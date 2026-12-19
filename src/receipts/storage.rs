use std::path::{Path, PathBuf};

use anyhow::Context;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::error::AppError;

const ALLOWED_EXTENSIONS: &[&str] = &["jpg", "png", "webp", "pdf"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectedFormat {
    pub extension: &'static str,
    pub mime_type: &'static str,
}

/// validates and detects receipt file format strictly from binary magic bytes
pub fn detect_receipt_format(bytes: &[u8]) -> Result<DetectedFormat, AppError> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok(DetectedFormat {
            extension: "jpg",
            mime_type: "image/jpeg",
        });
    }

    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Ok(DetectedFormat {
            extension: "png",
            mime_type: "image/png",
        });
    }

    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok(DetectedFormat {
            extension: "webp",
            mime_type: "image/webp",
        });
    }

    if bytes.starts_with(b"%PDF-") {
        return Ok(DetectedFormat {
            extension: "pdf",
            mime_type: "application/pdf",
        });
    }

    Err(AppError::Validation(
        "unsupported receipt format; only JPEG, PNG, WebP, and PDF files are allowed".to_owned(),
    ))
}

/// enforces strict `<uuid>.<allowed_ext>` naming to prevent path traversal and injection
pub fn validate_object_key(object_key: &str) -> Result<(), AppError> {
    let Some((stem, ext)) = object_key.split_once('.') else {
        return Err(AppError::Validation("invalid receipt object key".to_owned()));
    };

    if ext.contains('.') || !ALLOWED_EXTENSIONS.contains(&ext) {
        return Err(AppError::Validation("invalid receipt object key".to_owned()));
    }

    Uuid::parse_str(stem)
        .map_err(|_| AppError::Validation("invalid receipt object key".to_owned()))?;

    Ok(())
}

#[derive(Debug, Clone)]
pub struct LocalReceiptStorage {
    root_dir: PathBuf,
}

impl LocalReceiptStorage {
    pub fn new(storage_dir: &Path) -> anyhow::Result<Self> {
        let root_dir = std::fs::canonicalize(storage_dir).with_context(|| {
            format!(
                "failed to canonicalize receipt storage directory: {}",
                storage_dir.display()
            )
        })?;

        Ok(Self { root_dir })
    }

    pub async fn write_receipt(&self, bytes: &[u8], extension: &str) -> Result<String, AppError> {
        let object_key = format!("{}.{extension}", Uuid::new_v4());
        let final_path = self.resolve_safe_path(&object_key)?;
        let tmp_path = self.root_dir.join(format!("{object_key}.tmp"));

        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .await
            .context("failed to create temporary receipt file")?;

        let write_result: std::io::Result<()> = async {
            file.write_all(bytes).await?;
            file.flush().await?;
            file.sync_all().await?;
            Ok(())
        }
        .await;

        // explicitly close the file handle before renaming (required on Windows)
        drop(file);

        if let Err(err) = write_result {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(anyhow::Error::from(err)
                .context("failed to write receipt file")
                .into());
        }

        if let Err(err) = tokio::fs::rename(&tmp_path, &final_path).await {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(anyhow::Error::from(err)
                .context("failed to finalize receipt file")
                .into());
        }

        Ok(object_key)
    }

    pub async fn read_receipt(&self, object_key: &str) -> Result<Vec<u8>, AppError> {
        let path = self.resolve_safe_path(object_key)?;

        let canonical = match tokio::fs::canonicalize(&path).await {
            Ok(resolved) => resolved,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(AppError::NotFound("receipt file not found"));
            }
            Err(err) => {
                return Err(anyhow::Error::from(err)
                    .context("failed to resolve receipt file path")
                    .into());
            }
        };

        if !canonical.starts_with(&self.root_dir) {
            tracing::warn!(
                object_key,
                resolved_path = %canonical.display(),
                "blocked path traversal attempt outside storage directory"
            );
            return Err(AppError::Forbidden("access to requested file is denied"));
        }

        tokio::fs::read(&canonical)
            .await
            .context("failed to read receipt file")
            .map_err(AppError::Internal)
    }

    pub async fn delete_best_effort(&self, object_key: &str) {
        let Ok(path) = self.resolve_safe_path(object_key) else {
            return;
        };

        if let Err(err) = tokio::fs::remove_file(&path).await
            && err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(
                object_key,
                error = %err,
                "failed to remove receipt file from disk"
            );
        }
    }

    fn resolve_safe_path(&self, object_key: &str) -> Result<PathBuf, AppError> {
        validate_object_key(object_key)?;
        let candidate = self.root_dir.join(object_key);

        if candidate.parent() != Some(self.root_dir.as_path()) {
            return Err(AppError::Forbidden("invalid receipt file path"));
        }

        Ok(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_magic_bytes() -> anyhow::Result<()> {
        assert_eq!(
            detect_receipt_format(&[0xFF, 0xD8, 0xFF, 0xE0])?.mime_type,
            "image/jpeg"
        );
        assert_eq!(
            detect_receipt_format(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])?.mime_type,
            "image/png"
        );
        assert_eq!(
            detect_receipt_format(b"RIFF\x24\x00\x00\x00WEBP")?.mime_type,
            "image/webp"
        );
        assert_eq!(
            detect_receipt_format(b"%PDF-1.7\n")?.mime_type,
            "application/pdf"
        );
        Ok(())
    }

    #[test]
    fn rejects_unsafe_or_unknown_formats() {
        assert!(detect_receipt_format(b"").is_err());
        assert!(detect_receipt_format(b"plain text content").is_err());
        assert!(detect_receipt_format(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>").is_err());
        assert!(detect_receipt_format(b"GIF89a").is_err());
        assert!(detect_receipt_format(b"RIFF\x24\x00\x00\x00AVI ").is_err());
        assert!(detect_receipt_format(&[0xFF, 0xD8]).is_err());
    }

    #[test]
    fn validates_object_key_against_traversal() {
        assert!(validate_object_key("550e8400-e29b-41d4-a716-446655440000.jpg").is_ok());
        assert!(validate_object_key("550e8400-e29b-41d4-a716-446655440000.pdf").is_ok());

        assert!(validate_object_key("../etc/passwd").is_err());
        assert!(validate_object_key("..\\secret.jpg").is_err());
        assert!(validate_object_key("550e8400-e29b-41d4-a716-446655440000.php").is_err());
        assert!(validate_object_key("550e8400-e29b-41d4-a716-446655440000.jpg.php").is_err());
        assert!(validate_object_key("not-a-uuid.png").is_err());
    }
}
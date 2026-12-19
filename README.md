# tta-finance-api

Backend REST API untuk aplikasi pengelolaan keuangan mess (`tta-finance`), menangani autentikasi, RBAC (`ob`, `admin`, `finance`), sinkronisasi transaksi offline-first yang idempoten, tutup buku bulanan, serta unggah/unduh bukti nota melalui **local signed URL** (HMAC-SHA256).

## Stack

- **Language & Toolchain:** Rust `1.100.1` (`edition = 2024`), Cargo
- **HTTP Framework:** Axum `0.8.9`, Tower HTTP `0.7.1`
- **Async Runtime:** Tokio `1.54.2`
- **Database:** PostgreSQL `17` via SQLx `0.9.1` (`runtime-tokio`, `postgres`, `migrate`, `uuid`, `chrono`, `rust_decimal`)
- **Receipt Storage:** Local filesystem + HMAC-SHA256 signed URL (`STORAGE_DIR`)
- **Containerization:** Docker (multi-stage build)

## Struktur Repository

```text
tta-finance-api/
├── migrations/          # Skema & migrasi PostgreSQL (sqlx)
├── src/
│   └── main.rs          # Entrypoint API
├── storage/             # Direktori lokal bukti nota (di-ignore Git)
├── .env.example         # Template environment variables
├── .gitignore
├── Cargo.lock
├── Cargo.toml
└── Dockerfile
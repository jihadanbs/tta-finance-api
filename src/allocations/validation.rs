use jiff::civil::Date;
use rust_decimal::Decimal;

use crate::{
    allocations::model::{AllocationItemInput, AllocationPeriodType},
    error::AppError,
};

pub const MAX_PERIOD_LABEL_LEN: usize = 64;
pub const MAX_PURPOSE_LEN: usize = 1000;
pub const MAX_NOTE_LEN: usize = 1000;
pub const MAX_ITEM_NAME_LEN: usize = 120;
pub const MAX_ITEMS_PER_ALLOCATION: usize = 50;

const DEFAULT_PAGE_LIMIT: u32 = 20;
const MAX_PAGE_LIMIT: u32 = 100;

#[derive(Debug)]
pub struct ValidatedAllocationItem {
    pub item_name: String,
    pub quantity: i32,
    pub estimated_amount: Decimal,
    pub usage_purpose: String,
    pub is_replacement: bool,
    pub damage_reason: Option<String>,
}

fn max_monetary_amount() -> Decimal {
    // matches PostgreSQL NUMERIC(15, 2): max 9,999,999,999,999.99
    Decimal::new(999_999_999_999_999, 2)
}

pub fn validate_positive_amount(amount: Decimal, field: &str) -> Result<Decimal, AppError> {
    if amount <= Decimal::ZERO {
        return Err(AppError::Validation(format!(
            "{field} must be greater than zero"
        )));
    }

    if amount.normalize().scale() > 2 {
        return Err(AppError::Validation(format!(
            "{field} must have at most 2 decimal places"
        )));
    }

    if amount > max_monetary_amount() {
        return Err(AppError::Validation(format!(
            "{field} exceeds maximum supported amount"
        )));
    }

    Ok(amount)
}

pub fn resolve_approved_amount(
    requested_amount: Decimal,
    provided_amount: Option<Decimal>,
) -> Result<Decimal, AppError> {
    let Some(amount) = provided_amount else {
        return validate_positive_amount(requested_amount, "approved_amount");
    };

    let validated = validate_positive_amount(amount, "approved_amount")?;
    if validated > requested_amount {
        return Err(AppError::Validation(
            "approved_amount cannot exceed requested_amount".to_owned(),
        ));
    }

    Ok(validated)
}

pub fn validate_allocation_items(
    raw_items: &[AllocationItemInput],
) -> Result<(Vec<ValidatedAllocationItem>, Decimal), AppError> {
    if raw_items.is_empty() {
        return Err(AppError::Validation(
            "at least one item with usage_purpose is required for advance_request".to_owned(),
        ));
    }

    if raw_items.len() > MAX_ITEMS_PER_ALLOCATION {
        return Err(AppError::Validation(format!(
            "cannot exceed {MAX_ITEMS_PER_ALLOCATION} items per allocation"
        )));
    }

    let mut validated = Vec::with_capacity(raw_items.len());
    let mut total = Decimal::ZERO;

    for (idx, item) in raw_items.iter().enumerate() {
        let pos = idx + 1;
        let item_name = normalize_required_text(
            Some(item.item_name.as_str()),
            &format!("items[{pos}].item_name"),
            MAX_ITEM_NAME_LEN,
        )?;

        if item.quantity <= 0 {
            return Err(AppError::Validation(format!(
                "items[{pos}].quantity must be greater than zero"
            )));
        }

        let estimated_amount =
            validate_positive_amount(item.estimated_amount, &format!("items[{pos}].estimated_amount"))?;

        let usage_purpose = normalize_required_text(
            Some(item.usage_purpose.as_str()),
            &format!("items[{pos}].usage_purpose"),
            MAX_PURPOSE_LEN,
        )?;

        let damage_reason = if item.is_replacement {
            Some(normalize_required_text(
                item.damage_reason.as_deref(),
                &format!("items[{pos}].damage_reason"),
                MAX_PURPOSE_LEN,
            )?)
        } else {
            normalize_optional_text(
                item.damage_reason.as_deref(),
                &format!("items[{pos}].damage_reason"),
                MAX_PURPOSE_LEN,
            )?
        };

        total += estimated_amount;
        validated.push(ValidatedAllocationItem {
            item_name,
            quantity: item.quantity,
            estimated_amount,
            usage_purpose,
            is_replacement: item.is_replacement,
            damage_reason,
        });
    }

    validate_positive_amount(total, "requested_amount")?;
    Ok((validated, total))
}

pub fn resolve_period_label(
    raw: Option<&str>,
    period_type: AllocationPeriodType,
    office_date: Date,
) -> Result<String, AppError> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(label) => {
            if label.chars().count() > MAX_PERIOD_LABEL_LEN {
                return Err(AppError::Validation(format!(
                    "period_label must not exceed {MAX_PERIOD_LABEL_LEN} characters"
                )));
            }
            Ok(label.to_owned())
        }
        None => Ok(default_period_label(period_type, office_date)),
    }
}

#[must_use]
pub fn default_period_label(period_type: AllocationPeriodType, office_date: Date) -> String {
    match period_type {
        AllocationPeriodType::Daily => office_date.to_string(),
        AllocationPeriodType::Weekly => {
            let iso = office_date.iso_week_date();
            format!("{:04}-W{:02}", iso.year(), iso.week())
        }
        AllocationPeriodType::Monthly => {
            format!("{:04}-{:02}", office_date.year(), office_date.month())
        }
    }
}

pub fn normalize_optional_text(
    raw: Option<&str>,
    field: &str,
    max_len: usize,
) -> Result<Option<String>, AppError> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    if trimmed.chars().count() > max_len {
        return Err(AppError::Validation(format!(
            "{field} must not exceed {max_len} characters"
        )));
    }

    Ok(Some(trimmed.to_owned()))
}

pub fn normalize_required_text(
    raw: Option<&str>,
    field: &str,
    max_len: usize,
) -> Result<String, AppError> {
    normalize_optional_text(raw, field, max_len)?
        .ok_or_else(|| AppError::Validation(format!("{field} is required")))
}

pub fn normalize_pagination(
    limit: Option<u32>,
    offset: Option<u32>,
) -> Result<(i64, i64), AppError> {
    let limit = limit.unwrap_or(DEFAULT_PAGE_LIMIT);
    if limit == 0 || limit > MAX_PAGE_LIMIT {
        return Err(AppError::Validation(format!(
            "limit must be between 1 and {MAX_PAGE_LIMIT}"
        )));
    }

    let offset = offset.unwrap_or(0);
    Ok((i64::from(limit), i64::from(offset)))
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn validates_monetary_amounts_strictly() -> anyhow::Result<()> {
        assert!(validate_positive_amount(Decimal::from_str("500000")?, "requested_amount").is_ok());
        assert!(
            validate_positive_amount(Decimal::from_str("500000.50")?, "requested_amount").is_ok()
        );
        assert!(validate_positive_amount(Decimal::ZERO, "requested_amount").is_err());
        assert!(
            validate_positive_amount(Decimal::from_str("100.125")?, "requested_amount").is_err()
        );
        Ok(())
    }

    #[test]
    fn enforces_damage_reason_when_item_is_replacement() -> anyhow::Result<()> {
        let missing_reason = vec![AllocationItemInput {
            item_name: "Sapu lantai".to_owned(),
            quantity: 2,
            estimated_amount: Decimal::from_str("50000.00")?,
            usage_purpose: "Membersihkan ruang kerja".to_owned(),
            is_replacement: true,
            damage_reason: None,
        }];
        assert!(validate_allocation_items(&missing_reason).is_err());

        let valid_replacement = vec![AllocationItemInput {
            item_name: "Sapu lantai".to_owned(),
            quantity: 2,
            estimated_amount: Decimal::from_str("50000.00")?,
            usage_purpose: "Membersihkan ruang kerja".to_owned(),
            is_replacement: true,
            damage_reason: Some("Gagang patah saat dipakai".to_owned()),
        }];
        let (_, total) = validate_allocation_items(&valid_replacement)?;
        assert_eq!(total, Decimal::from_str("50000.00")?);
        Ok(())
    }

    #[test]
    fn enforces_approved_amount_ceiling() -> anyhow::Result<()> {
        let requested = Decimal::from_str("1000000.00")?;
        assert_eq!(resolve_approved_amount(requested, None)?, requested);
        assert!(
            resolve_approved_amount(requested, Some(Decimal::from_str("1000000.01")?)).is_err()
        );
        Ok(())
    }

    #[test]
    fn generates_default_period_labels_from_office_date() -> anyhow::Result<()> {
        let date = Date::new(2026, 12, 20)?;
        assert_eq!(
            default_period_label(AllocationPeriodType::Daily, date),
            "2026-12-20"
        );
        assert_eq!(
            default_period_label(AllocationPeriodType::Weekly, date),
            "2026-W51"
        );
        assert_eq!(
            default_period_label(AllocationPeriodType::Monthly, date),
            "2026-12"
        );
        Ok(())
    }
}
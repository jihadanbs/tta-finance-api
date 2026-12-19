use jiff::civil::Date;
use rust_decimal::Decimal;

use crate::{allocations::model::AllocationPeriodType, error::AppError};

pub const MAX_PERIOD_LABEL_LEN: usize = 64;
pub const MAX_PURPOSE_LEN: usize = 1000;
pub const MAX_NOTE_LEN: usize = 1000;

const DEFAULT_PAGE_LIMIT: u32 = 20;
const MAX_PAGE_LIMIT: u32 = 100;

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
        return Ok(requested_amount);
    };

    let validated = validate_positive_amount(amount, "approved_amount")?;
    if validated > requested_amount {
        return Err(AppError::Validation(
            "approved_amount cannot exceed requested_amount".to_owned(),
        ));
    }

    Ok(validated)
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
        assert!(
            validate_positive_amount(Decimal::from_str("500000.500")?, "requested_amount").is_ok()
        );

        assert!(validate_positive_amount(Decimal::ZERO, "requested_amount").is_err());
        assert!(validate_positive_amount(Decimal::from_str("-100")?, "requested_amount").is_err());
        assert!(
            validate_positive_amount(Decimal::from_str("100.125")?, "requested_amount").is_err()
        );
        assert!(
            validate_positive_amount(Decimal::from_str("10000000000000.00")?, "requested_amount")
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn enforces_approved_amount_ceiling() -> anyhow::Result<()> {
        let requested = Decimal::from_str("1000000.00")?;

        assert_eq!(resolve_approved_amount(requested, None)?, requested);
        assert_eq!(
            resolve_approved_amount(requested, Some(Decimal::from_str("750000.00")?))?,
            Decimal::from_str("750000.00")?
        );
        assert!(resolve_approved_amount(requested, Some(Decimal::from_str("1000000.01")?)).is_err());
        assert!(resolve_approved_amount(requested, Some(Decimal::ZERO)).is_err());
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

    #[test]
    fn validates_pagination_bounds() {
        assert_eq!(normalize_pagination(None, None).ok(), Some((20, 0)));
        assert_eq!(normalize_pagination(Some(100), Some(40)).ok(), Some((100, 40)));
        assert!(normalize_pagination(Some(0), None).is_err());
        assert!(normalize_pagination(Some(101), None).is_err());
    }
}
use jiff::civil::Date;
use rust_decimal::Decimal;

use crate::error::AppError;

pub const MAX_CATEGORY_LEN: usize = 80;
pub const MAX_DESCRIPTION_LEN: usize = 1000;

pub fn normalize_category(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("category is required".to_owned()));
    }
    if trimmed.chars().count() > MAX_CATEGORY_LEN {
        return Err(AppError::Validation(format!(
            "category must not exceed {MAX_CATEGORY_LEN} characters"
        )));
    }
    Ok(trimmed.to_owned())
}

pub fn resolve_tx_date(provided: Option<Date>, office_today: Date) -> Result<Date, AppError> {
    let date = provided.unwrap_or(office_today);
    if date > office_today {
        return Err(AppError::Validation(
            "tx_date cannot be in the future".to_owned(),
        ));
    }
    Ok(date)
}

pub fn validate_date_range(from: Option<Date>, to: Option<Date>) -> Result<(), AppError> {
    if let (Some(start), Some(end)) = (from, to)
        && start > end
    {
        return Err(AppError::Validation(
            "date_from cannot be later than date_to".to_owned(),
        ));
    }
    Ok(())
}

/** returns `(confirmed_balance, available_balance)`
 * unverified incoming transactions (`pending_in`) are excluded from spendable balance,
 * while unverified expenses (`pending_out`) are reserved to prevent overspending
 */
#[must_use]
pub fn compute_balances(
    disbursed_amount: Decimal,
    approved_in: Decimal,
    approved_out: Decimal,
    pending_out: Decimal,
) -> (Decimal, Decimal) {
    let confirmed_balance = disbursed_amount + approved_in - approved_out;
    let available_balance = confirmed_balance - pending_out;
    (confirmed_balance, available_balance)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn normalizes_and_validates_category() -> anyhow::Result<()> {
        assert_eq!(normalize_category("  galon  ")?, "galon");
        assert!(normalize_category("   ").is_err());
        assert!(normalize_category(&"a".repeat(MAX_CATEGORY_LEN + 1)).is_err());
        Ok(())
    }

    #[test]
    fn rejects_future_transaction_dates() -> anyhow::Result<()> {
        let today = Date::new(2026, 12, 20)?;
        let yesterday = Date::new(2026, 12, 19)?;
        let tomorrow = Date::new(2026, 12, 21)?;

        assert_eq!(resolve_tx_date(None, today)?, today);
        assert_eq!(resolve_tx_date(Some(yesterday), today)?, yesterday);
        assert!(resolve_tx_date(Some(tomorrow), today).is_err());
        Ok(())
    }

    #[test]
    fn computes_confirmed_and_available_balances() -> anyhow::Result<()> {
        let (confirmed, available) = compute_balances(
            Decimal::from_str("450000.00")?,
            Decimal::from_str("25000.00")?,
            Decimal::from_str("100000.00")?,
            Decimal::from_str("50000.00")?,
        );

        assert_eq!(confirmed, Decimal::from_str("375000.00")?);
        assert_eq!(available, Decimal::from_str("325000.00")?);
        Ok(())
    }

    #[test]
    fn rejects_inverted_date_range() -> anyhow::Result<()> {
        let earlier = Date::new(2026, 12, 1)?;
        let later = Date::new(2026, 12, 20)?;

        assert!(validate_date_range(Some(earlier), Some(later)).is_ok());
        assert!(validate_date_range(Some(later), Some(earlier)).is_err());
        Ok(())
    }
}
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, Sub};

use crate::currency::Currency;
use crate::error::ValidationError;

/// Represents a monetary amount with currency
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    amount: Decimal,
    currency: Currency,
}

impl Money {
    /// Creates a new Money instance
    pub fn new(amount: Decimal, currency: Currency) -> Result<Self, ValidationError> {
        if amount.is_sign_negative() {
            return Err(ValidationError::NegativeAmount {
                amount: amount.to_string(),
            });
        }
        Ok(Money { amount, currency })
    }

    /// Creates Money allowing negative amounts (for debits/credits)
    pub fn new_signed(amount: Decimal, currency: Currency) -> Self {
        Money { amount, currency }
    }

    /// Returns the amount
    pub fn amount(&self) -> Decimal {
        self.amount
    }

    /// Returns the currency
    pub fn currency(&self) -> Currency {
        self.currency
    }

    /// Checks if the amount is zero
    pub fn is_zero(&self) -> bool {
        self.amount.is_zero()
    }

    /// Checks if the amount is positive
    pub fn is_positive(&self) -> bool {
        self.amount.is_sign_positive() && !self.amount.is_zero()
    }

    /// Checks if the amount is negative
    pub fn is_negative(&self) -> bool {
        self.amount.is_sign_negative()
    }
}

impl Add for Money {
    type Output = Result<Money, ValidationError>;

    fn add(self, other: Money) -> Self::Output {
        if self.currency != other.currency {
            return Err(ValidationError::CurrencyMismatch {
                expected: self.currency.to_string(),
                actual: other.currency.to_string(),
            });
        }
        Ok(Money {
            amount: self.amount + other.amount,
            currency: self.currency,
        })
    }
}

impl Sub for Money {
    type Output = Result<Money, ValidationError>;

    fn sub(self, other: Money) -> Self::Output {
        if self.currency != other.currency {
            return Err(ValidationError::CurrencyMismatch {
                expected: self.currency.to_string(),
                actual: other.currency.to_string(),
            });
        }
        Ok(Money {
            amount: self.amount - other.amount,
            currency: self.currency,
        })
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.amount, self.currency)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_money_creation() {
        let money = Money::new(dec!(100.50), Currency::USD).unwrap();
        assert_eq!(money.amount(), dec!(100.50));
        assert_eq!(money.currency(), Currency::USD);
    }

    #[test]
    fn test_negative_amount_rejected() {
        let result = Money::new(dec!(-50.00), Currency::USD);
        assert!(result.is_err());
    }

    #[test]
    fn test_signed_money() {
        let money = Money::new_signed(dec!(-50.00), Currency::USD);
        assert!(money.is_negative());
    }

    #[test]
    fn test_money_addition_same_currency() {
        let m1 = Money::new(dec!(100.00), Currency::USD).unwrap();
        let m2 = Money::new(dec!(50.00), Currency::USD).unwrap();
        let result = (m1 + m2).unwrap();
        assert_eq!(result.amount(), dec!(150.00));
    }

    #[test]
    fn test_money_addition_different_currency() {
        let m1 = Money::new(dec!(100.00), Currency::USD).unwrap();
        let m2 = Money::new(dec!(50.00), Currency::EUR).unwrap();
        let result = m1 + m2;
        assert!(result.is_err());
    }

    #[test]
    fn test_money_subtraction() {
        let m1 = Money::new(dec!(100.00), Currency::USD).unwrap();
        let m2 = Money::new(dec!(30.00), Currency::USD).unwrap();
        let result = (m1 - m2).unwrap();
        assert_eq!(result.amount(), dec!(70.00));
    }

    #[test]
    fn test_is_zero() {
        let money = Money::new(Decimal::ZERO, Currency::USD).unwrap();
        assert!(money.is_zero());
    }

    #[test]
    fn test_display() {
        let money = Money::new(dec!(123.45), Currency::USD).unwrap();
        assert_eq!(money.to_string(), "123.45 USD");
    }
}

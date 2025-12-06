use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::error::ValidationError;

/// ISO 4217 currency code (3-letter uppercase)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Currency([u8; 3]);

impl Currency {
    /// Creates a new Currency from a 3-letter ISO 4217 code
    pub fn new(code: &str) -> Result<Self, ValidationError> {
        Self::validate_code(code)?;
        let bytes = code.as_bytes();
        Ok(Currency([bytes[0], bytes[1], bytes[2]]))
    }

    /// Validates that a currency code conforms to ISO 4217 standard
    fn validate_code(code: &str) -> Result<(), ValidationError> {
        if code.len() != 3 {
            return Err(ValidationError::InvalidCurrencyCode {
                code: code.to_string(),
                reason: "Currency code must be exactly 3 characters".to_string(),
            });
        }

        if !code.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(ValidationError::InvalidCurrencyCode {
                code: code.to_string(),
                reason: "Currency code must contain only uppercase ASCII letters".to_string(),
            });
        }

        Ok(())
    }

    /// Returns the currency code as a string
    pub fn code(&self) -> String {
        String::from_utf8_lossy(&self.0).to_string()
    }

    /// Common currency constants
    pub const USD: Currency = Currency(*b"USD");
    pub const EUR: Currency = Currency(*b"EUR");
    pub const GBP: Currency = Currency(*b"GBP");
    pub const JPY: Currency = Currency(*b"JPY");
    pub const CHF: Currency = Currency(*b"CHF");
    pub const CAD: Currency = Currency(*b"CAD");
    pub const AUD: Currency = Currency(*b"AUD");
}

impl FromStr for Currency {
    type Err = ValidationError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Currency::new(s)
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_currency_codes() {
        assert!(Currency::new("USD").is_ok());
        assert!(Currency::new("EUR").is_ok());
        assert!(Currency::new("GBP").is_ok());
    }

    #[test]
    fn test_invalid_length() {
        assert!(Currency::new("US").is_err());
        assert!(Currency::new("USDD").is_err());
        assert!(Currency::new("").is_err());
    }

    #[test]
    fn test_lowercase_rejected() {
        assert!(Currency::new("usd").is_err());
        assert!(Currency::new("Usd").is_err());
    }

    #[test]
    fn test_non_alpha_rejected() {
        assert!(Currency::new("US1").is_err());
        assert!(Currency::new("U$D").is_err());
    }

    #[test]
    fn test_currency_display() {
        let usd = Currency::USD;
        assert_eq!(usd.to_string(), "USD");
    }

    #[test]
    fn test_currency_equality() {
        let usd1 = Currency::new("USD").unwrap();
        let usd2 = Currency::USD;
        assert_eq!(usd1, usd2);
    }
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    /// **Feature: core-banking-ledger, Property 15: Currency Code Validation**
    /// **Validates: Requirements 11.1**
    ///
    /// For any transaction with currency codes, all currency codes conform to
    /// ISO 4217 standard (3-letter uppercase codes).
    #[test]
    fn prop_currency_code_validation() {
        proptest!(ProptestConfig::with_cases(100), |(code in "[A-Z]{3}")| {
            // Valid 3-letter uppercase codes should always succeed
            let result = Currency::new(&code);
            prop_assert!(result.is_ok(), "Valid ISO 4217 code '{}' should be accepted", code);
            
            // Verify the code round-trips correctly
            let currency = result.unwrap();
            prop_assert_eq!(currency.code(), code);
        });
    }

    #[test]
    fn prop_invalid_length_rejected() {
        proptest!(ProptestConfig::with_cases(100), |(code in "[A-Z]{0,2}|[A-Z]{4,10}")| {
            // Codes that are not exactly 3 characters should be rejected
            let result = Currency::new(&code);
            prop_assert!(result.is_err(), "Code '{}' with invalid length should be rejected", code);
        });
    }

    #[test]
    fn prop_lowercase_rejected() {
        proptest!(ProptestConfig::with_cases(100), |(code in "[a-z]{3}")| {
            // Lowercase codes should be rejected
            let result = Currency::new(&code);
            prop_assert!(result.is_err(), "Lowercase code '{}' should be rejected", code);
        });
    }

    #[test]
    fn prop_mixed_case_rejected() {
        proptest!(ProptestConfig::with_cases(100), |(
            c1 in "[A-Z]",
            c2 in "[a-z]",
            c3 in "[A-Z]"
        )| {
            let code = format!("{}{}{}", c1, c2, c3);
            let result = Currency::new(&code);
            prop_assert!(result.is_err(), "Mixed case code '{}' should be rejected", code);
        });
    }

    #[test]
    fn prop_non_alpha_rejected() {
        proptest!(ProptestConfig::with_cases(100), |(
            c1 in "[A-Z]",
            c2 in "[0-9!@#$%^&*()_+\\-=\\[\\]{}|;:',.<>?/]",
            c3 in "[A-Z]"
        )| {
            let code = format!("{}{}{}", c1, c2, c3);
            let result = Currency::new(&code);
            prop_assert!(result.is_err(), "Code '{}' with non-alpha character should be rejected", code);
        });
    }

    #[test]
    fn prop_currency_equality() {
        proptest!(ProptestConfig::with_cases(100), |(code in "[A-Z]{3}")| {
            let currency1 = Currency::new(&code).unwrap();
            let currency2 = Currency::new(&code).unwrap();
            prop_assert_eq!(currency1, currency2, "Same currency codes should be equal");
        });
    }

    #[test]
    fn prop_currency_serialization_roundtrip() {
        proptest!(ProptestConfig::with_cases(100), |(code in "[A-Z]{3}")| {
            let currency = Currency::new(&code).unwrap();
            
            // Serialize to JSON
            let json = serde_json::to_string(&currency).unwrap();
            
            // Deserialize back
            let deserialized: Currency = serde_json::from_str(&json).unwrap();
            
            prop_assert_eq!(currency, deserialized, "Currency should round-trip through JSON");
        });
    }
}

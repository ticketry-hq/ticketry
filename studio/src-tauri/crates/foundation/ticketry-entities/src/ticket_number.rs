//! Exact ticket numbers with an order-preserving representation for SQLite.

use std::{fmt, str::FromStr};

use sea_orm::{
    sea_query::{ArrayType, ColumnType, Nullable, ValueType, ValueTypeErr},
    ColIdx, DbErr, QueryResult, TryGetError, TryGetable, Value,
};
use serde::{Serialize, Serializer};

pub const TICKET_NUMBER_OVERFLOW: i32 = 100_000;

/// The sole persisted representation is the digits prefixed by their length.
/// The ten-digit prefix can represent any value that fits in a SQLite cell.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TicketNumber(String);

impl TicketNumber {
    pub fn decimal(&self) -> &str {
        self.0
            .split_once(':')
            .expect("number is stored with its length")
            .1
    }

    pub fn as_i32(&self) -> Option<i32> {
        self.decimal().parse().ok()
    }

    fn decode(value: &str) -> Result<Self, ValueTypeErr> {
        if let Some((_, decimal)) = value.split_once(':') {
            let number = decimal.parse::<Self>()?;
            return (number.0 == value).then_some(number).ok_or(ValueTypeErr);
        }
        // Older databases and isolated command fixtures can still have bare digits.
        value.parse()
    }
}

impl FromStr for TicketNumber {
    type Err = ValueTypeErr;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ValueTypeErr);
        }
        let digits = value.trim_start_matches('0');
        let digits = if digits.is_empty() { "0" } else { digits };
        Ok(Self(format!("{:010}:{digits}", digits.len())))
    }
}

impl From<i32> for TicketNumber {
    fn from(number: i32) -> Self {
        number
            .to_string()
            .parse()
            .expect("ordinary ticket numbers are nonnegative")
    }
}

impl fmt::Display for TicketNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.decimal())
    }
}

impl Serialize for TicketNumber {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.decimal())
    }
}

impl From<TicketNumber> for Value {
    fn from(number: TicketNumber) -> Self {
        number.0.into()
    }
}

impl Nullable for TicketNumber {
    fn null() -> Value {
        <String as Nullable>::null()
    }
}

impl ValueType for TicketNumber {
    fn try_from(value: Value) -> Result<Self, ValueTypeErr> {
        match value {
            Value::String(Some(value)) => Self::decode(&value),
            value => {
                <i32 as ValueType>::try_from(value).and_then(|value| value.to_string().parse())
            }
        }
    }

    fn type_name() -> String {
        "TicketNumber".to_owned()
    }

    fn array_type() -> ArrayType {
        <String as ValueType>::array_type()
    }

    fn column_type() -> ColumnType {
        ColumnType::Text
    }
}

impl TryGetable for TicketNumber {
    fn try_get_by<I: ColIdx>(result: &QueryResult, index: I) -> Result<Self, TryGetError> {
        let value = match String::try_get_by(result, index) {
            Ok(text) => text,
            Err(text_error) => match i64::try_get_by(result, index) {
                Ok(number) => number.to_string(),
                Err(_) => return Err(text_error),
            },
        };
        Self::decode(&value)
            .map_err(|_| DbErr::Custom("Invalid ticket number in storage".to_owned()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_numbers_round_trip_and_sort_in_numeric_order() {
        let digits = [
            "0",
            "9",
            "10",
            "99999",
            "100000",
            "2147483648",
            "9999999999999999999999999999999",
        ];
        let numbers: Vec<TicketNumber> =
            digits.iter().map(|digit| digit.parse().unwrap()).collect();
        assert!(numbers.windows(2).all(|pair| pair[0] < pair[1]));
        for (digits, number) in digits.iter().zip(numbers) {
            assert_eq!(number.decimal(), *digits);
            assert_eq!(
                <TicketNumber as ValueType>::try_from(number.clone().into()).unwrap(),
                number
            );
        }
    }
}

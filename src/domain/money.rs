use rust_decimal::Decimal;
use serde::{Serialize, Serializer};

/// Money is a decimal amount with its ISO 4217 currency ([BIZ-24]).
#[derive(Serialize)]
pub struct Money {
    /// Serialized as a string with exactly two fraction digits ([BIZ-23]).
    #[serde(serialize_with = "two_fraction_digits")]
    pub amount: Decimal,
    pub currency: String,
}

fn two_fraction_digits<S: Serializer>(amount: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(&format_args!("{amount:.2}"))
}

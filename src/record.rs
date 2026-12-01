use std::str::FromStr;
use std::sync::Arc;

pub mod a;
pub mod b;
pub mod extension;
pub mod h;
pub mod l;

pub use a::ARecord;
pub use b::{BRecord, split_latitude, split_longitude};
pub use extension::{
    ExtensionEntry, ExtensionRecord, Extensions, InvalidExtensionRecord, InvalidExtensions,
};
pub use h::{AltitudeDatum, FlightDate, HRecord, HSource, HValue};
pub use l::LRecord;

/// A record of an IGC file, named by the letter that starts its line.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    A(ARecord),
    B(BRecord),
    H(HRecord),
    /// The declaration of the extensions of the B records that follow.
    I(Arc<ExtensionRecord>),
    L(LRecord),
}

/// The number that `digits` spell, or `None` unless they are all ASCII digits.
pub fn number<T: FromStr>(digits: &[u8]) -> Option<T> {
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    str::from_utf8(digits).ok()?.parse().ok()
}

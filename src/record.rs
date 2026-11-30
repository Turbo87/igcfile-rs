use std::str::FromStr;

pub mod a;
pub mod b;
pub mod h;
pub mod l;

pub use a::ARecord;
pub use b::BRecord;
pub use h::{AltitudeDatum, FlightDate, HRecord, HSource, HValue};
pub use l::LRecord;

/// A record of an IGC file, named by the letter that starts its line.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    A(ARecord),
    B(BRecord),
    H(HRecord),
    L(LRecord),
}

/// The number that `digits` spell, or `None` unless they are all ASCII digits.
pub fn number<T: FromStr>(digits: &[u8]) -> Option<T> {
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    str::from_utf8(digits).ok()?.parse().ok()
}

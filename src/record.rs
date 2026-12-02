use std::io;
use std::str::FromStr;
use std::sync::Arc;

use crate::{InvalidRecord, Time};

pub mod a;
pub mod b;
pub mod e;
pub mod extension;
pub mod f;
pub mod h;
pub mod l;

pub use a::ARecord;
pub use b::{BRecord, split_latitude, split_longitude};
pub use e::ERecord;
pub use extension::{
    ExtensionEntry, ExtensionRecord, Extensions, InvalidExtensionRecord, InvalidExtensions,
};
pub use f::FRecord;
pub use h::{AltitudeDatum, FlightDate, HRecord, HSource, HValue};
pub use l::LRecord;

/// A record of an IGC file, named by the letter that starts its line.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    A(ARecord),
    B(BRecord),
    E(ERecord),
    F(FRecord),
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

/// The time of an `HHMMSS` field.
fn parse_time(field: &[u8; 6]) -> Option<Time> {
    let [hour, minute, second] = [&field[..2], &field[2..4], &field[4..6]].map(number);
    Time::new(hour?, minute?, second?).ok()
}

/// Fails for a time with a fraction of a second, which an `HHMMSS` field can't
/// hold.
fn check_time(time: Time) -> Result<(), InvalidRecord> {
    if time.nanosecond() != 0 {
        return Err(InvalidRecord::FractionalSecond);
    }
    Ok(())
}

/// Writes the `HHMMSS` field of the time, without its fraction of a second.
fn write_time(out: &mut impl io::Write, time: Time) -> io::Result<()> {
    let (hour, minute, second) = (time.hour(), time.minute(), time.second());
    write!(out, "{hour:02}{minute:02}{second:02}")
}

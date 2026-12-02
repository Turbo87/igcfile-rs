//! A reader and writer for IGC flight recorder files.
//!
//! The `jiff` and `time` features add conversions between the date and time
//! types of this crate and those of the `jiff` and `time` crates.

mod date_time;
mod dating;
mod policy;
mod reader;
mod record;
mod text;
mod tlc;
mod writer;

#[cfg(any(feature = "jiff", feature = "time"))]
pub use date_time::TimestampOutOfRange;
pub use date_time::{Date, InvalidDate, InvalidTime, Time, Timestamp};
pub use policy::Policy;
pub use reader::{Line, LineError, LineErrorKind, Reader, Violation};
pub use record::{
    ARecord, AltitudeDatum, BRecord, CRecord, DRecord, ERecord, ExtensionEntry, ExtensionRecord,
    Extensions, FRecord, FlightDate, GRecord, HRecord, HSource, HValue, InvalidExtensionRecord,
    InvalidExtensions, KRecord, LRecord, NRecord, Record, TaskDeclaration, TaskPoint,
    split_latitude, split_longitude,
};
pub use text::{InvalidText, Text};
pub use tlc::{InvalidTlc, Tlc};
pub use writer::{InvalidRecord, WriteError, Writer};

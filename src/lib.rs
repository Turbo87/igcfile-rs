#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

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
    ARecord, AltitudeDatum, BRecord, CRecord, DRecord, ERecord, EngineNoiseLevel, ExtensionEntry,
    ExtensionRecord, ExtensionValue, Extensions, ExtensionsBuilder, FRecord, FixAccuracy,
    FlightDate, GRecord, GroundSpeed, HRecord, HSource, HValue, InvalidExtensionField,
    InvalidExtensionRecord, InvalidExtensionValue, InvalidExtensions, KRecord, LRecord,
    MissingExtensionValue, NRecord, OutsideAirTemperature, PropulsionLevel, Record,
    SatellitesInUse, TaskDeclaration, TaskPoint, TotalEnergyVario, TrueAirspeed, TrueTrack,
    VerticalAcceleration, WindDirection, WindSpeed, WindVelocity, split_altitude, split_latitude,
    split_longitude,
};
pub use text::{InvalidText, Text};
pub use tlc::{InvalidTlc, Tlc};
pub use writer::{InvalidRecord, WriteError, Writer};

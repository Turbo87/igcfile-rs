use std::io::Write;

use crate::Tlc;
use crate::record::number;

/// The typed value of the [extension](crate::Extensions) of one TLC.
///
/// Each implementor is a marker type for one [TLC](Tlc), such as
/// [`FixAccuracy`] for `FXA`. It converts the bytes of the extension to a Rust
/// value in a fixed unit, and back. Read a value with
/// [`Extensions::get()`](crate::Extensions::get) and set one with
/// [`ExtensionsBuilder::set()`](crate::ExtensionsBuilder::set).
///
/// The [extension layout](crate::ExtensionRecord) gives the width of each
/// extension. Some TLCs have more than one width, and the width can set the
/// scale of the value. For example, [`GroundSpeed`] reads `12345` as
/// 123.45 km/h and `123` as 123 km/h.
///
/// Implement this trait for a TLC that this crate has no type for.
///
/// # Examples
///
/// Read the heart rate of the pilot in beats per minute from an `HRT` extension
/// of 3 digits:
///
/// ```
/// use std::sync::Arc;
///
/// use igcfile::{
///     ExtensionRecord, ExtensionValue, Extensions, InvalidExtensionValue, Tlc,
/// };
///
/// struct HeartRate;
///
/// impl ExtensionValue for HeartRate {
///     const CODE: Tlc = Tlc::new(*b"HRT");
///     type Value = u16;
///
///     fn decode(bytes: &[u8]) -> Option<u16> {
///         if bytes.len() != 3 || !bytes.iter().all(u8::is_ascii_digit) {
///             return None;
///         }
///         str::from_utf8(bytes).ok()?.parse().ok()
///     }
///
///     fn encode(
///         value: u16,
///         field: &mut [u8],
///     ) -> Result<(), InvalidExtensionValue> {
///         let digits = format!("{value:03}");
///         if field.len() != 3 || digits.len() != 3 {
///             return Err(InvalidExtensionValue);
///         }
///         field.copy_from_slice(digits.as_bytes());
///         Ok(())
///     }
/// }
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let layout = ExtensionRecord::contiguous([(HeartRate::CODE, 3)])?;
/// let mut builder = Extensions::builder(Arc::new(layout));
/// builder.set::<HeartRate>(112)?;
/// let extensions = builder.build()?;
/// assert_eq!(extensions.as_bytes(), b"112");
/// assert_eq!(extensions.get::<HeartRate>(), Some(112));
/// # Ok(()) }
/// ```
pub trait ExtensionValue {
    /// The TLC of the extension that holds the value.
    const CODE: Tlc;
    /// The Rust type of the value, in the unit of the marker type.
    type Value;

    /// Converts the bytes of an extension to a value.
    ///
    /// `bytes` has the width that the extension layout declares. Returns
    /// `None` in these cases:
    ///
    /// - The marker type has no format for that width.
    /// - The bytes are not a number. A flight recorder writes `?` bytes for
    ///   data that is not available, so these give `None` too.
    /// - The number means that the value is unknown.
    fn decode(bytes: &[u8]) -> Option<Self::Value>;

    /// Writes the value into `field`.
    ///
    /// `field` has the width that the extension layout declares. The types of
    /// this crate round a decimal value to the nearest step of the format.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidExtensionValue`] when the marker type has no format
    /// for the width of `field`, or when the value does not fit that width.
    /// `field` keeps its bytes then.
    fn encode(value: Self::Value, field: &mut [u8]) -> Result<(), InvalidExtensionValue>;
}

/// The error for a value that an extension cannot hold.
///
/// [`ExtensionValue::encode()`] returns it when the marker type has no format
/// for the width of the extension, or when the value is out of range for that
/// width. An unknown value, such as `999` for a 3-digit [`TrueAirspeed`], is
/// also out of range, and so are NaN and infinite values.
/// [`ExtensionsBuilder::set()`](crate::ExtensionsBuilder::set) returns it
/// inside [`InvalidExtensionField::Value`](crate::InvalidExtensionField::Value).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the value doesn't fit the width of the extension")]
pub struct InvalidExtensionValue;

/// How an extension of one width holds a value as a zero-padded decimal
/// integer.
#[derive(Debug, Clone, Copy)]
struct Format {
    /// The number of integer steps in one unit of the value, such as 100 for
    /// hundredths.
    steps_per_unit: u16,
    /// Whether the integer can be negative.
    ///
    /// A negative integer is a `-` and zero-padded digits, so it has one digit
    /// less than the width.
    signed: bool,
    /// The integer that means "unknown value", if the format has one.
    unknown: Option<i32>,
}

impl Format {
    /// Creates a format for integers from 0.
    const fn unsigned(steps_per_unit: u16) -> Format {
        Format {
            steps_per_unit,
            signed: false,
            unknown: None,
        }
    }

    /// Creates a format for integers that can be negative.
    const fn signed(steps_per_unit: u16) -> Format {
        Format {
            signed: true,
            ..Format::unsigned(steps_per_unit)
        }
    }

    /// Returns the format with an integer that means "unknown value".
    const fn unknown(self, integer: i32) -> Format {
        Format {
            unknown: Some(integer),
            ..self
        }
    }

    /// Reads the integer of `bytes`, or `None` for other bytes than digits and
    /// for the unknown value.
    fn decode(self, bytes: &[u8]) -> Option<i32> {
        let (sign, digits) = match bytes {
            [b'-', digits @ ..] if self.signed => (-1, digits),
            digits => (1, digits),
        };
        let integer = sign * number::<i32>(digits)?;
        (Some(integer) != self.unknown).then_some(integer)
    }

    /// Writes the integer into `field`, or fails without a change to `field`
    /// when the integer does not fit its width or is the unknown value.
    fn encode(self, integer: i32, mut field: &mut [u8]) -> Result<(), InvalidExtensionValue> {
        let width = field.len();
        // The largest integer of `count` digits. Every format has a width of at
        // most 5, so the power fits an `i32`.
        let digits = |count| u32::try_from(count).map_or(i32::MAX, |count| 10_i32.pow(count) - 1);
        let min = if self.signed { -digits(width - 1) } else { 0 };
        if !(min..=digits(width)).contains(&integer) || Some(integer) == self.unknown {
            return Err(InvalidExtensionValue);
        }
        write!(field, "{integer:0width$}").map_err(|_| InvalidExtensionValue)
    }
}

/// A Rust type of a value that a [`Format`] holds as an integer number of
/// steps.
trait Decimal: Sized {
    /// Converts a number of steps to a value, or `None` when the type cannot
    /// hold it.
    fn from_steps(steps: i32, steps_per_unit: u16) -> Option<Self>;
    /// Converts a value to a number of steps, or `None` when `i32` cannot hold
    /// it.
    fn to_steps(self, steps_per_unit: u16) -> Option<i32>;
}

/// Implements [`Decimal`] for unsigned integer types, which hold only whole
/// units.
macro_rules! unsigned_decimal {
    ($($integer:ty),+) => {$(
        impl Decimal for $integer {
            fn from_steps(steps: i32, steps_per_unit: u16) -> Option<$integer> {
                let steps_per_unit = i32::from(steps_per_unit);
                let whole = steps % steps_per_unit == 0;
                whole.then(|| <$integer>::try_from(steps / steps_per_unit).ok())?
            }

            fn to_steps(self, steps_per_unit: u16) -> Option<i32> {
                i32::from(self).checked_mul(i32::from(steps_per_unit))
            }
        }
    )+};
}

unsigned_decimal!(u8, u16);

impl Decimal for f64 {
    fn from_steps(steps: i32, steps_per_unit: u16) -> Option<f64> {
        Some(f64::from(steps) / f64::from(steps_per_unit))
    }

    /// Rounds to the nearest step, and half a step away from zero.
    fn to_steps(self, steps_per_unit: u16) -> Option<i32> {
        let steps = (self * f64::from(steps_per_unit)).round();
        let fits = steps.is_finite() && steps.abs() <= f64::from(i32::MAX);
        fits.then_some(steps as i32)
    }
}

/// Returns the format for the width, if the list has one.
fn format(formats: &[(usize, Format)], width: usize) -> Option<Format> {
    let format = formats
        .iter()
        .find(|&&(format_width, _)| format_width == width);
    format.map(|&(_, format)| format)
}

/// Reads a value in the format for the width of `bytes`.
fn decode<T: Decimal>(bytes: &[u8], formats: &[(usize, Format)]) -> Option<T> {
    let format = format(formats, bytes.len())?;
    T::from_steps(format.decode(bytes)?, format.steps_per_unit)
}

/// Writes a value in the format for the width of `field`.
fn encode<T: Decimal>(
    value: T,
    field: &mut [u8],
    formats: &[(usize, Format)],
) -> Result<(), InvalidExtensionValue> {
    let format = format(formats, field.len()).ok_or(InvalidExtensionValue)?;
    let steps = value.to_steps(format.steps_per_unit);
    format.encode(steps.ok_or(InvalidExtensionValue)?, field)
}

/// Defines a marker type that implements [`ExtensionValue`] for one TLC.
///
/// Each `width => format` pair gives the format of an extension of that width.
/// Other widths have no format.
macro_rules! decimal_marker {
    (
        $(#[$doc:meta])*
        $marker:ident: $code:ident as $value:ty,
        $($width:literal => $format:expr),+ $(,)?
    ) => {
        $(#[$doc])*
        ///
        /// Read the value with [`Extensions::get()`](crate::Extensions::get),
        /// and see [`ExtensionValue`] for how marker types work.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct $marker;

        impl $marker {
            const FORMATS: &[(usize, Format)] = &[$(($width, $format)),+];
        }

        impl ExtensionValue for $marker {
            const CODE: Tlc = Tlc::$code;
            type Value = $value;

            fn decode(bytes: &[u8]) -> Option<$value> {
                decode(bytes, Self::FORMATS)
            }

            fn encode(value: $value, field: &mut [u8]) -> Result<(), InvalidExtensionValue> {
                encode(value, field, Self::FORMATS)
            }
        }
    };
}

decimal_marker! {
    /// The fix accuracy ([TLC](crate::Tlc) `FXA`), in metres.
    ///
    /// The extension has 3 digits, from `000` to `999`. The value is a whole
    /// number of metres.
    FixAccuracy: FXA as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The number of satellites in use ([TLC](crate::Tlc) `SIU`).
    ///
    /// It is the number of satellites that the GNSS receiver uses for the fix.
    /// The extension has 2 digits.
    SatellitesInUse: SIU as u8,
    2 => Format::unsigned(1),
}

decimal_marker! {
    /// The engine noise level ([TLC](crate::Tlc) `ENL`), from 0 to 999.
    ///
    /// A microphone in the flight recorder measures the noise. The
    /// specification calls this value the Environmental Noise Level. It has no
    /// unit, and a high value usually means that an engine runs. The extension
    /// has 3 digits.
    EngineNoiseLevel: ENL as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The propulsion level ([TLC](crate::Tlc) `MOP`), from 0 to 999.
    ///
    /// It is the value of the means of propulsion sensor, which shows when an
    /// engine runs. The [`MOP` header](crate::HValue::PropulsionSensor)
    /// describes the sensor.
    ///
    /// The value has no unit. The specification requires a value over 900 at
    /// maximum engine power and over 600 when the engine generates any forward
    /// thrust. In unpowered flight, the value should be less than 300.
    ///
    /// The extension has 3 digits. The bytes `???` mean that the sensor system
    /// does not work.
    PropulsionLevel: MOP as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The ground speed ([TLC](crate::Tlc) `GSP`), in km/h.
    ///
    /// The extension has 5 digits in hundredths of a km/h, or 3 digits in
    /// whole km/h.
    GroundSpeed: GSP as f64,
    5 => Format::unsigned(100),
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The true track ([TLC](crate::Tlc) `TRT`), in degrees.
    ///
    /// It is the direction of the flight path over the ground, clockwise from
    /// true north, so 90 is east. The extension has 3 digits in whole degrees.
    TrueTrack: TRT as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The true airspeed ([TLC](crate::Tlc) `TAS`), in km/h.
    ///
    /// The extension has 5 digits in hundredths of a km/h, or 3 digits in
    /// whole km/h. In the 3-digit format, `999` means that the value is
    /// unknown.
    TrueAirspeed: TAS as f64,
    5 => Format::unsigned(100),
    3 => Format::unsigned(1).unknown(999),
}

decimal_marker! {
    /// The total energy vario ([TLC](crate::Tlc) `VAT`), in m/s.
    ///
    /// The value can be negative. The extension has 5 digits in hundredths of
    /// a m/s, or 4 digits in tenths of a m/s.
    TotalEnergyVario: VAT as f64,
    5 => Format::signed(100),
    4 => Format::signed(10),
}

decimal_marker! {
    /// The vertical acceleration ([TLC](crate::Tlc) `ACZ`), in g.
    ///
    /// The value can be negative. The extension has 4 digits in hundredths of
    /// a g, or 3 digits in tenths of a g. In the 4-digit format, `9999` means
    /// that the value is unknown.
    VerticalAcceleration: ACZ as f64,
    4 => Format::signed(100).unknown(9999),
    3 => Format::signed(10),
}

decimal_marker! {
    /// The outside air temperature ([TLC](crate::Tlc) `OAT`), in °C.
    ///
    /// The value can be negative. The extension has 4 digits in tenths of a
    /// degree.
    OutsideAirTemperature: OAT as f64,
    4 => Format::signed(10),
}

decimal_marker! {
    /// The wind direction ([TLC](crate::Tlc) `WDI`), in degrees.
    ///
    /// It is the direction that the wind blows from. Some Zander flight
    /// recorders also write 0 for a head wind and 180 for a tail wind, as
    /// [`WindVelocity`] describes.
    ///
    /// The extension has 3 digits in whole degrees.
    WindDirection: WDI as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The wind speed from the obsolete [TLC](crate::Tlc) `WVE`, in km/h.
    ///
    /// `WVE` is obsolete since the 3rd edition of the specification. Newer
    /// flight recorders write `WSP`, which [`WindSpeed`] reads.
    ///
    /// The extension has 5 digits in hundredths of a km/h, or 3 digits in
    /// whole km/h. Amendment list AL10 of the specification also mentions a
    /// wind direction for `WVE`, but this type holds only the speed.
    /// [`WindDirection`] holds the direction.
    ///
    /// Zander flight recorders write 3 digits. Some of them record only the wind
    /// along the flight path in straight flight. The direction is then 0 for a
    /// head wind or 180 for a tail wind, and not a compass direction.
    WindVelocity: WVE as f64,
    5 => Format::unsigned(100),
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The wind speed ([TLC](crate::Tlc) `WSP`), in km/h.
    ///
    /// The extension has 5 digits in hundredths of a km/h, or 3 digits in
    /// whole km/h. [`WindDirection`] holds the direction. Older flight
    /// recorders write the speed as `WVE`, which [`WindVelocity`] reads.
    ///
    /// Naviter flight recorders with firmware up to `3.11.0+3589` write wrong
    /// 3-digit values. In real files, these values match hundredths of a km/h,
    /// limited to `999`. This type still reads them as whole km/h, so a wind of
    /// 6.83 km/h gives 683.0, and any wind from 9.99 km/h gives 999.0. Check the
    /// [firmware version](crate::HValue::FirmwareVersion) before you use 3-digit
    /// values of these flight recorders.
    WindSpeed: WSP as f64,
    5 => Format::unsigned(100),
    3 => Format::unsigned(1),
}

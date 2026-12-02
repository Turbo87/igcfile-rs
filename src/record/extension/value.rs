use std::io::Write;

use crate::Tlc;
use crate::record::number;

/// A value that an extension of a B, K or N record holds, decoded by
/// [`Extensions::get()`](crate::Extensions::get).
///
/// Implementors are markers for one code. The scale of a value can depend on
/// the width that the I, J or M record declares.
pub trait ExtensionValue {
    /// The code of the extension that holds the value.
    const CODE: Tlc;
    type Value;

    /// The value of the bytes of an extension, which have the declared width.
    ///
    /// Returns `None` for a width the marker doesn't know, for bytes other
    /// than digits, such as the `?` of an unavailable value, and for numbers
    /// that stand for an unknown value.
    fn decode(bytes: &[u8]) -> Option<Self::Value>;

    /// Writes the value into `field`, which has the declared width.
    ///
    /// # Errors
    ///
    /// Fails when the marker doesn't know the width or the value doesn't fit
    /// it. `field` then keeps its bytes.
    fn encode(value: Self::Value, field: &mut [u8]) -> Result<(), InvalidExtensionValue>;
}

/// The reason a value can't be written into an extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the value doesn't fit the width of the extension")]
pub struct InvalidExtensionValue;

/// How a field of a given width writes a value as a decimal integer.
#[derive(Debug, Clone, Copy)]
struct Format {
    /// The steps of the integer per unit of the value.
    steps_per_unit: u16,
    /// Whether a negative integer is a `-` followed by zero-padded digits.
    signed: bool,
    /// The integer that stands for an unknown value.
    unknown: Option<i32>,
}

impl Format {
    const fn unsigned(steps_per_unit: u16) -> Format {
        Format {
            steps_per_unit,
            signed: false,
            unknown: None,
        }
    }

    const fn signed(steps_per_unit: u16) -> Format {
        Format {
            signed: true,
            ..Format::unsigned(steps_per_unit)
        }
    }

    const fn unknown(self, integer: i32) -> Format {
        Format {
            unknown: Some(integer),
            ..self
        }
    }

    fn decode(self, bytes: &[u8]) -> Option<i32> {
        let (sign, digits) = match bytes {
            [b'-', digits @ ..] if self.signed => (-1, digits),
            digits => (1, digits),
        };
        let integer = sign * number::<i32>(digits)?;
        (Some(integer) != self.unknown).then_some(integer)
    }

    fn encode(self, integer: i32, mut field: &mut [u8]) -> Result<(), InvalidExtensionValue> {
        let width = field.len();
        let digits = |count| u32::try_from(count).map_or(i32::MAX, |count| 10_i32.pow(count) - 1);
        let min = if self.signed { -digits(width - 1) } else { 0 };
        if !(min..=digits(width)).contains(&integer) || Some(integer) == self.unknown {
            return Err(InvalidExtensionValue);
        }
        write!(field, "{integer:0width$}").map_err(|_| InvalidExtensionValue)
    }
}

/// A value type that a [`Format`] writes as an integer count of steps.
trait Decimal: Sized {
    fn from_steps(steps: i32, steps_per_unit: u16) -> Option<Self>;
    fn to_steps(self, steps_per_unit: u16) -> Option<i32>;
}

impl Decimal for u16 {
    fn from_steps(steps: i32, steps_per_unit: u16) -> Option<u16> {
        let steps_per_unit = i32::from(steps_per_unit);
        let whole = steps % steps_per_unit == 0;
        whole.then(|| u16::try_from(steps / steps_per_unit).ok())?
    }

    fn to_steps(self, steps_per_unit: u16) -> Option<i32> {
        i32::from(self).checked_mul(i32::from(steps_per_unit))
    }
}

impl Decimal for f64 {
    fn from_steps(steps: i32, steps_per_unit: u16) -> Option<f64> {
        Some(f64::from(steps) / f64::from(steps_per_unit))
    }

    fn to_steps(self, steps_per_unit: u16) -> Option<i32> {
        let steps = (self * f64::from(steps_per_unit)).round();
        let fits = steps.is_finite() && steps.abs() <= f64::from(i32::MAX);
        fits.then_some(steps as i32)
    }
}

fn format(formats: &[(usize, Format)], width: usize) -> Option<Format> {
    let format = formats
        .iter()
        .find(|&&(format_width, _)| format_width == width);
    format.map(|&(_, format)| format)
}

fn decode<T: Decimal>(bytes: &[u8], formats: &[(usize, Format)]) -> Option<T> {
    let format = format(formats, bytes.len())?;
    T::from_steps(format.decode(bytes)?, format.steps_per_unit)
}

fn encode<T: Decimal>(
    value: T,
    field: &mut [u8],
    formats: &[(usize, Format)],
) -> Result<(), InvalidExtensionValue> {
    let format = format(formats, field.len()).ok_or(InvalidExtensionValue)?;
    let steps = value.to_steps(format.steps_per_unit);
    format.encode(steps.ok_or(InvalidExtensionValue)?, field)
}

/// Defines a marker whose value a field writes in the format of its width.
macro_rules! decimal_marker {
    (
        $(#[$doc:meta])*
        $marker:ident: $code:ident as $value:ty,
        $($width:literal => $format:expr),+ $(,)?
    ) => {
        $(#[$doc])*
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
    /// The fix accuracy of FXA in metres, of 3 digits.
    FixAccuracy: FXA as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The engine noise level of ENL from 0 to 999, of 3 digits.
    EngineNoiseLevel: ENL as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The ground speed of GSP in km/h, of 5 digits in hundredths or 3 digits
    /// in whole km/h.
    GroundSpeed: GSP as f64,
    5 => Format::unsigned(100),
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The true track of TRT in degrees, of 3 digits.
    TrueTrack: TRT as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The true airspeed of TAS in km/h, of 5 digits in hundredths or 3 digits
    /// in whole km/h, where `999` stands for an unknown value.
    TrueAirspeed: TAS as f64,
    5 => Format::unsigned(100),
    3 => Format::unsigned(1).unknown(999),
}

decimal_marker! {
    /// The total energy vario of VAT in m/s, of 5 digits in hundredths or 4
    /// digits in tenths.
    TotalEnergyVario: VAT as f64,
    5 => Format::signed(100),
    4 => Format::signed(10),
}

decimal_marker! {
    /// The vertical acceleration of ACZ in g, of 4 digits in hundredths, where
    /// `9999` stands for an unknown value, or 3 digits in tenths.
    VerticalAcceleration: ACZ as f64,
    4 => Format::signed(100).unknown(9999),
    3 => Format::signed(10),
}

decimal_marker! {
    /// The outside air temperature of OAT in °C, of 4 digits in tenths.
    OutsideAirTemperature: OAT as f64,
    4 => Format::signed(10),
}

decimal_marker! {
    /// The wind direction of WDI in degrees, of 3 digits.
    WindDirection: WDI as u16,
    3 => Format::unsigned(1),
}

decimal_marker! {
    /// The wind speed of WVE in km/h, of 5 digits in hundredths. It holds the
    /// speed alone, without the direction that AL8 describes.
    WindSpeed: WVE as f64,
    5 => Format::unsigned(100),
}

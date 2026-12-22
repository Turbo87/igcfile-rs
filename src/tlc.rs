use std::fmt;

/// A TLC (Three-Letter Code): a code of three characters that names a kind of
/// data in an IGC file.
///
/// The IGC specification lists the TLCs in its section A.5, and the TLCs of the
/// flight recorder manufacturers in section A.2.10. Several records use them:
///
/// - An [`H` record](crate::HRecord) names its subject with a TLC, such as
///   `DTE` for the flight date in `HFDTE`.
/// - An [`I`, `X`, `J` or `M` record](crate::ExtensionRecord) declares the TLC
///   of each [extension](crate::Extensions), such as `FXA` for the fix
///   accuracy.
/// - An [`E` record](crate::ERecord) names its event with a TLC.
/// - An [`L` record](crate::LRecord) can start with a TLC that names who wrote
///   it, such as the manufacturer, a program or the pilot.
/// - An [`A` record](crate::ARecord) starts with the TLC of the flight
///   recorder manufacturer.
///
/// A standard TLC has three uppercase ASCII letters or digits, such as `CM2`.
/// The constants of this type are the TLCs that this crate knows. Make other
/// TLCs with [`Tlc::new()`] or [`Tlc::try_from()`].
///
/// Some real files hold TLCs that break the rule, such as the `CU:` source of
/// the `LCU::` lines that SoaringSpot adds. [`Tlc::new_lenient()`] accepts
/// these TLCs, and [`Policy::allow_nonstandard_codes()`](crate::Policy::allow_nonstandard_codes)
/// lets a [`Reader`](crate::Reader) accept them in `E` and `L` records.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tlc([u8; 3]);

/// The error for bytes that do not form a TLC.
///
/// [`Tlc::try_from()`] returns it when the input does not have exactly three
/// bytes, or when a byte is not an uppercase ASCII letter or digit.
/// [`Tlc::new_lenient()`] returns it when the input does not have exactly
/// three bytes, or when a byte is a space or not printable ASCII.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the code isn't three uppercase ASCII letters and digits")]
pub struct InvalidTlc;

impl Tlc {
    /// Date of the flight, in the `DTE` header.
    ///
    /// See [`FlightDate`](crate::FlightDate).
    pub const DTE: Tlc = Tlc::new(*b"DTE");
    /// Offset of the local time zone from UTC, in hours, in the `TZN` header.
    pub const TZN: Tlc = Tlc::new(*b"TZN");
    /// Fix accuracy, in metres.
    ///
    /// The `FXA` header holds it for the whole file, and an extension holds
    /// it for each fix as [`FixAccuracy`](crate::FixAccuracy).
    pub const FXA: Tlc = Tlc::new(*b"FXA");
    /// Number of satellites in use.
    ///
    /// See [`SatellitesInUse`](crate::SatellitesInUse).
    pub const SIU: Tlc = Tlc::new(*b"SIU");
    /// Altitude datum of the GNSS altitude, in the `ALG` header.
    ///
    /// See [`AltitudeDatum`](crate::AltitudeDatum).
    pub const ALG: Tlc = Tlc::new(*b"ALG");
    /// Name of the pilot in charge.
    pub const PLT: Tlc = Tlc::new(*b"PLT");
    /// Name of the second crew member.
    pub const CM2: Tlc = Tlc::new(*b"CM2");
    /// Type of the glider.
    pub const GTY: Tlc = Tlc::new(*b"GTY");
    /// Registration of the glider.
    pub const GID: Tlc = Tlc::new(*b"GID");
    /// Competition ID of the glider.
    pub const CID: Tlc = Tlc::new(*b"CID");
    /// Competition class of the glider.
    pub const CCL: Tlc = Tlc::new(*b"CCL");
    /// Type of the flight recorder.
    pub const FTY: Tlc = Tlc::new(*b"FTY");
    /// Firmware version of the flight recorder.
    pub const RFW: Tlc = Tlc::new(*b"RFW");
    /// Hardware version of the flight recorder.
    pub const RHW: Tlc = Tlc::new(*b"RHW");
    /// GNSS receiver of the flight recorder.
    ///
    /// The specification names this TLC `GPS`.
    pub const GPS: Tlc = Tlc::new(*b"GPS");
    /// Pressure altitude sensor of the flight recorder.
    pub const PRS: Tlc = Tlc::new(*b"PRS");
    /// Flight recorder security, which is OK or suspect.
    pub const FRS: Tlc = Tlc::new(*b"FRS");
    /// Means of propulsion sensor, which shows when an engine runs.
    ///
    /// The `MOP` header describes the sensor, and an extension holds its value
    /// for each fix as [`PropulsionLevel`](crate::PropulsionLevel).
    pub const MOP: Tlc = Tlc::new(*b"MOP");
    /// Geodetic datum of the latitude and longitude.
    pub const DTM: Tlc = Tlc::new(*b"DTM");
    /// Altitude datum of the pressure altitude.
    pub const ALP: Tlc = Tlc::new(*b"ALP");
    /// Further decimal digits of the latitude minutes, after the thousandths
    /// in the fix.
    ///
    /// See [`BRecord::lat()`](crate::BRecord::lat).
    pub const LAD: Tlc = Tlc::new(*b"LAD");
    /// Further decimal digits of the longitude minutes, after the thousandths
    /// in the fix.
    ///
    /// See [`BRecord::lon()`](crate::BRecord::lon).
    pub const LOD: Tlc = Tlc::new(*b"LOD");
    /// Decimal fraction of the second of a fix.
    ///
    /// See [`BRecord::time()`](crate::BRecord::time).
    pub const TDS: Tlc = Tlc::new(*b"TDS");
    /// Decimals of the GNSS altitude, after the whole metres in the fix.
    ///
    /// See [`BRecord::gnss_altitude()`](crate::BRecord::gnss_altitude).
    pub const DAG: Tlc = Tlc::new(*b"DAG");
    /// Decimals of the pressure altitude, after the whole metres in the fix.
    ///
    /// See [`BRecord::pressure_altitude()`](crate::BRecord::pressure_altitude).
    pub const DAP: Tlc = Tlc::new(*b"DAP");
    /// Engine noise level.
    ///
    /// See [`EngineNoiseLevel`](crate::EngineNoiseLevel).
    pub const ENL: Tlc = Tlc::new(*b"ENL");
    /// Ground speed.
    ///
    /// See [`GroundSpeed`](crate::GroundSpeed).
    pub const GSP: Tlc = Tlc::new(*b"GSP");
    /// True track.
    ///
    /// See [`TrueTrack`](crate::TrueTrack).
    pub const TRT: Tlc = Tlc::new(*b"TRT");
    /// True airspeed.
    ///
    /// See [`TrueAirspeed`](crate::TrueAirspeed).
    pub const TAS: Tlc = Tlc::new(*b"TAS");
    /// Total energy vario.
    ///
    /// See [`TotalEnergyVario`](crate::TotalEnergyVario).
    pub const VAT: Tlc = Tlc::new(*b"VAT");
    /// Vertical acceleration.
    ///
    /// See [`VerticalAcceleration`](crate::VerticalAcceleration).
    pub const ACZ: Tlc = Tlc::new(*b"ACZ");
    /// Outside air temperature.
    ///
    /// See [`OutsideAirTemperature`](crate::OutsideAirTemperature).
    pub const OAT: Tlc = Tlc::new(*b"OAT");
    /// Wind direction, the direction that the wind blows from.
    ///
    /// See [`WindDirection`](crate::WindDirection).
    pub const WDI: Tlc = Tlc::new(*b"WDI");
    /// Wind velocity, an obsolete TLC for the wind speed.
    ///
    /// Newer flight recorders write [`WSP`](Tlc::WSP). See
    /// [`WindVelocity`](crate::WindVelocity).
    pub const WVE: Tlc = Tlc::new(*b"WVE");
    /// Wind speed.
    ///
    /// See [`WindSpeed`](crate::WindSpeed).
    pub const WSP: Tlc = Tlc::new(*b"WSP");

    /// Creates a standard TLC from bytes that are known at compile time.
    ///
    /// Use it in a `const` to check the TLC during compilation. Use
    /// [`Tlc::try_from()`] for input at run time.
    ///
    /// # Panics
    ///
    /// Panics when a byte is not an uppercase ASCII letter or digit. In a
    /// `const`, the panic makes the compilation fail.
    ///
    /// # Examples
    ///
    /// ```
    /// # use igcfile::Tlc;
    /// const RAI: Tlc = Tlc::new(*b"RAI");
    /// assert_eq!(RAI.as_str(), "RAI");
    /// ```
    pub const fn new(code: [u8; 3]) -> Tlc {
        match Tlc::checked(code) {
            Ok(tlc) => tlc,
            Err(_) => panic!("the code isn't three uppercase ASCII letters and digits"),
        }
    }

    /// Creates a TLC of any printable ASCII bytes other than space.
    ///
    /// It accepts the nonstandard TLCs of real files, such as the `CU:`
    /// source of the `LCU::` lines that SoaringSpot adds.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTlc`] when `code` does not have exactly three bytes, or
    /// when a byte is a space or not printable ASCII.
    pub fn new_lenient(code: &[u8]) -> Result<Tlc, InvalidTlc> {
        let code: [u8; 3] = code.try_into().map_err(|_| InvalidTlc)?;
        if code.iter().all(u8::is_ascii_graphic) {
            Ok(Tlc(code))
        } else {
            Err(InvalidTlc)
        }
    }

    /// Returns whether the TLC has only uppercase ASCII letters and digits.
    pub(crate) fn is_standard(&self) -> bool {
        Tlc::checked(self.0).is_ok()
    }

    /// Creates a standard TLC, or fails for a byte that a standard TLC cannot
    /// hold.
    const fn checked(code: [u8; 3]) -> Result<Tlc, InvalidTlc> {
        let [a, b, c] = code;
        if is_code_byte(a) && is_code_byte(b) && is_code_byte(c) {
            Ok(Tlc(code))
        } else {
            Err(InvalidTlc)
        }
    }

    /// Returns the three bytes of the TLC.
    pub const fn as_bytes(&self) -> &[u8; 3] {
        &self.0
    }

    /// Returns the TLC as a string.
    pub const fn as_str(&self) -> &str {
        match str::from_utf8(&self.0) {
            Ok(code) => code,
            // Both constructors accept only ASCII bytes.
            Err(_) => unreachable!(),
        }
    }
}

/// Returns whether a standard TLC can hold the byte.
const fn is_code_byte(byte: u8) -> bool {
    byte.is_ascii_uppercase() || byte.is_ascii_digit()
}

impl TryFrom<[u8; 3]> for Tlc {
    type Error = InvalidTlc;

    /// Creates a standard TLC.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTlc`] when a byte is not an uppercase ASCII letter or
    /// digit.
    fn try_from(code: [u8; 3]) -> Result<Tlc, InvalidTlc> {
        Tlc::checked(code)
    }
}

impl TryFrom<&[u8]> for Tlc {
    type Error = InvalidTlc;

    /// Creates a standard TLC.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTlc`] when `code` does not have exactly three bytes,
    /// or when a byte is not an uppercase ASCII letter or digit.
    fn try_from(code: &[u8]) -> Result<Tlc, InvalidTlc> {
        let code: [u8; 3] = code.try_into().map_err(|_| InvalidTlc)?;
        Tlc::checked(code)
    }
}

impl fmt::Debug for Tlc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Tlc").field(&self.as_str()).finish()
    }
}

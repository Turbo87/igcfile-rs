use std::fmt;

/// A three-letter code, which names the subject of an H record, an extension
/// in an I, J or M record, an E record event or the source of an L record.
///
/// It holds only uppercase ASCII letters and digits, unless
/// [`Tlc::new_lenient()`] built it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tlc([u8; 3]);

/// The error for a three-letter code with a byte that isn't an uppercase ASCII
/// letter or digit, or with other than three bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the code isn't three uppercase ASCII letters and digits")]
pub struct InvalidTlc;

impl Tlc {
    /// Flight date.
    pub const DTE: Tlc = Tlc::new(*b"DTE");
    /// Time zone offset.
    pub const TZN: Tlc = Tlc::new(*b"TZN");
    /// Fix accuracy.
    pub const FXA: Tlc = Tlc::new(*b"FXA");
    /// Altitude datum of the GNSS altitude.
    pub const ALG: Tlc = Tlc::new(*b"ALG");
    /// Pilot in charge.
    pub const PLT: Tlc = Tlc::new(*b"PLT");
    /// Second crew member.
    pub const CM2: Tlc = Tlc::new(*b"CM2");
    /// Glider type.
    pub const GTY: Tlc = Tlc::new(*b"GTY");
    /// Glider registration.
    pub const GID: Tlc = Tlc::new(*b"GID");
    /// Competition ID.
    pub const CID: Tlc = Tlc::new(*b"CID");
    /// Competition class.
    pub const CCL: Tlc = Tlc::new(*b"CCL");
    /// Flight recorder type.
    pub const FTY: Tlc = Tlc::new(*b"FTY");
    /// Firmware version.
    pub const RFW: Tlc = Tlc::new(*b"RFW");
    /// Hardware version.
    pub const RHW: Tlc = Tlc::new(*b"RHW");
    /// GNSS receiver.
    pub const GPS: Tlc = Tlc::new(*b"GPS");
    /// Pressure altitude sensor.
    pub const PRS: Tlc = Tlc::new(*b"PRS");
    /// Flight recorder security, written when the security of the recorder is
    /// suspect.
    pub const FRS: Tlc = Tlc::new(*b"FRS");
    /// Means of propulsion sensor.
    pub const MOP: Tlc = Tlc::new(*b"MOP");
    /// Geodetic datum.
    pub const DTM: Tlc = Tlc::new(*b"DTM");
    /// Altitude datum of the pressure altitude.
    pub const ALP: Tlc = Tlc::new(*b"ALP");
    /// Further decimal digits of the latitude minutes.
    pub const LAD: Tlc = Tlc::new(*b"LAD");
    /// Further decimal digits of the longitude minutes.
    pub const LOD: Tlc = Tlc::new(*b"LOD");
    /// Decimal fraction of the second of a fix.
    pub const TDS: Tlc = Tlc::new(*b"TDS");
    /// Engine noise level.
    pub const ENL: Tlc = Tlc::new(*b"ENL");
    /// Ground speed.
    pub const GSP: Tlc = Tlc::new(*b"GSP");
    /// True track.
    pub const TRT: Tlc = Tlc::new(*b"TRT");
    /// True airspeed.
    pub const TAS: Tlc = Tlc::new(*b"TAS");
    /// Total energy vario.
    pub const VAT: Tlc = Tlc::new(*b"VAT");
    /// Vertical acceleration.
    pub const ACZ: Tlc = Tlc::new(*b"ACZ");
    /// Outside air temperature.
    pub const OAT: Tlc = Tlc::new(*b"OAT");
    /// Wind direction.
    pub const WDI: Tlc = Tlc::new(*b"WDI");
    /// Wind speed.
    pub const WVE: Tlc = Tlc::new(*b"WVE");

    /// A three-letter code from compile-time bytes.
    ///
    /// # Panics
    ///
    /// Panics on a byte that isn't an uppercase ASCII letter or digit, which
    /// fails compilation in a const context. [`Tlc::try_from()`] checks
    /// runtime input.
    pub const fn new(code: [u8; 3]) -> Tlc {
        match Tlc::checked(code) {
            Ok(tlc) => tlc,
            Err(_) => panic!("the code isn't three uppercase ASCII letters and digits"),
        }
    }

    /// A three-letter code of any printable ASCII bytes other than space, such
    /// as the `CU:` source of the `LCU::` lines that SoaringSpot adds.
    pub fn new_lenient(code: &[u8]) -> Result<Tlc, InvalidTlc> {
        let code: [u8; 3] = code.try_into().map_err(|_| InvalidTlc)?;
        if code.iter().all(u8::is_ascii_graphic) {
            Ok(Tlc(code))
        } else {
            Err(InvalidTlc)
        }
    }

    pub(crate) fn is_standard(&self) -> bool {
        Tlc::checked(self.0).is_ok()
    }

    const fn checked(code: [u8; 3]) -> Result<Tlc, InvalidTlc> {
        let [a, b, c] = code;
        if is_code_byte(a) && is_code_byte(b) && is_code_byte(c) {
            Ok(Tlc(code))
        } else {
            Err(InvalidTlc)
        }
    }

    pub const fn as_bytes(&self) -> &[u8; 3] {
        &self.0
    }

    pub const fn as_str(&self) -> &str {
        match str::from_utf8(&self.0) {
            Ok(code) => code,
            Err(_) => unreachable!(),
        }
    }
}

const fn is_code_byte(byte: u8) -> bool {
    byte.is_ascii_uppercase() || byte.is_ascii_digit()
}

impl TryFrom<[u8; 3]> for Tlc {
    type Error = InvalidTlc;

    fn try_from(code: [u8; 3]) -> Result<Tlc, InvalidTlc> {
        Tlc::checked(code)
    }
}

impl TryFrom<&[u8]> for Tlc {
    type Error = InvalidTlc;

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

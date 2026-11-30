use std::io;

use bytes::Bytes;

use crate::{Text, Tlc};

/// The A record, which identifies the flight recorder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ARecord {
    pub manufacturer: Tlc,
    /// The serial of the recorder, which section A3.1 limits to 3 or 6
    /// letters and digits.
    pub serial: Text,
    /// The text after the hyphen that follows the serial.
    pub extra_data: Option<Text>,
}

impl ARecord {
    /// The A record in the form of section A3.1, read from the bytes after the
    /// record letter.
    pub(crate) fn parse(bytes: &Bytes) -> Option<ARecord> {
        let (manufacturer, rest) = split_manufacturer(bytes)?;
        let alphanumeric = rest.iter().take_while(|byte| byte.is_ascii_alphanumeric());
        let serial_len = alphanumeric.count();
        if serial_len != 3 && serial_len != 6 {
            return None;
        }
        let extra_data = match &rest[serial_len..] {
            [] => None,
            [b'-', extra @ ..] if is_letters_and_digits(extra) => {
                Some(Text::from_bytes(rest.slice(serial_len + 1..)).ok()?)
            }
            _ => return None,
        };
        let serial = Text::from_bytes(rest.slice(..serial_len)).ok()?;
        Some(ARecord {
            manufacturer,
            serial,
            extra_data,
        })
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        out.write_all(b"A")?;
        out.write_all(self.manufacturer.as_bytes())?;
        out.write_all(self.serial.as_bytes())?;
        if let Some(extra_data) = &self.extra_data {
            out.write_all(b"-")?;
            out.write_all(extra_data.as_bytes())?;
        }
        Ok(())
    }
}

fn split_manufacturer(bytes: &Bytes) -> Option<(Tlc, Bytes)> {
    let manufacturer = Tlc::try_from(bytes.get(..3)?).ok()?;
    Some((manufacturer, bytes.slice(3..)))
}

fn is_letters_and_digits(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_alphanumeric)
}

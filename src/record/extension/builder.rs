use std::sync::Arc;

use bytes::BytesMut;

use super::{
    ExtensionRecord, ExtensionValue, Extensions, InvalidExtensionValue, has_required_digits,
};
use crate::Tlc;

/// Builds [`Extensions`] by setting the value of each declared code.
///
/// Gaps between the entries of the declaration hold `?`. Setting a code that
/// the declaration declares twice sets every entry with that code.
#[derive(Debug, Clone)]
pub struct ExtensionsBuilder {
    declaration: Arc<ExtensionRecord>,
    bytes: BytesMut,
    /// The entries that hold a value, one bit per entry in declaration order.
    set_entries: u128,
}

/// The reason a value can't be set for a code.
///
/// After the error, the code has no value until it's set again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidExtensionField {
    #[error("the declaration doesn't declare the code")]
    UndeclaredCode,
    #[error("the number of bytes differs from the declared width")]
    WidthMismatch,
    #[error("the value holds a byte below 0x20")]
    ControlByte,
    #[error("a LAD, LOD or TDS value isn't all digits")]
    NotDigits,
    #[error(transparent)]
    Value(#[from] InvalidExtensionValue),
}

/// The code of a declared extension that has no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the {} extension has no value", .code.as_str())]
pub struct MissingExtensionValue {
    pub code: Tlc,
}

impl Extensions {
    /// A builder of extensions that `declaration` declares.
    pub fn builder(declaration: Arc<ExtensionRecord>) -> ExtensionsBuilder {
        ExtensionsBuilder {
            declaration,
            bytes: BytesMut::new(),
            set_entries: 0,
        }
    }
}

impl ExtensionsBuilder {
    /// Sets the value of the code of `T`, encoded for the declared width.
    pub fn set<T: ExtensionValue>(&mut self, value: T::Value) -> Result<(), InvalidExtensionField>
    where
        T::Value: Clone,
    {
        self.set_fields(T::CODE, |field| Ok(T::encode(value.clone(), field)?))
    }

    /// Sets the bytes of a code, which have exactly the declared width.
    pub fn set_bytes(&mut self, code: Tlc, bytes: &[u8]) -> Result<(), InvalidExtensionField> {
        self.set_fields(code, |field| {
            if field.len() != bytes.len() {
                return Err(InvalidExtensionField::WidthMismatch);
            }
            field.copy_from_slice(bytes);
            Ok(())
        })
    }

    /// Sets a code to `?`, which marks unavailable data. LAD, LOD and TDS
    /// values can't be unavailable.
    pub fn set_unavailable(&mut self, code: Tlc) -> Result<(), InvalidExtensionField> {
        self.set_fields(code, |field| {
            field.fill(b'?');
            Ok(())
        })
    }

    /// The extensions with the values set since the last build, which the
    /// builder then forgets.
    ///
    /// The builder reuses its buffer once the extensions it built before are
    /// dropped.
    ///
    /// # Errors
    ///
    /// Fails with the first declared code that has no value.
    pub fn build(&mut self) -> Result<Extensions, MissingExtensionValue> {
        let entries = self.declaration.entries();
        let missing = (0..entries.len()).find(|&index| self.set_entries & 1 << index == 0);
        if let Some(index) = missing {
            let code = entries[index].code;
            return Err(MissingExtensionValue { code });
        }
        let bytes = self.bytes.split().freeze();
        self.set_entries = 0;
        let declaration = self.declaration.clone();
        Ok(Extensions { declaration, bytes })
    }

    /// Fills the bytes with `?` after a build. Filling them only when the next
    /// value is set lets the buffer be reclaimed once the extensions built
    /// from it are dropped.
    fn fill(&mut self) {
        let last_entry = self.declaration.entries().last();
        let length = last_entry.map_or(0, |entry| entry.range().end);
        if self.bytes.is_empty() {
            self.bytes.resize(length, b'?');
        }
    }

    /// Writes the fields of every entry with the code, which then hold a value
    /// unless writing one fails.
    fn set_fields(
        &mut self,
        code: Tlc,
        mut write: impl FnMut(&mut [u8]) -> Result<(), InvalidExtensionField>,
    ) -> Result<(), InvalidExtensionField> {
        let entries = self.declaration.entries().iter().enumerate();
        let mask = entries
            .filter(|(_, entry)| entry.code == code)
            .fold(0, |mask, (index, _)| mask | 1 << index);
        if mask == 0 {
            return Err(InvalidExtensionField::UndeclaredCode);
        }
        self.fill();
        self.set_entries &= !mask;
        let entries = self.declaration.entries().iter();
        for entry in entries.filter(|entry| entry.code == code) {
            let field = &mut self.bytes[entry.range()];
            write(field)?;
            if field.iter().any(|&byte| byte < 0x20) {
                return Err(InvalidExtensionField::ControlByte);
            }
            if !has_required_digits(code, field) {
                return Err(InvalidExtensionField::NotDigits);
            }
        }
        self.set_entries |= mask;
        Ok(())
    }
}

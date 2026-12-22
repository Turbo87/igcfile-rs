use std::sync::Arc;

use bytes::BytesMut;

use super::{
    DIGIT_CODES, ExtensionRecord, ExtensionValue, Extensions, InvalidExtensionValue,
    is_digits_or_unavailable,
};
use crate::Tlc;

/// A builder of the [`Extensions`] of `B`, `K` or `N` records, for writing a
/// file.
///
/// Create it with [`Extensions::builder()`] and an
/// [extension layout](ExtensionRecord). Then set a value for each [TLC](Tlc)
/// that the layout declares, and call [`build()`](ExtensionsBuilder::build).
///
/// - [`set()`](ExtensionsBuilder::set) writes a typed value, such as a
///   [`FixAccuracy`](crate::FixAccuracy).
/// - [`set_bytes()`](ExtensionsBuilder::set_bytes) writes the bytes of the
///   extension as they are.
/// - [`set_unavailable()`](ExtensionsBuilder::set_unavailable) writes `?`
///   bytes, which mean that the data is not available.
///
/// The [`Writer`](crate::Writer) rejects a `B`, `K` or `N` record whose
/// [extension layout](ExtensionRecord) differs from the last `I`, `X`, `J` or
/// `M` record that it wrote for that record type. See
/// [`InvalidRecord::ExtensionLayoutMismatch`](crate::InvalidRecord::ExtensionLayoutMismatch).
///
/// A [lenient layout](ExtensionRecord::new_lenient) can have gaps and declare a
/// TLC twice. The builder fills the gaps with `?` and sets every extension with
/// that TLC.
///
/// # Examples
///
/// ```
/// # use std::sync::Arc;
/// # use igcfile::{ExtensionRecord, Extensions, FixAccuracy, Tlc};
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let layout = ExtensionRecord::contiguous([(Tlc::FXA, 3), (Tlc::ENL, 3)])?;
/// let mut builder = Extensions::builder(Arc::new(layout));
///
/// builder.set::<FixAccuracy>(12)?;
/// builder.set_unavailable(Tlc::ENL)?;
/// let extensions = builder.build()?;
/// assert_eq!(extensions.as_bytes(), b"012???");
///
/// // Each build needs a value for every TLC again.
/// assert!(builder.build().is_err());
/// # Ok(()) }
/// ```
#[derive(Debug, Clone)]
pub struct ExtensionsBuilder {
    layout: Arc<ExtensionRecord>,
    /// The bytes of the next build, or empty until the first value after a
    /// build is set.
    bytes: BytesMut,
    /// Whether each entry has a value, in layout order.
    has_value: Vec<bool>,
}

/// The error for a value that an [`ExtensionsBuilder`] cannot set.
///
/// The setters of the builder return it. After the error, the TLC has no value
/// until a setter succeeds for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidExtensionField {
    /// The layout does not declare the TLC.
    #[error("the layout doesn't declare the code")]
    UndeclaredCode,
    /// The bytes for [`ExtensionsBuilder::set_bytes()`] do not have the width
    /// that the layout declares.
    #[error("the number of bytes differs from the declared width")]
    WidthMismatch,
    /// The bytes hold a byte below 0x20, which no line can hold.
    #[error("the value holds a byte below 0x20")]
    ControlByte,
    /// A `LAD`, `LOD`, `TDS`, `DAG` or `DAP` value is neither all digits nor
    /// all `?`.
    #[error("a LAD, LOD, TDS, DAG or DAP value is neither all digits nor all `?`")]
    InvalidDigits,
    /// The typed value does not fit the extension.
    #[error(transparent)]
    Value(#[from] InvalidExtensionValue),
}

/// The error for a build with a declared TLC that has no value.
///
/// [`ExtensionsBuilder::build()`] returns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the {} extension has no value", .code.as_str())]
pub struct MissingExtensionValue {
    /// The first TLC in layout order that has no value.
    pub code: Tlc,
}

impl Extensions {
    /// Creates an [`ExtensionsBuilder`] for the extension layout.
    pub fn builder(layout: Arc<ExtensionRecord>) -> ExtensionsBuilder {
        let has_value = vec![false; layout.entries().len()];
        ExtensionsBuilder {
            layout,
            bytes: BytesMut::new(),
            has_value,
        }
    }
}

impl ExtensionsBuilder {
    /// Sets the extension with the TLC of `T` to a typed value.
    ///
    /// The marker type converts the value to bytes of the declared width.
    ///
    /// # Errors
    ///
    /// - [`InvalidExtensionField::UndeclaredCode`] when the layout does not
    ///   declare the TLC of `T`.
    /// - [`InvalidExtensionField::Value`] when `T` has no format for the
    ///   declared width, or when the value is out of range for that width. See
    ///   [`InvalidExtensionValue`].
    /// - [`InvalidExtensionField::ControlByte`] and
    ///   [`InvalidExtensionField::InvalidDigits`] when `T` writes bytes that
    ///   the extension cannot hold.
    pub fn set<T: ExtensionValue>(&mut self, value: T::Value) -> Result<(), InvalidExtensionField>
    where
        T::Value: Clone,
    {
        self.set_fields(T::CODE, |field| Ok(T::encode(value.clone(), field)?))
    }

    /// Sets the extension with the TLC `code` to `bytes`, as they are.
    ///
    /// # Errors
    ///
    /// - [`InvalidExtensionField::UndeclaredCode`] when the layout does not
    ///   declare the TLC.
    /// - [`InvalidExtensionField::WidthMismatch`] when `bytes` does not have
    ///   the declared width.
    /// - [`InvalidExtensionField::ControlByte`] when `bytes` holds a byte below
    ///   0x20.
    /// - [`InvalidExtensionField::InvalidDigits`] when the TLC is `LAD`,
    ///   `LOD`, `TDS`, `DAG` or `DAP` and `bytes` is neither all digits nor all
    ///   `?`.
    pub fn set_bytes(&mut self, code: Tlc, bytes: &[u8]) -> Result<(), InvalidExtensionField> {
        self.set_fields(code, |field| {
            if field.len() != bytes.len() {
                return Err(InvalidExtensionField::WidthMismatch);
            }
            field.copy_from_slice(bytes);
            Ok(())
        })
    }

    /// Sets the extension with the TLC `code` to `?` bytes, which mean that the
    /// data is not available.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidExtensionField::UndeclaredCode`] when the layout does
    /// not declare the TLC.
    pub fn set_unavailable(&mut self, code: Tlc) -> Result<(), InvalidExtensionField> {
        self.set_fields(code, |field| {
            field.fill(b'?');
            Ok(())
        })
    }

    /// Returns the extensions with the values set since the last build.
    ///
    /// After a successful build, no TLC has a value, so the builder is ready
    /// for the next record. The builder reuses its memory when the extensions
    /// of earlier builds are dropped.
    ///
    /// # Errors
    ///
    /// Returns [`MissingExtensionValue`] with the first declared TLC that has
    /// no value. The builder keeps its values then.
    pub fn build(&mut self) -> Result<Extensions, MissingExtensionValue> {
        if let Some(index) = self.has_value.iter().position(|has_value| !has_value) {
            let code = self.layout.entries()[index].code;
            return Err(MissingExtensionValue { code });
        }
        let bytes = self.bytes.split().freeze();
        self.has_value.fill(false);
        let layout = self.layout.clone();
        Ok(Extensions { layout, bytes })
    }

    /// Fills the bytes with `?` when they are empty after a build.
    ///
    /// The builder fills them when the next value is set, and not in
    /// [`build()`](ExtensionsBuilder::build). So the buffer can get its memory
    /// back when the extensions of the last build are dropped first.
    fn fill(&mut self) {
        let last_entry = self.layout.entries().last();
        let length = last_entry.map_or(0, |entry| entry.range().end);
        if self.bytes.is_empty() {
            self.bytes.resize(length, b'?');
        }
    }

    /// Calls `write` for the field of every entry with the TLC, and checks the
    /// bytes it writes.
    ///
    /// The TLC has a value only when every write and check succeeds.
    fn set_fields(
        &mut self,
        code: Tlc,
        mut write: impl FnMut(&mut [u8]) -> Result<(), InvalidExtensionField>,
    ) -> Result<(), InvalidExtensionField> {
        let mut entries = self.layout.entries().iter();
        let Some(first) = entries.position(|entry| entry.code == code) else {
            return Err(InvalidExtensionField::UndeclaredCode);
        };
        self.fill();
        // The TLC has no value when `write` panics.
        self.has_value[first] = false;
        let entries = &self.layout.entries()[first..];
        let mut fields = entries.iter().filter(|entry| entry.code == code);
        let result = fields.try_for_each(|entry| {
            let field = &mut self.bytes[entry.range()];
            write(field)?;
            if field.iter().any(|&byte| byte < 0x20) {
                return Err(InvalidExtensionField::ControlByte);
            }
            if DIGIT_CODES.contains(&code) && !is_digits_or_unavailable(field) {
                return Err(InvalidExtensionField::InvalidDigits);
            }
            Ok(())
        });
        for (entry, has_value) in entries.iter().zip(&mut self.has_value[first..]) {
            if entry.code == code {
                *has_value = result.is_ok();
            }
        }
        result
    }
}

use std::num::TryFromIntError;

use crate::{JsStr, JsStrVariant, JsString};

/// An owned sequence of bytes with [Web IDL `ByteString`][spec] semantics.
///
/// Each byte maps to one JavaScript UTF-16 code unit with the same numeric
/// value. The bytes are not interpreted as UTF-8.
///
/// [spec]: https://webidl.spec.whatwg.org/#es-ByteString
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteString(Vec<u8>);

impl AsRef<[u8]> for ByteString {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl From<Vec<u8>> for ByteString {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl TryFrom<JsStr<'_>> for ByteString {
    type Error = TryFromIntError;

    /// Converts a JavaScript string whose code units are all at most `0xFF`.
    ///
    /// # Errors
    /// Returns an error if a code unit exceeds `0xFF`.
    fn try_from(string: JsStr<'_>) -> Result<Self, Self::Error> {
        match string.variant() {
            JsStrVariant::Latin1(bytes) => Ok(Self(bytes.to_vec())),
            JsStrVariant::Utf16(units) => units
                .iter()
                .copied()
                .map(u8::try_from)
                .collect::<Result<Vec<_>, _>>()
                .map(Self),
        }
    }
}

impl TryFrom<&JsString> for ByteString {
    type Error = TryFromIntError;

    fn try_from(string: &JsString) -> Result<Self, Self::Error> {
        Self::try_from(string.as_str())
    }
}

impl From<&ByteString> for JsString {
    fn from(string: &ByteString) -> Self {
        Self::from(JsStr::latin1(string.as_ref()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_byte_values() -> Result<(), TryFromIntError> {
        let bytes = [0x00, 0x7F, 0x80, 0xFF];
        let units = bytes.map(u16::from);
        for input in [JsStr::latin1(&bytes), JsStr::utf16(&units)] {
            let byte_string = ByteString::try_from(input)?;
            assert_eq!(byte_string.as_ref(), bytes);

            let output = JsString::from(&byte_string);
            assert_eq!(output.as_str(), input);
            assert_eq!(ByteString::try_from(&output)?, byte_string);
        }
        Ok(())
    }

    #[test]
    fn rejects_code_units_outside_byte_range() {
        for units in [&[0x0100][..], &[0x0061, 0xD800], &[0xD83D, 0xDE00]] {
            assert!(ByteString::try_from(JsStr::utf16(units)).is_err());
        }
    }
}

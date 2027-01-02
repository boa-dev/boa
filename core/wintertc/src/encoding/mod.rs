//! Module implementing JavaScript classes to handle text encoding and decoding.
//!
//! See <https://developer.mozilla.org/en-US/docs/Web/API/Encoding_API> for more information.
//!
//! Spec: <https://encoding.spec.whatwg.org/>
//!
//! # TC55 Status
//!
//! `TextEncoder`, `TextDecoder`, `TextEncoderStream`, and `TextDecoderStream` are required in the
//! `WinterTC` TC55 Minimum Common Web API. `TextEncoder` and `TextDecoder` are implemented here.
//!
//! # TODO
//!
//! - Implement `TextEncoderStream`.
//! - Implement `TextDecoderStream`.

use boa_engine::object::builtins::{JsArrayBuffer, JsDataView, JsTypedArray, JsUint8Array};
use boa_engine::realm::Realm;
use boa_engine::value::TryFromJs;
use boa_engine::{
    Context, Finalize, JsData, JsResult, JsString, JsValue, Trace, boa_class, boa_module, js_error,
    js_string,
};

#[cfg(test)]
mod tests;

mod encodings;

/// Options for the [`TextDecoder`] constructor.
#[derive(Debug, Default, Clone, Copy)]
pub struct TextDecoderOptions {
    fatal: Option<bool>,
    ignore_bom: Option<bool>,
}

impl TryFromJs for TextDecoderOptions {
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        // Web IDL treats null and undefined as empty dictionaries.
        if value.is_null_or_undefined() {
            return Ok(Self::default());
        }
        let object = value
            .as_object()
            .ok_or_else(|| js_error!(TypeError: "TextDecoder options must be an object."))?;

        // Dictionary members are read in lexicographic order using ordinary Get,
        // including inherited properties, accessors, and proxy traps. Web IDL
        // boolean conversion uses ToBoolean rather than requiring a JS boolean.
        // https://webidl.spec.whatwg.org/#js-dictionary
        let fatal = object.get(js_string!("fatal"), context)?.to_boolean();
        let ignore_bom = object.get(js_string!("ignoreBOM"), context)?.to_boolean();
        Ok(Self {
            fatal: Some(fatal),
            ignore_bom: Some(ignore_bom),
        })
    }
}

/// The character encoding used by [`TextDecoder`].
#[derive(Debug, Default, Clone, Copy)]
pub enum Encoding {
    /// UTF-8 encoding.
    #[default]
    Utf8,
    /// UTF-16 little endian encoding.
    Utf16Le,
    /// UTF-16 big endian encoding.
    Utf16Be,
}

const TEXT_DECODER_LABELS: &[(&str, Encoding)] = &[
    ("unicode-1-1-utf-8", Encoding::Utf8),
    ("unicode11utf8", Encoding::Utf8),
    ("unicode20utf8", Encoding::Utf8),
    ("utf-8", Encoding::Utf8),
    ("utf8", Encoding::Utf8),
    ("x-unicode20utf8", Encoding::Utf8),
    ("unicodefffe", Encoding::Utf16Be),
    ("utf-16be", Encoding::Utf16Be),
    ("csunicode", Encoding::Utf16Le),
    ("iso-10646-ucs-2", Encoding::Utf16Le),
    ("ucs-2", Encoding::Utf16Le),
    ("unicode", Encoding::Utf16Le),
    ("unicodefeff", Encoding::Utf16Le),
    ("utf-16", Encoding::Utf16Le),
    ("utf-16le", Encoding::Utf16Le),
];

#[inline]
fn resolve_text_decoder_label(label: &str) -> Option<Encoding> {
    let label = label.trim_matches(['\u{0009}', '\u{000A}', '\u{000C}', '\u{000D}', '\u{0020}']);

    TEXT_DECODER_LABELS
        .iter()
        .find_map(|(supported, encoding)| {
            label.eq_ignore_ascii_case(supported).then_some(*encoding)
        })
}

/// The [`TextDecoder`][mdn] class represents an encoder for a specific method, that is
/// a specific character encoding, like `utf-8`.
///
/// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextDecoder
#[derive(Debug, Default, Clone, JsData, Trace, Finalize)]
pub struct TextDecoder {
    #[unsafe_ignore_trace]
    encoding: Encoding,
    #[unsafe_ignore_trace]
    fatal: bool,
    #[unsafe_ignore_trace]
    ignore_bom: bool,
}

#[boa_class]
impl TextDecoder {
    /// The [`TextDecoder()`][mdn] constructor returns a new `TextDecoder` object.
    ///
    /// # Errors
    /// This will return an error if the encoding or options are invalid or unsupported.
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextDecoder/TextDecoder
    #[boa(constructor)]
    pub fn constructor(
        encoding: Option<JsString>,
        options: Option<TextDecoderOptions>,
    ) -> JsResult<Self> {
        let ignore_bom = options.and_then(|o| o.ignore_bom).unwrap_or(false);
        let fatal = options.and_then(|o| o.fatal).unwrap_or(false);

        let encoding = match encoding {
            Some(enc) => {
                let label = enc.to_std_string_lossy();
                resolve_text_decoder_label(&label).ok_or_else(
                    || js_error!(RangeError: "The given encoding '{}' is not supported.", label),
                )?
            }
            None => Encoding::default(),
        };

        Ok(Self {
            encoding,
            fatal,
            ignore_bom,
        })
    }

    /// The [`TextDecoder.encoding`][mdn] read-only property returns a string containing
    /// the name of the character encoding that this decoder will use.
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextDecoder/encoding
    #[boa(getter)]
    #[must_use]
    pub fn encoding(&self) -> JsString {
        match self.encoding {
            Encoding::Utf8 => js_string!("utf-8"),
            Encoding::Utf16Le => js_string!("utf-16le"),
            Encoding::Utf16Be => js_string!("utf-16be"),
        }
    }

    /// The [`TextDecoder.fatal`][mdn] read-only property returns a `bool` indicating
    /// whether the decoder operates in fatal mode (throwing on invalid input).
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextDecoder/fatal
    #[boa(getter)]
    #[must_use]
    pub fn fatal(&self) -> bool {
        self.fatal
    }

    /// The [`TextDecoder.ignoreBOM`][mdn] read-only property returns a `bool` indicating
    /// whether the BOM (byte order mark) is ignored.
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextDecoder/ignoreBOM
    #[boa(getter)]
    #[boa(rename = "ignoreBOM")]
    #[must_use]
    pub fn ignore_bom(&self) -> bool {
        self.ignore_bom
    }

    /// The [`TextDecoder.decode()`][mdn] method returns a string containing text decoded from the
    /// buffer passed as a parameter.
    ///
    /// If `buffer` is omitted or `undefined`, this returns an empty string.
    ///
    /// `buffer` can be an `ArrayBuffer`, a `TypedArray` or a `DataView`.
    ///
    /// # Errors
    /// Any error that arises during decoding the specific encoding.
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextDecoder/decode
    pub fn decode(&self, buffer: JsValue, context: &mut Context) -> JsResult<JsString> {
        if buffer.is_undefined() {
            return Ok(js_string!(""));
        }

        let mut range = None;
        let array_buffer = if let Ok(array_buffer) = JsArrayBuffer::try_from_js(&buffer, context) {
            array_buffer
        } else if let Ok(typed_array) = JsTypedArray::try_from_js(&buffer, context) {
            let Some(obj) = typed_array.buffer(context)?.as_object() else {
                return Err(js_error!(TypeError: "Invalid buffer backing TypedArray."));
            };

            let offset = typed_array.byte_offset(context)?;
            let length = typed_array.byte_length(context)?;

            range = Some(offset..offset + length);

            JsArrayBuffer::from_object(obj)?
        } else if let Ok(data_view) = JsDataView::try_from_js(&buffer, context) {
            let Some(obj) = data_view.buffer(context)?.as_object() else {
                return Err(js_error!(TypeError: "Invalid buffer backing DataView."));
            };

            let offset = usize::try_from(data_view.byte_offset(context)?)
                .map_err(|_| js_error!(RangeError: "DataView offset exceeds addressable size."))?;
            let length = usize::try_from(data_view.byte_length(context)?)
                .map_err(|_| js_error!(RangeError: "DataView length exceeds addressable size."))?;

            range = Some(offset..offset + length);

            JsArrayBuffer::from_object(obj)?
        } else {
            return Err(js_error!(
                TypeError: "Argument 1 must be an ArrayBuffer, TypedArray or DataView."
            ));
        };

        let strip_bom = !self.ignore_bom;

        let Some(full_data) = array_buffer.data() else {
            return Err(js_error!(TypeError: "cannot decode a detached ArrayBuffer"));
        };

        let data: &[u8] = if let Some(range) = range {
            full_data.get(range).ok_or_else(
                // We do not say invalid range here, as both subarray(10, 5) and subarray("a", "b")
                // are valid JS, it would just an empty array. If this error occurs, it most likely means something else
                // is wrong
                || js_error!(RangeError: "The range for the underlying ArrayBuffer can not be accessed."),
            )?
        } else {
            &full_data
        };

        let decoded = match self.encoding {
            Encoding::Utf8 => encodings::utf8::decode(data, strip_bom, self.fatal),
            Encoding::Utf16Le => encodings::utf16le::decode(data, strip_bom, self.fatal),
            Encoding::Utf16Be => encodings::utf16be::decode(data, strip_bom, self.fatal),
        };

        decoded.ok_or_else(|| js_error!(TypeError: "The encoded data was not valid."))
    }
}

/// The `TextEncoder`[mdn] class represents a UTF-8 encoder.
///
/// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextEncoder
#[derive(Debug, Default, Clone, JsData, Trace, Finalize)]
pub struct TextEncoder;

#[boa_class]
impl TextEncoder {
    /// The [`TextEncoder()`][mdn] constructor returns a newly created `TextEncoder` object.
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextEncoder/TextEncoder
    #[boa(constructor)]
    #[must_use]
    pub fn constructor() -> Self {
        Self
    }

    /// The [`TextEncoder.encoding`][mdn] read-only property returns a string containing
    /// the name of the encoding algorithm used by the specific encoder.
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextEncoder/encoding
    #[boa(getter)]
    #[must_use]
    fn encoding() -> JsString {
        js_string!("utf-8")
    }

    /// The [`TextEncoder.encode()`][mdn] method takes a string as input, and returns
    /// a `Uint8Array` containing the string encoded using UTF-8.
    ///
    /// # Errors
    /// This will error if there is an issue creating the `Uint8Array` or encoding
    /// the string itself.
    ///
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/API/TextEncoder/encode
    pub fn encode(&self, text: Option<JsString>, context: &mut Context) -> JsResult<JsUint8Array> {
        let Some(text) = text else {
            return JsUint8Array::from_iter([], context);
        };

        JsUint8Array::from_iter(encodings::utf8::encode(&text), context)
    }
}

/// JavaScript module containing the text encoding/decoding classes.
#[boa_module]
pub mod js_module {
    type TextDecoder = super::TextDecoder;
    type TextEncoder = super::TextEncoder;
}

/// Register both `TextDecoder` and `TextEncoder` classes into the realm/context.
///
/// # Errors
/// This will error if the context or realm cannot register the class.
pub fn register(realm: Option<Realm>, context: &mut Context) -> JsResult<()> {
    js_module::boa_register(realm, context)
}

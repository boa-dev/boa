//! The `Headers` JavaScript class, implemented as [`JsHeaders`].
//!
//! See <https://developer.mozilla.org/en-US/docs/Web/API/Headers>.
#![allow(clippy::needless_pass_by_value)]

use super::headers_iterator::{HeadersIterator, IterationKind};
use boa_engine::interop::JsClass;
use boa_engine::object::builtins::TypedJsFunction;
use boa_engine::value::{Convert, TryFromJs};
use boa_engine::{
    Context, Finalize, JsData, JsObject, JsResult, JsStr, JsString, JsValue, Trace, boa_class,
    js_error,
};
use http::header::HeaderMap as HttpHeaderMap;
use http::{HeaderName, HeaderValue};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::str::FromStr;

/// A callback function for the `forEach` method.
pub type ForEachCallback = TypedJsFunction<(JsString, JsString, JsObject), ()>;

/// Converts a JavaScript string to a valid header name (or error).
///
/// # Errors
/// If the key is not a valid header name, an error is returned.
#[inline]
fn to_header_name(key: impl AsRef<str>) -> JsResult<HeaderName> {
    HeaderName::from_str(key.as_ref()).map_err(|_| js_error!(TypeError: "Invalid header name."))
}

/// Trims leading and trailing HTTP whitespace from a header value.
#[inline]
fn normalize_header_value(value: &str) -> &str {
    value.trim_matches(['\t', '\n', '\r', ' '])
}

/// Converts a JavaScript string to a valid header value (or error).
///
/// # Errors
/// If the value is not a valid header value, an error is returned.
#[inline]
fn to_header_value(value: impl AsRef<str>) -> JsResult<HeaderValue> {
    let bytes = normalize_header_value(value.as_ref())
        .chars()
        .map(|ch| u8::try_from(u32::from(ch)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| js_error!(TypeError: "Header value contains a character above 0xFF."))?;
    HeaderValue::from_bytes(&bytes).map_err(|_| js_error!(TypeError: "Invalid header value."))
}

pub(super) fn header_value_to_js_string(value: &HeaderValue) -> JsString {
    JsString::from(JsStr::latin1(value.as_bytes()))
}

/// A JavaScript wrapper for the `Headers` object.
#[derive(Debug, Default, Clone, JsData, Trace, Finalize)]
pub struct JsHeaders {
    #[unsafe_ignore_trace]
    pub(crate) headers: Rc<RefCell<HttpHeaderMap>>,
}

impl TryFromJs for JsHeaders {
    fn try_from_js(value: &JsValue, context: &mut Context) -> JsResult<Self> {
        JsHeaders::constructor(value.clone(), context)
    }
}

impl JsHeaders {
    /// Creates a [`JsHeaders`] from an internal [`http::HeaderMap`]. Takes ownership
    /// of the inner map.
    #[must_use]
    pub fn from_http(http: HttpHeaderMap) -> Self {
        Self {
            headers: Rc::new(RefCell::new(http)),
        }
    }

    /// Returns a shared handle to the inner [`http::HeaderMap`].
    #[must_use]
    pub fn as_header_map(&self) -> Rc<RefCell<HttpHeaderMap>> {
        self.headers.clone()
    }

    pub(crate) fn deep_clone(&self) -> Self {
        Self {
            headers: Rc::new(RefCell::new((*self.headers.borrow()).clone())),
        }
    }

    /// Returns owned pairs using Fetch's header list sort-and-combine algorithm.
    fn sorted_pairs(&self) -> Vec<(JsString, JsString)> {
        let headers = self.headers.borrow();
        let mut names: Vec<_> = headers.keys().collect();
        names.sort_unstable_by_key(|name| name.as_str());

        let mut pairs = Vec::new();
        for name in names {
            let values = headers.get_all(name);
            let key = JsString::from(name.as_str());
            if name == http::header::SET_COOKIE {
                for value in values {
                    pairs.push((key.clone(), header_value_to_js_string(value)));
                }
            } else {
                let mut combined = Vec::new();
                for (index, value) in values.iter().enumerate() {
                    if index != 0 {
                        combined.extend_from_slice(b", ");
                    }
                    combined.extend_from_slice(value.as_bytes());
                }
                pairs.push((key, JsString::from(JsStr::latin1(&combined))));
            }
        }
        pairs
    }
}

#[boa_class(rename = "Headers")]
#[boa(rename_all = "camelCase")]
impl JsHeaders {
    #[boa(constructor)]
    fn constructor(init: JsValue, context: &mut Context) -> JsResult<Self> {
        let headers = JsHeaders::default();
        if init.is_undefined() {
            return Ok(headers);
        }

        // `init` can be a simple object literal with String values, an array of name-value
        // pairs, where each pair is a 2-element string array; or an existing Headers object.
        let mut h = headers.headers.borrow_mut();
        if let Some(other_header) = init
            .as_object()
            .as_ref()
            .and_then(JsObject::downcast_ref::<JsHeaders>)
        {
            for (key, value) in other_header.headers.borrow().iter() {
                if h.contains_key(key) {
                    h.append(key, value.clone());
                } else {
                    h.insert(key, value.clone());
                }
            }
        } else if let Ok(init) = Vec::<(String, Convert<String>)>::try_from_js(&init, context) {
            for (k, v) in init {
                let key = to_header_name(k)?;
                let value = to_header_value(&v.0)?;
                if h.contains_key(&key) {
                    h.append(key, value);
                } else {
                    h.insert(key, value);
                }
            }
        } else if let Ok(init) = BTreeMap::<String, Convert<String>>::try_from_js(&init, context) {
            for (k, v) in init {
                let key = to_header_name(k)?;
                let value = to_header_value(&v.0)?;
                if h.contains_key(&key) {
                    h.append(key, value);
                } else {
                    h.insert(key, value);
                }
            }
        } else {
            return Err(js_error!(TypeError: "Cannot convert init to header object."));
        }
        drop(h);

        Ok(headers)
    }

    /// Appends a new value onto an existing header inside a Headers object,
    /// or adds the header if it does not already exist.
    ///
    /// # Errors
    /// If the key or value is not a valid HTTP header byte string, an error is returned.
    pub fn append(&mut self, key: Convert<String>, value: Convert<String>) -> JsResult<()> {
        let key = to_header_name(key.as_ref())?;
        let value = to_header_value(value.as_ref())?;
        if !self.headers.borrow_mut().append(&key, value.clone()) {
            self.headers.borrow_mut().insert(key, value);
        }
        Ok(())
    }

    /// Deletes a header from a Headers object.
    ///
    /// # Errors
    /// If the key is not valid ASCII, an error is returned.
    pub fn delete(&mut self, key: Convert<String>) -> JsResult<()> {
        let key = to_header_name(key.as_ref())?;
        self.headers.borrow_mut().remove(key);
        Ok(())
    }

    /// Returns an iterator allowing to go through all key/value pairs contained in this object.
    ///
    /// # Errors
    ///
    /// Returns an error if the headers iterator cannot be created.
    #[boa(method)]
    pub fn entries(this: JsClass<Self>, context: &mut Context) -> JsResult<JsValue> {
        HeadersIterator::create_headers_iterator(this.inner(), IterationKind::KeyAndValue, context)
    }

    /// Executes a provided function once for each key/value pair in the Headers object.
    ///
    /// # Errors
    /// If the callback function returns an error, it is returned.
    #[allow(clippy::needless_pass_by_value)]
    #[boa(method)]
    pub fn for_each(
        this: JsClass<Self>,
        callback: ForEachCallback,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<()> {
        let object = this.inner().upcast();
        let this_arg = this_arg.unwrap_or_default();
        let headers = this.clone_inner();
        let mut index = 0;
        // Web IDL refreshes the pairs after every callback. Keep the borrow inside
        // `sorted_pairs` so callbacks can mutate the headers or re-enter forEach.
        while let Some((k, v)) = headers.sorted_pairs().into_iter().nth(index) {
            callback.call_with_this(&this_arg, context, (v, k, object.clone()))?;
            index += 1;
        }
        Ok(())
    }

    /// Returns a byte string of all the values in a header within a Headers object
    /// with a given name. If the requested header doesn't exist in the Headers
    /// object, it returns null.
    ///
    /// # Errors
    /// If the key is not valid ASCII, an error is returned.
    pub fn get(&self, key: JsValue, context: &mut Context) -> JsResult<JsValue> {
        let key: Convert<String> = Convert::try_from_js(&key, context)?;
        let name = to_header_name(key.as_ref())?;
        let value = self
            .headers
            .borrow()
            .get_all(name.clone())
            .into_iter()
            .map(|v| {
                v.as_bytes()
                    .iter()
                    .map(|&byte| char::from(byte))
                    .collect::<String>()
            })
            .fold(None, |mut acc, v| {
                let str = acc.get_or_insert_with(String::new);
                if !str.is_empty() {
                    str.push_str(", ");
                }
                str.push_str(&v);
                acc
            });

        Ok(value.map_or_else(JsValue::null, |v| JsString::from(v).into()))
    }

    /// Returns an array containing the values of all Set-Cookie headers associated with a response.
    fn get_set_cookie(&self) -> Vec<JsString> {
        self.headers
            .borrow()
            .get_all("Set-Cookie")
            .into_iter()
            .map(header_value_to_js_string)
            .collect()
    }

    /// Returns a boolean stating whether a Headers object contains a certain header.
    ///
    /// # Errors
    /// If the key isn't a valid header name, this will error.
    pub fn has(&self, key: Convert<String>) -> JsResult<bool> {
        let key = to_header_name(key.as_ref())?;
        Ok(self.headers.borrow().get(key).is_some())
    }

    /// Returns an iterator allowing you to go through all keys of the key/value pairs
    /// contained in this object.
    ///
    /// # Errors
    ///
    /// Returns an error if the headers iterator cannot be created.
    #[boa(method)]
    fn keys(this: JsClass<Self>, context: &mut Context) -> JsResult<JsValue> {
        HeadersIterator::create_headers_iterator(this.inner(), IterationKind::Key, context)
    }

    /// Sets a new value for an existing header inside a Headers object, or adds the
    /// header if it does not already exist.
    fn set(&mut self, key: Convert<String>, value: Convert<String>) -> JsResult<()> {
        let key = to_header_name(key.as_ref())?;
        let value = to_header_value(value.as_ref())?;
        self.headers.borrow_mut().insert(key, value);
        Ok(())
    }

    /// Returns an iterator allowing you to go through all values of the key/value pairs
    /// contained in this object.
    ///
    /// # Errors
    ///
    /// Returns an error if the headers iterator cannot be created.
    #[boa(method)]
    fn values(this: JsClass<Self>, context: &mut Context) -> JsResult<JsValue> {
        HeadersIterator::create_headers_iterator(this.inner(), IterationKind::Value, context)
    }

    /// `[Symbol.iterator]()` is an alias for `entries()`
    ///
    /// # Errors
    ///
    /// Returns an error if the headers iterator cannot be created.
    #[boa(symbol = "iterator")]
    fn symbol_iterator(this: JsClass<Self>, context: &mut Context) -> JsResult<JsValue> {
        HeadersIterator::create_headers_iterator(this.inner(), IterationKind::KeyAndValue, context)
    }
}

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
use http::header::{GetAll, HeaderMap as HttpHeaderMap};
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

/// Joins all the values of a header with `, `.
///
/// This is step 2 of the header list "get" algorithm. Callers handle step 1, which returns null if
/// the list does not contain the name.
///
/// More information:
///  - [Fetch specification][spec]
///
/// [spec]: https://fetch.spec.whatwg.org/#concept-header-list-get
fn combine_values(values: GetAll<'_, HeaderValue>) -> JsString {
    // 2. Return the values of all headers in list whose name is a byte-case-insensitive match
    //    for name, separated from each other by 0x2C 0x20, in order.
    // NOTE: `HeaderName` is always lowercase, so `values` already holds every match.
    let values: Vec<_> = values.into_iter().map(HeaderValue::as_bytes).collect();
    JsString::from(JsStr::latin1(&values.join(&b", "[..])))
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

    /// Returns owned pairs using the header list "sort and combine" algorithm.
    ///
    /// These are the "value pairs to iterate over" of a `Headers` object.
    ///
    /// More information:
    ///  - [Fetch specification][spec]
    ///
    /// [spec]: https://fetch.spec.whatwg.org/#concept-header-list-sort-and-combine
    pub(super) fn sorted_pairs(&self) -> Vec<(JsString, JsString)> {
        let list = self.headers.borrow();

        // 1. Let headers be a header list.
        let mut headers = Vec::new();

        // 2. Let names be the result of convert header names to a sorted-lowercase set with all
        //    the names of the headers in list.
        // NOTE: `HeaderMap::keys` yields each name once, and `HeaderName` is always lowercase, so
        //       only the sort is needed.
        let mut names: Vec<_> = list.keys().collect();
        names.sort_unstable_by_key(|name| name.as_str());

        // 3. For each name of names:
        for name in names {
            // 3.1.1. Let values be a list of all values of headers in list whose name is a
            //        byte-case-insensitive match for name, in order.
            // NOTE: Step 3.2 needs the same values, so they are looked up before the branch.
            let values = list.get_all(name);

            // 3.1. If name is `set-cookie`, then:
            if name == http::header::SET_COOKIE {
                // 3.1.2. For each value of values:
                for value in values {
                    // 3.1.2.1. Append (name, value) to headers.
                    headers.push((
                        JsString::from(name.as_str()),
                        header_value_to_js_string(value),
                    ));
                }
            }
            // 3.2. Otherwise:
            else {
                // 3.2.1. Let value be the result of getting name from list.
                // 3.2.2. Assert: value is non-null.
                // NOTE: `name` comes from `list`, so it always has at least one value.
                let value = combine_values(values);

                // 3.2.3. Append (name, value) to headers.
                headers.push((JsString::from(name.as_str()), value));
            }
        }

        // 4. Return headers.
        headers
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
    /// More information:
    ///  - [Web IDL specification][spec] (see "Define the `forEach` method")
    ///
    /// # Errors
    /// If the callback function returns an error, it is returned.
    ///
    /// [spec]: https://webidl.spec.whatwg.org/#js-iterable
    #[allow(clippy::needless_pass_by_value)]
    #[boa(method)]
    pub fn for_each(
        this: JsClass<Self>,
        callback: ForEachCallback,
        this_arg: Option<JsValue>,
        context: &mut Context,
    ) -> JsResult<()> {
        // 1. Let jsValue be ? ToObject(this value).
        // 2. If jsValue is a platform object, then perform a security check, passing jsValue,
        //    "forEach", and "method".
        // 3. If jsValue does not implement definition, then throw a TypeError.
        // 4. Let idlCallback be callback, converted to a Function.
        // NOTE: The `JsClass` and `ForEachCallback` arguments do steps 1, 3 and 4. Boa does not
        //       implement the security check.

        // 5. Let idlObject be the IDL interface type value that represents a reference to jsValue.
        let object = this.inner().upcast();
        let headers = this.clone_inner();
        let this_arg = this_arg.unwrap_or_default();

        // 6. Let pairs be idlObject's list of value pairs to iterate over.
        // NOTE: `pairs` is not stored. The loop condition reads it again on every iteration, which
        //       also does step 8.3. The borrow stays inside `sorted_pairs`, so callbacks can mutate
        //       the headers or re-enter `forEach`.

        // 7. Let i be 0.
        let mut i = 0;

        // 8. While i < pairs's size:
        // 8.1. Let pair be pairs[i].
        while let Some((key, value)) = headers.sorted_pairs().into_iter().nth(i) {
            // 8.2. Invoke idlCallback with « pair's value, pair's key, idlObject » and with thisArg
            //      as the callback this value.
            callback.call_with_this(&this_arg, context, (value, key, object.clone()))?;

            // 8.3. Set pairs to idlObject's current list of value pairs to iterate over. (It might
            //      have changed.)
            // 8.4. Set i to i + 1.
            i += 1;
        }

        Ok(())
    }

    /// Returns a byte string of all the values in a header within a Headers object
    /// with a given name. If the requested header doesn't exist in the Headers
    /// object, it returns null.
    ///
    /// More information:
    ///  - [Fetch specification][spec]
    ///
    /// # Errors
    /// If the key is not valid ASCII, an error is returned.
    ///
    /// [spec]: https://fetch.spec.whatwg.org/#dom-headers-get
    pub fn get(&self, key: JsValue, context: &mut Context) -> JsResult<JsValue> {
        // 1. If name is not a header name, then throw a TypeError.
        let key: Convert<String> = Convert::try_from_js(&key, context)?;
        let name = to_header_name(key.as_ref())?;

        // 2. Return the result of getting name from this's header list.
        // NOTE: The steps below are those of the header list "get" algorithm:
        //       https://fetch.spec.whatwg.org/#concept-header-list-get
        let headers = self.headers.borrow();

        // 2.1. If list does not contain name, then return null.
        if !headers.contains_key(&name) {
            return Ok(JsValue::null());
        }

        // 2.2. Return the values of all headers in list whose name is a byte-case-insensitive
        //      match for name, separated from each other by 0x2C 0x20, in order.
        Ok(combine_values(headers.get_all(&name)).into())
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

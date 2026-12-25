//! Boa's implementation of ECMAScript's `WeakMap` builtin object.
//!
//! More information:
//!  - [ECMAScript reference][spec]
//!  - [MDN documentation][mdn]
//!
//! [spec]: https://tc39.es/ecma262/#sec-weakmap-objects
//! [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap

use crate::{
    Context, JsArgs, JsResult, JsString, JsValue,
    builtins::{
        BuiltInBuilder, BuiltInConstructor, BuiltInObject, IntrinsicObject,
        map::add_entries_from_iterable,
    },
    context::intrinsics::{Intrinsics, StandardConstructor, StandardConstructors},
    js_error, js_string,
    object::{ErasedVTableObject, JsObject, internal_methods::get_prototype_from_constructor},
    property::Attribute,
    realm::Realm,
    string::StaticJsStrings,
    symbol::{JsSymbol, WeakJsSymbol},
    value::WeakKey,
};
use boa_gc::{Finalize, Trace, custom_trace};
use boa_macros::JsData;
use rustc_hash::FxHashMap;

pub(crate) type NativeWeakMap = boa_gc::WeakMap<ErasedVTableObject, JsValue>;

/// A weak map keyed by [`WeakJsSymbol`], keyed by each symbol's unique `u64` hash.
#[derive(Finalize)]
pub(crate) struct SymbolWeakMap<V: Trace + 'static> {
    entries: FxHashMap<u64, (WeakJsSymbol, V)>,
}

impl<V: Trace + 'static> Default for SymbolWeakMap<V> {
    fn default() -> Self {
        Self {
            entries: FxHashMap::default(),
        }
    }
}

// SAFETY: Traces the values of all entries whose symbol key is still alive.
unsafe impl<V: Trace + 'static> Trace for SymbolWeakMap<V> {
    custom_trace!(this, mark, {
        for (weak_sym, value) in this.entries.values() {
            if weak_sym.is_alive() {
                mark(value);
            }
        }
    });
}

impl<V: Trace + 'static> SymbolWeakMap<V> {
    pub(crate) fn insert(&mut self, sym: &JsSymbol, value: V) {
        self.entries.retain(|_, (s, _)| s.is_alive());
        self.entries.insert(sym.hash(), (sym.downgrade(), value));
    }

    pub(crate) fn remove(&mut self, sym: &JsSymbol) -> bool {
        self.entries
            .remove(&sym.hash())
            .is_some_and(|(s, _)| s.is_alive())
    }

    pub(crate) fn contains_key(&self, sym: &JsSymbol) -> bool {
        self.entries
            .get(&sym.hash())
            .is_some_and(|(s, _)| s.is_alive())
    }

    pub(crate) fn get(&self, sym: &JsSymbol) -> Option<&V> {
        self.entries
            .get(&sym.hash())
            .filter(|(s, _)| s.is_alive())
            .map(|(_, v)| v)
    }
}

#[derive(Default, Trace, Finalize, JsData)]
pub(crate) struct WeakMap {
    pub(crate) objects: NativeWeakMap,
    pub(crate) symbols: SymbolWeakMap<JsValue>,
}

#[cfg(test)]
mod tests;

impl IntrinsicObject for WeakMap {
    fn get(intrinsics: &Intrinsics) -> JsObject {
        Self::STANDARD_CONSTRUCTOR(intrinsics.constructors()).constructor()
    }

    fn init(realm: &Realm) {
        BuiltInBuilder::from_standard_constructor::<Self>(realm)
            .property(
                JsSymbol::to_string_tag(),
                Self::NAME,
                Attribute::READONLY | Attribute::NON_ENUMERABLE | Attribute::CONFIGURABLE,
            )
            .method(Self::delete, js_string!("delete"), 1)
            .method(Self::get, js_string!("get"), 1)
            .method(Self::has, js_string!("has"), 1)
            .method(Self::set, js_string!("set"), 2)
            .method(Self::get_or_insert, js_string!("getOrInsert"), 2)
            .method(
                Self::get_or_insert_computed,
                js_string!("getOrInsertComputed"),
                2,
            )
            .build();
    }
}

impl BuiltInObject for WeakMap {
    const NAME: JsString = StaticJsStrings::WEAK_MAP;

    const ATTRIBUTE: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
}

impl BuiltInConstructor for WeakMap {
    /// The amount of arguments the `WeakMap` constructor takes.
    const CONSTRUCTOR_ARGUMENTS: usize = 0;
    const PROTOTYPE_STORAGE_SLOTS: usize = 7;
    const CONSTRUCTOR_STORAGE_SLOTS: usize = 0;

    const STANDARD_CONSTRUCTOR: fn(&StandardConstructors) -> &StandardConstructor =
        StandardConstructors::weak_map;

    /// `WeakMap ( [ iterable ] )`
    ///
    /// More information:
    ///  - [ECMAScript reference][spec]
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-weakmap-iterable
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/WeakMap
    fn constructor(
        new_target: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. If NewTarget is undefined, throw a TypeError exception.
        if new_target.is_undefined() {
            return Err(js_error!(TypeError: "WeakMap: cannot call constructor without `new`"));
        }

        // 2. Let map be ? OrdinaryCreateFromConstructor(NewTarget, "%WeakMap.prototype%", « [[WeakMapData]] »).
        // 3. Set map.[[WeakMapData]] to a new empty List.
        let prototype =
            get_prototype_from_constructor(new_target, StandardConstructors::weak_map, context)?;
        let map = JsObject::from_proto_and_data_with_shared_shape(
            context.root_shape(),
            prototype,
            WeakMap::default(),
        )
        .upcast();

        // 4. If iterable is either undefined or null, return map.
        let iterable = args.get_or_undefined(0);
        if iterable.is_null_or_undefined() {
            return Ok(map.into());
        }

        // 5. Let adder be ? Get(map, "set").
        // 6. If IsCallable(adder) is false, throw a TypeError exception.
        let adder = map
            .get(js_string!("set"), context)?
            .as_function()
            .ok_or_else(|| js_error!(TypeError: "WeakMap: 'add' is not a function"))?;

        // 7. Return ? AddEntriesFromIterable(map, iterable, adder).
        add_entries_from_iterable(&map, iterable, &adder, context)
    }
}

impl WeakMap {
    /// `WeakMap.prototype.delete ( key )`
    ///
    /// More information:
    ///  - [ECMAScript reference][spec]
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-weakmap.prototype.delete
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/delete
    pub(crate) fn delete(
        this: &JsValue,
        args: &[JsValue],
        _context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[WeakMapData]]).
        let object = this.as_object();
        let mut map = object
            .as_ref()
            .and_then(JsObject::downcast_mut::<Self>)
            .ok_or_else(|| {
                js_error!(TypeError:
                    "WeakMap.prototype.delete: expected 'this' to be a WeakMap object",
                )
            })?;

        // 3. Let entries be M.[[WeakMapData]].
        // 4. If CanBeHeldWeakly(key) is false, return false.
        // 5. For each Record { [[Key]], [[Value]] } p of entries, do
        // a. If p.[[Key]] is not empty and SameValue(p.[[Key]], key) is true, then
        // i. Set p.[[Key]] to empty.
        // ii. Set p.[[Value]] to empty.
        // iii. Return true.
        // 6. Return false.
        let removed = match args.get_or_undefined(0).as_weak_key() {
            Some(WeakKey::Object(key)) => map.objects.remove(key.inner()),
            Some(WeakKey::Symbol(sym)) => map.symbols.remove(&sym),
            None => false,
        };
        Ok(removed.into())
    }

    /// `WeakMap.prototype.get ( key )`
    ///
    /// More information:
    ///  - [ECMAScript reference][spec]
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-weakmap.prototype.get
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/get
    pub(crate) fn get(
        this: &JsValue,
        args: &[JsValue],
        _context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[WeakMapData]]).
        let map = this.require_internal_slot::<Self>()?;

        // 3. Let entries be M.[[WeakMapData]].
        // 4. If CanBeHeldWeakly(key) is false, return undefined.
        // 5. For each Record { [[Key]], [[Value]] } p of entries, do
        // a. If p.[[Key]] is not empty and SameValue(p.[[Key]], key) is true, return p.[[Value]].
        // 6. Return undefined.
        let map_ref = map.borrow();
        let data = map_ref.data();
        match args.get_or_undefined(0).as_weak_key() {
            Some(WeakKey::Object(key)) => {
                if let Some(entry) = data.objects.get(key.inner())
                    && let Some(val) = entry.value()
                {
                    Ok(val.clone())
                } else {
                    Ok(JsValue::undefined())
                }
            }
            Some(WeakKey::Symbol(sym)) => {
                Ok(data.symbols.get(&sym).cloned().unwrap_or_default())
            }
            None => Ok(JsValue::undefined()),
        }
    }

    /// `WeakMap.prototype.has ( key )`
    ///
    /// More information:
    ///  - [ECMAScript reference][spec]
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-weakmap.prototype.has
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/has
    pub(crate) fn has(
        this: &JsValue,
        args: &[JsValue],
        _context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[WeakMapData]]).
        let map = this.require_internal_slot::<Self>()?;

        // 3. Let entries be M.[[WeakMapData]].
        // 4. If CanBeHeldWeakly(key) is false, return false.
        // 5. For each Record { [[Key]], [[Value]] } p of entries, do
        // a. If p.[[Key]] is not empty and SameValue(p.[[Key]], key) is true, return true.
        // 6. Return false.
        let map_ref = map.borrow();
        let data = map_ref.data();
        let has = match args.get_or_undefined(0).as_weak_key() {
            Some(WeakKey::Object(key)) => data.objects.contains_key(key.inner()),
            Some(WeakKey::Symbol(sym)) => data.symbols.contains_key(&sym),
            None => false,
        };
        Ok(has.into())
    }

    /// `WeakMap.prototype.set ( key, value )`
    ///
    /// More information:
    ///  - [ECMAScript reference][spec]
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/ecma262/#sec-weakmap.prototype.set
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/set
    pub(crate) fn set(
        this: &JsValue,
        args: &[JsValue],
        _context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[WeakMapData]]).
        let object = this.as_object();
        let mut map = object
            .as_ref()
            .and_then(JsObject::downcast_mut::<Self>)
            .ok_or_else(|| {
                js_error!(TypeError:
                    "WeakMap.prototype.set: expected 'this' to be a WeakMap object")
            })?;

        // 3. Let entries be M.[[WeakMapData]].
        // 4. If CanBeHeldWeakly(key) is false, throw a TypeError exception.
        let key = args.get_or_undefined(0);
        let value = args.get_or_undefined(1).clone();
        match key.as_weak_key() {
            Some(WeakKey::Object(key)) => map.objects.insert(key.inner(), value),
            Some(WeakKey::Symbol(sym)) => map.symbols.insert(&sym, value),
            None => {
                return Err(js_error!(TypeError:
                    "WeakMap.set: key must be an object or unregistered symbol, got `{}`",
                    key.type_of()
                ));
            }
        }

        // 8. Return M.
        Ok(this.clone())
    }

    /// `WeakMap.prototype.getOrInsert ( key, value )`
    ///
    /// Given a key and a value, returns the existing value if it exists; otherwise inserts the
    /// provided default value and returns that value.
    ///
    /// More information:
    ///  - [Upsert proposal reference][spec]
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/proposal-upsert/#sec-weakmap.prototype.getOrInsert
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/getOrInsert
    pub(crate) fn get_or_insert(
        this: &JsValue,
        args: &[JsValue],
        _context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[WeakMapData]]).
        let map = this.require_internal_slot::<Self>()?;

        // 3. If CanBeHeldWeakly(key) is false, throw a TypeError exception.
        let key_val = args.get_or_undefined(0);
        let Some(weak_key) = key_val.as_weak_key() else {
            return Err(js_error!(TypeError:
                "WeakMap.getOrInsert: key must be an object or unregistered symbol, got `{}`",
                key_val.type_of()
            ));
        };

        // 4. For each Record { [[Key]], [[Value]] } p of M.[[WeakMapData]]
        match &weak_key {
            WeakKey::Object(key) => {
                if let Some(existing) = map.borrow().data().objects.get(key.inner())
                    && let Some(value) = existing.value()
                {
                    return Ok(value.clone());
                }
            }
            WeakKey::Symbol(sym) => {
                if let Some(value) = map.borrow().data().symbols.get(sym) {
                    return Ok(value.clone());
                }
            }
        }

        // 5-6. Insert the new record with provided value and return it.
        let value = args.get_or_undefined(1).clone();
        let mut map_mut = map.borrow_mut();
        let data = map_mut.data_mut();
        match &weak_key {
            WeakKey::Object(key) => data.objects.insert(key.inner(), value.clone()),
            WeakKey::Symbol(sym) => data.symbols.insert(sym, value.clone()),
        }
        Ok(value)
    }

    /// `WeakMap.prototype.getOrInsertComputed ( key, callback )`
    ///
    /// If the key exists, returns the existing value. Otherwise computes a new value by calling
    /// `callback` with the key, inserts it into the `WeakMap`, and returns it.
    ///
    /// More information:
    ///  - [Upsert proposal reference][spec]
    ///  - [MDN documentation][mdn]
    ///
    /// [spec]: https://tc39.es/proposal-upsert/#sec-weakmap.prototype.getOrInsertComputed
    /// [mdn]: https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/WeakMap/getOrInsertComputed
    pub(crate) fn get_or_insert_computed(
        this: &JsValue,
        args: &[JsValue],
        context: &mut Context,
    ) -> JsResult<JsValue> {
        // 1. Let M be the this value.
        // 2. Perform ? RequireInternalSlot(M, [[WeakMapData]]).
        let map = this.require_internal_slot::<Self>()?;

        // 3. If CanBeHeldWeakly(key) is false, throw a TypeError exception.
        let key_value = args.get_or_undefined(0).clone();
        let Some(weak_key) = key_value.as_weak_key() else {
            return Err(js_error!(TypeError:
                "WeakMap.getOrInsertComputed: key must be an object or unregistered symbol, got `{}`",
                key_value.type_of()
            ));
        };

        // 4. If IsCallable(callback) is false, throw a TypeError exception.
        let Some(callback_fn) = args.get_or_undefined(1).as_callable() else {
            return Err(js_error!(TypeError:
                "Method WeakMap.prototype.getOrInsertComputed called with non-callable callback function"
            ));
        };

        // 5. For each Record { [[Key]], [[Value]] } p of M.[[WeakMapData]]
        match &weak_key {
            WeakKey::Object(key_obj) => {
                if let Some(existing) = map.borrow().data().objects.get(key_obj.inner())
                    && let Some(value) = existing.value()
                {
                    return Ok(value.clone());
                }
            }
            WeakKey::Symbol(sym) => {
                if let Some(value) = map.borrow().data().symbols.get(sym) {
                    return Ok(value.clone());
                }
            }
        }

        // 6. Let value be ? Call(callback, undefined, « key »).
        // 7. NOTE: The WeakMap may have been modified during execution of callback.
        let value = callback_fn.call(
            &JsValue::undefined(),
            std::slice::from_ref(&key_value),
            context,
        )?;

        // 8-10. Insert or update the entry and return value.
        let mut map_mut = map.borrow_mut();
        let data = map_mut.data_mut();
        match &weak_key {
            WeakKey::Object(key_obj) => data.objects.insert(key_obj.inner(), value.clone()),
            WeakKey::Symbol(sym) => data.symbols.insert(sym, value.clone()),
        }
        Ok(value)
    }
}

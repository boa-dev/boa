use boa_gc::Gc;
use boa_parser::Source;

use crate::{
    Context, TestAction,
    builtins::{OrdinaryObject, function::OrdinaryFunction},
    error::internal::JsResult,
    js_string,
    object::{
        ObjectInitializer, ObjectStorage, internal::JsObject,
        internal_methods::InternalMethodPropertyContext, shape::slot::SlotAttributes,
    },
    property::{Attribute, PropertyDescriptor, PropertyKey},
    run_test_actions,
    value::internal::JsValue,
    vm::CodeBlock,
};

#[test]
fn get_own_property_internal_method() {
    let context = &mut Context::default();

    let o = context
        .internal_intrinsics()
        .templates()
        .ordinary_object()
        .create(context.mc(), OrdinaryObject, ObjectStorage::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__get_own_property__(&property, context)
        .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn get_internal_method() {
    let context = &mut Context::default();

    let o = context
        .internal_intrinsics()
        .templates()
        .ordinary_object()
        .create(context.mc(), OrdinaryObject, ObjectStorage::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__get__(&property, o.clone().into(), context)
        .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn get_internal_method_in_prototype() {
    let context = &mut Context::default();

    let o = context
        .internal_intrinsics()
        .templates()
        .ordinary_object()
        .create(context.mc(), OrdinaryObject, ObjectStorage::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    let prototype = context.intrinsics().constructors().object().prototype();

    prototype
        .set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__get__(&property, o.clone().into(), context)
        .expect("should not fail");

    assert!(
        context.slot().in_prototype(),
        "Since it's an prototype property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an prototype property, this should be cacheable"
    );

    let shape = prototype.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn define_own_property_internal_method_non_existent_property() {
    let context = &mut Context::default();

    let o = context
        .internal_intrinsics()
        .templates()
        .ordinary_object()
        .create(context.mc(), OrdinaryObject, ObjectStorage::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__define_own_property__(
        &property,
        PropertyDescriptor::builder()
            .value(value)
            .writable(true)
            .configurable(true)
            .enumerable(true)
            .build(),
        context,
    )
    .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn define_own_property_internal_method_existing_property_property() {
    let context = &mut Context::default();

    let o = context
        .internal_intrinsics()
        .templates()
        .ordinary_object()
        .create(context.mc(), OrdinaryObject, ObjectStorage::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    o.__define_own_property__(
        &property,
        PropertyDescriptor::builder()
            .value(value)
            .writable(true)
            .configurable(true)
            .enumerable(true)
            .build(),
        &mut context.into(),
    )
    .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__define_own_property__(
        &property,
        PropertyDescriptor::builder()
            .value(value + 100)
            .writable(true)
            .configurable(true)
            .enumerable(true)
            .build(),
        context,
    )
    .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

#[test]
fn set_internal_method() {
    let context = &mut Context::default();

    let o = context
        .internal_intrinsics()
        .templates()
        .ordinary_object()
        .create(context.mc(), OrdinaryObject, ObjectStorage::default());

    let property: PropertyKey = js_string!("prop").into();
    let value = 100;

    o.set(property.clone(), value, true, context)
        .expect("should not fail");

    let context = &mut InternalMethodPropertyContext::new(context);

    assert_eq!(context.slot().index, 0);
    assert_eq!(context.slot().attributes, SlotAttributes::empty());

    o.__set__(property.clone(), value.into(), o.clone().into(), context)
        .expect("should not fail");

    assert!(
        !context.slot().in_prototype(),
        "Since it's an owned property, the prototype bit should not be set"
    );

    assert!(
        context.slot().is_cacheable(),
        "Since it's an owned property, this should be cacheable"
    );

    let shape = o.borrow().shape().clone();

    let slot = shape.lookup(&property);

    assert!(slot.is_some(), "the property should be found in the object");

    let slot = slot.expect("the property should be found in the object");

    assert_eq!(context.slot().index, slot.index);
}

fn get_codeblock(value: &JsValue) -> Option<(JsObject, Gc<'static, CodeBlock>)> {
    let object = value.as_object()?.clone();
    let code = object.downcast_ref::<OrdinaryFunction>()?.code.clone();

    Some((object, code))
}

#[test]
fn set_property_by_name_set_inline_cache_on_property_load() -> JsResult<()> {
    let context = &mut Context::default();
    let function =
        context.internal_eval(Source::from_bytes("(function (o) { return o.test; })"))?;
    let (function, code) = get_codeblock(&function).unwrap();

    assert_eq!(code.ic.len(), 1);
    assert_eq!(code.ic[0].entries.borrow().len(), 0);

    let o = ObjectInitializer::new(context)
        .internal_property(js_string!("test"), 0, Attribute::all())
        .internal_build();
    let o_shape = o.borrow().shape().clone();

    function.call(&JsValue::undefined(), &[o.clone().into()], context)?;

    assert_eq!(code.ic[0].entries.borrow().len(), 1);
    assert_eq!(
        code.ic[0].entries.borrow()[0]
            .shape
            .upgrade(context.mc())
            .unwrap()
            .to_addr_usize(),
        o_shape.to_addr_usize()
    );

    Ok(())
}

#[test]
fn get_property_by_name_set_inline_cache_on_property_load() -> JsResult<()> {
    let context = &mut Context::default();
    let function = context.internal_eval(Source::from_bytes("(function (o) { o.test = 30; })"))?;
    let (function, code) = get_codeblock(&function).unwrap();

    assert_eq!(code.ic.len(), 1);
    assert_eq!(code.ic[0].entries.borrow().len(), 0);

    let o = ObjectInitializer::new(context)
        .internal_property(js_string!("test"), 0, Attribute::all())
        .internal_build();
    let o_shape = o.borrow().shape().clone();

    function.call(&JsValue::undefined(), &[o.clone().into()], context)?;

    assert_eq!(code.ic[0].entries.borrow().len(), 1);
    assert_eq!(
        code.ic[0].entries.borrow()[0]
            .shape
            .upgrade(context.mc())
            .unwrap()
            .to_addr_usize(),
        o_shape.to_addr_usize()
    );

    Ok(())
}

#[test]
fn test_polymorphic_inline_cache() -> JsResult<()> {
    let context = &mut Context::default();
    let function =
        context.internal_eval(Source::from_bytes("(function (o) { return o.test; })"))?;
    let (function, code) = get_codeblock(&function).unwrap();

    assert_eq!(code.ic.len(), 1);
    assert_eq!(code.ic[0].entries.borrow().len(), 0);
    assert!(!code.ic[0].megamorphic.get());

    let shapes = vec![
        ObjectInitializer::new(context)
            .internal_property(js_string!("test"), 1, Attribute::all())
            .internal_build(),
        ObjectInitializer::new(context)
            .internal_property(js_string!("a"), 2, Attribute::all())
            .internal_property(js_string!("test"), 3, Attribute::all())
            .internal_build(),
        ObjectInitializer::new(context)
            .internal_property(js_string!("b"), 4, Attribute::all())
            .internal_property(js_string!("test"), 5, Attribute::all())
            .internal_build(),
        ObjectInitializer::new(context)
            .internal_property(js_string!("c"), 6, Attribute::all())
            .internal_property(js_string!("test"), 7, Attribute::all())
            .internal_build(),
    ];

    for o in &shapes {
        function.call(&JsValue::undefined(), &[o.clone().into()], context)?;
    }

    assert_eq!(code.ic[0].entries.borrow().len(), 4);
    assert!(!code.ic[0].megamorphic.get());

    Ok(())
}

#[test]
fn test_megamorphic_inline_cache() -> JsResult<()> {
    let context = &mut Context::default();
    let function =
        context.internal_eval(Source::from_bytes("(function (o) { return o.test; })"))?;
    let (function, code) = get_codeblock(&function).unwrap();

    let shapes = vec![
        ObjectInitializer::new(context)
            .internal_property(js_string!("test"), 1, Attribute::all())
            .internal_build(),
        ObjectInitializer::new(context)
            .internal_property(js_string!("a"), 1, Attribute::all())
            .internal_property(js_string!("test"), 1, Attribute::all())
            .internal_build(),
        ObjectInitializer::new(context)
            .internal_property(js_string!("b"), 1, Attribute::all())
            .internal_property(js_string!("test"), 1, Attribute::all())
            .internal_build(),
        ObjectInitializer::new(context)
            .internal_property(js_string!("c"), 1, Attribute::all())
            .internal_property(js_string!("test"), 1, Attribute::all())
            .internal_build(),
        ObjectInitializer::new(context)
            .internal_property(js_string!("d"), 1, Attribute::all())
            .internal_property(js_string!("test"), 1, Attribute::all())
            .internal_build(),
    ];

    for o in &shapes {
        function.call(&JsValue::undefined(), &[o.clone().into()], context)?;
    }

    assert_eq!(code.ic[0].entries.borrow().len(), 0);
    assert!(code.ic[0].megamorphic.get());

    // Regression check: repeated miss should remain empty
    let o6 = ObjectInitializer::new(context)
        .internal_property(js_string!("e"), 1, Attribute::all())
        .internal_property(js_string!("test"), 1, Attribute::all())
        .internal_build();
    function.call(&JsValue::undefined(), &[o6.clone().into()], context)?;
    assert_eq!(code.ic[0].entries.borrow().len(), 0);
    assert!(code.ic[0].megamorphic.get());

    Ok(())
}

#[test]
fn prototype_property_deleted_after_cached_load() {
    run_test_actions([
        TestAction::run(
            r#"
                var p = { a: 1, x: 50 };
                var o = Object.create(p);
                function get(v) { return v.x; }
                get(o);
                delete p.a;
            "#,
        ),
        // The cached slot index now points past the end of the prototype's storage.
        TestAction::assert_eq("get(o)", 50),
        TestAction::run("delete p.x"),
        TestAction::assert_eq("get(o) === undefined", true),
    ]);
}

#[test]
fn prototype_property_redefined_after_cached_load() {
    run_test_actions([
        TestAction::run(
            r#"
                var p = { x: 1 };
                var o = Object.create(p);
                function get(v) { return v.x; }
                get(o);
                Object.defineProperty(p, "x", { get() { return 2; }, configurable: true });
            "#,
        ),
        TestAction::assert_eq("get(o)", 2),
        TestAction::run(r#"Object.defineProperty(p, "x", { value: 3, configurable: true });"#),
        TestAction::assert_eq("get(o)", 3),
    ]);
}

/// `super.x = v` looks `x` up from the home object's prototype but stores to
/// `this`. A store that wrote the found slot because `this` was its holder
/// must not be replayed for another `this`.
#[test]
fn super_store_writes_found_slot_only_for_its_holder() {
    run_test_actions([
        TestAction::run(
            r#"
                var p = { x: 1 };
                var o = Object.create(p);
                var home = { __proto__: o, m() { super.x = 5; } };
                home.m.call(p);
                p.x = 1;
                home.m.call(p);
                p.x = 1;
                var q = {};
                home.m.call(q);
            "#,
        ),
        TestAction::assert_eq("p.x", 1),
        TestAction::assert("Object.hasOwn(q, 'x')"),
        TestAction::assert_eq("q.x", 5),
        TestAction::run(
            r#"
                var own = { x: 1 };
                var home2 = { __proto__: own, m() { super.x = 5; } };
                home2.m.call(own);
                own.x = 1;
                home2.m.call(own);
                own.x = 1;
                var r = {};
                home2.m.call(r);
            "#,
        ),
        TestAction::assert_eq("own.x", 1),
        TestAction::assert("Object.hasOwn(r, 'x')"),
        TestAction::assert_eq("r.x", 5),
    ]);
}

#[test]
fn prototype_load_not_cached_for_unique_receiver() {
    run_test_actions([
        TestAction::run(
            r#"
                function f() { return Math.toString; }
                var g = new Function('return hasOwnProperty;');
            "#,
        ),
        TestAction::assert("f() === Object.prototype.toString"),
        TestAction::assert("f() === Object.prototype.toString"),
        TestAction::run("Math.toString = 5;"),
        TestAction::assert_eq("f()", 5),
        TestAction::assert("g() === Object.prototype.hasOwnProperty"),
        TestAction::assert("g() === Object.prototype.hasOwnProperty"),
        TestAction::run("globalThis.hasOwnProperty = 6;"),
        TestAction::assert_eq("g()", 6),
    ]);
}

#[test]
fn lookup_that_changes_layout_is_not_cached() {
    run_test_actions([
        TestAction::run(
            r#"
                var o = { a: 1, get x() { delete this.x; return 'first'; }, b: 'b' };
                function f(q) { return q.x; }
            "#,
        ),
        TestAction::assert_eq("[f(o), f(o), f(o)].join()", js_string!("first,,")),
        TestAction::run(
            r#"
                var p = { a: 1, get x() { delete p.a; return 'got'; }, b: 'b' };
                var c = Object.create(p);
                function g(q) { return q.x; }
            "#,
        ),
        TestAction::assert_eq("[g(c), g(c), g(c)].join()", js_string!("got,got,got")),
    ]);
}

mod prototype_holder {
    use boa_parser::Source;

    use crate::{Context, value::internal::JsValue};

    /// Evaluates `source` in a fresh context; it must end in an expression that
    /// is `true`.
    fn check(source: &str) {
        let context = &mut Context::default();
        let result = context
            .internal_eval(Source::from_bytes(source))
            .expect("script should run");
        assert_eq!(
            result,
            JsValue::from(true),
            "script checks failed: {source}"
        );
    }

    /// Deleting a property of the prototype shifts the slots after it; a cached
    /// load must not read the old slot.
    #[test]
    fn prototype_load_after_holder_delete() {
        check(
            "var proto = { a: 1, b: 2 };
             var o = Object.create(proto);
             function f() { return o.b; }
             var before = [f(), f()];
             delete proto.a;
             before.join() === '2,2' && f() === 2 && f() === 2",
        );
    }

    /// Only the immediate prototype is ever a cached holder. Deleting the cached
    /// property there exposes the one further up; deleting further up leaves the
    /// cached holder alone.
    #[test]
    fn prototype_load_after_delete_further_up_the_chain() {
        check(
            "var top = { a: 'top-a', x: 'top-x', y: 'top-y' };
             var mid = Object.create(top);
             mid.m = 'mid-m';
             mid.x = 'mid-x';
             var o = Object.create(mid);
             function fx() { return o.x; }
             function fy() { return o.y; }
             var before = [fx(), fx(), fy(), fy()].join();
             delete top.a;
             var afterTop = [fx(), fx(), fy(), fy()].join();
             delete mid.m;
             delete mid.x;
             var afterMid = [fx(), fx(), fy()].join();
             before === 'mid-x,mid-x,top-y,top-y'
                 && afterTop === before
                 && afterMid === 'top-x,top-x,top-y'",
        );
    }

    /// Redefining a data property as an accessor turns its slot into a getter and
    /// setter pair, on a shared holder and on a unique one (`Math`).
    #[test]
    fn prototype_load_after_accessor_redefinition() {
        check(
            "var p = { a: 1, x: 2 };
             var o = Object.create(p);
             function f() { return o.x; }
             var before = [f(), f()].join();
             Object.defineProperty(p, 'x', { get() { return 'got'; } });
             var shared = before === '2,2' && f() === 'got' && f() === 'got';

             Math.y = 1;
             var u = Object.create(Math);
             function g() { return u.y; }
             var beforeU = [g(), g()].join();
             Object.defineProperty(Math, 'y', { get() { return 'got-u'; }, configurable: true });
             var unique = beforeU === '1,1' && g() === 'got-u' && g() === 'got-u';
             shared && unique",
        );
    }

    #[test]
    fn prototype_load_after_delete_and_readd() {
        check(
            "var p = { a: 1, x: 'old' };
             var o = Object.create(p);
             function f() { return o.x; }
             f(); f();
             delete p.x;
             var gone = f();
             p.x = 'new';
             var shared = gone === undefined && f() === 'new' && f() === 'new';

             Math.z = 'old';
             var u = Object.create(Math);
             function g() { return u.z; }
             g(); g();
             delete Math.z;
             var goneU = g();
             Math.z = 'new';
             shared && goneU === undefined && g() === 'new' && g() === 'new'",
        );
    }

    /// A cached store through a prototype setter depends on the holder's layout
    /// like a load does: deleting a property before the setter shifts its slot.
    #[test]
    fn prototype_setter_store_after_holder_delete() {
        check(
            "var log = [];
             var p = { a: 1, set x(v) { log.push('p' + v); } };
             var o = Object.create(p);
             function s(v) { o.x = v; }
             s(1); s(2);
             delete p.a;
             s(3);
             Object.defineProperty(p, 'x', { set(v) { log.push('q' + v); } });
             s(4);
             log.join() === 'p1,p2,p3,q4'",
        );
    }
}

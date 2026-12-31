use crate::{TestAction, error::JsNativeErrorKind, run_test_actions};
use indoc::indoc;

#[test]
fn ordinary_has_instance_nonobject_prototype() {
    run_test_actions([TestAction::assert_native_error(
        indoc! {r#"
            function C() {}
            C.prototype = 1
            String instanceof C
        "#},
        JsNativeErrorKind::Type,
        "function has non-object prototype in instanceof check",
    )]);
}

#[test]
fn object_properties_return_order() {
    run_test_actions([
        TestAction::run_harness(),
        TestAction::run(indoc! {r#"
                var o = {
                    p1: 'v1',
                    p2: 'v2',
                    p3: 'v3',
                };
                o.p4 = 'v4';
                o[2] = 'iv2';
                o[0] = 'iv0';
                o[1] = 'iv1';
                delete o.p1;
                delete o.p3;
                o.p1 = 'v1';
            "#}),
        TestAction::assert(r#"arrayEquals(Object.keys(o), [ "0", "1", "2", "p2", "p4", "p1" ])"#),
        TestAction::assert(
            r#"arrayEquals(Object.values(o), [ "iv0", "iv1", "iv2", "v2", "v4", "v1" ])"#,
        ),
    ]);
}

/// The collectors skip the finalize call for types whose `needs_finalize`
/// is false. Plain objects, arrays, functions and environments must stay
/// that way, or every dead one costs a call; a type with a real finalizer
/// must still report it.
#[test]
fn needs_finalize_only_with_a_custom_finalizer() {
    use super::jsobject::VTableObject;
    use crate::builtins::{Array, OrdinaryObject, function::OrdinaryFunction, map::MapIterator};
    use crate::environments::DeclarativeEnvironment;
    use crate::value::internal::JsValue;
    use boa_gc::Trace;

    assert!(!<JsValue as Trace>::needs_finalize());
    assert!(!<super::ObjectStorage as Trace>::needs_finalize());
    assert!(!<VTableObject<OrdinaryObject> as Trace>::needs_finalize());
    assert!(!<VTableObject<Array> as Trace>::needs_finalize());
    assert!(!<VTableObject<OrdinaryFunction> as Trace>::needs_finalize());
    assert!(!<DeclarativeEnvironment as Trace>::needs_finalize());
    assert!(<VTableObject<MapIterator> as Trace>::needs_finalize());
    // A by-value cycle (`JsError` -> its panic's `Box<JsError>` source)
    // must terminate.
    assert!(!<crate::error::internal::JsError as Trace>::needs_finalize());
}

/// The derive leaves a field that holds its own type out of
/// `needs_finalize`, so a recursive type's answer terminates.
#[test]
fn needs_finalize_terminates_on_a_recursive_type() {
    use boa_gc::{Finalize, Trace};

    #[derive(Trace, Finalize)]
    struct List {
        value: u32,
        next: Option<Box<List>>,
    }

    #[derive(Trace, Finalize)]
    struct Tree {
        children: Vec<Self>,
    }

    assert!(!<List as Trace>::needs_finalize());
    assert!(!<Tree as Trace>::needs_finalize());
}

fn constructor_builder_with_empty_accessor(is_static: bool) {
    use crate::JsValue;
    use crate::{
        Context, NativeFunction, js_string, object::ConstructorBuilder, property::Attribute,
    };

    let context = &mut Context::default();
    let mut builder = ConstructorBuilder::new(
        context,
        NativeFunction::from_fn_ptr(|_, _, _| Ok(JsValue::undefined())),
    );
    if is_static {
        builder.static_accessor(js_string!("k"), None, None, Attribute::CONFIGURABLE);
    } else {
        builder.accessor(js_string!("k"), None, None, Attribute::CONFIGURABLE);
    }
    drop(builder.build());
}

/// An accessor with neither getter nor setter panics, as documented,
/// instead of defining a data property.
#[test]
#[should_panic(expected = "an accessor needs a getter or a setter")]
fn constructor_builder_empty_accessor_panics() {
    constructor_builder_with_empty_accessor(false);
}

#[test]
#[should_panic(expected = "an accessor needs a getter or a setter")]
fn constructor_builder_empty_static_accessor_panics() {
    constructor_builder_with_empty_accessor(true);
}

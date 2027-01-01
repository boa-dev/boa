use crate::{TestAction, run_test_actions};
use boa_macros::js_str;
use indoc::indoc;

#[test]
fn class_field_initializer_name_static() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class C {
                static a = function() {};
                static ["b"] = function() {};
                static #c = function() {};
                static c = this.#c
            }
        "#}),
        TestAction::assert_eq("C.a.name", js_str!("a")),
        TestAction::assert_eq("C.b.name", js_str!("b")),
        TestAction::assert_eq("C.c.name", js_str!("#c")),
    ]);
}

#[test]
fn string_literal_constructor() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class A { 'constructor'(a, b) { this.x = a; } }
            class B extends A { "\x63onstructor"() { super(1); this.y = 2; } }
        "#}),
        TestAction::assert_eq("new A(3).x", 3),
        TestAction::assert_eq("A.length", 2),
        TestAction::assert("A.prototype.constructor === A"),
        TestAction::assert_eq("new B().x + new B().y", 3),
        // A static or a computed `constructor` is an ordinary method.
        TestAction::assert_eq(
            "(class { static 'constructor'() { return 4; } }).constructor()",
            4,
        ),
        TestAction::assert_eq(
            "new (class { ['constructor']() { return 5; } })().constructor()",
            5,
        ),
    ]);
}

#[test]
fn class_field_initializer_name() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class C {
                a = function() {};
                ["b"] = function() {};
                #c = function() {};
                c = this.#c
            }
            let c = new C();
        "#}),
        TestAction::assert_eq("c.a.name", js_str!("a")),
        TestAction::assert_eq("c.b.name", js_str!("b")),
        TestAction::assert_eq("c.c.name", js_str!("#c")),
    ]);
}

#[test]
fn computed_anonymous_class_name_object() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const symbol = Symbol("s");
            let coercions = 0;
            const key = { [Symbol.toPrimitive]() { coercions++; return "x"; } };
            let blockName;
            const object = {
                ["b"]: class { static { blockName = this.name; } },
                [symbol]: (class { static captured = this.name; }),
                [key]: class extends Object { static captured = this.name; },
                ["method"]: class { static name() { return "method"; } },
                ["named"]: class Explicit { static captured = this.name; },
            };
        "#}),
        TestAction::assert_eq("blockName", js_str!("b")),
        TestAction::assert_eq("object[symbol].captured", js_str!("[s]")),
        TestAction::assert_eq("object.x.captured", js_str!("x")),
        TestAction::assert_eq("coercions", 1),
        TestAction::assert_eq("object.method.name()", js_str!("method")),
        TestAction::assert_eq("object.named.captured", js_str!("Explicit")),
    ]);
}

#[test]
fn computed_anonymous_class_name_instance_field() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const symbol = Symbol("s");
            class C {
                ["y"] = class { static captured = this.name; };
                [symbol] = (class { static { this.captured = this.name; } });
                [42] = class { static captured = this.name; };
                ["renamed"] = class { static name = "replacement"; };
            }
            const first = new C();
            const second = new C();
        "#}),
        TestAction::assert_eq("first.y.captured", js_str!("y")),
        TestAction::assert_eq("second[symbol].captured", js_str!("[s]")),
        TestAction::assert_eq("first[42].captured", js_str!("42")),
        TestAction::assert_eq("first.renamed.name", js_str!("replacement")),
    ]);
}

#[test]
fn computed_anonymous_class_name_static_field() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const symbol = Symbol("s");
            let coercions = 0;
            const key = { [Symbol.toPrimitive]() { coercions++; return symbol; } };
            class C {
                static coercionsAtStart = coercions;
                static ["y"] = class { static captured = this.name; };
                static [key] = (class extends Object {
                    static { this.captured = `${this.name}:${coercions}`; }
                });
                static ["renamed"] = class { static name = "replacement"; };
            }
        "#}),
        TestAction::assert_eq("C.y.captured", js_str!("y")),
        TestAction::assert_eq("C[symbol].captured", js_str!("[s]:1")),
        TestAction::assert_eq("C.coercionsAtStart", 1),
        TestAction::assert_eq("coercions", 1),
        TestAction::assert_eq("C.renamed.name", js_str!("replacement")),
    ]);
}

#[test]
fn computed_static_field_keys_are_converted_in_source_order() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const events = [];
            const key = name => ({ toString() { events.push(name); return name; } });
            class C {
                static [key("a")] = events.push("a value");
                static [key("b")] = class { static { events.push("b value"); } };
                static [key("c")] = events.push("c value");
            }

            const fail = name => ({ toString() { throw name; } });
            let thrown;
            try {
                class D {
                    static [fail("first")] = 0;
                    static [fail("second")] = class {};
                }
            } catch (e) {
                thrown = e;
            }
        "#}),
        TestAction::assert_eq("events.join()", js_str!("a,b,c,a value,b value,c value")),
        TestAction::assert_eq("thrown", js_str!("first")),
    ]);
}

#[test]
fn class_superclass_from_regex_error() {
    run_test_actions([TestAction::assert_native_error(
        "class A extends /=/ {}",
        crate::JsNativeErrorKind::Type,
        "superclass must be a constructor",
    )]);
}

// https://github.com/boa-dev/boa/issues/3055
#[test]
fn class_can_access_super_from_static_initializer() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class a {
                static field = "super field";
            }

            class b extends a {
                static #field = super.field;
                static get field() {
                    return this.#field;
                }
            }

            class c extends a {
                static field = super.field;
            }

        "#}),
        TestAction::assert_eq("a.field", js_str!("super field")),
        TestAction::assert_eq("b.field", js_str!("super field")),
        TestAction::assert_eq("c.field", js_str!("super field")),
    ]);
}

// https://github.com/boa-dev/boa/issues/4400
#[test]
fn class_in_constructor() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class C {
                constructor() {
                    class D {}
                    this.v = D.name.toString()
                }
            }
            let c = new C()

        "#}),
        TestAction::assert_eq("c.v", js_str!("D")),
    ]);
}

// https://github.com/boa-dev/boa/issues/4555
#[test]
fn nested_class_in_class_expression_constructor() {
    run_test_actions([TestAction::run(
        "new (class { constructor() { class D {} } })();",
    )]);
}

// https://github.com/boa-dev/boa/issues/4555
#[test]
fn nested_class_in_static_block() {
    run_test_actions([TestAction::run("(class { static { class D {} } });")]);
}

#[test]
fn property_initializer_reference_escaped_variable() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            function run() {
                const x = "D";
                class C {
                    a = x;
                    static b = x;
                    #c = x;
                    static #d = x;

                    getC() { return this.#c }
                    static getD() { return C.#d }
                }
                return C
            }
            var Z = run();
            var z = new Z();
        "#}),
        TestAction::assert_eq("z.a", js_str!("D")),
        TestAction::assert_eq("Z.b", js_str!("D")),
        TestAction::assert_eq("z.getC()", js_str!("D")),
        TestAction::assert_eq("Z.getD()", js_str!("D")),
    ]);
}

#[test]
fn private_field_initializer_reference_non_escaped_variable() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            function outer() {
                let x = 1;
                class C {
                    #p = x;
                    m() { return this.#p; }
                }
                return new C().m();
            }
        "#}),
        TestAction::assert_eq("outer()", 1),
    ]);
}

// https://github.com/boa-dev/boa/issues/4605
#[test]
fn class_boolean_literal_method_names() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class A {
                true() { return 1; }
                false() { return 2; }
                null() { return 3; }
            }
            var a = new A();
        "#}),
        TestAction::assert_eq("a.true()", 1),
        TestAction::assert_eq("a.false()", 2),
        TestAction::assert_eq("a.null()", 3),
    ]);
}

// https://github.com/boa-dev/boa/issues/4605
#[test]
fn class_boolean_literal_static_method_names() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class B {
                static true() { return 10; }
                static false() { return 20; }
            }
        "#}),
        TestAction::assert_eq("B.true()", 10),
        TestAction::assert_eq("B.false()", 20),
    ]);
}

// https://github.com/boa-dev/boa/issues/4605
#[test]
fn class_boolean_literal_getter_setter_names() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class C {
                get true() { return this._true; }
                set true(v) { this._true = v; }
                get false() { return this._false; }
                set false(v) { this._false = v; }
            }
            var c = new C();
            c.true = 42;
            c.false = 84;
        "#}),
        TestAction::assert_eq("c.true", 42),
        TestAction::assert_eq("c.false", 84),
    ]);
}

// https://github.com/boa-dev/boa/issues/5739
#[test]
fn computed_method_key_functions_resolve_bindings() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            const g = "a";
            class C {
                [(() => g)()]() { return 1; }
                get [((o) => o)("b")]() { return 2; }
                static [(() => { const l = g + "s"; return () => l; })()()]() { return 3; }
            }
            const E = class { [((o) => o + "")("c")]() { return 4; } };
            function f(p) { return class { [(() => p)()]() { return 5; } }; }
        "#}),
        TestAction::assert_eq("new C().a() + new C().b + C.as()", 6),
        TestAction::assert_eq("new E().c()", 4),
        TestAction::assert_eq("new (f('d'))().d()", 5),
    ]);
}

#[test]
fn derived_constructor_primitive_return_after_this_access() {
    const NOT_OBJECT: &str = "derived constructor can only return an Object or undefined";
    run_test_actions([
        TestAction::run(indoc! {r#"
            class A { constructor() { this.a = 1; } }
            class PrimitiveAfterThis extends A {
                constructor() { super(); this.b = 2; return 5; }
            }
            class PrimitiveThroughFinally extends A {
                constructor() {
                    super();
                    try {
                        return "x";
                    } finally {
                        this.b = 2;
                    }
                }
            }
            class UndefinedAfterThis extends A {
                constructor() { super(); this.b = 2; return undefined; }
            }
        "#}),
        TestAction::assert_native_error(
            "new PrimitiveAfterThis()",
            crate::JsNativeErrorKind::Type,
            NOT_OBJECT,
        ),
        TestAction::assert_native_error(
            "new PrimitiveThroughFinally()",
            crate::JsNativeErrorKind::Type,
            NOT_OBJECT,
        ),
        TestAction::assert_eq("new UndefinedAfterThis().b", 2),
    ]);
}

#[test]
fn super_in_class_fields_and_private_accessors() {
    run_test_actions([
        TestAction::run(indoc! {r#"
            class A { m() { return "proto"; } static m() { return "static"; } }
            A.prototype.x = "proto";
            A.x = "static";
            class C extends A {
                a = super.x;
                #b = super.x;
                get #g() { return super.m(); }
                set #s(v) { this.r = super.m(); }
                static get #sg() { return super.m(); }
                m() { return "own"; }
                t() { this.#s = 1; return [this.a, this.#b, this.#g, this.r, C.#sg].join(); }
            }
        "#}),
        TestAction::assert_eq("new C().t()", js_str!("proto,proto,proto,proto,static")),
    ]);
}

#[test]
fn static_field_throws_if_property_cannot_be_defined() {
    const CANNOT_DEFINE: &str = "failed to define own property";
    let non_configurable = |field: &str| {
        TestAction::assert_native_error(
            format!(
                "(class {{
                    static {{
                        Object.defineProperty(this, 'x', {{ value: 1, configurable: false }});
                    }}
                    {field}
                }})"
            ),
            crate::JsNativeErrorKind::Type,
            CANNOT_DEFINE,
        )
    };

    run_test_actions([
        non_configurable("static x = 2;"),
        non_configurable("static x;"),
        non_configurable("static x = () => {};"),
        non_configurable("static ['x'] = 2;"),
        TestAction::assert_native_error(
            "(class { static { Object.freeze(this); } static x = 2; })",
            crate::JsNativeErrorKind::Type,
            CANNOT_DEFINE,
        ),
        // Defining a field again is allowed while the property is configurable.
        TestAction::assert_eq("(class { static x = 1; static x = 2; }).x", 2),
    ]);
}

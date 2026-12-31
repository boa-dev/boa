use crate::{
    Parser, Source,
    parser::tests::{check_invalid_script, check_script_parser},
};
use boa_ast::{
    Declaration, Expression, Span, Statement, StatementList, StatementListItem,
    declaration::{LexicalDeclaration, Variable, VariableList},
    expression::{
        Call, Identifier, NewTarget,
        access::{PropertyAccess, SimplePropertyAccess},
        literal::Literal,
    },
    function::{
        ClassDeclaration, ClassElement, ClassElementName, ClassFieldDefinition,
        ClassMethodDefinition, FormalParameterList, FunctionBody, FunctionExpression, PrivateName,
    },
    property::MethodDefinitionKind,
};
use boa_interner::Interner;
use boa_macros::utf16;
use indoc::indoc;

#[test]
fn check_async_ordinary_method() {
    let interner = &mut Interner::default();

    let elements = vec![ClassElement::MethodDefinition(ClassMethodDefinition::new(
        ClassElementName::PropertyName(
            Identifier::new(
                interner.get_or_intern_static("async", utf16!("async")),
                Span::new((2, 5), (2, 10)),
            )
            .into(),
        ),
        FormalParameterList::default(),
        FunctionBody::new(StatementList::default(), Span::new((2, 13), (2, 16))),
        MethodDefinitionKind::Ordinary,
        false,
        boa_ast::LinearPosition::default(),
    ))];

    check_script_parser(
        indoc! {r#"
            class A {
                async() { }
            }
        "#},
        [Declaration::ClassDeclaration(
            ClassDeclaration::new(
                Identifier::new(
                    interner.get_or_intern_static("A", utf16!("A")),
                    Span::new((1, 7), (1, 8)),
                ),
                None,
                None,
                elements.into(),
            )
            .into(),
        )
        .into()],
        interner,
    );
}

#[test]
fn reject_class_setter_rest_parameters() {
    check_invalid_script("class A { set value(...args) {} }");
    check_invalid_script("class A { static set value(...args) {} }");
    check_invalid_script("class A { set #value(...args) {} }");
}

#[test]
fn reject_class_setter_invalid_parameter_count() {
    check_invalid_script("class A { set value() {} }");
    check_invalid_script("class A { static set value() {} }");
    check_invalid_script("class A { set #value() {} }");
    check_invalid_script("class A { set value(a, b) {} }");
    check_invalid_script("class A { static set value(a, b) {} }");
    check_invalid_script("class A { set #value(a, b) {} }");
}

#[test]
fn check_class_setter_single_parameter_forms() {
    for source in [
        "class A { set value(a) {} }",
        "class A { static set value(a = 1) {} }",
        "class A { set #value(a) {} }",
    ] {
        assert!(
            Parser::new(Source::from_bytes(source))
                .parse_script(
                    &boa_ast::scope::Scope::new_global(),
                    &mut Interner::default(),
                )
                .is_ok(),
            "expected script to parse successfully: {source}"
        );
    }
}

#[test]
fn check_private_class_getters_without_parameters() {
    let interner = &mut Interner::default();

    let value = interner.get_or_intern_static("value", utf16!("value"));
    let elements = vec![ClassElement::MethodDefinition(ClassMethodDefinition::new(
        ClassElementName::PrivateName(PrivateName::new(value, Span::new((1, 21), (1, 27)))),
        FormalParameterList::default(),
        FunctionBody::new(StatementList::default(), Span::new((1, 30), (1, 32))),
        MethodDefinitionKind::Get,
        false,
        boa_ast::LinearPosition::default(),
    ))];

    check_script_parser(
        "class Example { get #value() {} }",
        [Declaration::ClassDeclaration(
            ClassDeclaration::new(
                Identifier::new(
                    interner.get_or_intern_static("Example", utf16!("Example")),
                    Span::new((1, 7), (1, 14)),
                ),
                None,
                None,
                elements.into(),
            )
            .into(),
        )
        .into()],
        interner,
    );

    let value = interner.get_or_intern_static("value", utf16!("value"));
    let elements = vec![ClassElement::MethodDefinition(ClassMethodDefinition::new(
        ClassElementName::PrivateName(PrivateName::new(value, Span::new((1, 28), (1, 34)))),
        FormalParameterList::default(),
        FunctionBody::new(StatementList::default(), Span::new((1, 37), (1, 39))),
        MethodDefinitionKind::Get,
        true,
        boa_ast::LinearPosition::default(),
    ))];

    check_script_parser(
        "class Example { static get #value() {} }",
        [Declaration::ClassDeclaration(
            ClassDeclaration::new(
                Identifier::new(
                    interner.get_or_intern_static("Example", utf16!("Example")),
                    Span::new((1, 7), (1, 14)),
                ),
                None,
                None,
                elements.into(),
            )
            .into(),
        )
        .into()],
        interner,
    );
}

#[test]
fn reject_private_class_getter_parameters() {
    for source in [
        "class Example { get #value(argument) {} }",
        "class Example { get #value(argument = 1) {} }",
        "class Example { get #value({ argument }) {} }",
        "class Example { get #value(...arguments) {} }",
        "class Example { get #value(,) {} }",
        "class Example { static get #value(argument) {} }",
        "class Example { static get #value(...arguments) {} }",
    ] {
        check_invalid_script(source);
    }
}

#[test]
fn check_async_field_initialization() {
    let interner = &mut Interner::default();

    let elements = vec![ClassElement::FieldDefinition(ClassFieldDefinition::new(
        Identifier::new(
            interner.get_or_intern_static("async", utf16!("async")),
            Span::new((2, 5), (2, 10)),
        )
        .into(),
        Some(Literal::new(1, Span::new((3, 7), (3, 8))).into()),
    ))];

    check_script_parser(
        indoc! {"
            class A {
                async
                = 1
            }
        "},
        [
            Declaration::ClassDeclaration(Box::new(ClassDeclaration::new(
                Identifier::new(
                    interner.get_or_intern_static("A", utf16!("A")),
                    Span::new((1, 7), (1, 8)),
                ),
                None,
                None,
                elements.into(),
            )))
            .into(),
        ],
        interner,
    );
}

#[test]
fn check_async_field() {
    let interner = &mut Interner::default();

    let elements = vec![ClassElement::FieldDefinition(ClassFieldDefinition::new(
        Identifier::new(
            interner.get_or_intern_static("async", utf16!("async")),
            Span::new((2, 5), (2, 10)),
        )
        .into(),
        None,
    ))];

    check_script_parser(
        indoc! {r#"
            class A {
                async
            }
        "#},
        [
            Declaration::ClassDeclaration(Box::new(ClassDeclaration::new(
                Identifier::new(
                    interner.get_or_intern_static("A", utf16!("A")),
                    Span::new((1, 7), (1, 8)),
                ),
                None,
                None,
                elements.into(),
            )))
            .into(),
        ],
        interner,
    );
}

#[test]
fn check_new_target_with_property_access() {
    let interner = &mut Interner::default();

    let new_target = Expression::PropertyAccess(
        SimplePropertyAccess::new(
            NewTarget::new(Span::new((3, 21), (3, 31))).into(),
            Identifier::new(
                interner.get_or_intern_static("name", utf16!("name")),
                Span::new((3, 32), (3, 36)),
            ),
        )
        .into(),
    );

    let console = Call::new(
        PropertyAccess::Simple(SimplePropertyAccess::new(
            Identifier::new(
                interner.get_or_intern_static("console", utf16!("console")),
                Span::new((3, 9), (3, 16)),
            )
            .into(),
            Identifier::new(
                interner.get_or_intern_static("log", utf16!("log")),
                Span::new((3, 17), (3, 20)),
            ),
        ))
        .into(),
        [new_target].into(),
        Span::new((3, 20), (3, 37)),
    )
    .into();

    let constructor = FunctionExpression::new(
        Some(Identifier::new(
            interner.get_or_intern_static("A", utf16!("A")),
            Span::new((1, 7), (1, 8)),
        )),
        FormalParameterList::default(),
        FunctionBody::new(
            StatementList::new(
                [Statement::Expression(console).into()],
                boa_ast::LinearPosition::new(0),
                false,
            ),
            Span::new((2, 19), (4, 6)),
        ),
        None,
        false,
        Span::new((2, 5), (4, 6)),
    );

    let class = ClassDeclaration::new(
        Identifier::new(interner.get("A").unwrap(), Span::new((1, 7), (1, 8))),
        None,
        Some(constructor),
        Box::default(),
    );

    let instantiation = Expression::New(
        Call::new(
            Identifier::new(interner.get("A").unwrap(), Span::new((6, 15), (6, 16))).into(),
            Box::default(),
            Span::new((6, 11), (6, 18)),
        )
        .into(),
    );

    let const_decl = LexicalDeclaration::Const(
        VariableList::new(
            [Variable::from_identifier(
                Identifier::new(
                    interner.get_or_intern_static("a", utf16!("a")),
                    Span::new((6, 7), (6, 8)),
                ),
                Some(instantiation),
            )]
            .into(),
        )
        .unwrap(),
    );

    let script = [
        StatementListItem::Declaration(Declaration::ClassDeclaration(class.into()).into()),
        StatementListItem::Declaration(Declaration::Lexical(const_decl).into()),
    ];

    check_script_parser(
        indoc! {r#"
            class A {
                constructor() {
                    console.log(new.target.name);
                }
            }
            const a = new A();
        "#},
        script,
        interner,
    );
}

#[test]
fn check_non_reserved_keyword_as_identifier() {
    let interner = &mut Interner::default();

    check_script_parser(
        indoc! {r#"
            class of {}
        "#},
        [Declaration::ClassDeclaration(
            ClassDeclaration::new(
                Identifier::new(
                    interner.get_or_intern_static("of", utf16!("of")),
                    Span::new((1, 7), (1, 9)),
                ),
                None,
                None,
                vec![].into(),
            )
            .into(),
        )
        .into()],
        interner,
    );
}

#[test]
fn string_literal_constructor_early_errors() {
    for source in [
        "class A { 'constructor'() {} 'constructor'() {} }",
        "class A { constructor() {} 'constructor'() {} }",
        "class A { 'constructor'() { super(); } }",
        "class A { get 'constructor'() {} }",
        "class A { set 'constructor'(v) {} }",
        "class A { *'constructor'() {} }",
        "class A { async 'constructor'() {} }",
        "class A { async *'constructor'() {} }",
        "class A { 'constructor' = 1 }",
        "class A { 'constructor'; }",
    ] {
        check_invalid_script(source);
    }
}

#[test]
fn reject_yield_in_field_initializer() {
    for field in [
        "a = yield",
        "a = yield 1",
        "static a = yield 1",
        "#a = yield 1",
        "static #a = yield 1",
        "a = () => yield 1",
    ] {
        check_invalid_script(&format!("function* g() {{ class A {{ {field}; }} }}"));
    }
}

#[test]
fn reject_await_in_field_initializer() {
    for field in [
        "a = await 1",
        "static a = await 1",
        "#a = await 1",
        "static #a = await 1",
        "a = () => await 1",
    ] {
        check_invalid_script(&format!("async function f() {{ class A {{ {field}; }} }}"));

        let module = format!("class A {{ {field}; }}");
        assert!(
            Parser::new(Source::from_bytes(&module))
                .parse_module(
                    &boa_ast::scope::Scope::new_global(),
                    &mut Interner::default(),
                )
                .is_err(),
            "expected module to be rejected: {module}"
        );
    }
}

#[test]
fn check_yield_and_await_around_field_initializer() {
    for source in [
        // Computed names use the parameters of the outer function.
        "function* g() { class A { [yield 1] = 2; static [yield 1] = 2; } }",
        "async function f() { class A { [await 1] = 2; static [await 1] = 2; } }",
        // Functions inside of an initializer have their own parameters.
        "class A { a = function* () { yield 1; }; #b = async () => await 1; }",
        // The parameters of the outer function are used again after the class.
        "function* g() { class A { a = 1; #b = 2; } yield 1; }",
        "async function f() { class A { a = 1; #b = 2; } await 1; }",
    ] {
        assert!(
            Parser::new(Source::from_bytes(source))
                .parse_script(
                    &boa_ast::scope::Scope::new_global(),
                    &mut Interner::default(),
                )
                .is_ok(),
            "expected script to parse successfully: {source}"
        );
    }
}

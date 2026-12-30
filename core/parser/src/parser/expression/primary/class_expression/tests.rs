use crate::parser::tests::{check_invalid_script, check_script_parser};
use boa_ast::{
    Expression, Span, Statement,
    expression::{Identifier, Parenthesized},
    function::ClassExpression,
};
use boa_interner::{Interner, Sym};
use boa_macros::utf16;

/// Checks that `js`, a one line script of the form `(class ... {});`, is parsed as an empty
/// class expression with the given name and super class.
#[track_caller]
fn check_class_expression(
    js: &str,
    name: Option<Identifier>,
    super_ref: Option<Expression>,
    interner: &mut Interner,
) {
    let len = u32::try_from(js.len()).expect("script should be short");
    let class = ClassExpression::new(
        name,
        super_ref,
        None,
        Box::default(),
        name.is_some(),
        Span::new((1, 2), (1, len - 1)),
    );

    check_script_parser(
        js,
        [Statement::Expression(
            Parenthesized::new(class.into(), Span::new((1, 1), (1, len))).into(),
        )
        .into()],
        interner,
    );
}

#[test]
fn check_non_reserved_keyword_as_name() {
    let interner = &mut Interner::default();

    let of = Identifier::new(Sym::OF, Span::new((1, 8), (1, 10)));
    check_class_expression("(class of {});", Some(of), None, interner);

    let r#async = Identifier::new(Sym::ASYNC, Span::new((1, 8), (1, 13)));
    check_class_expression("(class async {});", Some(r#async), None, interner);
}

#[test]
fn check_non_reserved_keyword_as_name_with_heritage() {
    let interner = &mut Interner::default();

    let name = Identifier::new(Sym::OF, Span::new((1, 8), (1, 10)));
    let super_ref = Identifier::new(
        interner.get_or_intern_static("A", utf16!("A")),
        Span::new((1, 19), (1, 20)),
    );
    check_class_expression(
        "(class of extends A {});",
        Some(name),
        Some(super_ref.into()),
        interner,
    );
}

#[test]
fn check_anonymous_with_heritage() {
    let interner = &mut Interner::default();

    let super_ref = Identifier::new(
        interner.get_or_intern_static("A", utf16!("A")),
        Span::new((1, 16), (1, 17)),
    );
    check_class_expression(
        "(class extends A {});",
        None,
        Some(super_ref.into()),
        interner,
    );
}

#[test]
fn check_reserved_word_as_name() {
    check_invalid_script("(class if {});");
    // Class code is always strict, so strict mode reserved words are not allowed either.
    check_invalid_script("(class let {});");
    check_invalid_script("(class static {});");
}

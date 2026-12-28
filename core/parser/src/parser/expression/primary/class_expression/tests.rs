use crate::{Parser, Source};
use boa_ast::{Expression, Statement, StatementListItem, expression::Identifier, scope::Scope};
use boa_interner::{Interner, Sym};

fn class_expression_names(src: &str) -> Vec<Option<Sym>> {
    let mut interner = Interner::default();
    let script = Parser::new(Source::from_bytes(src))
        .parse_script(&Scope::new_global(), &mut interner)
        .unwrap_or_else(|err| panic!("failed to parse `{src}`: {err}"));

    script
        .statements()
        .statements()
        .iter()
        .map(|item| {
            let StatementListItem::Statement(statement) = item else {
                panic!("expected statement, got {item:?}");
            };
            let Statement::Expression(expression) = statement.as_ref() else {
                panic!("expected expression statement, got {statement:?}");
            };
            let Expression::Parenthesized(parenthesized) = expression else {
                panic!("expected parenthesized expression, got {expression:?}");
            };
            let Expression::ClassExpression(class) = parenthesized.expression() else {
                panic!(
                    "expected class expression, got {:?}",
                    parenthesized.expression()
                );
            };
            class.name().map(Identifier::sym)
        })
        .collect()
}

#[test]
fn check_contextual_keywords_as_class_expression_name() {
    assert_eq!(
        class_expression_names("(class of {}); (class async {});"),
        vec![Some(Sym::OF), Some(Sym::ASYNC)]
    );
}

#[test]
fn check_named_class_expression_with_heritage() {
    assert_eq!(
        class_expression_names("(class of extends Object {});"),
        vec![Some(Sym::OF)]
    );
}

#[test]
fn check_anonymous_class_expression_with_heritage() {
    assert_eq!(
        class_expression_names("(class extends Object {});"),
        vec![None]
    );
}

#[test]
fn check_reserved_keyword_as_class_expression_name() {
    assert!(
        Parser::new(Source::from_bytes("(class if {});"))
            .parse_script(&Scope::new_global(), &mut Interner::default())
            .is_err()
    );
}

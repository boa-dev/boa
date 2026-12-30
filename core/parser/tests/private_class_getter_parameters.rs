//! Regression test for private class getter parameter validation.

use boa_ast::scope::Scope;
use boa_interner::Interner;
use boa_parser::{Parser, Source};

fn parses(source: &str) -> bool {
    Parser::new(Source::from_bytes(source))
        .parse_script(&Scope::new_global(), &mut Interner::default())
        .is_ok()
}

#[test]
fn private_class_getters_require_an_empty_parameter_list() {
    for source in [
        "class Example { get #value() {} }",
        "class Example { static get #value() {} }",
        "class Example { get #value(\n) {} }",
        "class Example { get #value() {} method(argument) {} }",
    ] {
        assert!(parses(source), "expected valid JavaScript: {source}");
    }

    for source in [
        "class Example { get #value(argument) {} }",
        "class Example { get #value(argument = 1) {} }",
        "class Example { get #value({ argument }) {} }",
        "class Example { get #value(...arguments) {} }",
        "class Example { get #value(,) {} }",
        "class Example { static get #value(argument) {} }",
        "class Example { static get #value(...arguments) {} }",
    ] {
        assert!(!parses(source), "expected invalid JavaScript: {source}");
    }
}

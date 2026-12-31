#![allow(missing_docs)]
#![allow(rustdoc::missing_crate_level_docs)]

#[test]
fn compile_bytecode() {
    use boa_engine::{Context, Script, Source};
    use insta::glob;

    glob!("../scripts/", "**/*.js", |path| {
        let context = &mut Context::default();
        let source = Source::from_filepath(path).expect("Could not load source");
        let script = Script::parse(source, None, context).unwrap();
        let output = script.with_codeblock(context, ToString::to_string).unwrap();
        insta::assert_snapshot!(output);
    });
}

#![allow(unused_crate_dependencies, missing_docs)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future;
use std::rc::Rc;

use boa_engine::builtins::promise::PromiseState;
use boa_engine::module::{ModuleLoader, ModuleRequest, Referrer};
use boa_engine::{Context, JsResult, JsString, JsValue, Module, Source, js_string};
use serde_json::{Value, json};

/// Module loader that serves a fixed set of modules and records the requests it gets.
#[derive(Default)]
struct TestModuleLoader {
    modules: RefCell<BTreeMap<String, Module>>,
    requests: RefCell<Vec<ModuleRequest>>,
}

impl TestModuleLoader {
    /// Gets the module registered for `specifier`.
    fn get(&self, specifier: &str) -> Module {
        self.modules.borrow()[specifier].clone()
    }

    /// Gets the only request the loader has received.
    fn single_request(&self) -> ModuleRequest {
        let requests = self.requests.borrow();
        assert_eq!(requests.len(), 1);
        requests[0].clone()
    }
}

impl ModuleLoader for TestModuleLoader {
    fn load_imported_module(
        self: Rc<Self>,
        _referrer: Referrer,
        request: ModuleRequest,
        _context: &RefCell<&mut Context>,
    ) -> impl Future<Output = JsResult<Module>> {
        let specifier = request.specifier().to_std_string_escaped();
        let module = self
            .modules
            .borrow()
            .get(&specifier)
            .cloned()
            .unwrap_or_else(|| panic!("`{specifier}` is not in the module graph"));
        self.requests.borrow_mut().push(request);

        future::ready(Ok(module))
    }
}

/// Creates a context that can import the modules of `graph`, a JSON object with one module
/// per specifier.
///
/// A string is the source of a JavaScript module, any other value is the content of a JSON
/// module.
fn module_graph(graph: &Value) -> (Context, Rc<TestModuleLoader>) {
    let loader = Rc::new(TestModuleLoader::default());
    let mut context = Context::builder()
        .module_loader(loader.clone())
        .build()
        .unwrap();

    for (specifier, module) in graph.as_object().unwrap() {
        let module = match module {
            Value::String(source) => Module::parse(Source::from_bytes(source), None, &mut context),
            json => Module::parse_json(JsString::from(json.to_string()), &mut context),
        }
        .unwrap();
        loader
            .modules
            .borrow_mut()
            .insert(specifier.clone(), module);
    }

    (context, loader)
}

#[test]
fn test_json_module_from_str() {
    let graph = json!({
        "main": "
            import basic_json from 'basic';
            export let json = basic_json;
        ",
        "basic": { "key": "value", "other": 123 },
    });
    let (mut context, loader) = module_graph(&graph);

    let module = loader.get("main");
    let promise = module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    match promise.state() {
        PromiseState::Pending => {}
        PromiseState::Fulfilled(v) => {
            assert!(v.is_undefined());
        }
        PromiseState::Rejected(e) => {
            panic!("Unexpected error: {:?}", e.to_string(&mut context).unwrap());
        }
    }

    let json = module
        .namespace(&mut context)
        .get(js_string!("json"), &mut context)
        .unwrap();

    assert_eq!(json.to_json(&mut context).unwrap().unwrap(), graph["basic"]);
}

#[test]
fn test_json_module_dynamic_import() {
    let graph = json!({
        "main": "export let p = import('basic', { with: { type: 'json' } });",
        "basic": { "key": "value", "other": 123 },
    });
    let (mut context, loader) = module_graph(&graph);

    let module = loader.get("main");
    let promise = module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    match promise.state() {
        PromiseState::Fulfilled(_) => {}
        _ => panic!("Module evaluation failed"),
    }

    // Verify attributes were passed correctly
    assert_eq!(
        loader.single_request().get_attribute("type"),
        Some(&js_string!("json"))
    );

    // Get the exported promise 'p'
    let p = module
        .namespace(&mut context)
        .get(js_string!("p"), &mut context)
        .unwrap();

    let p_obj = p.as_promise().unwrap();
    context.run_jobs().unwrap();

    match p_obj.state() {
        PromiseState::Fulfilled(module_ns) => {
            let default_export = module_ns
                .as_object()
                .unwrap()
                .get(js_string!("default"), &mut context)
                .unwrap();

            assert_eq!(
                default_export.to_json(&mut context).unwrap().unwrap(),
                graph["basic"]
            );
        }
        PromiseState::Rejected(e) => {
            panic!(
                "Dynamic import failed: {:?}",
                e.to_string(&mut context).unwrap()
            );
        }
        PromiseState::Pending => panic!("Dynamic import is still pending"),
    }
}

#[test]
fn test_json_module_static_import_with_attributes() {
    let graph = json!({
        "main": "
            import json from 'basic' with { type: 'json' };
            export let value = json;
        ",
        "basic": { "static": "import" },
    });
    let (mut context, loader) = module_graph(&graph);

    let module = loader.get("main");
    let promise = module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    assert_eq!(
        promise.state(),
        PromiseState::Fulfilled(JsValue::undefined())
    );
    assert_eq!(
        loader.single_request().get_attribute("type"),
        Some(&js_string!("json"))
    );

    let value = module
        .namespace(&mut context)
        .get(js_string!("value"), &mut context)
        .unwrap();

    assert_eq!(
        value.to_json(&mut context).unwrap().unwrap(),
        graph["basic"]
    );
}

#[test]
fn test_json_module_reexport_with_attributes() {
    let graph = json!({
        "main": "export { default as json } from 'basic' with { type: 'json' };",
        "basic": { "re": "export" },
    });
    let (mut context, loader) = module_graph(&graph);

    let module = loader.get("main");
    let promise = module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    assert_eq!(
        promise.state(),
        PromiseState::Fulfilled(JsValue::undefined())
    );
    assert_eq!(
        loader.single_request().get_attribute("type"),
        Some(&js_string!("json"))
    );

    let json = module
        .namespace(&mut context)
        .get(js_string!("json"), &mut context)
        .unwrap();

    assert_eq!(json.to_json(&mut context).unwrap().unwrap(), graph["basic"]);
}

#[test]
fn test_dynamic_import_invalid_options() {
    // `basic` is not in the graph, so the loader panics if the import gets that far.
    let graph = json!({
        "main": "export let p = import('basic', 'invalid-option-string');",
    });
    let (mut context, loader) = module_graph(&graph);

    let module = loader.get("main");
    let promise = module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    match promise.state() {
        PromiseState::Fulfilled(_) => {}
        _ => panic!("Module evaluation failed"),
    }

    // Get the exported promise 'p'
    let p = module
        .namespace(&mut context)
        .get(js_string!("p"), &mut context)
        .unwrap();

    let p_obj = p.as_promise().unwrap();
    context.run_jobs().unwrap();

    match p_obj.state() {
        PromiseState::Rejected(e) => {
            let error = e.as_object().unwrap();
            let name = error.get(js_string!("name"), &mut context).unwrap();
            assert_eq!(name.as_string().unwrap(), js_string!("TypeError"));
        }
        state => panic!("Dynamic import should be rejected with TypeError, got {state:?}"),
    }
}

#[test]
fn test_dynamic_import_non_string_attribute_value() {
    // `basic` is not in the graph, so the loader panics if the import gets that far.
    let graph = json!({
        "main": "export let p = import('basic', { with: { type: 123 } });",
    });
    let (mut context, loader) = module_graph(&graph);

    let module = loader.get("main");
    let promise = module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    match promise.state() {
        PromiseState::Fulfilled(_) => {}
        _ => panic!("Module evaluation failed"),
    }

    let p = module
        .namespace(&mut context)
        .get(js_string!("p"), &mut context)
        .unwrap();

    let p_obj = p.as_promise().unwrap();
    context.run_jobs().unwrap();

    match p_obj.state() {
        PromiseState::Rejected(e) => {
            let error = e.as_object().unwrap();
            let name = error.get(js_string!("name"), &mut context).unwrap();
            assert_eq!(name.as_string().unwrap(), js_string!("TypeError"));
            let message = error.get(js_string!("message"), &mut context).unwrap();
            assert_eq!(
                message.as_string().unwrap(),
                js_string!("import attribute value must be a string")
            );
        }
        state => panic!("Dynamic import should be rejected with TypeError, got {state:?}"),
    }
}

#[test]
fn test_dynamic_import_symbol_key() {
    let graph = json!({
        "main": "
            let sym = Symbol('type');
            export let p = import('basic', { with: { [sym]: 'json' } });
        ",
        "basic": { "ignore": "symbol" },
    });
    let (mut context, loader) = module_graph(&graph);

    let module = loader.get("main");
    let promise = module.load_link_evaluate(&mut context);
    context.run_jobs().unwrap();

    match promise.state() {
        PromiseState::Fulfilled(_) => {}
        _ => panic!("Module evaluation failed"),
    }

    // Verify attributes were passed correctly (symbol key should be ignored)
    assert!(loader.single_request().get_attribute("type").is_none());

    let p = module
        .namespace(&mut context)
        .get(js_string!("p"), &mut context)
        .unwrap();

    let p_obj = p.as_promise().unwrap();
    context.run_jobs().unwrap();

    match p_obj.state() {
        PromiseState::Fulfilled(module_ns) => {
            let default_export = module_ns
                .as_object()
                .unwrap()
                .get(js_string!("default"), &mut context)
                .unwrap();

            assert_eq!(
                default_export.to_json(&mut context).unwrap().unwrap(),
                graph["basic"]
            );
        }
        PromiseState::Rejected(e) => {
            panic!(
                "Dynamic import failed: {:?}",
                e.to_string(&mut context).unwrap()
            );
        }
        PromiseState::Pending => panic!("Dynamic import is still pending"),
    }
}

#[test]
fn test_failed_link_in_import_cycle() {
    // In both graphs `a` cannot be linked, and the other modules are in a cycle with it.
    let graphs = [
        json!({
            "a": "import { missing } from 'b';",
            "b": "import 'a';",
        }),
        json!({
            "a": "import 'b'; import { missing } from 'c';",
            "b": "import 'c';",
            "c": "import 'a'; export let value = 1;",
        }),
    ];

    for graph in graphs {
        let (mut context, loader) = module_graph(&graph);
        let modules: Vec<_> = loader.modules.borrow().values().cloned().collect();

        // No module of the cycle can be linked, no matter which one is imported or how often.
        for module in modules.iter().chain(&modules) {
            let promise = module.load_link_evaluate(&mut context);
            context.run_jobs().unwrap();

            match promise.state() {
                PromiseState::Rejected(e) => {
                    let error = e.as_object().unwrap();
                    let name = error.get(js_string!("name"), &mut context).unwrap();
                    assert_eq!(name.as_string().unwrap(), js_string!("SyntaxError"));
                }
                state => panic!("Linking should fail with a SyntaxError, got {state:?}"),
            }
        }
    }
}

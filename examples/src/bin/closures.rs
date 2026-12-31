// This example goes into the details on how to pass closures as functions inside Rust and call them
// from Javascript.

use std::cell::{Cell, RefCell};

use boa_engine::{
    Context, JsError, JsNativeError, JsString, JsValue, Source, Traced, js_string,
    native_function::NativeFunction,
    object::{FunctionObjectBuilder, JsObject, builtins::JsArray},
    property::{Attribute, PropertyDescriptor},
};
use boa_gc::{Finalize, Trace};

fn main() -> Result<(), JsError> {
    // We create a new `Context` to create a new Javascript executor.
    let mut context = Context::default();

    // We make some operations in Rust that return a `Copy` value that we want to pass to a Javascript
    // function.
    let variable = 128 + 64 + 32 + 16 + 8 + 4 + 2 + 1;

    // We register a global closure function that has the name 'closure' with length 0.
    context
        .register_global_callable(
            JsString::from("closure"),
            0,
            NativeFunction::from_copy_closure(&context, move |_, _, _| {
                println!("Called `closure`");
                // `variable` is captured from the main function.
                println!("variable = {variable}");
                println!();

                // We return the moved variable as a `JsValue`.
                Ok(JsValue::new(variable))
            }),
        )
        .unwrap();

    assert_eq!(context.eval(Source::from_bytes("closure()"))?, 255.into());

    // We have created a closure with moved variables and executed that closure
    // inside Javascript!

    // This struct is passed to a closure as a capture. A capture is traced by the closure that
    // holds it, so it holds the object through a `Traced` handle rather than a rooted one.
    #[derive(Debug, Clone, Trace, Finalize)]
    struct BigStruct {
        // A `JsString` holds no GC pointer, so a plain `RefCell` can make it mutable.
        #[unsafe_ignore_trace]
        greeting: RefCell<JsString>,
        object: Traced<JsObject>,
    }

    // We create a new `JsObject` with some data
    let object = JsObject::with_object_proto(&context);
    object.define_property_or_throw(
        js_string!("name"),
        PropertyDescriptor::builder()
            .value(js_string!("Boa dev"))
            .writable(false)
            .enumerable(false)
            .configurable(false),
        &mut context,
    )?;

    // Now, we execute some operations that return a `Clone` type
    let clone_variable = BigStruct {
        greeting: RefCell::new(JsString::from("Hello!")),
        object: Traced::new(&object, &context),
    };

    // We can use `FunctionBuilder` to define a closure with additional captures and custom property
    // attributes.
    let js_function = FunctionObjectBuilder::new(
        &context.realm(),
        NativeFunction::from_copy_closure_with_captures(
            &context,
            |_, _, captures, context| {
                let BigStruct { greeting, object } = captures;
                let object = object.root(context);
                println!("Called `createMessage`");
                // We obtain the `name` property of `captures.object`
                let name = object.get(js_string!("name"), context)?;

                // We create a new message from our captured variable.
                let message = js_string!(
                    &js_string!("message from `"),
                    &name.to_string(context)?,
                    &js_string!("`: "),
                    &*greeting.borrow()
                );

                // We can also mutate the moved data inside the closure.
                greeting.replace_with(|greeting| js_string!(&*greeting, &js_string!(" Hello!")));

                println!("{}", message.to_std_string_escaped());
                println!();

                // We convert `message` into `JsValue` to be able to return it.
                Ok(message.into())
            },
            // Here is where we move `clone_variable` into the closure.
            clone_variable,
        ),
    )
    // And here we assign `createMessage` to the `name` property of the closure.
    .name(js_string!("createMessage"))
    // By default all `FunctionBuilder`s set the `length` property to `0` and
    // the `constructable` property to `false`.
    .build(&context);

    // We bind the newly constructed closure as a global property in Javascript.
    context
        .register_global_property(
            // We set the key to access the function the same as its name for
            // consistency, but it may be different if needed.
            js_string!("createMessage"),
            // We pass `js_function` as a property value.
            js_function,
            // We assign to the "createMessage" property the desired attributes.
            Attribute::READONLY | Attribute::NON_ENUMERABLE | Attribute::PERMANENT,
        )
        .unwrap();

    assert_eq!(
        context.eval(Source::from_bytes("createMessage()"))?,
        js_string!("message from `Boa dev`: Hello!").into()
    );

    // The data mutates between calls
    assert_eq!(
        context.eval(Source::from_bytes("createMessage(); createMessage();"))?,
        js_string!("message from `Boa dev`: Hello! Hello! Hello!").into()
    );

    // We have moved `Clone` variables into a closure and executed that closure
    // inside Javascript!

    // ADVANCED

    // If we can ensure the captured variables are not traceable by the garbage collector,
    // we can pass any static closure easily.

    let index = Cell::new(0i32);
    let numbers = RefCell::new(Vec::new());

    // We register a global closure that is not `Copy`.
    context
        .register_global_callable(
            js_string!("enumerate"),
            0,
            // Note that it is required to use `unsafe` code, since the compiler cannot verify that the
            // types captured by the closure are not traceable.
            unsafe {
                NativeFunction::from_closure(&context, move |_, _, context| {
                    println!("Called `enumerate`");
                    // `index` is captured from the main function.
                    println!("index = {}", index.get());
                    println!();

                    numbers.borrow_mut().push(index.get());
                    index.set(index.get() + 1);

                    // We return the moved variable as a `JsValue`.
                    Ok(JsArray::from_iter(
                        numbers.borrow().iter().copied().map(JsValue::from),
                        context,
                    )
                    .into())
                })
            },
        )
        .unwrap();

    // First call should return the array `[0]`.
    let result = context.eval(Source::from_bytes("enumerate()"))?;
    let object = result
        .as_object()
        .ok_or_else(|| JsNativeError::typ().with_message("not an array!"))?;
    let array = JsArray::from_object(object)?;

    assert_eq!(array.get(0, &mut context)?, JsValue::from(0i32));
    assert_eq!(array.get(1, &mut context)?, JsValue::undefined());

    // First call should return the array `[0, 1]`.
    let result = context.eval(Source::from_bytes("enumerate()"))?;
    let object = result
        .as_object()
        .ok_or_else(|| JsNativeError::typ().with_message("not an array!"))?;
    let array = JsArray::from_object(object)?;

    assert_eq!(array.get(0, &mut context)?, JsValue::from(0i32));
    assert_eq!(array.get(1, &mut context)?, JsValue::from(1i32));
    assert_eq!(array.get(2, &mut context)?, JsValue::undefined());

    // We have moved non-traceable variables into a closure and executed that closure inside Javascript!
    Ok(())
}

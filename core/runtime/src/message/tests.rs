//! Tests for the `postMessage` extension.

use crate::message;
use crate::message::senders::OnMessageQueueSender;
use crate::test::{TestAction, run_test_actions_with};
use boa_engine::job::{JobExecutor, SimpleJobExecutor};
use boa_engine::{Context, js_string};
use futures_lite::future;
use std::cell::RefCell;
use std::thread;
use std::time::Duration;

/// Create a basic context and allow postMessage from the same context.
#[test]
fn basic() {
    let context = &mut Context::default();

    let sender = OnMessageQueueSender::create(context);
    message::register(sender, None, context).unwrap();

    run_test_actions_with(
        [
            TestAction::harness(),
            TestAction::run(
                r#"
                let latestMessage = null;
                function onMessageQueue(message) {
                    latestMessage = message;
                }

                const message = { "hello": "world" };
                postMessage(message);
                assert(latestMessage === null);
            "#,
            ),
            TestAction::inspect_context(move |context| {
                drop(future::block_on(future::poll_once(
                    context
                        .downcast_job_executor::<SimpleJobExecutor>()
                        .expect("")
                        .run_jobs_async(&RefCell::new(context)),
                )));
            }),
            TestAction::run(
                r#"
                assert(latestMessage !== null);
                assert(latestMessage !== message);
                assertEq(latestMessage.hello, "world");
            "#,
            ),
        ],
        context,
    );
}

#[test]
fn error_message() {
    let context = &mut Context::default();

    let sender = OnMessageQueueSender::create(context);
    message::register(sender, None, context).unwrap();

    run_test_actions_with(
        [
            TestAction::harness(),
            TestAction::run(
                r#"
                let latestMessage = null;
                function onMessageQueue(message) {
                    latestMessage = message;
                }

                postMessage(new RangeError("boom", { cause: { code: 7 } }));
            "#,
            ),
            TestAction::inspect_context(move |context| {
                drop(future::block_on(future::poll_once(
                    context
                        .downcast_job_executor::<SimpleJobExecutor>()
                        .expect("")
                        .run_jobs_async(&RefCell::new(context)),
                )));
            }),
            TestAction::run(
                r#"
                assert(latestMessage instanceof RangeError);
                assertEq(latestMessage.message, "boom");
                assertEq(latestMessage.cause.code, 7);
            "#,
            ),
        ],
        context,
    );
}

#[test]
fn post_message_error_preserves_internal_stack() {
    let mut sender_ctx = Context::default();
    let mut receiver_ctx = Context::default();

    let sender = OnMessageQueueSender::create(&mut receiver_ctx);
    message::register(sender, None, &mut sender_ctx).unwrap();

    let expected_stack = sender_ctx
        .eval(boa_engine::Source::from_bytes(
            r#"
            function fail() {
                return new RangeError("boom", { cause: { code: 7 } });
            }
            const original = fail();
            postMessage(original);
            original.stack
            "#,
        ))
        .unwrap()
        .as_string()
        .unwrap()
        .to_std_string_escaped();

    run_test_actions_with(
        [
            TestAction::harness(),
            TestAction::run(
                r#"
                let latestMessage = null;
                function onMessageQueue(message) {
                    latestMessage = message;
                }
            "#,
            ),
            TestAction::inspect_context(move |context| {
                drop(future::block_on(future::poll_once(
                    context
                        .downcast_job_executor::<SimpleJobExecutor>()
                        .expect("")
                        .run_jobs_async(&RefCell::new(context)),
                )));
            }),
            TestAction::inspect_context(move |context| {
                let stack = context
                    .eval(boa_engine::Source::from_bytes(
                        r#"
                        assert(latestMessage instanceof RangeError);
                        assertEq(latestMessage.message, "boom");
                        assertEq(latestMessage.cause.code, 7);
                        assert(!Object.prototype.hasOwnProperty.call(latestMessage, "stack"));
                        latestMessage.stack
                        "#,
                    ))
                    .unwrap()
                    .as_string()
                    .unwrap()
                    .to_std_string_escaped();
                assert_eq!(stack, expected_stack);
            }),
        ],
        &mut receiver_ctx,
    );
}

#[test]
fn shared_multi_thread() {
    let (sender, receiver) = std::sync::mpsc::channel::<OnMessageQueueSender>();

    let destination_handle = thread::spawn(move || {
        let context = &mut Context::default();

        // It's important to declare the `onMessageQueue` function before we might
        // receive any messages, as those will be lost.
        run_test_actions_with(
            [
                TestAction::harness(),
                TestAction::run(
                    r#"
                    done = false;
                    function onMessageQueue(message) {
                        assert(message.hello === "world");
                        done = true;
                    }
                "#,
                ),
            ],
            context,
        );

        sender.send(OnMessageQueueSender::create(context)).unwrap();

        loop {
            thread::sleep(Duration::from_millis(10));
            context.run_jobs().unwrap();

            let global_object = context.global_object();
            if global_object
                .get(js_string!("done"), context)
                .unwrap()
                .as_boolean()
                == Some(true)
            {
                break;
            }
        }
    });

    let source_handle = thread::spawn(move || {
        let context = &mut Context::default();
        let message_sender = receiver.recv().unwrap();
        message::register(message_sender, None, context).unwrap();

        run_test_actions_with(
            [TestAction::run(
                r#"
                    const message = { "hello": "world" };
                    postMessage(message);
                "#,
            )],
            context,
        );
    });

    source_handle.join().unwrap();
    destination_handle.join().unwrap();
}

#[test]
fn shared_array_buffer() {
    let (sender, receiver) = std::sync::mpsc::channel::<OnMessageQueueSender>();

    let destination_handle = thread::spawn(move || {
        let context = &mut Context::default();

        // It's important to declare the `onMessageQueue` function before we might
        // receive any messages, as those will be lost.
        run_test_actions_with(
            [
                TestAction::harness(),
                TestAction::run(
                    r#"
                    done = false;
                    function onMessageQueue(message) {
                        const shared = message.shared;
                        const view = new DataView(shared);
                        while (true) {
                            if (view.getUint8(0) == 1) {
                                view.setUint8(0, 2);
                                break;
                            }
                        }

                        // Verify that it also comes back.
                        while (true) {
                            if (view.getUint8(0) == 3) {
                                done = true;
                                break;
                            }
                        }
                    }
                "#,
                ),
            ],
            context,
        );

        sender.send(OnMessageQueueSender::create(context)).unwrap();

        loop {
            thread::sleep(Duration::from_millis(10));
            context.run_jobs().unwrap();

            let global_object = context.global_object();
            if global_object
                .get(js_string!("done"), context)
                .unwrap()
                .as_boolean()
                == Some(true)
            {
                break;
            }
        }
    });

    let source_handle = thread::spawn(move || {
        let context = &mut Context::default();

        let message_sender = receiver.recv().unwrap();
        message::register(message_sender, None, context).unwrap();

        run_test_actions_with(
            [TestAction::run(
                r#"
                    const shared = new SharedArrayBuffer(1);
                    const message = { shared };
                    postMessage(message);

                    // Set shared to 1.
                    const view = new DataView(shared);
                    view.setUint8(0, 1);

                    // This would never work if the two contexts are in the same context.
                    while (true) {
                        if (view.getUint8(0) == 2) {
                            view.setUint8(0, 3);
                            break;
                        }
                    }
                "#,
            )],
            context,
        );
    });

    source_handle.join().unwrap();
    destination_handle.join().unwrap();
}

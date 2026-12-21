//! WinterTC event APIs.

use boa_engine::class::Class;
use boa_engine::object::builtins::JsFunction;
use boa_engine::realm::Realm;
use boa_engine::value::TryFromJs;
use boa_engine::{
    Context, Finalize, JsData, JsObject, JsResult, JsString, JsValue, Trace, boa_class, boa_module,
    js_error, js_string,
};
use boa_gc::GcRefCell;
use std::cell::Cell;

#[derive(Debug, Default, Clone, Copy, TryFromJs)]
struct EventInit {
    bubbles: Option<bool>,
    cancelable: Option<bool>,
    composed: Option<bool>,
}

#[derive(Debug, Clone, Default, JsData, Trace, Finalize)]
pub struct Event {
    #[unsafe_ignore_trace]
    type_name: JsString,
    #[unsafe_ignore_trace]
    bubbles: bool,
    #[unsafe_ignore_trace]
    cancelable: bool,
    #[unsafe_ignore_trace]
    composed: bool,
    #[unsafe_ignore_trace]
    default_prevented: Cell<bool>,
    #[unsafe_ignore_trace]
    propagation_stopped: Cell<bool>,
    target: GcRefCell<JsValue>,
    current_target: GcRefCell<JsValue>,
}

#[boa_class(rename = "Event")]
#[boa(rename_all = "camelCase")]
impl Event {
    #[boa(constructor)]
    fn constructor(type_name: JsString, init: Option<EventInit>) -> JsResult<Self> {
        let init = init.unwrap_or_default();
        Ok(Self {
            type_name,
            bubbles: init.bubbles.unwrap_or(false),
            cancelable: init.cancelable.unwrap_or(false),
            composed: init.composed.unwrap_or(false),
            default_prevented: Cell::new(false),
            propagation_stopped: Cell::new(false),
            target: GcRefCell::default(),
            current_target: GcRefCell::default(),
        })
    }

    #[boa(getter)]
    fn type_(&self) -> JsString {
        self.type_name.clone()
    }

    #[boa(getter)]
    fn bubbles(&self) -> bool {
        self.bubbles
    }

    #[boa(getter)]
    fn cancelable(&self) -> bool {
        self.cancelable
    }

    #[boa(getter)]
    fn composed(&self) -> bool {
        self.composed
    }

    #[boa(getter)]
    fn default_prevented(&self) -> bool {
        self.default_prevented.get()
    }

    #[boa(getter)]
    fn target(&self) -> JsValue {
        self.target.borrow().clone()
    }

    #[boa(getter)]
    fn current_target(&self) -> JsValue {
        self.current_target.borrow().clone()
    }

    fn prevent_default(&self) {
        if self.cancelable {
            self.default_prevented.set(true);
        }
    }

    fn stop_propagation(&self) {
        self.propagation_stopped.set(true);
    }

    fn stop_immediate_propagation(&self) {
        self.propagation_stopped.set(true);
    }

    fn composed_path(&self) -> Vec<JsValue> {
        let target = self.target.borrow().clone();
        if target.is_undefined() {
            Vec::new()
        } else {
            vec![target]
        }
    }
}

#[derive(Debug, Default, Clone, Copy, TryFromJs)]
struct ListenerOptions {
    capture: Option<bool>,
    once: Option<bool>,
    passive: Option<bool>,
}

#[derive(Debug, Clone, Trace, Finalize)]
struct EventListener {
    type_name: JsString,
    callback: JsFunction,
    capture: bool,
    once: bool,
    passive: bool,
}

#[derive(Debug, Clone, JsData, Trace, Finalize)]
pub struct EventTarget {
    listeners: GcRefCell<Vec<EventListener>>,
}

impl Default for EventTarget {
    fn default() -> Self {
        Self {
            listeners: GcRefCell::default(),
        }
    }
}

#[boa_class(rename = "EventTarget")]
impl EventTarget {
    #[boa(constructor)]
    fn constructor() -> Self {
        Self::default()
    }

    fn add_event_listener(
        &self,
        type_name: JsString,
        callback: JsFunction,
        options: Option<ListenerOptions>,
        _context: &mut Context,
    ) {
        let options = options.unwrap_or_default();
        let capture = options.capture.unwrap_or(false);
        let listener_exists = self.listeners.borrow().iter().any(|listener| {
            listener.type_name == type_name
                && listener.capture == capture
                && JsObject::equals(&listener.callback, &callback)
        });
        if listener_exists {
            return;
        }
        self.listeners.borrow_mut().push(EventListener {
            type_name,
            callback,
            capture,
            once: options.once.unwrap_or(false),
            passive: options.passive.unwrap_or(false),
        });
    }

    fn remove_event_listener(
        &self,
        type_name: JsString,
        callback: JsFunction,
        options: Option<ListenerOptions>,
    ) {
        let capture = options.and_then(|options| options.capture).unwrap_or(false);
        self.listeners.borrow_mut().retain(|listener| {
            listener.type_name != type_name
                || listener.capture != capture
                || !JsObject::equals(&listener.callback, &callback)
        });
    }

    fn dispatch_event(
        &self,
        event: JsObject,
        context: &mut Context,
    ) -> JsResult<bool> {
        let Some(event_data) = event.downcast_ref::<Event>() else {
            return Err(js_error!(TypeError: "Argument 1 must be an Event."));
        };
        let type_name = event_data.type_name.clone();

        let listeners: Vec<EventListener> = self.listeners.borrow().iter()
            .filter(|listener| listener.type_name == type_name)
            .cloned()
            .collect();
        for listener in listeners {
            if listener.once {
                self.listeners.borrow_mut().retain(|item| {
                    !JsObject::equals(&item.callback, &listener.callback)
                        || item.type_name != listener.type_name
                });
            }
            listener.callback.call(
                &JsValue::undefined(),
                &[event.clone().into()],
                context,
            )?;
        }
        Ok(!event_data.default_prevented.get())
    }
}


#[derive(Debug, Clone, JsData, Trace, Finalize)]
pub struct CustomEvent {
    detail: JsValue,
}

#[boa_class(rename = "CustomEvent")]
impl CustomEvent {
    #[boa(constructor)]
    fn constructor(type_name: JsString, init: Option<CustomEventInit>) -> JsResult<Self> {
        let detail = init.map_or(JsValue::null(), |init| init.detail);
        let _ = type_name;
        Ok(Self { detail })
    }

    #[boa(getter)]
    fn detail(&self) -> JsValue {
        self.detail.clone()
    }
}

#[derive(Debug, Default, Clone, TryFromJs)]
struct CustomEventInit {
    detail: JsValue,
}

#[derive(Debug, Clone, JsData, Trace, Finalize)]
pub struct MessageEvent {
    data: JsValue,
}

#[boa_class(rename = "MessageEvent")]
impl MessageEvent {
    #[boa(constructor)]
    fn constructor(_type_name: JsString, init: Option<MessageEventInit>) -> JsResult<Self> {
        Ok(Self {
            data: init.map_or(JsValue::undefined(), |init| init.data),
        })
    }

    #[boa(getter)]
    fn data(&self) -> JsValue {
        self.data.clone()
    }
}

#[derive(Debug, Default, Clone, TryFromJs)]
struct MessageEventInit {
    data: JsValue,
}

#[derive(Debug, Clone, JsData, Trace, Finalize)]
pub struct ErrorEvent {
    message: JsString,
}

#[boa_class(rename = "ErrorEvent")]
impl ErrorEvent {
    #[boa(constructor)]
    fn constructor(_type_name: JsString, init: Option<ErrorEventInit>) -> JsResult<Self> {
        Ok(Self {
            message: init.map_or_else(|| js_string!(""), |init| init.message),
        })
    }

    #[boa(getter)]
    fn message(&self) -> JsString {
        self.message.clone()
    }
}

#[derive(Debug, Default, Clone, TryFromJs)]
struct ErrorEventInit {
    message: JsString,
}

#[boa_module]
pub mod js_module {
    type Event = super::Event;
    type EventTarget = super::EventTarget;
    type CustomEvent = super::CustomEvent;
    type ErrorEvent = super::ErrorEvent;
    type MessageEvent = super::MessageEvent;
}

/// Register event globals.
pub fn register(realm: Option<Realm>, context: &mut Context) -> JsResult<()> {
    js_module::boa_register(realm, context)
}

#[cfg(test)]
mod tests {
    use crate::test::{TestAction, run_test_actions};

    #[test]
    fn event_properties_and_prevent_default() {
        run_test_actions([TestAction::run(
            r#"
            const event = new Event("demo", { bubbles: true, cancelable: true });
            if (event.type !== "demo") throw new Error("bad type");
            if (!event.bubbles) throw new Error("bad bubbles");
            event.preventDefault();
            if (!event.defaultPrevented) throw new Error("bad defaultPrevented");
            "#,
        )]);
    }

    #[test]
    fn listener_registration_duplicate_remove_and_once() {
        run_test_actions([TestAction::run(
            r#"
            const target = new EventTarget();
            let count = 0;
            function listener() { count += 1; }
            target.addEventListener("demo", listener, { once: true });
            target.addEventListener("demo", listener);
            if (!target.dispatchEvent(new Event("demo"))) throw new Error("dispatch canceled");
            target.dispatchEvent(new Event("demo"));
            target.removeEventListener("demo", listener);
            target.dispatchEvent(new Event("demo"));
            if (count !== 1) throw new Error("bad listener count");
            "#,
        )]);
    }

    #[test]
    fn custom_event_detail() {
        run_test_actions([TestAction::run(
            r#"
            const event = new CustomEvent("demo", { detail: 42 });
            if (event.detail !== 42) throw new Error("bad detail");
            "#,
        )]);
    }
}

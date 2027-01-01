use std::fmt::{self, Display};

use boa_gc::{Finalize, Trace};
use boa_string::JsString;
use thin_vec::ThinVec;

use super::{
    CallFrame,
    source_info::{NativeSourceInfo, SourceInfo},
};
use crate::object::internal::JsObject;

#[derive(Debug, Default, Clone, Trace, Finalize)]
pub(crate) struct Backtrace {
    // SAFETY: Nothing in `ShadowEntry` requires trace, so this is safe.
    #[unsafe_ignore_trace]
    stack: ThinVec<ShadowEntry>,
}

impl Backtrace {
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = &ShadowEntry> {
        self.stack.iter()
    }
}

#[derive(Debug, Clone, Trace, Finalize)]
pub(crate) enum ErrorStack {
    Position(#[unsafe_ignore_trace] ShadowEntry),
    Backtrace(#[unsafe_ignore_trace] Backtrace),
}

impl ErrorStack {
    pub(crate) fn backtrace(&self) -> Option<&Backtrace> {
        match self {
            Self::Backtrace(bt) => Some(bt),
            Self::Position(_) => None,
        }
    }

    pub(crate) fn position(&self) -> Option<&ShadowEntry> {
        match self {
            Self::Position(position) => Some(position),
            Self::Backtrace(bt) => bt.iter().next(),
        }
    }

    pub(crate) fn is_backtrace(&self) -> bool {
        matches!(self, Self::Backtrace(_))
    }
}

#[derive(Debug, Clone)]
pub(crate) enum ShadowEntry {
    Native {
        function_name: Option<JsString>,
        source_info: NativeSourceInfo,
    },
    Bytecode {
        pc: u32,
        source_info: SourceInfo,
    },
}

impl ShadowEntry {
    /// Create a display wrapper for this entry.
    ///
    /// # Arguments
    ///
    /// * `show_function_name` - Whether to include the function name in the output.
    pub(crate) fn display(&self, show_function_name: bool) -> DisplayShadowEntry<'_> {
        DisplayShadowEntry {
            entry: self,
            show_function_name,
        }
    }
}

/// Helper struct to format a shadow entry for display.
pub(crate) struct DisplayShadowEntry<'a> {
    entry: &'a ShadowEntry,
    show_function_name: bool,
}

impl Display for DisplayShadowEntry<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.entry {
            ShadowEntry::Native {
                function_name,
                source_info,
            } => {
                if self.show_function_name {
                    if let Some(function_name) = function_name {
                        write!(f, "{}", function_name.to_std_string_escaped())?;
                    } else {
                        f.write_str("<anonymous>")?;
                    }
                }

                if let Some(loc) = source_info.as_location() {
                    write!(
                        f,
                        " (native at {}:{}:{})",
                        loc.file(),
                        loc.line(),
                        loc.column()
                    )?;
                } else {
                    f.write_str(" (native)")?;
                }
            }
            ShadowEntry::Bytecode { pc, source_info } => {
                if self.show_function_name {
                    let has_function_name = !source_info.function_name().is_empty();
                    if has_function_name {
                        write!(f, "{}", source_info.function_name().to_std_string_escaped())?;
                    } else {
                        f.write_str("<main>")?;
                    }
                }
                f.write_str(" (")?;

                source_info.map().path().fmt(f)?;

                if let Some(position) = source_info.map().find(*pc) {
                    write!(
                        f,
                        ":{}:{}",
                        position.line_number(),
                        position.column_number()
                    )?;
                } else {
                    f.write_str(":?:?")?;
                }
                f.write_str(")")?;
            }
        }
        Ok(())
    }
}

/// Holds one entry per [`NATIVE_FRAME`](super::CallFrameFlags::NATIVE_FRAME) frame on
/// [`Vm::frames`](super::Vm::frames), in the same order.
#[derive(Debug, Default, Clone, Trace, Finalize)]
pub(crate) struct NativeFrames {
    natives: Vec<NativeEntry>,
}

#[derive(Debug, Clone, Trace, Finalize)]
pub(crate) struct NativeEntry {
    function: JsObject,
    function_name: JsString,
    // SAFETY: a Rust source location holds no GC pointers.
    #[unsafe_ignore_trace]
    source_info: NativeSourceInfo,
}

impl NativeEntry {
    pub(crate) fn new(
        function: JsObject,
        function_name: JsString,
        source_info: NativeSourceInfo,
    ) -> Self {
        Self {
            function,
            function_name,
            source_info,
        }
    }
}

impl NativeFrames {
    pub(super) fn push(&mut self, caller: &CallFrame, entry: NativeEntry) {
        self.patch_last_native(caller, entry.source_info);
        self.natives.push(entry);
    }

    pub(super) fn truncate(&mut self, len: usize) {
        self.natives.truncate(len);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.natives.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.natives.len()
    }

    pub(crate) fn active_function(&self) -> Option<&JsObject> {
        self.natives.last().map(|native| &native.function)
    }

    #[cfg(feature = "experimental")]
    pub(crate) fn last(&self) -> Option<&NativeEntry> {
        self.natives.last()
    }

    pub(crate) fn take(&self, frames: &[CallFrame], n: usize) -> Backtrace {
        Backtrace {
            stack: self.entries(frames, 0, n),
        }
    }

    pub(crate) fn take_and_push(
        &self,
        frames: &[CallFrame],
        n: usize,
        value: ShadowEntry,
    ) -> Backtrace {
        let mut stack = self.entries(frames, 0, n);
        stack.push(value);
        Backtrace { stack }
    }

    pub(crate) fn caller_position(&self, frames: &[CallFrame], n: usize) -> Backtrace {
        Backtrace {
            stack: self.entries(frames, 1, n),
        }
    }

    pub(crate) fn patch_last_native(
        &mut self,
        caller: &CallFrame,
        new_source_info: NativeSourceInfo,
    ) {
        if caller.is_native_frame()
            && let Some(native) = self.natives.last_mut()
        {
            native.source_info = new_source_info;
        }
    }

    fn entries(&self, frames: &[CallFrame], mut skip: usize, n: usize) -> ThinVec<ShadowEntry> {
        let frames = frames.get(1..).unwrap_or_default();
        let mut natives = self.natives.iter().rev();
        let mut stack = ThinVec::with_capacity(n.min(frames.len()));
        for frame in frames.iter().rev() {
            if stack.len() == n {
                break;
            }
            let native = if frame.is_native_frame() {
                let native = natives.next();
                debug_assert!(native.is_some(), "a native frame without a shadow entry");
                native
            } else {
                None
            };
            if skip > 0 {
                skip -= 1;
                continue;
            }
            stack.push(match native {
                Some(native) => ShadowEntry::Native {
                    function_name: Some(native.function_name.clone()),
                    source_info: native.source_info,
                },
                None => ShadowEntry::Bytecode {
                    // NOTE: pc points to the next opcode, so we offset by -1 to put it within range.
                    pc: frame.pc.saturating_sub(1),
                    source_info: frame.code_block().source_info.clone(),
                },
            });
        }
        stack.reverse();
        stack
    }
}

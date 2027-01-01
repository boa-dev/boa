macro_rules! from_inner_unchecked {
    ($inner:ty) => {
        #[inline]
        pub(crate) fn from_inner_unchecked(inner: $inner) -> Self {
            Self { inner }
        }
    };
}

mod jsarray;
mod jsarraybuffer;
mod jsasyncgenerator;
mod jsdataview;
mod jsdate;
mod jsfunction;
mod jsgenerator;
mod jsgeneratorfunction;
mod jsmap;
mod jsmap_iterator;
mod jspromise;
mod jsproxy;
mod jsregexp;
mod jsset;
mod jsset_iterator;
mod jssharedarraybuffer;
mod jstypedarray;
mod jsweakmap;
mod jsweakset;

pub(crate) use jsarray::*;
pub(crate) use jsarraybuffer::*;
pub(crate) use jsasyncgenerator::JsAsyncGenerator;
pub(crate) use jsdataview::*;
pub(crate) use jsdate::*;
pub(crate) use jsfunction::*;
pub(crate) use jsgenerator::*;
pub(crate) use jsgeneratorfunction::JsGeneratorFunction;
pub(crate) use jsmap::*;
pub(crate) use jsmap_iterator::*;
pub(crate) use jspromise::*;
pub(crate) use jsproxy::JsProxy;
pub(crate) use jsregexp::JsRegExp;
pub(crate) use jsset::*;
pub(crate) use jsset_iterator::*;
pub(crate) use jssharedarraybuffer::*;
pub(crate) use jstypedarray::*;
pub(crate) use jsweakmap::JsWeakMap;
pub(crate) use jsweakset::JsWeakSet;

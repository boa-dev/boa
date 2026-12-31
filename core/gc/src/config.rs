//! [`GcConfig`]: how a [`GcContext`](crate::GcContext) is built.
//!
//! A context never reads the environment. Embedders build a config by hand,
//! or at their edges (a CLI, a test harness) from [`GcConfig::from_env`].

use core::num::NonZeroUsize;

pub use crate::backend::{
    CollectTrigger, ConfigError, GcConfig as CollectorConfig, Poison, Tuning,
};

/// The collector's settings and diagnostic modes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GcConfig {
    /// What requests a collection. `BOA_GC_THRESHOLD=<bytes>` sets
    /// [`EveryBytes`](CollectTrigger::EveryBytes), and `0`
    /// [`Never`](CollectTrigger::Never).
    pub collect_trigger: CollectTrigger,
    /// The collector's own config. `BOA_GC_PAGE_SIZE=<bytes>` sets its
    /// `page_size`; the `OSCARS_*` variables set the rest.
    pub collector: CollectorConfig,
}

impl GcConfig {
    /// The default config with every `BOA_GC_*` and `OSCARS_*` variable that
    /// is set applied.
    ///
    /// # Errors
    ///
    /// A [`ConfigError`] naming the first variable whose value does not
    /// parse.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(|name| std::env::var(name).ok())
    }

    /// [`from_env`](Self::from_env) over `var`, which returns a variable's
    /// value if it is set.
    ///
    /// # Errors
    ///
    /// As [`from_env`](Self::from_env).
    pub fn from_vars(var: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let bytes = |name: &'static str| match var(name) {
            None => Ok(None),
            Some(v) => v.parse::<usize>().map(Some).map_err(|_| ConfigError {
                var: name,
                value: v,
                expected: "a whole number of bytes",
            }),
        };
        let mut collector = CollectorConfig::from_vars(&var)?;
        if let Some(v) = var("BOA_GC_PAGE_SIZE") {
            collector.page_size = CollectorConfig::parse_page_size("BOA_GC_PAGE_SIZE", v)?;
        }
        let collect_trigger = match bytes("BOA_GC_THRESHOLD")? {
            None => CollectTrigger::CollectorRule,
            Some(n) => {
                NonZeroUsize::new(n).map_or(CollectTrigger::Never, CollectTrigger::EveryBytes)
            }
        };
        Ok(Self {
            collect_trigger,
            collector,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GcContext;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        }
    }

    #[test]
    fn nothing_set_is_the_default() {
        let config = GcConfig::from_vars(|_| None);
        assert_eq!(config, Ok(GcConfig::default()));
        assert_eq!(
            GcConfig::default().collect_trigger,
            CollectTrigger::CollectorRule
        );
    }

    #[test]
    fn each_variable_sets_its_field() {
        let config = GcConfig::from_vars(vars(&[
            ("BOA_GC_PAGE_SIZE", "4096"),
            ("BOA_GC_THRESHOLD", "8192"),
            ("OSCARS_POISON_MOVED", "1"),
        ]))
        .unwrap();
        assert_eq!(config.collector.page_size.get(), 4096);
        assert_eq!(
            config.collect_trigger,
            CollectTrigger::EveryBytes(NonZeroUsize::new(8192).unwrap())
        );
        assert_eq!(config.collector.poison, Poison::Moved);
    }

    #[test]
    fn a_zero_threshold_never_collects() {
        let config = GcConfig::from_vars(vars(&[("BOA_GC_THRESHOLD", "0")])).unwrap();
        assert_eq!(config.collect_trigger, CollectTrigger::Never);
    }

    #[test]
    fn a_bad_value_names_the_variable() {
        for (var, value) in [
            ("BOA_GC_PAGE_SIZE", "4k"),
            ("BOA_GC_PAGE_SIZE", "0"),
            ("BOA_GC_THRESHOLD", "-1"),
            ("OSCARS_VERIFY_HEAP", "on"),
        ] {
            let err = GcConfig::from_vars(vars(&[(var, value)])).unwrap_err();
            assert_eq!((err.var, err.value.as_str()), (var, value));
        }
    }

    fn requests_collection(trigger: CollectTrigger, bytes: usize) -> bool {
        let context = GcContext::with_config(GcConfig {
            collect_trigger: trigger,
            ..GcConfig::default()
        });
        for _ in 0..bytes / 512 {
            // SAFETY: the handle is dropped at once, in this heap.
            let _ = unsafe { context.mc() }.alloc([0u64; 64]);
        }
        context.collect_requested()
    }

    #[test]
    fn each_trigger_requests_as_it_says() {
        let every = |n| CollectTrigger::EveryBytes(NonZeroUsize::new(n).unwrap());
        assert!(requests_collection(every(8192), 64 << 10));
        assert!(!requests_collection(every(1 << 30), 64 << 10));
        assert!(requests_collection(CollectTrigger::CollectorRule, 64 << 20));
        assert!(!requests_collection(CollectTrigger::Never, 64 << 20));
    }
}

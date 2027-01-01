use boa_engine::Context;

/// A context with the environment's GC config (`BOA_GC_*`, `OSCARS_*`).
pub(crate) fn new_context() -> Context {
    Context::builder()
        .gc_config(boa_engine::gc::GcConfig::from_env().expect("invalid GC config"))
        .build()
        .expect("context should build")
}

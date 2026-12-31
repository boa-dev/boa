//! The collector's report, printed when a [`GcContext`](crate::GcContext)
//! drops (`diagnostics`).

use crate::backend::GcContext;

/// Prints the conservative-scan, pause, pacing and heap statistics of
/// `heap`, each only if it has something to report.
#[expect(clippy::print_stderr, reason = "the report is this feature's output")]
pub(crate) fn print_report(heap: &GcContext) {
    let scan = heap.scan_stats();
    if scan.candidates > 0 {
        eprintln!("{scan}");
    }
    let stats = heap.gc_stats();
    if stats.collections() == 0 {
        return;
    }
    eprintln!("{stats}");
    eprintln!("{}", heap.pacing());
    print_heap_stats(heap);
}

#[expect(
    clippy::print_stderr,
    clippy::cast_precision_loss,
    reason = "the report is this feature's output, and rounding byte counts to MiB and percentages is fine"
)]
fn print_heap_stats(heap: &GcContext) {
    let st = heap.heap_stats();
    if st.collections > 0 {
        let n = st.collections as f64;
        let mib = |b: u64| b as f64 / n / 1_048_576.0;
        let l = st.locality;
        let pct = |x: u64| 100.0 * x as f64 / l.edges.max(1) as f64;
        eprintln!(
            "[heap-stats] collections={} mean_retained={:.2}MiB mean_live={:.2}MiB \
             mean_compacted={:.2}MiB retained/compacted={:.2}x \
             peak_retained={:.2}MiB peak_live={:.2}MiB",
            st.collections,
            mib(st.retained_bytes),
            mib(st.live_bytes),
            mib(st.compacted_bytes),
            st.retained_bytes as f64 / st.compacted_bytes.max(1) as f64,
            st.peak_retained_bytes as f64 / 1_048_576.0,
            st.peak_live_bytes as f64 / 1_048_576.0,
        );
        eprintln!("[heap-stats] occupancy_deciles={:?}", st.occupancy_deciles);
        eprintln!(
            "[heap-stats] edges={} same_pool={:.1}% cross_class={:.1}% \
             same_4k_page: actual={:.1}% class_mark_order={:.1}% \
             mixed_mark_order={:.1}% mixed_alloc_order={:.1}%",
            l.edges,
            pct(l.same_pool),
            pct(l.cross_class),
            pct(l.same_os_page),
            pct(l.same_os_page_mark_order),
            pct(l.same_os_page_mixed_mark_order),
            pct(l.same_os_page_alloc_order),
        );
        eprintln!(
            "[heap-stats] gc_total={:.1}ms mark={:.1}ms",
            st.total_nanos as f64 / 1e6,
            st.mark_nanos as f64 / 1e6,
        );
        let g = st.generations;
        eprintln!(
            "[heap-stats] allocated={} young_survivors={} survival={:.2}% \
             old_to_young_edges={} remembered_objects={} root_to_young_edges={} \
             per_cycle: alloc={:.0} survivors={:.0} remembered={:.0} root_to_young={:.0}",
            g.allocated,
            g.young_survivors,
            100.0 * g.young_survivors as f64 / g.allocated.max(1) as f64,
            g.old_to_young_edges,
            g.remembered_objects,
            g.root_to_young_edges,
            g.allocated as f64 / n,
            g.young_survivors as f64 / n,
            g.remembered_objects as f64 / n,
            g.root_to_young_edges as f64 / n,
        );
        eprintln!(
            "[heap-stats] compactions={} evacuated={} slabs_kept_by_pins={}",
            st.compactions, st.evacuated, st.slabs_kept_by_pins,
        );
    }
}

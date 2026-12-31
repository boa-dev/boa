mod miri {
    #[cfg(not(feature = "gc-stress"))]
    use boa_macros::{Finalize, Trace};

    use super::super::{Harness, run_test};
    #[cfg(not(feature = "gc-stress"))]
    use crate::GcBox;
    use crate::{Gc, GcRefCell, force_collect};

    #[cfg(feature = "gc-stress")]
    #[test]
    fn gc_stress_collects_before_allocating() {
        run_test(|| {
            let live = Gc::new(16_u8);
            let collections_before =
                crate::BOA_GC.with(|current| current.borrow().runtime.collections);

            let another_live = Gc::new(32_u8);
            let collections_after =
                crate::BOA_GC.with(|current| current.borrow().runtime.collections);

            assert_eq!(collections_after, collections_before + 1);
            assert_eq!(*live, 16);
            assert_eq!(*another_live, 32);
        });
    }

    #[test]
    fn gc_basic_cell_allocation() {
        run_test(|| {
            let gc_cell = Gc::new(GcRefCell::new(16_u16));

            force_collect();
            Harness::assert_collections(1);
            Harness::assert_bytes_allocated();
            assert_eq!(*gc_cell.borrow_mut(), 16);
        });
    }

    #[test]
    fn gc_basic_pointer_alloc() {
        run_test(|| {
            let gc = Gc::new(16_u8);

            force_collect();
            Harness::assert_collections(1);
            Harness::assert_bytes_allocated();
            assert_eq!(*gc, 16);

            drop(gc);
            force_collect();
            Harness::assert_collections(2);
            Harness::assert_empty_gc();
        });
    }

    #[test]
    // Takes too long to finish in miri
    #[cfg(not(feature = "gc-stress"))]
    #[cfg_attr(miri, ignore)]
    fn gc_recursion() {
        run_test(|| {
            #[derive(Debug, Finalize, Trace)]
            struct S {
                i: usize,
                next: Option<Gc<S>>,
            }

            const SIZE: usize = size_of::<GcBox<S>>();
            const COUNT: usize = 1_000_000;

            let mut root = Gc::new(S { i: 0, next: None });
            for i in 1..COUNT {
                root = Gc::new(S {
                    i,
                    next: Some(root),
                });
            }

            Harness::assert_bytes_allocated();
            Harness::assert_exact_bytes_allocated(SIZE * COUNT);

            drop(root);
            force_collect();
            Harness::assert_empty_gc();
        });
    }
}

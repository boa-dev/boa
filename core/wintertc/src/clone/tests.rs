use crate::test::{TestAction, run_test_actions};
use indoc::indoc;

#[test]
fn sparse_array_large_length() {
    run_test_actions([TestAction::run(indoc! {r#"
            const empty = new Array(0xffffffff);
            const clonedEmpty = structuredClone(empty);
            if (clonedEmpty.length !== 0xffffffff) {
                throw new Error("expected length 0xffffffff, got " + clonedEmpty.length);
            }
            if (0 in clonedEmpty || 0xfffffffe in clonedEmpty) {
                throw new Error("expected cloned large array to remain sparse");
            }

            const sparse = [];
            sparse[0xfffffffe] = "tail";
            const clonedSparse = structuredClone(sparse);
            if (clonedSparse.length !== 0xffffffff) {
                throw new Error("expected sparse length 0xffffffff, got " + clonedSparse.length);
            }
            if (clonedSparse[0xfffffffe] !== "tail") {
                throw new Error("expected tail element to be preserved");
            }
            if (0 in clonedSparse) {
                throw new Error("expected leading indices to remain holes");
            }
        "#})]);
}

#[test]
fn sparse_array_preserves_holes_and_length() {
    run_test_actions([TestAction::run(indoc! {r#"
            const holes = structuredClone(new Array(5));
            if (holes.length !== 5 || 0 in holes || 4 in holes) {
                throw new Error("expected empty sparse array length 5 with holes preserved");
            }

            const mixed = structuredClone([1, , 3, , ]);
            if (mixed.length !== 4 || mixed[0] !== 1 || 1 in mixed || mixed[2] !== 3 || 3 in mixed) {
                throw new Error("expected mixed sparse array holes and trailing length to be preserved");
            }

            const denseUndefined = structuredClone([undefined, , undefined]);
            if (
                denseUndefined.length !== 3 ||
                !(0 in denseUndefined) ||
                denseUndefined[0] !== undefined ||
                1 in denseUndefined ||
                !(2 in denseUndefined) ||
                denseUndefined[2] !== undefined
            ) {
                throw new Error("expected explicit undefined elements to stay distinct from holes");
            }
        "#})]);
}

#[test]
fn sparse_array_index_accessors() {
    run_test_actions([TestAction::run(indoc! {r#"
            const arr = Object.defineProperty([], 0, {
                enumerable: true,
                get() {
                    return 42;
                },
            });
            let nonEnumerableCalled = false;
            Object.defineProperty(arr, 1, {
                enumerable: false,
                get() {
                    nonEnumerableCalled = true;
                    return 99;
                },
            });
            Object.defineProperty(arr, 2, {
                enumerable: true,
                set(_) {},
            });

            const cloned = structuredClone(arr);
            if (cloned.length !== 3 || cloned[0] !== 42 || !(0 in cloned)) {
                throw new Error("expected enumerable index getter to be invoked");
            }
            if (nonEnumerableCalled || 1 in cloned) {
                throw new Error("expected non-enumerable index getter to be skipped");
            }
            if (!(2 in cloned) || cloned[2] !== undefined) {
                throw new Error("expected setter-only enumerable accessor to clone as own undefined");
            }
        "#})]);
}

#[test]
fn array_getter_mutations_and_prototype_isolation() {
    run_test_actions([TestAction::run(indoc! {r#"
            const throwingArr = Object.defineProperty([], 0, {
                enumerable: true,
                get() {
                    throw new RangeError("getter failed");
                },
            });
            let threw = false;
            try {
                structuredClone(throwingArr);
            } catch (e) {
                threw = e instanceof RangeError;
            }
            if (!threw) {
                throw new Error("expected enumerable index getter exception to propagate");
            }

            Object.defineProperty(Array.prototype, 1, {
                configurable: true,
                enumerable: true,
                get() {
                    throw new Error("should not read inherited getter after own delete");
                },
                set() {
                    throw new Error("should not invoke Array.prototype setter");
                },
            });
            try {
                const shrinker = [10, 20, 30];
                Object.defineProperty(shrinker, 0, {
                    enumerable: true,
                    get() {
                        shrinker.length = 1;
                        return 100;
                    },
                });
                const cloned = structuredClone(shrinker);
                if (
                    cloned.length !== 3 ||
                    cloned[0] !== 100 ||
                    Object.hasOwn(cloned, 1) ||
                    Object.hasOwn(cloned, 2)
                ) {
                    throw new Error("expected initial length snapshot with deleted indices skipped");
                }

                const simple = structuredClone([1, 2]);
                if (simple[0] !== 1 || simple[1] !== 2) {
                    throw new Error("expected CreateDataProperty to bypass Array.prototype setters");
                }
            } finally {
                delete Array.prototype[1];
            }
        "#})]);
}

#[test]
fn array_extra_properties_and_cycles() {
    run_test_actions([TestAction::run(indoc! {r#"
            const extra = [1, , 3];
            extra.foo = "bar";
            Object.defineProperty(extra, "hidden", {
                enumerable: false,
                value: "secret",
            });
            extra[Symbol("ignored")] = "sym";

            const clonedExtra = structuredClone(extra);
            if (
                clonedExtra.length !== 3 ||
                clonedExtra[0] !== 1 ||
                1 in clonedExtra ||
                clonedExtra[2] !== 3 ||
                clonedExtra.foo !== "bar" ||
                "hidden" in clonedExtra ||
                Object.getOwnPropertySymbols(clonedExtra).length !== 0
            ) {
                throw new Error("expected enumerable own string properties preserved and non-enumerable/symbol skipped");
            }

            const cyclic = [];
            cyclic[2] = cyclic;
            cyclic.length = 5;
            const clonedCyclic = structuredClone(cyclic);
            if (
                clonedCyclic === cyclic ||
                clonedCyclic.length !== 5 ||
                0 in clonedCyclic ||
                1 in clonedCyclic ||
                clonedCyclic[2] !== clonedCyclic ||
                3 in clonedCyclic ||
                4 in clonedCyclic
            ) {
                throw new Error("expected sparse cyclic array to preserve cycle and length");
            }

            const getterCyclic = [];
            Object.defineProperty(getterCyclic, 0, {
                enumerable: true,
                get() {
                    return getterCyclic;
                },
            });
            const clonedGetterCyclic = structuredClone(getterCyclic);
            if (
                clonedGetterCyclic === getterCyclic ||
                clonedGetterCyclic.length !== 1 ||
                clonedGetterCyclic[0] !== clonedGetterCyclic
            ) {
                throw new Error("expected cyclic array returned from index getter to resolve self-reference");
            }
        "#})]);
}

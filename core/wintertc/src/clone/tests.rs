use crate::test::{TestAction, run_test_actions};
use indoc::indoc;

/// Helpers shared by the typed array tests.
const HELPERS: &str = indoc! {r#"
    function assertEq(actual, expected, message) {
        if (actual !== expected) {
            throw new Error(`${message}: expected ${expected}, got ${actual}`);
        }
    }

    function assertView(view, byteOffset, values, bufferLength) {
        const name = view.constructor.name;
        assertEq(view.byteOffset, byteOffset, `${name} byteOffset`);
        assertEq(view.length, values.length, `${name} length`);
        assertEq(Array.from(view).join(), values.join(), `${name} values`);
        assertEq(view.buffer.byteLength, bufferLength, `${name} buffer length`);
    }

    function assertDataCloneError(value) {
        let message = "nothing was thrown";
        try {
            structuredClone(value);
        } catch (e) {
            message = e.message;
        }
        assertEq(message.startsWith("DataCloneError"), true, message);
    }
"#};

fn run(source: &'static str) {
    run_test_actions([TestAction::run(HELPERS), TestAction::run(source)]);
}

#[test]
fn typed_array_view_keeps_offset_and_length() {
    run(indoc! {r#"
        const source = new Uint8Array([1, 2, 3, 4]);

        const middle = structuredClone(source.subarray(1, 3));
        assertView(middle, 1, [2, 3], 4);
        assertEq(Array.from(new Uint8Array(middle.buffer)).join(), "1,2,3,4", "whole buffer");

        assertView(structuredClone(new Uint8Array(source.buffer, 2)), 2, [3, 4], 4);
        assertView(structuredClone(source), 0, [1, 2, 3, 4], 4);

        // The clone is independent from the original.
        source[1] = 42;
        assertEq(middle[0], 2, "clone after changing the original");
    "#});
}

#[test]
fn typed_array_view_empty() {
    run(indoc! {r#"
        assertView(structuredClone(new Uint8Array()), 0, [], 0);
        assertView(structuredClone(new Uint16Array(new ArrayBuffer(4), 2, 0)), 2, [], 4);
        assertView(structuredClone(new Uint8Array(new ArrayBuffer(4), 4)), 4, [], 4);
    "#});
}

#[test]
fn typed_array_view_all_kinds() {
    run(indoc! {r#"
        const kinds = [
            Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array,
            Uint32Array, Float32Array, Float64Array, BigInt64Array, BigUint64Array,
        ];
        if (typeof Float16Array !== "undefined") {
            kinds.push(Float16Array);
        }

        for (const Kind of kinds) {
            const size = Kind.BYTES_PER_ELEMENT;
            const big = Kind === BigInt64Array || Kind === BigUint64Array;
            const values = big ? [1n, 2n, 3n, 4n] : [1, 2, 3, 4];

            const clone = structuredClone(new Kind(values).subarray(1, 3));
            assertEq(Object.getPrototypeOf(clone), Kind.prototype, "prototype");
            assertView(clone, size, values.slice(1, 3), 4 * size);
        }
    "#});
}

#[test]
fn typed_array_view_on_unaligned_buffer() {
    run(indoc! {r#"
        const view = new Uint16Array(new ArrayBuffer(5), 2, 1);
        view[0] = 7;
        assertView(structuredClone(view), 2, [7], 5);
    "#});
}

#[test]
fn typed_array_views_share_the_cloned_buffer() {
    run(indoc! {r#"
        const { buffer } = new Uint8Array([1, 2, 3, 4]);
        const clone = structuredClone({
            first: new Uint8Array(buffer, 0, 3),
            second: new Uint8Array(buffer, 2),
            buffer,
        });

        assertView(clone.first, 0, [1, 2, 3], 4);
        assertView(clone.second, 2, [3, 4], 4);
        assertEq(clone.first.buffer, clone.buffer, "first buffer");
        assertEq(clone.second.buffer, clone.buffer, "second buffer");

        clone.first[2] = 42;
        assertEq(clone.second[0], 42, "write through the other view");
    "#});
}

#[test]
fn typed_array_view_with_transferred_buffer() {
    run(indoc! {r#"
        const view = new Uint8Array([1, 2, 3, 4]).subarray(1, 3);
        const clone = structuredClone(view, { transfer: [view.buffer] });

        assertView(clone, 1, [2, 3], 4);
        assertEq(view.buffer.byteLength, 0, "original buffer length");
    "#});
}

#[test]
fn typed_array_length_tracking_view() {
    run(indoc! {r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        const view = new Uint8Array(buffer, 1);
        new Uint8Array(buffer).set([1, 2, 3, 4]);
        assertView(structuredClone(view), 1, [2, 3, 4], 4);

        buffer.resize(6);
        assertView(structuredClone(view), 1, [2, 3, 4, 0, 0], 6);

        // Only whole elements are visible.
        buffer.resize(5);
        assertView(structuredClone(new Uint16Array(buffer)), 0, [513, 1027], 5);

        // In bounds, but empty.
        buffer.resize(1);
        assertView(structuredClone(view), 1, [], 1);
    "#});
}

#[test]
fn typed_array_length_tracking_clone_follows_its_buffer() {
    run(indoc! {r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        new Uint8Array(buffer).set([1, 2, 3, 4]);

        // Both look the same until their buffer is resized.
        const tracking = structuredClone(new Uint8Array(buffer, 1));
        const fixed = structuredClone(new Uint8Array(buffer, 1, 3));
        assertView(tracking, 1, [2, 3, 4], 4);
        assertView(fixed, 1, [2, 3, 4], 4);

        tracking.buffer.resize(6);
        fixed.buffer.resize(6);
        assertView(tracking, 1, [2, 3, 4, 0, 0], 6);
        assertView(fixed, 1, [2, 3, 4], 6);

        tracking.buffer.resize(2);
        fixed.buffer.resize(2);
        assertView(tracking, 1, [2], 2);
        assertEq(fixed.length, 0, "fixed view out of bounds");

        assertEq(buffer.byteLength, 4, "original buffer length");
    "#});
}

#[test]
fn typed_array_length_tracking_clone_edge_cases() {
    run(indoc! {r#"
        // The buffer isn't a whole number of elements.
        const unaligned = structuredClone(new Uint16Array(new ArrayBuffer(5, { maxByteLength: 8 })));
        assertView(unaligned, 0, [0, 0], 5);
        unaligned.buffer.resize(8);
        assertView(unaligned, 0, [0, 0, 0, 0], 8);

        // Empty, but in bounds.
        const buffer = new ArrayBuffer(1, { maxByteLength: 8 });
        const empty = structuredClone(new Uint8Array(buffer, 1));
        assertView(empty, 1, [], 1);
        empty.buffer.resize(3);
        assertView(empty, 1, [0, 0], 3);

        // Transferred buffer.
        const view = new Uint8Array(buffer);
        view[0] = 7;
        const transferred = structuredClone(view, { transfer: [buffer] });
        assertEq(buffer.byteLength, 0, "original buffer length");
        assertEq(transferred.buffer.maxByteLength, 8, "transferred maxByteLength");
        transferred.buffer.resize(2);
        assertView(transferred, 0, [7, 0], 2);
    "#});
}

#[test]
fn array_buffer_keeps_max_byte_length() {
    run(indoc! {r#"
        const buffer = new ArrayBuffer(4, { maxByteLength: 8 });
        // The clone must not read properties added by the user.
        Object.defineProperty(buffer, "maxByteLength", { value: 100 });

        for (const options of [undefined, { transfer: [buffer] }]) {
            const clone = structuredClone(buffer, options);
            assertEq(clone.resizable, true, "resizable");
            assertEq(clone.byteLength, 4, "byteLength");
            assertEq(clone.maxByteLength, 8, "maxByteLength");
        }

        const fixed = structuredClone(new ArrayBuffer(4));
        assertEq(fixed.resizable, false, "fixed-length buffer");
        assertEq(fixed.maxByteLength, 4, "fixed-length buffer maxByteLength");
    "#});
}

#[test]
fn typed_array_out_of_bounds_or_detached_view() {
    run(indoc! {r#"
        const buffer = new ArrayBuffer(8, { maxByteLength: 8 });
        const fixed = new Uint8Array(buffer, 2, 4);
        const tracking = new Uint8Array(buffer, 5);
        buffer.resize(4);
        assertDataCloneError(fixed);
        assertDataCloneError(tracking);

        // Growing the buffer again brings the views back in bounds.
        buffer.resize(8);
        assertView(structuredClone(fixed), 2, [0, 0, 0, 0], 8);

        const detached = new Uint8Array(4);
        structuredClone(detached.buffer, { transfer: [detached.buffer] });
        assertDataCloneError(detached);
    "#});
}

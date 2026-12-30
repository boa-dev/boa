# Parser accepts formal parameters in private class getters

## Summary

Boa currently accepts formal parameters in private class getter definitions, even though ECMAScript class getters must have an empty parameter list.

Public class getters correctly require `()`, but private getters incorrectly use the general formal-parameter parser.

## Reproduction

```js
class Example {
  get #value(argument) {}
}
```

Boa currently accepts this source, but it should produce a `SyntaxError`.

Additional invalid examples:

```js
class Example {
  get #value(argument = 1) {}
}

class Example {
  get #value({ argument }) {}
}

class Example {
  get #value(...arguments) {}
}

class Example {
  static get #value(argument) {}
}
```

## Expected behavior

All of the examples above should be rejected because getter definitions cannot declare parameters.

These forms should remain valid:

```js
class Example {
  get #value() {
    return 1;
  }
}

class Example {
  static get #value() {
    return 1;
  }
}
```

Ordinary private methods must continue to accept parameters:

```js
class Example {
  #method(argument) {
    return argument;
  }
}
```

## Actual behavior

Boa accepts:

```js
class Example {
  get #value(argument) {}
}
```

The standalone regression test fails on clean `main` with:

```text
expected invalid JavaScript: class Example { get #value(argument) {} }
test result: FAILED
```

This confirms that the parser currently accepts invalid private getter parameters.

## Root cause

The private getter parser calls `UniqueFormalParameters`, which allows general formal parameters:

```rust
let params =
    UniqueFormalParameters::new(false, false).parse(cursor, interner)?;
```

The public getter path already explicitly expects an empty parameter list. The private getter path should apply the same restriction.

## Proposed fix

Update the private getter parser to require an opening parenthesis immediately followed by a closing parenthesis, and construct an empty `FormalParameterList`.

The fix should apply to both:

- Instance private getters
- Static private getters

## Acceptance criteria

- Reject private getters with ordinary parameters.
- Reject private getters with default parameters.
- Reject private getters with destructuring parameters.
- Reject private getters with rest parameters.
- Reject private getters with trailing commas.
- Accept instance private getters with `()`.
- Accept static private getters with `()`.
- Preserve parameter support for ordinary private methods.
- Add parser regression tests.
- Ensure the existing parser test suite continues to pass.

## Verification

Run from the Boa repository root:

```powershell
cargo fmt --all -- --check
cargo test -p boa_parser --test private_class_getter_parameters -- --nocapture
```

The attached test screenshot shows the failing test on clean GitHub `main`, confirming the issue.

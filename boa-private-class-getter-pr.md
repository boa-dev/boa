# PR title

```text
fix(parser): reject parameters in private class getters
```

# PR description

## Summary

Private class getters incorrectly accept formal parameters in Boa.

ECMAScript getter definitions must have an empty parameter list. Public class getters already enforce this rule, but private getters were parsed using the general `UniqueFormalParameters` parser.

## Reproduction

Before this fix, Boa accepted:

```js
class Example {
  get #value(argument) {}
}
```

The following invalid forms were also accepted:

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

## Changes

- Require private instance getters to use `()`.
- Require static private getters to use `()`.
- Reject ordinary, default, destructuring, rest, and trailing-comma parameters.
- Preserve parameters for ordinary private methods.
- Add a standalone parser regression test.
- Include the related issue description in `boa-private-class-getter-parameters-issue.md`.

## Verification

```text
cargo fmt --all -- --check
cargo test -p boa_parser --test private_class_getter_parameters -- --nocapture
cargo test -p boa_parser
cargo clippy --all-features --all-targets -- -D warnings
cargo clippy --no-default-features
```

All checks pass.

Fixes #5907

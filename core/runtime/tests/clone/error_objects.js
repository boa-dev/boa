// https://html.spec.whatwg.org/multipage/structured-data.html#structuredserializeinternal

function assertHidden(object, key, value) {
  const desc = Object.getOwnPropertyDescriptor(object, key);
  assertEq(desc.value, value, `value of ${key}`);
  assertEq(desc.writable, true, `${key} should be writable`);
  assertEq(desc.enumerable, false, `${key} should not be enumerable`);
  assertEq(desc.configurable, true, `${key} should be configurable`);
}

// Every native error keeps its type and message.
for (const Type of [
  Error,
  EvalError,
  RangeError,
  ReferenceError,
  SyntaxError,
  TypeError,
  URIError,
]) {
  const original = new Type("boom");
  const clone = structuredClone(original);

  assertNEq(clone, original);
  assertEq(Object.getPrototypeOf(clone), Type.prototype);
  assertEq(Object.prototype.toString.call(clone), "[object Error]");
  assertHidden(clone, "message", "boom");
  assertEq(clone.stack, original.stack);
  assertEq(Object.hasOwn(clone, "cause"), false);
}

// The `name` property selects the type, and unknown names become `Error`.
{
  const renamed = new Error("x");
  renamed.name = "RangeError";
  assertEq(
    Object.getPrototypeOf(structuredClone(renamed)),
    RangeError.prototype,
  );

  const custom = new TypeError("x");
  custom.name = "CustomError";
  const clone = structuredClone(custom);
  assertEq(Object.getPrototypeOf(clone), Error.prototype);
  assertEq(clone.name, "Error");

  class Derived extends TypeError {}
  assertEq(
    Object.getPrototypeOf(structuredClone(new Derived("x"))),
    TypeError.prototype,
  );
  assertEq(
    Object.getPrototypeOf(structuredClone(new AggregateError([], "x"))),
    Error.prototype,
  );
}

// Only an own data property is used as the message, and it is converted to a string.
{
  assertEq(Object.hasOwn(structuredClone(new Error()), "message"), false);

  const number = new Error();
  number.message = 42;
  assertHidden(structuredClone(number), "message", "42");

  const getter = new Error();
  Object.defineProperty(getter, "message", { get: () => "getter" });
  assertEq(Object.hasOwn(structuredClone(getter), "message"), false);
}

// The cause is cloned as a value.
{
  const cause = { code: 7 };
  const clone = structuredClone(new Error("x", { cause }));
  assertNEq(clone.cause, cause);
  assertEq(clone.cause.code, 7);
  assertHidden(clone, "cause", clone.cause);

  assertHidden(
    structuredClone(new Error("x", { cause: undefined })),
    "cause",
    undefined,
  );

  const nested = structuredClone(
    new Error("x", { cause: new RangeError("y") }),
  );
  assertEq(Object.getPrototypeOf(nested.cause), RangeError.prototype);
  assertEq(nested.cause.message, "y");

  assertThrows(() => structuredClone(new Error("x", { cause: () => {} })));
}

// Identity and cycles are preserved.
{
  const error = new Error("x");
  error.cause = { error };
  const [first, second] = structuredClone([error, error]);
  assertEq(first, second);
  assertEq(first.cause.error, first);
}

// Other own properties are not cloned.
{
  const error = new Error("x");
  error.code = 5;
  assertEq(Object.hasOwn(structuredClone(error), "code"), false);
}

// Exceptions thrown by user code propagate.
{
  const badName = new Error("x");
  Object.defineProperty(badName, "name", {
    get() {
      throw new RangeError("name");
    },
  });
  assertThrows(() => structuredClone(badName));

  const badMessage = new Error();
  badMessage.message = {
    toString() {
      throw new RangeError("message");
    },
  };
  assertThrows(() => structuredClone(badMessage));
}

// A long chain of causes is subject to the same depth limit as other objects.
{
  function makeCauseChain(depth) {
    let error = new Error("root");
    for (let i = 0; i < depth; i++) {
      error = new Error("wrapper", { cause: error });
    }
    return error;
  }

  let error = structuredClone(makeCauseChain(100));
  for (let i = 0; i < 100; i++) {
    error = error.cause;
  }
  assertEq(error.message, "root");

  assertThrows(() => structuredClone(makeCauseChain(300)));
  assertThrows(() => structuredClone(makeCauseChain(10000)));
}

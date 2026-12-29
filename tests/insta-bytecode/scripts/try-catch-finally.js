// Regression test for try/catch/finally (see PR #5695 / issue #5648).
// An exception from `catch` must move into a register before `finally`
// runs. It is thrown again only if `finally` completes normally.
for (let i = 0; i < 3; ++i) {
  try {
    if (i === 0) continue;
    throw i;
  } catch (e) {
    if (i === 1) continue;
    throw e;
  } finally {
    try {
      throw "inner";
    } catch {}
    if (i === 2) break;
  }
}
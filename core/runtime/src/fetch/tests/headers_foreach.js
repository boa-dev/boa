// Shared by the Rust regression tests and the independent Node/CLI runner.
// No network requests: all cases operate on local Headers instances.
function testHeadersForEach(testCase) {
  function equal(actual, expected) {
    if (actual !== expected) {
      throw new Error(
        `Expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`,
      );
    }
  }

  const headers = new Headers([["a", "1"]]);
  const visited = [];
  function record(value, name, owner) {
    equal(owner, headers);
    visited.push([name, value]);
    if (visited.length > 4) throw new Error("Iteration did not terminate");
  }

  switch (testCase) {
    case "set": {
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        owner.set(name, "2");
      });
      equal(headers.get("a"), "2");
      equal(JSON.stringify(visited), '[["a","1"]]');
      break;
    }
    case "append": {
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        if (name === "a") owner.append("b", "2");
      });
      equal(headers.get("b"), "2");
      equal(JSON.stringify(visited), '[["a","1"],["b","2"]]');
      break;
    }
    case "delete": {
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        owner.delete(name);
      });
      equal(headers.has("a"), false);
      equal(JSON.stringify(visited), '[["a","1"]]');
      break;
    }
    case "delete_pending": {
      headers.append("b", "2");
      headers.append("c", "3");
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        if (name === "a") owner.delete("b");
      });
      equal(headers.has("b"), false);
      equal(JSON.stringify(visited), '[["a","1"],["c","3"]]');
      break;
    }
    case "delete_current": {
      headers.append("b", "2");
      headers.append("c", "3");
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        if (name === "a") owner.delete("a");
      });
      equal(headers.has("a"), false);
      equal(headers.get("b"), "2");
      // Web IDL refreshes the live pairs, then increments the index.
      equal(JSON.stringify(visited), '[["a","1"],["c","3"]]');
      break;
    }
    case "read_only": {
      const receiver = {};
      headers.forEach(function (value, name, owner) {
        equal(this, receiver);
        record(value, name, owner);
        equal(owner.get(name), value);
      }, receiver);
      equal(JSON.stringify(visited), '[["a","1"]]');
      break;
    }
    case "set_pending": {
      headers.append("b", "2");
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        if (name === "a") owner.set("b", "updated");
      });
      equal(JSON.stringify(visited), '[["a","1"],["b","updated"]]');
      break;
    }
    case "append_before": {
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        if (visited.length === 1) owner.append("0", "first");
      });
      // Inserting before the current index makes the current header run again.
      equal(JSON.stringify(visited), '[["a","1"],["a","1"]]');
      break;
    }
    case "combine": {
      headers.append("c", "3");
      headers.append("b", "");
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        if (name === "a") {
          owner.append("a", "another");
          owner.append("b", "2");
        }
      });
      equal(JSON.stringify(visited), '[["a","1"],["b",", 2"],["c","3"]]');
      break;
    }
    case "cookies": {
      headers.append("set-cookie", "first=1");
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        if (value === "first=1") owner.append(name, "second=2");
      });
      equal(
        JSON.stringify(visited),
        '[["a","1"],["set-cookie","first=1"],["set-cookie","second=2"]]',
      );
      break;
    }
    case "nested": {
      headers.append("b", "2");
      headers.forEach((value, name, owner) => {
        record(value, name, owner);
        if (name === "a") {
          owner.forEach((innerValue, innerName, innerOwner) => {
            equal(innerOwner, headers);
            innerOwner.set(innerName, innerValue + "!");
          });
        }
      });
      equal(JSON.stringify(visited), '[["a","1"],["b","2!"]]');
      break;
    }
    case "throw": {
      const sentinel = new Error("callback sentinel");
      let caught;
      try {
        headers.forEach(() => {
          throw sentinel;
        });
      } catch (error) {
        caught = error;
      }
      equal(caught, sentinel);
      // A thrown callback must also release the borrow.
      headers.set("a", "after catch");
      equal(headers.get("a"), "after catch");
      break;
    }
    default:
      throw new Error(`Unknown test case: ${testCase}`);
  }
}

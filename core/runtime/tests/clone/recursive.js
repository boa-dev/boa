// Recursive values must keep their shape and identity through `structuredClone`.

const array = [];
array.push(array);
const arrayClone = structuredClone(array);
assert(arrayClone !== array);
assert(arrayClone[0] === arrayClone);

const object = {};
object.self = object;
const objectClone = structuredClone(object);
assert(objectClone !== object);
assert(objectClone.self === objectClone);

const map = new Map();
map.set(map, map);
const mapClone = structuredClone(map);
assert(mapClone !== map);
assert(mapClone.get(mapClone) === mapClone);

const set = new Set();
set.add(set);
const setClone = structuredClone(set);
assert(setClone !== set);
assert(setClone.has(setClone));

// A cycle going through every container type.
const root = { list: [] };
const inner = new Map([["set", new Set([root])]]);
root.list.push(inner);
const rootClone = structuredClone(root);
assert(rootClone !== root);
assert(rootClone.list[0].get("set").has(rootClone));

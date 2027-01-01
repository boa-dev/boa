import { answer, double } from "./dep.js";

export const result = double(answer);
export const counter = new Counter(globalThis.api, "from-module");

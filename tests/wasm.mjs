// Exercise the actual publication directory, including its copied examples.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import init, { query, rewrite } from "../site/pkg/sysapps.js";

await init({ module_or_path: readFileSync("site/pkg/sysapps_bg.wasm") });
const sample = name => readFileSync("site/examples/" + name + ".hymeko", "utf8");
const host = sample("host");
const investigate = sample("investigate");

assert.match(query(host, investigate), /launcher = runner, \?process = encoder$/);
assert.equal(query(host + "\n@frame <progress> { (+ video); }", investigate), "(no matches)");
assert.equal(query(rewrite(host, sample("mark")), sample("inspect")), "?job = export_job, ?process = encoder");
assert.match(readFileSync("site/index.html", "utf8"), /id="pattern-lab"/);
console.log("WebAssembly query, negative evidence and rewrite passed.");

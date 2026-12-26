import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

// wasm-bindgen invokes the Rust test harness on module initialization.
const wasm = process.argv[2];
const output = `${wasm}.node`;
execFileSync(
    "wasm-bindgen",
    ["--target", "nodejs", "--out-dir", output, "--out-name", "startup", wasm],
    { stdio: "inherit" },
);
await import(pathToFileURL(join(output, "startup.js")));

let failed = false;
const timer = setTimeout(() => {
    console.error("an asynchronous test timed out");
    process.exit(1);
}, 10_000);
for (const [name, task] of globalThis.asyncTests ?? []) {
    try {
        await task;
        console.log(`async test ${name} ... ok`);
    } catch (error) {
        failed = true;
        console.error(`async test ${name} ... FAILED`, error);
    }
}
clearTimeout(timer);
// Ports with listeners keep Node alive.
process.exit(failed ? 1 : 0);

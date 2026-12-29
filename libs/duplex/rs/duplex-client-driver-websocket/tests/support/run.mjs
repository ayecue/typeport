import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";

const server = spawn(
    "cargo",
    ["run", "--locked", "--quiet", "-p", "duplex-provider-driver-websocket", "--example", "websocket-provider"],
    { stdio: ["pipe", "pipe", "inherit"] },
);
const exit = once(server, "exit");

try {
    const lines = createInterface({ input: server.stdout });
    const [line] = await Promise.race([once(lines, "line"), exit]);
    if (typeof line !== "string" || !line.startsWith("listening ws://")) {
        throw new Error(`WebSocket provider failed to start: ${line}`);
    }

    execFileSync("wasm-bindgen-test-runner", process.argv.slice(2), {
        env: { ...process.env, DUPLEX_PROVIDER_URL: line.slice("listening ".length) },
        stdio: "inherit",
    });
} finally {
    server.stdin.end();
    const [code] = await exit;
    if (code !== 0) throw new Error(`WebSocket provider exited with code ${code}`);
}

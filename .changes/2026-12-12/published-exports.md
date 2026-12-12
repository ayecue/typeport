---
ts/@typeport/typedef-core: patch
ts/@typeport/typecast-core: patch
ts/@typeport/typecast-binary: patch
ts/@typeport/typecast-json: patch
ts/@typeport/typecast-stream: patch
ts/@typeport/emitter: patch
ts/@typeport/handle-error: patch
ts/@typeport/duplex-core: patch
ts/@typeport/duplex-driver-http: patch
ts/@typeport/duplex-driver-stream: patch
ts/@typeport/duplex-driver-websocket: patch
ts/@typeport/duplex-driver-worker: patch
---

The published `exports` name only the files of the package: the `source` condition, which pointed at `src/index.ts`,
a file the package doesn't contain, is gone. Bundlers and test runners that resolve `source`, such as Vite and Vitest
with that condition, failed with `Failed to resolve entry for package`.

# duplex-driver-websocket

## 0.2.0 · 2026-12-13

Bundlers can now remove modules with unused exports (`"sideEffects": false`).

## 0.1.2 · 2026-12-12

The published `exports` name only the files of the package: the `source` condition, which pointed at `src/index.ts`,
a file the package doesn't include, was removed. Bundlers and test runners that resolve `source`, such as Vite and
Vitest with that condition, failed with `Failed to resolve entry for package`.

## 0.1.0 · 2026-12-12

First release.

# duplex-test-support

## 0.1.1 · 2026-12-12

First release on crates.io, for the tests of other projects: the in-memory driver `Memory`, the manual clock and
scheduler, the frame codec, the binary helpers, the fixture protocols, and `GeneratedFolder`, which checks generated
files and rewrites them under `UPDATE_TS`, `UPDATE_CS`, `UPDATE_RS` or, with `create_greyscript`, `UPDATE_GREYSCRIPT`.
The helpers that read the fixture files of the typeport repository panic outside it instead of failing to compile.

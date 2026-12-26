# duplex-transport-stream

## 1.0.0 · 2026-12-25

### Minor changes

- Read and write length-delimited records over Node streams. Both roles share `StreamDriver` for framing, read suspension and tracked write completion.

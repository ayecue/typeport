# duplex-client-strategy-batch

## 1.0.0 · 2026-12-29

### Minor changes

- Configure ordered sends and prompt flushes for client messages with `ClientBatchPolicy`. The ordered strategy plans batches. The transport accounts for bytes across all routes.

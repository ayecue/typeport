# duplex-transport-worker

## 1.0.0 · 2026-12-25

### Minor changes

- Share port ownership, bootstrap messages and write acknowledgments between worker drivers. `WorkerBootstrap` lets a worker register channels before input starts. Direct worker connections can omit the relay package.

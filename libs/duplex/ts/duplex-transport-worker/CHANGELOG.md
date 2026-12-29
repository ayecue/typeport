# duplex-transport-worker

## 1.0.0 · 2026-12-29

### Minor changes

- Share port ownership, bootstrap messages and write acknowledgments between worker drivers. `WorkerBootstrap` lets a worker register channels before input starts. Direct worker connections can omit the relay package.

- Use `WorkerBootstrap.accept` or `WorkerBootstrap.listen` to receive transferred ports. `findPortTransport` looks up a port by channel and `findTransport` falls back to the local transport. A second `PortDriver` can take over only an idle, unsecured port after its channels close and writes drain.

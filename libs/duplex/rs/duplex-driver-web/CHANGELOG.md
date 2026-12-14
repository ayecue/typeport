# duplex-driver-web

## 0.2.0 · 2026-12-13

**Breaking:** the side that is a worker, `WorkerScope`, `WorkerListener` and `EventLoop`, is behind the new feature
`worker`, which is off by default; a worker enables it (`duplex-driver-web = { version = "0.2", features =
["worker"] }`). `PostMessageDriver` and `MessageTarget` need no feature, and without `worker` the crate no longer
depends on `futures-channel`, `futures-core` or `typecast-binary`.

## 0.1.0 · 2026-12-12

First release.

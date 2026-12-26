# duplex-provider-driver-stream

## 1.0.0 · 2026-12-25

### Minor changes

- `ProviderStream::accept` accepts a TCP connection for Duplex providers. `prepare` and `prepare_tcp` adopt an existing byte stream or socket. Each returns a `PreparedTransport`; register channels before calling `start`. `Server::serve_tcp` serves connections on a `WorkerPool` and starts each transport after its callback has registered the channels.

  The `stdio` feature adds `prepare_stdio`, and `prepare_reserved_stdio`, which keeps stray prints out of the transport. The `security` feature adds Noise encryption.

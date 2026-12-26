# duplex-client-driver-stream

## 1.0.0 · 2026-12-25

### Minor changes

- `ClientStream::connect` opens a TCP connection for Duplex clients. `prepare` and `prepare_tcp` adopt an existing byte stream or socket. Each returns a `PreparedTransport`; register channels before calling `start`.

  The `stdio` feature adds `prepare_stdio`, and `prepare_reserved_stdio`, which keeps stray prints out of the transport. The `security` feature adds Noise encryption.

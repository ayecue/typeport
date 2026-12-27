# Typeport.Duplex.Transport.Http.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- Both HTTP drivers share `HttpMode`, binary and event readers and receive cursors. Choose `LongPoll`, `Events` or `Stream` on both peers. Only the peer’s receive cursor releases replay space.

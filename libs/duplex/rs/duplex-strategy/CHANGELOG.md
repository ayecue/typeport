# Changelog

## 1.0.0 · 2026-12-25

### Minor changes

- Use `Strategy` and `FrameStorage` to manage pending notifications separately from `OrderedPlanner`. The transport owns the encoded bytes.

- Ordered writes share a byte budget with delivery strategies. Frames accepted during selection precede any ordered write made by the callback. A full destination makes the sender wait or rejects the send with `Overload`.

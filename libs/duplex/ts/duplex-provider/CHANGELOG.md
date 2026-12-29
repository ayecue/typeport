# Changelog

## 1.0.0 · 2026-12-29

### Minor changes

- Use the generated `ProviderChannel` with a provider driver. Use `HandshakeDenial.create` to deny an open. Only provider bindings include migration adapters.

- Providers activate a session when its acknowledgment commits. Repeated opens cannot replace a pending acceptance, and queued messages cannot cross into a replacement session.

- If an exchange ends while an iterator or codec runs, the writer discards the uncommitted item and reports the error. A request can receive a reply as soon as its first frame commits.

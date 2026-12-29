# duplex-provider-strategy

## 1.0.0 · 2026-12-29

### Minor changes

- Implement custom delivery for the messages that a provider sends. `Sender` registers a strategy and binds it to a notification declared `snapshot by`, and `Delivery` submits and invalidates its values. `ProviderChannel::sender()` returns a sender for the current connection; it cannot be used on a later one.

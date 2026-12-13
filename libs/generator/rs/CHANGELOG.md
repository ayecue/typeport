# typeport-generator-rs

## 0.1.3 · 2026-12-13

A generated Rust protocol module contains only its local peer's send trait: the provider's module no longer has the
client's `<Client>Channel` trait or its impl for `Channel<Client, D, C>`, and the client's module no longer has the
provider's. Both peers' `Peer` impls stay, since a channel accesses the remote peer through `Peer::Remote`.

## 0.1.0 · 2026-12-12

First release.

# duplex-client-strategy

The client delivery interface for custom strategies. `ClientChannel::sender()` in
`duplex-client` returns a `ClientSender` for the current connection. It cannot be used
on a later one. Implement the algorithm once using `duplex-strategy`, register it on
the transport, then bind it to a declared outgoing snapshot with `Sender::bind_delivery`.
Offer and invalidate values through `Delivery`. The transport owns its storage and
statistics.

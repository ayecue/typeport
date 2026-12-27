# duplex-relay

## 1.0.0 · 2026-12-25

### Minor changes

- Forward a route between a transport and a local port without loading either channel role. Relays require tracked writes and pause reads where supported while the destination is full.

- Use `Relay.attach(transport, channelId, localRole, bundle).port` to obtain the message port. Relay attachment and `drain` require a driver that tracks write completion.

- Relays reserve room for the entire batch before forwarding any slice. If the destination cannot accept it, forwarding waits and the relay pauses reads where supported.

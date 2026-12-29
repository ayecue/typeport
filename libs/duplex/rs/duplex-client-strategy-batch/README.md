# duplex-client-strategy-batch

Clients [batch sends](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#batching-and-completion) automatically. `send_with` overrides the bundle for one message. `send_prompt` requests an earlier flush only after connection. Before `Ack`, sends wait in a bounded queue for the negotiated minor check.

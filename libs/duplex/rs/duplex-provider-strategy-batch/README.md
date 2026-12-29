# duplex-provider-strategy-batch

Providers [batch ordered sends](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#batching-and-completion) by default. Use `send_with` to choose a bundle or `send_prompt` to flush sooner on an active session. Queued messages use the negotiated minor or the older major’s migration.

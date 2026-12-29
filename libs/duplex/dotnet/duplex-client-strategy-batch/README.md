# Typeport.Duplex.Client.Strategy.Batch

`ClientChannel` installs `ClientBatchPolicy` for ordered and prompt sends. It enforces declared message limits unless `ChannelOptions.SkipValidation` is true.

After negotiation the policy selects which queued messages to copy, re-encode for an earlier minor version or reject. A send rejected with `Overload` leaves no queued copy.

`netstandard2.1` · [Typeport.Duplex.Client.Strategy.Batch.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)

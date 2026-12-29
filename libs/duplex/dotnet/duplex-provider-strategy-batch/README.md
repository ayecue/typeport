# Typeport.Duplex.Provider.Strategy.Batch

`ProviderChannel` installs `ProviderBatchPolicy` for ordered and prompt sends. Declared message limits apply to frames sent by the client. The provider checks them on receipt.

The policy rejects queued messages unavailable in the negotiated version and selects re-encoding for older minor versions. A send rejected with `Overload` leaves no queued copy.

`netstandard2.1` · [Typeport.Duplex.Provider.Strategy.Batch.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)

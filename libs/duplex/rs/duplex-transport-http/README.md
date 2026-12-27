# Duplex HTTP codecs

Keep incomplete [binary records](https://github.com/ayecue/typeport/blob/main/libs/duplex/SPEC.md#http-transport) between chunks: `Records::take` leaves them untouched. `Events::read` buffers partial events internally. At EOF, reject leftover binary input or a false `events.is_complete()`.

# Duplex HTTP codecs

Both HTTP drivers use these mode descriptors, transport identifiers, cursor headers, binary
record envelopes and server-sent event codecs. `Records::take` leaves partial input untouched;
`Events::read` consumes chunks incrementally. A response ending with remaining binary input
or an incomplete event is invalid.

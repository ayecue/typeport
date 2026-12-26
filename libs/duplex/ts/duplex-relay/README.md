# @typeport/duplex-relay

`Relay.attach(transport, channelId, localRole, bundle)` forwards one channel of a transport to a `MessagePort`.
The optional bundle defaults to `Bundle.COMMON`. Attach before starting a prepared transport, or attach a new
route to a running transport.

```ts
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Relay } from '@typeport/duplex-relay';
import { Transport } from '@typeport/duplex-transport';

const owner = Transport.prepare(driver);
const relay = Relay.attach(owner.transport, channelId, Role.Provider);
owner.start();
// Transfer relay.port to the worker or give it to the local port driver.
// When the route is no longer needed:
relay.close(ErrorCode.ClosedChannel);
await owner.transport.drain();
```

The local role is the sender on the shared transport. The driver must support that role and tracked writes.
Each direction accepts one batch at a time. The port source waits for `duplex:received` until the last
corresponding driver record completes. In the reverse direction, all routes on the reader can pause until the
port acknowledges receipt. A second batch on the blocked route closes it with `Overload`.

`close` releases the port, finishes the current batch, and sends a final `Close` for a live connection.
Wait for `drain()` before reusing a route with outstanding output. Disposing the transport aborts all routes.

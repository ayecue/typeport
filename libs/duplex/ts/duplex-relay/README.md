# @typeport/duplex-relay

Forward one channel to a [worker](https://github.com/ayecue/typeport/blob/main/libs/duplex/ts/README.md#workers) or local `MessagePort` driver. Choose the role that sends on the shared transport. Its driver must support that role and track write completion. Attach before startup or while running.

```ts
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Relay } from '@typeport/duplex-relay';

const relay = Relay.attach(transport, channelId, Role.Provider);
// Give relay.port to the worker. When the route is done:
relay.close(ErrorCode.ClosedChannel);
await transport.drain();
```

The fourth argument defaults to `Bundle.COMMON`. Allow [one batch per direction](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#relays). The port gets `duplex:received` after the last driver write completes. Waiting for the port’s receipt pauses shared reads. A second batch on a blocked route closes it with `Overload`.

`close()` releases the port, finishes pending output and sends `Close` for a live session. Drain before reusing the route. Disposing the transport aborts every route.

import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { Transport } from '@typeport/duplex-transport';
import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import { PortDriver } from '@typeport/duplex-transport-worker';

export function createPlainTransport(port: MessagePort): Transport {
  return startTransport(new PortDriver(port, [clientWorkerAttachment]));
}

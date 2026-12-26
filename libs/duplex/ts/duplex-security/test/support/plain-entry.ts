import { startTransport } from '../../../duplex-channel/test/support/transport.js';
import { Transport } from '@typeport/duplex-transport';
import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import { PortDriver } from '@typeport/duplex-transport-worker';

export function createPlainTransport(port: MessagePort): Transport {
  return startTransport(new PortDriver(port, [clientWorkerAttachment]));
}

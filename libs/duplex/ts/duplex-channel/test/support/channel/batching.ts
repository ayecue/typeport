import { PassThrough } from 'node:stream';
import { RuntimeScheduler } from '@typeport/duplex-transport';
import { StreamDriver } from '@typeport/duplex-transport-stream';

import { clientStreamAttachment } from '@typeport/duplex-client-driver-stream';
import { providerStreamAttachment } from '@typeport/duplex-provider-driver-stream';
import { UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { type BatchCounter, type Counter, STREAM_OPTIONS, WINDOW } from '../streams.js';

export function connect(counter: Counter | BatchCounter, streamWindow = WINDOW) {
  const requests = new PassThrough();
  const replies = new PassThrough();
  const client = StreamDriver.createFromStreams(replies, requests, [clientStreamAttachment]);
  const provider = StreamDriver.createFromStreams(requests, replies, [providerStreamAttachment]);
  const clientOwner = client.prepare();
  const scheduler = new RuntimeScheduler();
  const providerOwner = provider.prepare({ scheduler });
  const calculator = new CalculatorChannel(providerOwner.transport, {
    ...STREAM_OPTIONS,
    streamWindow,
    routers: [counter]
  });
  const user = new UserChannel(clientOwner.transport, { ...STREAM_OPTIONS, streamWindow });

  providerOwner.start();
  clientOwner.start();

  return { user, calculator, client, provider, scheduler };
}

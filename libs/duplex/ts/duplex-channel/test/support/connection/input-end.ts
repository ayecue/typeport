import { once } from 'node:events';
import { PassThrough } from 'node:stream';
import { type ErrorCode, Role } from '@typeport/duplex-core';
import { LengthEnvelope } from '@typeport/typecast-binary';
import { RecordStream } from '@typeport/typecast-stream';

import { ClientStreamDriver } from '@typeport/duplex-client-driver-stream';
import { LogLevel, createEventLog } from '@typeport/duplex-event-log';
import { collectTransportMetrics } from '@typeport/duplex-metrics-transport';
import { providerStreamAttachment } from '@typeport/duplex-provider-driver-stream';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { Sum, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  CalculatorChannel,
  CalculatorRouter,
  type Log
} from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  ack,
  CONNECTION,
  createBatch,
  NO_CHECKS,
  NO_CONNECTION,
  open
} from '@typeport/duplex-test-support/harness/channel';
import { encode, type TestFrame } from '@typeport/duplex-test-support/harness/frames';
import { createNotificationSequence } from '../order.js';
import { PEER_CLOSE } from './lifecycle.js';

export function createStream() {
  const input = new PassThrough();
  const output = new PassThrough();
  const scheduler = new TurnScheduler();
  const { transport, start } = ClientStreamDriver.adopt(input, output, {
    additionalAttachments: [providerStreamAttachment],
    transport: { scheduler, metrics: collectTransportMetrics, logger: createEventLog({ level: LogLevel.Information }) }
  });
  const calculator = new CalculatorChannel(transport, NO_CHECKS);
  const user = new UserChannel(transport, NO_CHECKS);
  const events: (string | ErrorCode)[] = [];
  const write = (from: Role, connection: number, ...frames: TestFrame[]) => {
    input.write(RecordStream.enclose(LengthEnvelope.instance, encode(createBatch(from, connection, ...frames))));
  };

  start();
  scheduler.drainDeferred();
  write(Role.Client, NO_CONNECTION, open());
  write(Role.Provider, NO_CONNECTION, ack());
  scheduler.drainDeferred();
  calculator.use(
    new (class extends CalculatorRouter {
      override handleLog(message: Log): void {
        events.push(message.text);
        scheduler.now += 2;
      }
    })()
  );
  calculator.subscribeClose(({ reason }) => events.push(reason));
  calculator.subscribeHandshake(() => events.push('handshake'));

  return { input, scheduler, transport, calculator, user, events, write };
}

/** Ends the input while a Close for the given connection follows more notifications than one turn dispatches. */
export async function createEndedStream(closedConnection: number) {
  const fixture = createStream();
  const { input, scheduler, user, write } = fixture;
  const { stream, response } = user.send(new Sum());
  const outcome = response.catch((error: unknown) => error);

  scheduler.drainDeferred();
  scheduler.runCycle();
  write(Role.Provider, CONNECTION, ...createNotificationSequence(1025));
  write(Role.Provider, closedConnection, PEER_CLOSE);

  const end = once(input, 'end');

  input.end();
  await end;

  return { ...fixture, stream, outcome };
}

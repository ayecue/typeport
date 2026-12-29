import { expect, vi } from 'vitest';

import { ErrorCode } from '@typeport/duplex-core';
import { getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { SecurityRole } from '@typeport/duplex-security';
import {
  CLIENT_IDENTITY,
  createIdentifiedSecurity,
  PROVIDER_IDENTITY
} from '@typeport/duplex-test-support/harness/security';
import type { RouteContext } from '../../../src/index.js';
import { Add, Count, Log, UserChannel, UserRouter } from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  CalculatorChannel,
  CalculatorRouter,
  Confirm
} from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { Adder, MemoryLink } from '@typeport/duplex-test-support/harness/channel';
import { deliverAll, monitoring, type Configuration } from '../monitoring.js';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

export async function runDeterministicWorkload(config: Configuration, secure: boolean) {
  const link = new MemoryLink();
  const { transportOptions, channelOptions } = monitoring(config);
  const options = { ...transportOptions, scheduler: link.scheduler };
  const clientTransport = startTransport(
    link.client,
    secure
      ? {
          ...options,
          security: createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY, true)
        }
      : options
  );
  const providerTransport = startTransport(
    link.provider,
    secure
      ? {
          ...options,
          security: createIdentifiedSecurity(SecurityRole.Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY, true)
        }
      : options
  );
  const callbacks: string[] = [];
  const user = new UserChannel(clientTransport, channelOptions).use(
    new (class extends UserRouter {
      override handleConfirm(request: Confirm): boolean {
        callbacks.push(request.question);

        return true;
      }
    })()
  );
  const calculator = new CalculatorChannel(providerTransport, channelOptions).use(
    new Adder(),
    new (class extends CalculatorRouter {
      override handleLog(message: Log): void {
        callbacks.push(message.text);
      }

      override handleCount(request: Count, _stream: unknown, _next: unknown, context: RouteContext): Promise<bigint> {
        context.signal.addEventListener('abort', () => callbacks.push(`timeout:${request.to}`));

        return new Promise(() => {});
      }
    })()
  );

  calculator.subscribeAck(() => callbacks.push('provider:ack'));
  user.subscribeAck(() => callbacks.push('client:ack'));
  user.subscribeClose(({ reason }) => callbacks.push(`client:${ErrorCode[reason]}`));
  calculator.subscribeClose(({ reason }) => callbacks.push(`provider:${ErrorCode[reason]}`));
  await deliverAll(link);

  const sumPromise = user.send(new Add({ a: 19n, b: 23n }));
  const confirmPromise = calculator.send(new Confirm({ question: 'ok?' }));

  user.send(new Log({ text: 'hello' }));
  await deliverAll(link);

  const [sum, confirmed] = await Promise.all([sumPromise, confirmPromise]);

  const stagger = 10;
  const first = user.send(new Count({ to: 1 }));

  await deliverAll(link);
  vi.advanceTimersByTime(stagger);

  const second = user.send(new Count({ to: 2 }));

  await deliverAll(link);
  vi.advanceTimersByTime(Count.timeout - stagger - 1);
  expect(callbacks).not.toContain('timeout:1');
  vi.advanceTimersByTime(1);
  await deliverAll(link);
  await expect(first.start()).rejects.toMatchObject({ code: ErrorCode.Timeout });
  expect(callbacks.at(-1)).toBe('timeout:1');
  vi.advanceTimersByTime(stagger);
  await deliverAll(link);
  await expect(second.start()).rejects.toMatchObject({ code: ErrorCode.Timeout });

  // Compare both directions while the two receivers are still subscribed.
  if (config.transport) {
    const client = getTransportMetrics(clientTransport)!.read();
    const provider = getTransportMetrics(providerTransport)!.read();

    expect(client.recordsCompleted).toBeUndefined();
    expect(provider.submissionFailures).toBeUndefined();
    expect(client.recordsSubmitted + provider.recordsSubmitted).toBe(link.deliveredBatches.length);
    expect(client.bytesSubmitted).toBe(provider.bytesReceived);
    expect(provider.bytesSubmitted).toBe(client.bytesReceived);
    expect(client.bytesSubmitted + provider.bytesSubmitted).toBe(
      link.deliveredBatches.reduce((total, batch) => total + batch.byteLength, 0)
    );
  }

  user.close(ErrorCode.ClosedChannel);
  await deliverAll(link);

  return {
    clientTransport,
    providerTransport,
    user,
    calculator,
    sum,
    confirmed,
    callbacks,
    wireBatches: link.deliveredBatches
  };
}

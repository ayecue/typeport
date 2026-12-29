import { Requirement, Violation } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { ChannelOptions, IncomingStream, NextHandler, RouteContext } from '../../src/index.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Phase, Quotient, Step } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { MemoryLink, NO_CHECKS, settle } from '@typeport/duplex-test-support/harness/channel';

export async function exchangeMessages(link: MemoryLink): Promise<void> {
  for (let round = 0; round < 4; round++) {
    await settle();
    link.deliver();
  }
}

export const SKIP_VALIDATION: ChannelOptions = { ...NO_CHECKS, skipValidation: true };

export function createValidationError(path: number[], requirement: Requirement): ChannelError<never> {
  return ChannelError.createInvalid(new Violation({ path, requirement }));
}

export function createConnectedChannels(user: ChannelOptions = NO_CHECKS, calculator: ChannelOptions = NO_CHECKS) {
  const link = new MemoryLink();
  const handledMessages: unknown[] = [];
  const retainedStreams: IncomingStream<void, bigint>[] = [];
  const channel = new provider.CalculatorChannel(link.providerTransport, calculator).use(
    new (class extends provider.CalculatorRouter {
      override handleDivide(message: provider.Divide): Quotient {
        handledMessages.push(message);

        return new Quotient.Exact({ value: message.dividend / message.divisor });
      }

      override handleCount(message: provider.Count): Promise<bigint> {
        handledMessages.push(message);

        return new Promise(() => undefined);
      }

      override handleSum(
        _message: provider.Sum,
        items: IncomingStream<void, bigint>,
        _next: NextHandler<bigint>,
        _context: RouteContext
      ): Promise<bigint> {
        retainedStreams.push(items);

        return new Promise(() => undefined);
      }
    })()
  );
  const userChannel = new client.UserChannel(link.clientTransport, user);

  link.deliver();

  return { link, user: userChannel, calculator: channel, handledMessages, retainedStreams };
}

export function createProgress(...names: string[]): provider.Progress {
  return new provider.Progress({
    phase: Phase.Active,
    doneShare: null,
    steps: names.map((name) => new Step({ name, result: null })),
    counts: {}
  });
}

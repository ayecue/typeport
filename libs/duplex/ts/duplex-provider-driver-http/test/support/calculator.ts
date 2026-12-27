import { ChannelError, type Transport } from '@typeport/duplex-transport';
import type { IncomingStream, ResponseWriter } from '@typeport/duplex-channel';

import type { ConnectionScope } from '../../src/index.js';
import {
  type Add,
  CalculatorChannel,
  CalculatorRouter,
  type Count,
  type Divide,
  DivisionFailure,
  type Log,
  Phase,
  Progress,
  Quotient,
  type Sum
} from '@typeport/duplex-test-support/fixtures/calculator.provider';

/** Behaves like the calculator of the Rust example. */
class CalculatorService extends CalculatorRouter {
  channel: CalculatorChannel | undefined;

  override handleLog(message: Log): void {
    this.channel!.send(
      new Progress({ phase: Phase.Active, doneShare: null, steps: [], note: message.text, counts: {} })
    );
  }

  override handleAdd(message: Add): bigint {
    return message.a + message.b;
  }

  override handleDivide(message: Divide): Quotient {
    if (message.divisor === 0n) throw ChannelError.fail(DivisionFailure.ByZero);

    const value = message.dividend / message.divisor;
    const remainder = message.dividend % message.divisor;

    return remainder === 0n ? new Quotient.Exact({ value }) : new Quotient.WithRemainder({ value, remainder });
  }

  override async handleCount(message: Count, stream: ResponseWriter<Phase, number>): Promise<bigint> {
    let sum = 0n;

    stream.start(Phase.Active);

    for (let item = 1; item <= message.to; item++) {
      await stream.send(item);
      sum += BigInt(item);
    }

    return sum;
  }

  override async handleSum(_: Sum, terms: IncomingStream<void, bigint>): Promise<bigint> {
    let sum = 0n;

    for await (const term of terms) sum += term;

    return sum;
  }
}

export function serveCalculator(transport: Transport, observe?: (channel: CalculatorChannel) => void): ConnectionScope {
  const service = new CalculatorService();
  const channel = new CalculatorChannel(transport, { healthCheck: false, routers: [service] });

  service.channel = channel;
  observe?.(channel);

  return { dispose: () => channel.close() };
}

import type { ResponseWriter } from '@typeport/duplex-channel';
import { ChannelError } from '@typeport/duplex-transport';
import {
  type Add,
  CalculatorRouter,
  type Count,
  type Divide,
  DivisionFailure,
  Phase,
  Quotient
} from '../../../duplex-channel/test/calculator.provider.generated.js';

export class Calculator extends CalculatorRouter {
  override handleAdd({ a, b }: Add): bigint {
    if (a < 0n) throw new Error(`refused ${a}`);

    return a + b;
  }

  override handleDivide({ dividend, divisor }: Divide): Quotient {
    if (divisor === 0n) throw ChannelError.fail(DivisionFailure.ByZero);

    return new Quotient.Exact({ value: dividend / divisor });
  }

  override async handleCount({ to }: Count, stream: ResponseWriter<Phase, number>): Promise<bigint> {
    stream.start(Phase.Active);
    for (let item = 1; item <= to; item++) await stream.send(item);

    return BigInt(to);
  }
}

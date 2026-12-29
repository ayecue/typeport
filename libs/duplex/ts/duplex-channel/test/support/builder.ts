import type { NextHandler, RouteContext } from '../../src/index.js';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';

/** Builds responses only once a test starts them. */
export class ControlledBuilder extends provider.CalculatorRouter {
  readonly starts: (() => void)[] = [];
  builtCount = 0;

  override handleAdd({ a, b }: provider.Add, _next: NextHandler<bigint>, context: RouteContext): Promise<bigint> {
    return new Promise((resolve) => {
      this.starts.push(() => resolve(context.respondWith(() => this.#build(a + b))));
    });
  }

  #build(sum: bigint): bigint {
    this.builtCount++;

    return sum;
  }
}

import { do_not_optimize } from 'mitata';

import * as client from '../../test/calculator.client.generated.js';
import * as provider from '../../test/calculator.provider.generated.js';
import { Bundle } from '@typeport/duplex-transport';
import type { BenchGroup } from '../case.js';
import { createConnectedPair } from '../support/link.js';

class Adder extends provider.CalculatorRouter {
  override handleAdd(message: provider.Add): bigint {
    return message.a + message.b;
  }
}

class AsyncAdder extends provider.CalculatorRouter {
  override async handleAdd(message: provider.Add): Promise<bigint> {
    return message.a + message.b;
  }
}

const ADD = new client.Add({ a: 1n, b: 2n });

function createBurstCase(count: number): BenchGroup['cases'][number] {
  return {
    name: `${count} at once`,
    async createIteration() {
      const { user } = await createConnectedPair(new Adder());

      return async () => {
        const sentRequests: Promise<bigint>[] = new Array(count);

        for (let index = 0; index < count; index++) sentRequests[index] = user.send(ADD);
        do_not_optimize(await Promise.all(sentRequests));
      };
    }
  };
}

function createKeyedBurstCase(count: number): BenchGroup['cases'][number] {
  return {
    name: `${count} at once, each in a bundle of its own`,
    async createIteration() {
      const { user } = await createConnectedPair(new Adder());

      return async () => {
        const sentRequests: Promise<bigint>[] = new Array(count);

        for (let index = 0; index < count; index++)
          sentRequests[index] = user.send(ADD, { bundle: Bundle.createWithKey(index + 1) });
        do_not_optimize(await Promise.all(sentRequests));
      };
    }
  };
}

export const requests: BenchGroup = {
  name: 'a message and its response',
  cases: [
    {
      name: 'one, synchronous handler',
      async createIteration() {
        const { user } = await createConnectedPair(new Adder());

        return async () => do_not_optimize(await user.send(ADD));
      }
    },
    {
      name: 'one, asynchronous handler',
      async createIteration() {
        const { user } = await createConnectedPair(new AsyncAdder());

        return async () => do_not_optimize(await user.send(ADD));
      }
    },
    createBurstCase(128),
    createBurstCase(8192),
    createKeyedBurstCase(1024)
  ]
};

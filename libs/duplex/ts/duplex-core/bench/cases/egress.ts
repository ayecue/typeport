import { do_not_optimize } from 'mitata';

import { Egress } from '../../src/transport/egress.js';
import * as client from '../../test/calculator.client.generated.js';
import * as provider from '../../test/calculator.provider.generated.js';
import { ROUTE, write } from '../../test/support/egress.js';
import type { BenchCase, BenchGroup } from '../case.js';
import { createConnectedPair } from '../support/link.js';

export class Confirmer extends client.UserRouter {
  override handleConfirm(message: client.Confirm): boolean {
    return message.question.endsWith('?');
  }
}

export function createConfirm(bytes: number): provider.Confirm {
  return new provider.Confirm({ question: `${'x'.repeat(bytes - 1)}?` });
}

function createConfirmCase(name: string, createRequest: () => provider.Confirm): BenchCase {
  return {
    name,
    async createIteration() {
      const { user, calculator } = await createConnectedPair();
      const request = createRequest();

      user.use(new Confirmer());

      return async () => {
        if (!(await calculator.send(request))) throw new Error('incomplete request');
      };
    }
  };
}

export const fragmentation: BenchGroup = {
  name: 'fragmentation',
  cases: [
    createConfirmCase('a 32 byte request', () => createConfirm(32)),
    // A 64 KiB question plus its frame header needs a second batch.
    ...[4, 32, 63, 64, 65, 256, 4095, 4096, 4097].map((size) =>
      createConfirmCase(`a ${size} KiB request`, () => createConfirm(size * 1024))
    ),
    createConfirmCase(
      'a 256 KiB multibyte request',
      () => new provider.Confirm({ question: `${'界'.repeat((256 * 1024 - 1) / 3)}?` })
    )
  ]
};

function createBurstCase(name: string, largeIndex?: number): BenchCase {
  return {
    name,
    async createIteration() {
      const { user, calculator } = await createConnectedPair();
      const requests = Array<provider.Confirm>(128).fill(createConfirm(32));

      user.use(new Confirmer());
      if (largeIndex !== undefined) requests.splice(largeIndex, 0, createConfirm(1024 * 1024));

      return async () => {
        const responses = await Promise.all(requests.map((request) => calculator.send(request)));

        if (!responses.every(Boolean)) throw new Error('incomplete request');
      };
    }
  };
}

export const bursts: BenchGroup = {
  name: 'request bursts',
  cases: [
    createBurstCase('128 small requests'),
    createBurstCase('1 MiB then 128 small requests', 0),
    createBurstCase('128 small requests then 1 MiB', 128)
  ]
};

function createFramesCase(count: number, bytes: number): BenchCase {
  return {
    name: `${count} × ${bytes} bytes`,
    createIteration() {
      const egress = new Egress();
      const route = { ...ROUTE, connection: 5 };
      const payload = new Uint8Array(bytes).fill(3);

      return () => {
        for (let index = 0; index < count; index++) write(egress, route, payload);
        while (!egress.isEmpty) egress.flush(do_not_optimize);
      };
    }
  };
}

export const egress: BenchGroup = {
  name: 'egress',
  cases: [
    createFramesCase(1, 8),
    createFramesCase(1, 4096),
    createFramesCase(1, 64000),
    createFramesCase(60, 1000),
    createFramesCase(1, 300000)
  ]
};

import { Egress } from '../src/output/batch/egress.js';
import { ROUTE, write } from '../test/support/egress.js';

export function createEgressGroup(submit: (batch: Uint8Array) => void) {
  const createCase = (count: number, bytes: number) => ({
    name: `${count} × ${bytes} bytes`,
    createIteration: () => createFrameIteration(count, bytes, submit)
  });

  return {
    name: 'egress',
    cases: [createCase(1, 8), createCase(1, 4096), createCase(1, 64000), createCase(60, 1000), createCase(1, 300000)]
  };
}

function createFrameIteration(count: number, bytes: number, submit: (batch: Uint8Array) => void) {
  const egress = new Egress();
  const route = { ...ROUTE, connection: 5 };
  const payload = new Uint8Array(bytes).fill(3);

  return () => {
    for (let index = 0; index < count; index++) write(egress, route, payload);
    while (!egress.isEmpty) egress.flush(submit);
  };
}

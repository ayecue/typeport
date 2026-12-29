import { EventEmitter } from 'node:events';
import { OneShotEmitter } from '@typeport/emitter';
import { expect, test } from 'vitest';

type Listener = (value: number) => void;

const LISTENER_COUNT = 16;
// A single notification is shorter than the clock's resolution.
const ROUND_COUNT = 100;

class ValueEmitter extends OneShotEmitter<Listener> {}

test(`should register and notify ${LISTENER_COUNT} one-shot listeners ${ROUND_COUNT} times`, async ({ bench }) => {
  let sum = 0;
  const listeners = Array.from({ length: LISTENER_COUNT }, (): Listener => (value) => {
    sum += value;
  });
  const oneShot = new ValueEmitter();
  const nodeEmitter = new EventEmitter().setMaxListeners(0);
  let pendingListeners: Listener[] = [];

  await bench.compare(
    bench('OneShotEmitter', () => {
      for (let round = 0; round < ROUND_COUNT; round++) {
        for (const listener of listeners) oneShot.emitter.add(listener);
        oneShot.emit(1);
      }
    }),
    bench('EventEmitter from Node', () => {
      for (let round = 0; round < ROUND_COUNT; round++) {
        for (const listener of listeners) nodeEmitter.once('value', listener);
        nodeEmitter.emit('value', 1);
      }
    }),
    bench('array replacement', () => {
      for (let round = 0; round < ROUND_COUNT; round++) {
        for (const listener of listeners) pendingListeners.push(listener);

        const readyListeners = pendingListeners;

        pendingListeners = [];
        for (const listener of readyListeners) listener(1);
      }
    })
  );

  expect(sum).toBeGreaterThan(0);
});

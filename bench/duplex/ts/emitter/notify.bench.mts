import { EventEmitter } from 'node:events';
import { Emitter } from '@typeport/emitter';
import { Subject } from 'rxjs';
import { expect, test } from 'vitest';

type Listener = (value: number) => void;

// A single notification is shorter than the clock's resolution.
const ROUND_COUNT = 1000;

test.for([1, 16])(`should notify %i listeners ${ROUND_COUNT} times`, async (count, { bench }) => {
  let sum = 0;
  const createListener = (): Listener => (value) => {
    sum += value;
  };

  const emitter = new Emitter<Listener>();
  const subject = new Subject<number>();
  const nodeEmitter = new EventEmitter().setMaxListeners(0);
  const listeners = new Set<Listener>();

  for (let index = 0; index < count; index++) {
    emitter.emitter.add(createListener());
    subject.subscribe(createListener());
    nodeEmitter.on('value', createListener());
    listeners.add(createListener());
  }

  await bench.compare(
    bench('Emitter', () => {
      for (let round = 0; round < ROUND_COUNT; round++) emitter.emit(1);
    }),
    bench('Subject from RxJS', () => {
      for (let round = 0; round < ROUND_COUNT; round++) subject.next(1);
    }),
    bench('EventEmitter from Node', () => {
      for (let round = 0; round < ROUND_COUNT; round++) nodeEmitter.emit('value', 1);
    }),
    bench('set of functions', () => {
      for (let round = 0; round < ROUND_COUNT; round++) for (const listener of listeners) listener(1);
    })
  );

  expect(sum).toBeGreaterThan(0);
});

test(`should add and remove a listener beside 16 others ${ROUND_COUNT} times`, async ({ bench }) => {
  const emitter = new Emitter<Listener>();
  const subject = new Subject<number>();
  const nodeEmitter = new EventEmitter().setMaxListeners(0);

  for (let index = 0; index < 16; index++) {
    emitter.emitter.add(() => {});
    subject.subscribe(() => {});
    nodeEmitter.on('value', () => {});
  }

  await bench.compare(
    bench('Emitter', () => {
      for (let round = 0; round < ROUND_COUNT; round++) emitter.emitter.addDisposable(() => {})();
    }),
    bench('Subject from RxJS', () => {
      for (let round = 0; round < ROUND_COUNT; round++) subject.subscribe(() => {}).unsubscribe();
    }),
    bench('EventEmitter from Node', () => {
      for (let round = 0; round < ROUND_COUNT; round++) {
        const listener = () => {};

        nodeEmitter.on('value', listener);
        nodeEmitter.off('value', listener);
      }
    })
  );
});

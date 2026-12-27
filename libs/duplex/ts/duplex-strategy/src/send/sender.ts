import type { DeliveryStatus } from '../delivery/submission.js';
import type { StrategyType } from '../delivery/strategy.js';
import type { SendSession } from './description.js';

export interface KeyedType {
  new (body: never): object;
  getSnapshotKey(message: never): number;
}

export interface DeliverySender<T extends KeyedType> {
  readonly connection: number;
  readonly version: SendSession;
  readonly maxMessage: number;
  bind<O>(type: T, strategy: StrategyType<O>, options: NoInfer<O>): void;
  submit(message: InstanceType<T>): DeliveryStatus;
  invalidate(type: T, key: number): boolean;
  flush(): void;
}

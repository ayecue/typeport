import { ClientSession } from '@typeport/duplex-client-strategy';
import type { DeliveryStatus, KeyedType } from '@typeport/duplex-strategy';
import { SnapshotStrategy, type SnapshotOptions } from '@typeport/duplex-strategy-snapshot';

export class ClientSnapshotBinding<T extends KeyedType> {
  readonly #session: ClientSession<T>;
  readonly #type: T;

  constructor(session: ClientSession<T>, type: T, options: SnapshotOptions) {
    if (!(session instanceof ClientSession)) throw new TypeError('Expected a client sender');
    this.#session = session;
    this.#type = type;
    session.bind(type, SnapshotStrategy, options);
  }

  submit(message: InstanceType<T>): DeliveryStatus {
    if (Object.getPrototypeOf(message) !== this.#type.prototype) throw new TypeError('Unexpected client snapshot type');

    return this.#session.submit(message);
  }

  invalidate(key: number): boolean {
    return this.#session.invalidate(this.#type, key);
  }

  flush(): void {
    this.#session.flush();
  }
}

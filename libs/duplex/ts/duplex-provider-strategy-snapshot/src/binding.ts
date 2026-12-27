import { ProviderSession } from '@typeport/duplex-provider-strategy';
import type { DeliveryStatus, KeyedType } from '@typeport/duplex-strategy';
import { SnapshotStrategy, type SnapshotOptions } from '@typeport/duplex-strategy-snapshot';

export class ProviderSnapshotBinding<T extends KeyedType> {
  readonly #session: ProviderSession<T>;
  readonly #type: T;

  constructor(session: ProviderSession<T>, type: T, options: SnapshotOptions) {
    if (!(session instanceof ProviderSession)) throw new TypeError('Expected a provider sender');
    this.#session = session;
    this.#type = type;
    session.bind(type, SnapshotStrategy, options);
  }

  submit(message: InstanceType<T>): DeliveryStatus {
    if (Object.getPrototypeOf(message) !== this.#type.prototype)
      throw new TypeError('Unexpected provider snapshot type');

    return this.#session.submit(message);
  }

  invalidate(key: number): boolean {
    return this.#session.invalidate(this.#type, key);
  }

  flush(): void {
    this.#session.flush();
  }
}

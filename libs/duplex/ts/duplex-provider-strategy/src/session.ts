import { Role } from '@typeport/duplex-core';
import type { DeliverySender, DeliveryStatus, KeyedType, StrategyType } from '@typeport/duplex-strategy';

export class ProviderSession<T extends KeyedType> implements DeliverySender<T> {
  readonly #sender: DeliverySender<T>;

  constructor(sender: DeliverySender<T> & { readonly role: Role.Provider }) {
    if (sender.role !== Role.Provider) throw new TypeError('Expected a provider sender');
    this.#sender = sender;
  }

  get connection(): number {
    return this.#sender.connection;
  }

  get version() {
    return this.#sender.version;
  }

  get maxMessage(): number {
    return this.#sender.maxMessage;
  }

  bind<O>(type: T, strategy: StrategyType<O>, options: NoInfer<O>): void {
    this.#sender.bind(type, strategy, options);
  }

  submit(message: InstanceType<T>): DeliveryStatus {
    return this.#sender.submit(message);
  }

  invalidate(type: T, key: number): boolean {
    return this.#sender.invalidate(type, key);
  }

  flush(): void {
    this.#sender.flush();
  }
}

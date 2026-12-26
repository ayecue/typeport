import type { IMessage, Protocol, Role } from '@typeport/duplex-core';
import { ProviderCatalog } from '@typeport/duplex-provider-strategy';
import type { Bundle, PendingEncoding, SendDescription, SendPolicy, SendSession } from '@typeport/duplex-strategy';
import type { ProviderBatchOptions } from './options.js';
import { ProviderPending } from './pending.js';

type ProviderMessage<P extends Protocol> = P['messages'][Role.Client][number];

export class ProviderBatchPolicy<P extends Protocol> implements SendPolicy<IMessage> {
  readonly catalog: ProviderCatalog;
  readonly #pending: ProviderPending;
  readonly #bundle: Bundle;

  constructor(protocol: P, options: ProviderBatchOptions) {
    this.catalog = new ProviderCatalog(protocol);
    this.#pending = new ProviderPending(protocol.version);
    this.#bundle = options.bundle === 'common' ? 'common' : { key: options.bundle.key };
  }

  describe(type: ProviderMessage<P>, bundle: Bundle | undefined, prompt: boolean): SendDescription {
    if (!this.catalog.declares(type)) throw new TypeError('Expected an outgoing message from the provider catalog');

    const selected = bundle ?? this.#bundle;

    return {
      messageId: type.id,
      prompt,
      bundle: selected === 'common' ? 'common' : { key: selected.key },
      bodyLimit: Infinity
    };
  }

  selectPending(type: ProviderMessage<P>, session: SendSession): PendingEncoding {
    if (!this.catalog.declares(type)) return 'unavailable';

    return this.#pending.select(type, session);
  }
}

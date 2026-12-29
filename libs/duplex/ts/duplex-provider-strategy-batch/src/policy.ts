import type { IMessage, Protocol, Role } from '@typeport/duplex-core';
import { ProviderCatalog } from '@typeport/duplex-provider-strategy';
import {
  Bundle,
  PendingEncoding,
  type SendDescription,
  type SendPolicy,
  type SendSession
} from '@typeport/duplex-strategy';
import type { ProviderBatchOptions } from './options.js';
import { PendingProvider } from './pending-provider.js';

type ProviderMessage<P extends Protocol> = P['messages'][Role.Client][number];

export class ProviderBatchPolicy<P extends Protocol> implements SendPolicy<IMessage> {
  readonly catalog: ProviderCatalog;
  readonly #pending: PendingProvider;
  readonly #bundle: Bundle;

  constructor(protocol: P, options: ProviderBatchOptions) {
    this.catalog = new ProviderCatalog(protocol);
    this.#pending = new PendingProvider(protocol.version);
    this.#bundle = options.bundle === Bundle.COMMON ? Bundle.COMMON : { key: options.bundle.key };
  }

  describe(type: ProviderMessage<P>, bundle: Bundle | undefined, prompt: boolean): SendDescription {
    if (!this.catalog.declares(type)) throw new TypeError('Expected an outgoing message from the provider catalog');

    const resolvedBundle = bundle ?? this.#bundle;

    return {
      messageId: type.id,
      prompt,
      bundle: resolvedBundle === Bundle.COMMON ? Bundle.COMMON : { key: resolvedBundle.key },
      bodyLimit: Infinity
    };
  }

  selectPendingEncoding(type: ProviderMessage<P>, session: SendSession): PendingEncoding {
    if (!this.catalog.declares(type)) return PendingEncoding.Unavailable;

    return this.#pending.select(type, session);
  }
}

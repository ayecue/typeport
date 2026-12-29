import type { IMessage, Protocol, Role } from '@typeport/duplex-core';
import { ClientCatalog } from '@typeport/duplex-client-strategy';
import {
  Bundle,
  PendingEncoding,
  type SendDescription,
  type SendPolicy,
  type SendSession
} from '@typeport/duplex-strategy';
import type { ClientBatchOptions } from './options.js';
import { PendingClient } from './pending-client.js';

type ClientMessage<P extends Protocol> = P['messages'][Role.Provider][number];

export class ClientBatchPolicy<P extends Protocol> implements SendPolicy<IMessage> {
  readonly catalog: ClientCatalog;
  readonly #pending: PendingClient;
  readonly #bundle: Bundle;
  readonly #validates: boolean;

  constructor(protocol: P, options: ClientBatchOptions) {
    this.catalog = new ClientCatalog(protocol);
    this.#pending = new PendingClient(protocol.version);
    this.#bundle = options.bundle === Bundle.COMMON ? Bundle.COMMON : { key: options.bundle.key };
    this.#validates = options.validates;
  }

  describe(type: ClientMessage<P>, bundle: Bundle | undefined, prompt: boolean): SendDescription {
    if (!this.catalog.declares(type)) throw new TypeError('Expected an outgoing message from the client catalog');

    const resolvedBundle = bundle ?? this.#bundle;

    return {
      messageId: type.id,
      prompt,
      bundle: resolvedBundle === Bundle.COMMON ? Bundle.COMMON : { key: resolvedBundle.key },
      bodyLimit: this.#validates ? type.limit : Infinity
    };
  }

  selectPendingEncoding(type: ClientMessage<P>, session: SendSession): PendingEncoding {
    if (!this.catalog.declares(type)) return PendingEncoding.Unavailable;

    return this.#pending.select(type, session);
  }
}

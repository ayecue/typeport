import type { IMessage, Protocol, Role } from '@typeport/duplex-core';
import { ClientCatalog } from '@typeport/duplex-client-strategy';
import type { Bundle, PendingEncoding, SendDescription, SendPolicy, SendSession } from '@typeport/duplex-strategy';
import type { ClientBatchOptions } from './options.js';
import { ClientPending } from './pending.js';

type ClientMessage<P extends Protocol> = P['messages'][Role.Provider][number];

export class ClientBatchPolicy<P extends Protocol> implements SendPolicy<IMessage> {
  readonly catalog: ClientCatalog;
  readonly #pending: ClientPending;
  readonly #bundle: Bundle;
  readonly #validates: boolean;

  constructor(protocol: P, options: ClientBatchOptions) {
    this.catalog = new ClientCatalog(protocol);
    this.#pending = new ClientPending(protocol.version);
    this.#bundle = options.bundle === 'common' ? 'common' : { key: options.bundle.key };
    this.#validates = options.validates;
  }

  describe(type: ClientMessage<P>, bundle: Bundle | undefined, prompt: boolean): SendDescription {
    if (!this.catalog.declares(type)) throw new TypeError('Expected an outgoing message from the client catalog');

    const selected = bundle ?? this.#bundle;

    return {
      messageId: type.id,
      prompt,
      bundle: selected === 'common' ? 'common' : { key: selected.key },
      bodyLimit: this.#validates ? type.limit : Infinity
    };
  }

  selectPending(type: ClientMessage<P>, session: SendSession): PendingEncoding {
    if (!this.catalog.declares(type)) return 'unavailable';

    return this.#pending.select(type, session);
  }
}

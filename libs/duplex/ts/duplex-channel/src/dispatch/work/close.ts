import type { CloseControl, Work } from '@typeport/duplex-transport/endpoint';

import type { RemoteClose } from '../../input/close.js';

export class CloseWork implements Work {
  readonly #remoteClose: RemoteClose;
  readonly #close: CloseControl;
  readonly #connection: number;

  constructor(remoteClose: RemoteClose, close: CloseControl, connection: number) {
    this.#remoteClose = remoteClose;
    this.#close = close;
    this.#connection = connection;
  }

  proceed(): void {
    this.#remoteClose.apply(this.#close, this.#connection);
  }
}

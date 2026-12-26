import { Socket } from 'node:net';
import type { Readable, Writable } from 'node:stream';

import type { Transport } from '@typeport/duplex-transport';
import { StreamDriver, type ChildPipes, type StreamAttachment } from '@typeport/duplex-transport-stream';

import { clientStreamAttachment } from './attachment.js';
import { createConnector } from './connector.js';
import type { ClientStreamOptions, DialOptions } from './options.js';

type Owner = ReturnType<typeof Transport.prepare>;

export class ClientStreamDriver {
  static dial(options: DialOptions): Owner {
    if ('owned' in options && options.owned !== true) throw new TypeError('Dialed sockets are always owned');

    const { transport } = options;

    return StreamDriver.createForDial(createConnector(options), this.#resolveAttachments(options)).prepare(transport);
  }

  static adopt(input: Readable, output: Writable, options: ClientStreamOptions = {}): Owner {
    const { transport } = options;

    return StreamDriver.createFromStreams(input, output, this.#resolveAttachments(options), options.owned).prepare(
      transport
    );
  }

  static adoptTcp(socket: Socket, options: ClientStreamOptions = {}): Owner {
    if (!(socket instanceof Socket)) throw new TypeError('Expected a TCP socket');

    const { transport } = options;

    return StreamDriver.createFromTcp(socket, this.#resolveAttachments(options), options.owned).prepare(transport);
  }

  /** Borrows process.stdin and process.stdout. They remain open after shutdown. */
  static adoptStdio(options: Omit<ClientStreamOptions, 'owned'> = {}): Owner {
    if ('owned' in options && options.owned !== false) throw new TypeError('Process standard I/O is always borrowed');

    const { transport } = options;

    return StreamDriver.createFromStdio(this.#resolveAttachments(options)).prepare(transport);
  }

  static adoptChild(child: ChildPipes, options: ClientStreamOptions = {}): Owner {
    const { transport } = options;

    return StreamDriver.createFromChild(child, this.#resolveAttachments(options), options.owned).prepare(transport);
  }

  static #resolveAttachments({ additionalAttachments = [] }: ClientStreamOptions): StreamAttachment[] {
    return [clientStreamAttachment, ...additionalAttachments];
  }
}

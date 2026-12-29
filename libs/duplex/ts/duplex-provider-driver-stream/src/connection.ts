import { Socket } from 'node:net';
import type { Readable, Writable } from 'node:stream';

import type { Transport } from '@typeport/duplex-transport';
import { StreamDriver, StreamAttachment, type ChildStdio } from '@typeport/duplex-transport-stream';

import { providerStreamAttachment } from './attachment.js';
import { StreamListener } from './listener.js';
import type { ListenOptions, ProviderStreamOptions } from './options.js';

type Owner = ReturnType<typeof Transport.prepare>;

export class ProviderStreamDriver {
  static async listen(options: ListenOptions): Promise<StreamListener> {
    if ('owned' in options && options.owned !== true) throw new TypeError('Listener sockets are always owned');

    const attachments = this.#resolveAttachments(options);

    StreamAttachment.combine(attachments);

    return StreamListener.listen(options, attachments);
  }

  static accept(socket: Socket, options: ProviderStreamOptions = {}): Owner {
    if (!(socket instanceof Socket)) throw new TypeError('Expected a TCP socket');

    const { transport, owned = true } = options;

    return StreamDriver.createFromTcp(socket, this.#resolveAttachments(options), owned).prepare(transport);
  }

  static adopt(input: Readable, output: Writable, options: ProviderStreamOptions = {}): Owner {
    const { transport } = options;

    return StreamDriver.createFromStreams(input, output, this.#resolveAttachments(options), options.owned).prepare(
      transport
    );
  }

  static adoptTcp(socket: Socket, options: ProviderStreamOptions = {}): Owner {
    if (!(socket instanceof Socket)) throw new TypeError('Expected a TCP socket');

    const { transport } = options;

    return StreamDriver.createFromTcp(socket, this.#resolveAttachments(options), options.owned).prepare(transport);
  }

  /** Borrows process.stdin and process.stdout. They remain open after shutdown. */
  static adoptStdio(options: Omit<ProviderStreamOptions, 'owned'> = {}): Owner {
    if ('owned' in options && options.owned !== false) throw new TypeError('Process standard I/O is always borrowed');

    const { transport } = options;

    return StreamDriver.createFromStdio(this.#resolveAttachments(options)).prepare(transport);
  }

  static adoptChild(child: ChildStdio, options: ProviderStreamOptions = {}): Owner {
    const { transport } = options;

    return StreamDriver.createFromChild(child, this.#resolveAttachments(options), options.owned).prepare(transport);
  }

  static #resolveAttachments({ additionalAttachments = [] }: ProviderStreamOptions): StreamAttachment[] {
    return [providerStreamAttachment, ...additionalAttachments];
  }
}

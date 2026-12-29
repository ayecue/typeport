import { Console } from 'node:console';

import type { Transport, TransportOptions } from '@typeport/duplex-transport';
import { StreamDriver, type StreamAttachment } from '@typeport/duplex-transport-stream';

import { Cleanup } from '../cleanup.js';

export interface ServeOptions {
  /** Sends `console` output to standard error, because standard output carries the records. Defaults to true. */
  readonly redirectConsole?: boolean;
  readonly transport?: TransportOptions;
}

/** The side of a child process, over its own standard streams. */
export class ProcessWorker {
  /** Registers the channels in `setup`, then starts. The process can exit once its input ends. */
  static serve(
    attachments: readonly StreamAttachment[],
    setup: (transport: Transport) => void,
    { redirectConsole = true, transport }: ServeOptions = {}
  ): ReturnType<typeof Transport.prepare> {
    const owner = StreamDriver.createFromStdio(attachments).prepare(transport);

    const { console } = globalThis;

    if (redirectConsole) globalThis.console = new Console(process.stderr, process.stderr);
    try {
      setup(owner.transport);
      owner.start();

      return owner;
    } catch (error) {
      globalThis.console = console;
      new Cleanup().run(() => owner.dispose());
      throw error;
    }
  }
}

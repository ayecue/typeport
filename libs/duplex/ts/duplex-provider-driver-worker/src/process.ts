import type { ChildProcess } from 'node:child_process';

import { Role } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { StreamAttachment } from '@typeport/duplex-transport-stream';
import {
  ProcessHost,
  ProcessWorker,
  type CommandOptions,
  type ProcessOptions,
  type ServeOptions
} from '@typeport/duplex-transport-worker/process';

const attachments = [StreamAttachment.create(Role.Provider)];

export class ProviderProcess {
  static spawn(options: CommandOptions): ProcessHost {
    return ProcessHost.spawn(options, attachments);
  }

  /** Takes over the child. If the setup fails, the child stays with the caller. */
  static adopt(child: ChildProcess, options?: ProcessOptions): ProcessHost {
    return ProcessHost.adopt(child, attachments, options);
  }

  /** Serves the parent of this process over standard input and output. */
  static serve(setup: (transport: Transport) => void, options?: ServeOptions): ReturnType<typeof ProcessWorker.serve> {
    return ProcessWorker.serve(attachments, setup, options);
  }
}

export type {
  CommandOptions,
  ProcessExit,
  ProcessHost,
  ProcessOptions,
  ServeOptions
} from '@typeport/duplex-transport-worker/process';

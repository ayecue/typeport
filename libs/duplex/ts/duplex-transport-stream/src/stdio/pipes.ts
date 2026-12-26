import type { Readable, Writable } from 'node:stream';

export interface ChildPipes {
  readonly stdout: Readable;
  readonly stdin: Writable;
}

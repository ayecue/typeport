import type { Readable, Writable } from 'node:stream';

export interface ChildStdio {
  readonly stdout: Readable;
  readonly stdin: Writable;
}

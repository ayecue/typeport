import type { TransportOptions } from '@typeport/duplex-transport';

export interface ProcessOptions {
  /** Bytes of standard error to retain. */
  readonly stderrTail?: number;
  /** Receives each line of standard error without its line ending. */
  readonly handleStderrLine?: (line: string) => void;
  /** Milliseconds to wait for the exit after a kill. */
  readonly exitWait?: number;
  readonly transport?: TransportOptions;
}

export interface CommandOptions extends ProcessOptions {
  readonly program: string;
  readonly args?: readonly string[];
  readonly cwd?: string;
  readonly env?: NodeJS.ProcessEnv;
}

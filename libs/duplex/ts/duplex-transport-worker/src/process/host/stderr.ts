import type { Readable } from 'node:stream';
import { StringDecoder } from 'node:string_decoder';

const CONTINUATION_MASK = 0b1100_0000;
const CONTINUATION_BYTE = 0b1000_0000;

/** Retains the end of standard error. The pipe must be read, or the child blocks once it is full. */
export class StderrReader {
  readonly #decoder = new StringDecoder('utf8');
  readonly #limit: number;
  readonly #handleLine: ((line: string) => void) | undefined;
  #tail: Buffer = Buffer.alloc(0);
  #line = '';

  constructor(stderr: Readable | null, limit: number, handleLine?: (line: string) => void) {
    this.#limit = limit;
    this.#handleLine = handleLine;
    stderr?.on('data', (chunk: Buffer) => this.#read(chunk));
    stderr?.on('end', () => this.#end());
    // The exit reports why the pipe failed.
    stderr?.on('error', () => {});
  }

  /** Starts at a character boundary. */
  get tail(): string {
    const start = this.#tail.findIndex((byte) => (byte & CONTINUATION_MASK) !== CONTINUATION_BYTE);

    return start < 0 ? '' : this.#tail.toString('utf8', start);
  }

  #read(chunk: Buffer): void {
    const bytes = Buffer.concat([this.#tail, chunk]);

    this.#tail = Buffer.from(bytes.subarray(Math.max(0, bytes.length - this.#limit)));
    if (this.#handleLine === undefined) return;

    const lines = (this.#line + this.#decoder.write(chunk)).split('\n');

    this.#line = lines.pop()!;
    for (const line of lines) this.#handleLine(line.replace(/\r$/, ''));
  }

  #end(): void {
    const line = this.#line + this.#decoder.end();

    this.#line = '';
    if (line === '') return;
    this.#handleLine?.(line);
  }
}

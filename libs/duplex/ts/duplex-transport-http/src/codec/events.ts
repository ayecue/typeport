import { Base64 } from './base64.js';
import { CodecError } from './error.js';
import type { BatchListener } from './records.js';
import { Sequence } from './sequence.js';

const LINE_END = '\n';
const LINE_PREFIX_LENGTH = 32;
const ID_FIELD = 'id:';
const DATA_FIELD = 'data:';

const encoder = new TextEncoder();

export const Events = {
  PREAMBLE: encoder.encode(': open\n\n'),
  HEARTBEAT: encoder.encode(': alive\n\n'),

  format(sequence: bigint, batch: Uint8Array): string {
    return `id: ${sequence}\ndata: ${Base64.encode(batch)}\n\n`;
  }
} as const;

/** Reads server-sent events across arbitrary chunk boundaries. */
export class EventReader {
  readonly #decoder = new TextDecoder('utf-8', { fatal: true });
  readonly #limit: number;
  readonly #maxLineLength: number;
  #unread = '';
  #line = '';
  #sequence: bigint | undefined;
  #batch: Uint8Array | undefined;

  /** `limit` covers the decoded batch of an event. */
  constructor(limit: number) {
    this.#limit = limit;
    this.#maxLineLength = Math.ceil(limit / 3) * 4 + LINE_PREFIX_LENGTH;
  }

  /** Stops after the batch during which `isPaused` became true. `resume` continues with the remaining input. */
  process(chunk: Uint8Array, receive: BatchListener, isPaused?: () => boolean): void {
    this.#read(this.#unread + this.#decode(chunk), receive, isPaused);
  }

  resume(receive: BatchListener, isPaused?: () => boolean): void {
    this.#read(this.#unread, receive, isPaused);
  }

  finish(): void {
    this.#decode();
    if (this.#unread !== '' || this.#line !== '' || this.#sequence !== undefined || this.#batch !== undefined)
      throw new CodecError();
  }

  #read(text: string, receive: BatchListener, isPaused?: () => boolean): void {
    let start = 0;

    this.#unread = '';
    for (let end = text.indexOf(LINE_END); end >= 0; end = text.indexOf(LINE_END, start)) {
      this.#append(text.slice(start, end));
      start = end + LINE_END.length;

      const line = this.#line.replace(/\r$/, '');

      this.#line = '';
      if (line !== '') {
        this.#readField(line);
        continue;
      }

      if (!this.#dispatch(receive) || !isPaused?.()) continue;
      this.#unread = text.slice(start);

      return;
    }

    this.#append(text.slice(start));
  }

  #append(text: string): void {
    if (this.#line.length + text.length > this.#maxLineLength) throw new CodecError();
    this.#line += text;
  }

  #readField(line: string): void {
    if (line.startsWith(ID_FIELD)) {
      const sequence = Sequence.parse(line.slice(ID_FIELD.length));

      if (sequence === undefined || sequence === 0n || this.#sequence !== undefined) throw new CodecError();
      this.#sequence = sequence;
    } else if (line.startsWith(DATA_FIELD)) {
      const batch = Base64.decode(line.slice(DATA_FIELD.length).trim());

      if (batch.byteLength === 0 || batch.byteLength > this.#limit || this.#batch !== undefined) throw new CodecError();
      this.#batch = batch;
    } else if (!line.startsWith(':')) throw new CodecError();
  }

  #dispatch(receive: BatchListener): boolean {
    const sequence = this.#sequence;
    const batch = this.#batch;

    this.#sequence = undefined;
    this.#batch = undefined;
    if (sequence === undefined && batch === undefined) return false;
    if (sequence === undefined || batch === undefined) throw new CodecError();
    receive(sequence, batch);

    return true;
  }

  #decode(chunk?: Uint8Array): string {
    try {
      return chunk === undefined ? this.#decoder.decode() : this.#decoder.decode(chunk, { stream: true });
    } catch (cause) {
      throw new CodecError({ cause });
    }
  }
}

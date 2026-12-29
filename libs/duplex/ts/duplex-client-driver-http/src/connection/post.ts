import { LengthEnvelope } from '@typeport/typecast-binary';

interface QueuedPost {
  readonly parts: Uint8Array[];
  size: number;
}

export interface ReadyPost {
  readonly body: Uint8Array<ArrayBuffer>;
  readonly size: number;
}

export class PostQueue {
  readonly #maxPostBytes: number;
  #queue: QueuedPost[] = [];
  #queuedBytes = 0;

  constructor(maxPostBytes: number) {
    this.#maxPostBytes = maxPostBytes;
  }

  get queuedBytes(): number {
    return this.#queuedBytes;
  }

  get hasPending(): boolean {
    return this.#queue.length > 0;
  }

  enqueue(batch: Uint8Array): boolean {
    const header = LengthEnvelope.instance.createHeader(batch.byteLength);
    const size = header.byteLength + batch.byteLength;

    if (size > this.#maxPostBytes) return false;

    let post = this.#queue.at(-1);

    if (post === undefined || post.size + size > this.#maxPostBytes) {
      post = { parts: [], size: 0 };
      this.#queue.push(post);
    }

    post.parts.push(header, batch);
    post.size += size;
    this.#queuedBytes += size;

    return true;
  }

  takeNext(): ReadyPost | undefined {
    const post = this.#queue.shift();

    if (post === undefined) return undefined;

    return { body: PostQueue.#concat(post.parts, post.size), size: post.size };
  }

  complete(size: number): void {
    this.#queuedBytes -= size;
  }

  clear(): void {
    this.#queue = [];
    this.#queuedBytes = 0;
  }

  static #concat(parts: Uint8Array[], size: number): Uint8Array<ArrayBuffer> {
    const concatenation = new Uint8Array(size);
    let offset = 0;

    for (const part of parts) {
      concatenation.set(part, offset);
      offset += part.byteLength;
    }

    return concatenation;
  }
}

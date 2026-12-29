import { ErrorCode } from '@typeport/duplex-core';
import { Submission, type Receiver } from '@typeport/duplex-transport';
import { Downstream, CodecError } from '@typeport/duplex-transport-http';
import { handleError } from '@typeport/handle-error';

import { DownstreamReader } from './connection/downstream.js';
import { ResponseError } from './connection/failure.js';
import { PostQueue } from './connection/post.js';
import { RequestClient } from './connection/request.js';
import type { HttpSettings } from './options.js';

const EMPTY = new Uint8Array(0);
const ACK_DELAY_MS = 5;
const ACK_IMMEDIATE_BATCHES = 8n;

export class HttpConnection {
  readonly #requests: RequestClient;
  readonly #downstream: DownstreamReader;
  readonly #posts: PostQueue;
  readonly #receiver: Receiver;
  readonly #isLongPoll: boolean;
  #posting = false;
  #isReading = false;
  #ackdIdx = 0n;
  #ackTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(settings: HttpSettings, receiver: Receiver) {
    const requests = new RequestClient(settings);

    this.#requests = requests;
    this.#receiver = receiver;
    this.#posts = new PostQueue(settings.maxPostBytes);
    this.#isLongPoll = settings.downstream === Downstream.LongPoll;
    this.#downstream = new DownstreamReader(settings, {
      get isClosed() {
        return requests.isClosed;
      },
      receive: (batch) => this.#receive(batch)
    });
  }

  get queuedBytes(): number {
    return this.#posts.queuedBytes;
  }

  get notifiesCapacity(): boolean {
    return this.#posts.queuedBytes > 0;
  }

  pause(): void {
    this.#downstream.pause();
  }

  resume(): void {
    this.#downstream.resume();
  }

  close(): void {
    this.#clearAckTimer();
    this.#posts.clear();
    this.#requests.close();
    this.#downstream.close();
  }

  submit(batch: Uint8Array): Submission {
    if (this.#requests.isClosed) return Submission.fail(ErrorCode.ConnectionLoss);
    if (!this.#posts.enqueue(batch)) {
      this.close();

      return Submission.fail(ErrorCode.Overload);
    }

    this.#clearAckTimer();
    this.#start();

    return Submission.UNTRACKED;
  }

  #clearAckTimer(): void {
    if (this.#ackTimer === undefined) return;
    clearTimeout(this.#ackTimer);
    this.#ackTimer = undefined;
  }

  #start(): void {
    if (this.#posting) return;
    this.#posting = true;
    queueMicrotask(() => void this.#post());
  }

  /** The provider retains the records of a one-way stream until a POST acknowledges them. */
  get #needsAcknowledgement(): boolean {
    return !this.#isLongPoll && this.#requests.hasTransport && this.#ackdIdx < this.#downstream.sequence;
  }

  async #post(): Promise<void> {
    try {
      while (!this.#requests.isClosed && (this.#posts.hasPending || this.#needsAcknowledgement)) {
        const post = this.#posts.takeNext();

        if (post === undefined && this.#ackTimer !== undefined) break;
        this.#clearAckTimer();

        const cursor = this.#downstream.sequence;

        await this.#requests.post(cursor, post?.body ?? EMPTY, (body, response) => this.#readPost(body, response));
        this.#ackdIdx = cursor;
        if (post === undefined || this.#requests.isClosed) continue;
        this.#posts.complete(post.size);
        this.#notify(() => this.#receiver.resumeWrites?.());
      }
    } catch (error) {
      this.#disconnect(error);
    } finally {
      this.#posting = false;
    }
  }

  async #readPost(body: ReadableStream<Uint8Array> | undefined, response: Response): Promise<void> {
    if (!this.#isReading) {
      this.#isReading = true;
      void this.#readDownstream();
    }

    if (this.#isLongPoll) {
      await this.#downstream.read(body, response);

      return;
    }

    if (body === undefined) return;

    const { done } = await body.getReader().read();

    if (!done) throw new CodecError();
  }

  async #readDownstream(): Promise<void> {
    let endedInOrder = false;

    try {
      for (;;) {
        await this.#downstream.wait();
        if (this.#requests.isClosed) return;

        const cursor = this.#downstream.sequence;

        await this.#requests.get(cursor, (body, response) => this.#downstream.read(body, response));
        if (this.#isLongPoll) continue;
        // Only a new cursor lets the next GET acknowledge records while a POST is blocked.
        if (this.#downstream.sequence === cursor) return this.#finish();
        endedInOrder = true;
      }
    } catch (error) {
      if (endedInOrder && error instanceof ResponseError && error.isSessionEnd) this.#finish();
      else this.#disconnect(error);
    }
  }

  #receive(batch: Uint8Array): void {
    this.#notify(() => this.#receiver.receive(batch));
    if (this.#requests.isClosed || !this.#needsAcknowledgement) return;
    if (this.#posts.hasPending || this.#downstream.sequence - this.#ackdIdx >= ACK_IMMEDIATE_BATCHES) {
      this.#clearAckTimer();
      this.#start();

      return;
    }

    if (this.#ackTimer !== undefined) return;
    this.#ackTimer = setTimeout(() => {
      this.#ackTimer = undefined;
      if (this.#requests.isClosed || !this.#needsAcknowledgement) return;
      this.#start();
    }, ACK_DELAY_MS);
  }

  /** An application callback error preserves transport usability, so it must not end the requests. */
  #notify(callback: () => void): void {
    try {
      callback();
    } catch (error) {
      handleError(error, this);
    }
  }

  #finish(): void {
    if (this.#requests.isClosed) return;
    this.close();
    this.#notify(() => {
      if (this.#receiver.handleEndOfStream !== undefined) this.#receiver.handleEndOfStream();
      else this.#receiver.handleDisconnect();
    });
  }

  #disconnect(error: unknown): void {
    if (this.#requests.isClosed) return;
    this.close();
    this.#notify(() => this.#receiver.handleDisconnect(ResponseError.getReason(error)));
  }
}

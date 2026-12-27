import { once } from 'node:events';
import type { Socket } from 'node:net';
import { setTimeout as delay } from 'node:timers/promises';

import { Role } from '@typeport/duplex-core';
import type { PreparedTransport } from '@typeport/duplex-transport';

import { client, provider } from '../../support/calculator.mjs';
import type { Encryption } from '../encryption.mjs';

const OPTIONS = { healthCheck: false } as const;
const ITEM_COUNT = 256;
const PAUSE_INTERVAL = 16;
const PAUSE_DURATION = 5;
const LOG_COUNT = 3;
const LOG_LENGTH = 3 << 20;

export interface Client {
  exchange(): Promise<void>;
  close(): Promise<void>;
}

export type CreateClient = (port: number, encryption: Encryption) => Promise<Client>;

abstract class SocketClient implements Client {
  protected constructor(
    protected readonly socket: Socket,
    protected readonly owner: PreparedTransport
  ) {}

  abstract exchange(): Promise<void>;

  async close(): Promise<void> {
    if (this.socket.closed) return;

    const closePromise = once(this.socket, 'close');

    this.socket.destroy();
    await closePromise;
  }
}

export class ConfirmClient extends SocketClient {
  readonly #channel: provider.CalculatorChannel;
  readonly #request: provider.Confirm;

  private constructor(socket: Socket, owner: PreparedTransport, request: provider.Confirm) {
    super(socket, owner);
    this.#channel = new provider.CalculatorChannel(owner.transport, OPTIONS);
    this.#request = request;
  }

  static async connect(port: number, encryption: Encryption, request: provider.Confirm): Promise<ConfirmClient> {
    const socket = await encryption.connectSocket(port);
    const confirmClient = new ConfirmClient(socket, encryption.prepareClient(socket, Role.Provider), request);

    confirmClient.owner.start();
    await confirmClient.exchange();

    return confirmClient;
  }

  async exchange(): Promise<void> {
    if (!(await this.#channel.send(this.#request))) throw new Error('incomplete request');
  }

  /** Stops reading while the server sends more than the sockets buffer. The result resumes and drains them. */
  pause(): () => Promise<void> {
    const logs = new LogRouter();

    this.#channel.use(logs);
    this.socket.pause();

    const response = this.#channel.send(new provider.Confirm({ question: 'pause?' }));

    return async () => {
      this.socket.resume();
      if (!(await response) || logs.count !== LOG_COUNT) throw new Error('failed to drain the paused connection');
    };
  }
}

class LogRouter extends provider.CalculatorRouter {
  count = 0;

  override handleLog(message: provider.Log): void {
    if (message.text.length !== LOG_LENGTH) throw new Error('incomplete log');
    this.count++;
  }
}

export interface StreamOptions {
  readonly streamWindow?: number;
  readonly pauses?: boolean;
}

export class StreamClient extends SocketClient {
  readonly #channel: client.UserChannel;
  readonly #pauses: boolean;
  readonly #request = new client.Count({ to: ITEM_COUNT });

  private constructor(socket: Socket, owner: PreparedTransport, { streamWindow, pauses = false }: StreamOptions) {
    super(socket, owner);
    this.#channel = new client.UserChannel(owner.transport, { ...OPTIONS, streamWindow });
    this.#pauses = pauses;
  }

  static async connect(port: number, encryption: Encryption, options: StreamOptions = {}): Promise<StreamClient> {
    const socket = await encryption.connectSocket(port);
    const streamClient = new StreamClient(socket, encryption.prepareClient(socket, Role.Client), options);

    streamClient.owner.start();
    await streamClient.exchange();

    return streamClient;
  }

  async exchange(): Promise<void> {
    const response = this.#channel.send(this.#request);
    let count = 0;

    if ((await response.start()) !== client.Phase.Active) throw new Error('unexpected stream start');
    for await (const item of response) {
      if (item !== ++count) throw new Error('unexpected stream item');
      if (!this.#pauses || count % PAUSE_INTERVAL !== 0) continue;
      await delay(PAUSE_DURATION);
    }

    if (count !== ITEM_COUNT || (await response.end()) !== BigInt((count * (count + 1)) / 2))
      throw new Error('incomplete stream');
  }
}

class ProgressRouter extends client.UserRouter {
  pending?: { resolve: () => void; reject: (error: Error) => void };

  override handleProgress(message: client.Progress): void {
    const resolver = this.pending;

    if (resolver === undefined) throw new Error('unexpected Progress');
    delete this.pending;
    if (message.phase !== client.Phase.Active) resolver.reject(new Error('unexpected progress phase'));
    else resolver.resolve();
  }
}

export class NotificationClient extends SocketClient {
  readonly #channel: client.UserChannel;
  readonly #router = new ProgressRouter();
  readonly #log = new client.Log({ text: 'a short log line' });

  private constructor(socket: Socket, owner: PreparedTransport) {
    super(socket, owner);
    this.#channel = new client.UserChannel(owner.transport, { ...OPTIONS, routers: [this.#router] });
    this.#channel.subscribeClose(() => {
      this.#router.pending?.reject(new Error('channel closed before Progress'));
      delete this.#router.pending;
    });
  }

  static async connect(port: number, encryption: Encryption): Promise<NotificationClient> {
    const socket = await encryption.connectSocket(port);
    const notificationClient = new NotificationClient(socket, encryption.prepareClient(socket, Role.Client));

    notificationClient.owner.start();
    await notificationClient.exchange();

    return notificationClient;
  }

  exchange(): Promise<void> {
    return new Promise((resolve, reject) => {
      if (this.#router.pending) throw new Error('notification already in progress');
      this.#router.pending = { resolve, reject };
      this.#channel.send(this.#log);
    });
  }
}

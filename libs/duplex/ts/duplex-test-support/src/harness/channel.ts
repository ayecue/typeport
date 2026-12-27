import { startTransport } from './transport.js';
import { onTestFinished, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import type { Control } from '@typeport/duplex-transport/endpoint';
import {
  ChannelError,
  Driver,
  RuntimeScheduler,
  Submission,
  Transport,
  WriteCompletion,
  type Receiver,
  type TransportOptions
} from '@typeport/duplex-transport';
import { CORE, Role } from '@typeport/duplex-core';
import type { ChannelOptions, Health, NextHandler, RouteContext } from '@typeport/duplex-channel';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { DivisionFailure, Phase, Quotient, Step } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { encodeBody, encode, TestAliasTable, type TestBatch, type TestFrame } from './frames.js';
import { DeferredScheduler } from './scheduler.js';

export const HEALTH_CHECK = { healthCheck: { interval: 100, unhealthyThreshold: 2, closeThreshold: 3 } } as const;
export const NO_CHECKS: ChannelOptions = { healthCheck: false };
export const CONNECTION = 1;
export const CLIENT = 0;
export const NO_CONNECTION = 0;
export const CHANNEL = client.Calculation.channelId;

export function zeroRandomValues(): void {
  vi.spyOn(crypto, 'getRandomValues').mockImplementation(<T extends ArrayBufferView | null>(array: T): T => {
    new Uint8Array(array!.buffer, array!.byteOffset, array!.byteLength).fill(0);

    return array;
  });
}

export function restoreMocksAndTimers(): void {
  vi.restoreAllMocks();
  vi.useRealTimers();
}

export async function waitForSettlement(): Promise<void> {
  for (let round = 0; round < 8; round++) await new Promise((resolve) => setTimeout(resolve, 0));
}

export function settle(): Promise<void> {
  return new Promise((resolve) => queueMicrotask(resolve));
}

export class MemoryDriver extends Driver {
  readonly transport = 'memory';
  override readonly writeCompletion = WriteCompletion.Tracked;
  readonly postedBatches: Uint8Array[] = [];
  readonly #aliases = new TestAliasTable();
  #receiver: Receiver | undefined;
  queuedBytes = 0;
  lastSequence = 0;

  get isOpen(): boolean {
    return this.#receiver !== undefined;
  }

  open(receiver: Receiver): () => void {
    this.#receiver = receiver;

    return () => {
      this.#receiver = undefined;
    };
  }

  submit(batch: Uint8Array, sequence: number): Submission {
    this.lastSequence = sequence;
    this.postedBatches.push(batch);

    return Submission.COMPLETE;
  }

  override getQueuedBytes(): number {
    return this.queuedBytes;
  }

  dispatch(batch: Uint8Array): void {
    this.#receiver?.receive(batch);
  }

  deliver(to: Role, connection: number, ...frames: TestFrame[]): void {
    this.dispatch(encode(createBatch(to === Role.Client ? Role.Provider : Role.Client, connection, ...frames)));
  }

  disconnect(): void {
    this.#receiver?.handleDisconnect();
  }

  completeWrite(sequence = this.lastSequence): void {
    this.#receiver?.completeWrite?.(sequence);
  }

  resumeWrites(): void {
    this.#receiver?.resumeWrites?.();
  }

  take(): TestBatch[] {
    return this.postedBatches.splice(0).flatMap((batch) => this.#aliases.read(batch));
  }
}

export class UntrackedPortDriver extends Driver {
  readonly transport = 'port';
  readonly #port: MessagePort;
  #receiver: Receiver | undefined;

  constructor(port: MessagePort) {
    super();
    this.#port = port;
  }

  open(receiver: Receiver): () => void {
    const receiveMessage = ({ data }: MessageEvent) => receiver.receive(data as Uint8Array);

    this.#receiver = receiver;

    this.#port.addEventListener('message', receiveMessage);
    this.#port.start();

    return () => this.#port.removeEventListener('message', receiveMessage);
  }

  submit(batch: Uint8Array): Submission {
    this.#port.postMessage(batch, [batch.buffer as ArrayBuffer]);

    return Submission.UNTRACKED;
  }

  disconnect(): void {
    this.#receiver?.handleDisconnect();
  }
}

export function createBatch(from: Role, connection: number, ...frames: TestFrame[]): TestBatch {
  return { channel: CHANNEL, from, connection, frames };
}

const VERSION = client.Calculation.version;
const FINGERPRINT = client.Calculation.versions[VERSION.minor]!.fingerprint;

export function open(id = CLIENT): Control {
  return {
    kind: FrameKind.Open,
    id,
    core: CORE,
    protocol: VERSION,
    fingerprint: FINGERPRINT,
    payload: new Uint8Array(0)
  };
}

export function ack(id = CLIENT): Control {
  return {
    kind: FrameKind.Ack,
    id,
    connection: CONNECTION,
    core: CORE,
    protocol: VERSION,
    fingerprint: FINGERPRINT,
    deprecation: null,
    payload: new Uint8Array(0)
  };
}

export function logFrame(text: string): TestFrame {
  return { kind: FrameKind.Message, typeId: client.Log.id, id: undefined, body: encodeBody(new client.Log({ text })) };
}

export function addFrame(id: number, a: bigint, b: bigint): TestFrame {
  return { kind: FrameKind.Message, typeId: client.Add.id, id, body: encodeBody(new client.Add({ a, b })) };
}

export class Adder extends provider.CalculatorRouter {
  override handleAdd(message: provider.Add): bigint {
    return message.a + message.b;
  }
}

export class Divider extends provider.CalculatorRouter {
  override handleDivide({ dividend, divisor }: provider.Divide): Quotient {
    const value = dividend / divisor;
    const remainder = dividend % divisor;

    return remainder === 0n ? new Quotient.Exact({ value }) : new Quotient.WithRemainder({ value, remainder });
  }
}

export class Logger extends provider.CalculatorRouter {
  readonly loggedTexts: string[] = [];
  #wake?: () => void;

  override handleLog(message: provider.Log): void {
    this.loggedTexts.push(message.text);
    this.#wake?.();
  }

  waitForNext(): Promise<void> {
    return new Promise((resolve) => (this.#wake = resolve));
  }
}

export class Confirmer extends client.UserRouter {
  override async handleConfirm(request: client.Confirm): Promise<boolean> {
    return request.question.endsWith('?');
  }
}

export class Doubler extends provider.CalculatorRouter {
  override async handleAdd(_message: provider.Add, next: NextHandler<bigint>): Promise<bigint> {
    return 2n * (await next());
  }
}

export class Failer extends provider.CalculatorRouter {
  override handleAdd(): bigint {
    throw new Error('overflow');
  }

  override async handleDivide(): Promise<Quotient> {
    throw ChannelError.fail(DivisionFailure.ByZero);
  }
}

export class InvalidAdder extends provider.CalculatorRouter {
  // @ts-expect-error: `Add` replies with a number
  override handleAdd(): string {
    return 'three';
  }
}

export function createMemoryTransport(options: TransportOptions = {}) {
  const driver = new MemoryDriver();
  const scheduler = options.scheduler ?? new RuntimeScheduler();
  const transport = startTransport(driver, { ...options, scheduler });

  return { driver, transport, scheduler };
}

export async function createProvider(options: ChannelOptions = NO_CHECKS, transportOptions?: TransportOptions) {
  const { driver, transport, scheduler } = createMemoryTransport(transportOptions);
  const calculator = new provider.CalculatorChannel(transport, options);

  await settle();
  driver.take();

  return { driver, transport, scheduler, calculator };
}

export async function createConnectedClient(options: ChannelOptions = NO_CHECKS) {
  const { driver, transport, scheduler } = createMemoryTransport();
  const user = new client.UserChannel(transport, options);

  driver.deliver(Role.Client, NO_CONNECTION, ack());
  await settle();
  driver.take();

  return { driver, transport, scheduler, user };
}

export async function createConnectedProvider(
  options: ChannelOptions = NO_CHECKS,
  transportOptions?: TransportOptions
) {
  const fixture = await createProvider(options, transportOptions);

  fixture.driver.deliver(Role.Provider, NO_CONNECTION, open());
  await settle();
  fixture.driver.take();

  return fixture;
}

export function createPair() {
  const ports = new MessageChannel();
  const calculator = new provider.CalculatorChannel(startTransport(new UntrackedPortDriver(ports.port2)), NO_CHECKS);
  const user = new client.UserChannel(startTransport(new UntrackedPortDriver(ports.port1)), NO_CHECKS);

  onTestFinished(() => {
    user.close();
    calculator.close();
    ports.port1.close();
    ports.port2.close();
  });

  return { user, calculator };
}

export function createRoutedPair() {
  const { user, calculator } = createPair();
  const logger = new Logger();

  calculator.use(logger, new Doubler(), new Adder(), new Divider());

  return { user, logger };
}

export function waitForLog(calculator: provider.CalculatorChannel): Promise<provider.Log> {
  return new Promise<provider.Log>((resolve) =>
    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleLog(message: provider.Log): void {
          resolve(message);
        }
      })()
    )
  );
}

export function waitForProgress(user: client.UserChannel): Promise<client.Progress> {
  return new Promise<client.Progress>((resolve) =>
    user.use(
      new (class extends client.UserRouter {
        override handleProgress(message: client.Progress): void {
          resolve(message);
        }
      })()
    )
  );
}

export function createProgress(note?: string | null): provider.Progress {
  return new provider.Progress({
    phase: Phase.Active,
    doneShare: null,
    steps: [
      new Step({ name: 'divide', result: new Quotient.WithRemainder({ value: 2n, remainder: 1n }) }),
      new Step({ name: 'wait', result: null })
    ],
    counts: { divisions: 1 },
    note
  });
}

export async function createWatchedClient() {
  vi.useFakeTimers();

  const { driver, user } = await createConnectedClient(HEALTH_CHECK);
  const healthReports: Health[] = [];
  const removedHealthReports: Health[] = [];

  user.subscribeHealth((health) => healthReports.push(health));

  const remove = user.subscribeHealth((health) => removedHealthReports.push(health));

  remove();

  return { driver, user, healthReports, removedHealthReports };
}

export function pongEach(driver: MemoryDriver, checks: number): void {
  for (let check = 0; check < checks; check++) {
    vi.advanceTimersByTime(100);
    driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Pong });
  }
}

export class MemoryLink {
  readonly deliveredBatches: Uint8Array[] = [];
  readonly #queue: { to: LinkedDriver; batch: Uint8Array }[] = [];
  readonly scheduler = new DeferredScheduler();
  readonly client = new LinkedDriver(this);
  readonly provider = new LinkedDriver(this);
  #clientTransport: Transport | undefined;
  #providerTransport: Transport | undefined;

  get clientTransport(): Transport {
    return (this.#clientTransport ??= startTransport(this.client, { scheduler: this.scheduler }));
  }

  get providerTransport(): Transport {
    return (this.#providerTransport ??= startTransport(this.provider, { scheduler: this.scheduler }));
  }

  post(from: LinkedDriver, batch: Uint8Array): void {
    this.#queue.push({ to: from === this.client ? this.provider : this.client, batch: batch.slice() });
  }

  deliver(): void {
    while (this.deliverNext());
  }

  deliverNext(): boolean {
    this.scheduler.drainDeferred();

    const next = this.#queue.shift();

    if (next === undefined) return false;
    this.deliveredBatches.push(next.batch);
    next.to.receiver?.receive(next.batch);

    return true;
  }
}

export class LinkedDriver extends Driver {
  readonly transport = 'memory';
  receiver: Receiver | undefined;
  readonly #link: MemoryLink;

  constructor(link: MemoryLink) {
    super();
    this.#link = link;
  }

  open(receiver: Receiver): () => void {
    this.receiver = receiver;

    return () => {
      this.receiver = undefined;
    };
  }

  submit(batch: Uint8Array): Submission {
    this.#link.post(this, batch);

    return Submission.UNTRACKED;
  }
}

export class Delayer extends provider.CalculatorRouter {
  readonly delayedRequests: { message: provider.Add; signal: AbortSignal; respond(sum: bigint): void }[] = [];
  #notifyArrival?: () => void;

  override handleAdd(message: provider.Add, _next: unknown, context: RouteContext): Promise<bigint> {
    return new Promise((respond) => {
      this.delayedRequests.push({ message, signal: context.signal, respond });
      this.#notifyArrival?.();
    });
  }

  awaitArrival(): Promise<void> {
    return this.delayedRequests.length > 0
      ? Promise.resolve()
      : new Promise((resolve) => (this.#notifyArrival = resolve));
  }
}

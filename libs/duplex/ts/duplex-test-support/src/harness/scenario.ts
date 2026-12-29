import { startTransport } from './transport.js';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { Ajv2020 } from 'ajv/dist/2020.js';
import { inject, vi } from 'vitest';

import { BinaryWriter } from '@typeport/typecast-binary';
import { HandshakeDenial, type HandshakeHandler } from '@typeport/duplex-provider';
import {
  ErrorCode,
  Requirement,
  Violation,
  CORE,
  DEFAULT_HEALTH_CHECK,
  Role,
  type VersionNumber
} from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelErrorKind, ChannelError, Transport, type SecurityFactory } from '@typeport/duplex-transport';
import {
  ConnectionStateKind,
  Health,
  type ChannelOptions,
  type IncomingStream,
  type NextHandler,
  type ResponseStream,
  type ResponseWriter,
  type StreamWriter
} from '@typeport/duplex-channel';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { TaskScheduler } from './scheduler.js';
import { DivisionFailure, Phase, Quotient } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { CalculationMigration1 } from '@typeport/duplex-test-support/fixtures/calculator.provider.migration';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as v2 from '@typeport/duplex-test-support/fixtures/calculator.v2.provider';
import * as login from '@typeport/duplex-test-support/fixtures/login.provider';
import * as loginMember from '@typeport/duplex-test-support/fixtures/login.client';
import * as asker from '@typeport/duplex-test-support/fixtures/vault.client';
import * as vault from '@typeport/duplex-test-support/fixtures/vault.provider';
import { MemoryDriver, NO_CHECKS, zeroRandomValues } from './channel.js';
import {
  decode,
  encode,
  encodeFrame,
  encodeHex,
  encodeViolation,
  decodeHex,
  type TestBatch,
  type TestFrame
} from './frames.js';

enum ProtocolMajor {
  V1 = 1,
  V2 = 2
}

const ROLES = { client: Role.Client, provider: Role.Provider } as const;
const PROTOCOLS = { calculator: client.Calculation, login: login.Login, vault: vault.Vault } as const;

export interface ScenarioFile {
  description: string;
  peer: keyof typeof ROLES;
  requires?: string[];
  protocol?: keyof typeof PROTOCOLS;
  major?: ProtocolMajor;
  migrates?: boolean;
  open?: { user: string; token: string };
  connected?: boolean;
  neighbour?: boolean;
  healthCheck?: boolean;
  unhandled?: string[];
  limits?: { queued?: number; pending?: number; responding?: number; waiting?: number; message?: number };
  streamWindow?: number;
  unvalidated?: boolean;
  security?: { channel: SecuredEnd; remote: SecuredEnd };
  steps: Json[];
}

export interface SecuredEnd {
  identity?: number;
  trusts?: number[];
  signsBatches?: boolean;
}

export type SecurityFactoryBuilder = (role: Role, end: SecuredEnd) => SecurityFactory;

type Json = any;

const CORE_OFFSET = 0;

type Subject = (typeof PROTOCOLS)[keyof typeof PROTOCOLS];

function parseEntry(value: Json): [string, Json] {
  const entries = Object.entries(value as object);

  if (entries.length !== 1) throw new TypeError(`not one entry: ${JSON.stringify(value)}`);

  return entries[0]!;
}

function parseEnumMember<E extends number>(enumeration: object, name: string): E {
  const value = (enumeration as Record<string, unknown>)[name];

  if (typeof value !== 'number') throw new TypeError(`no member ${name}`);

  return value as E;
}

function parseErrorCode(name: string): ErrorCode {
  return parseEnumMember<ErrorCode>(ErrorCode, name);
}

function parseId(message: object): number {
  return (message.constructor as unknown as { id: number }).id;
}

type CalculatorMessage =
  | client.Log
  | client.Add
  | client.Divide
  | client.Reset
  | client.Count
  | client.Sum
  | provider.Confirm
  | provider.Progress;

function createMessage(value: Json, subject: Subject = client.Calculation): CalculatorMessage | loginMember.Whoami {
  const [name, fields] = parseEntry(value);

  if (subject === login.Login) {
    if (name === 'Whoami') return new loginMember.Whoami();
    throw new TypeError(`no message ${name}`);
  }

  switch (name) {
    case 'Log':
      return new client.Log({ text: fields.text });
    case 'Add':
      return new client.Add({ a: BigInt(fields.a), b: BigInt(fields.b) });
    case 'Divide':
      return new client.Divide({
        dividend: BigInt(fields.dividend),
        divisor: BigInt(fields.divisor),
        precision: fields.precision
      });
    case 'Reset':
      return new client.Reset();
    case 'Count':
      return new client.Count({ to: fields.to });
    case 'Sum':
      return new client.Sum();
    case 'Confirm':
      return new provider.Confirm({ question: fields.question });
    case 'Progress':
      return new provider.Progress({
        phase: parseEnumMember<Phase>(Phase, fields.phase),
        doneShare: null,
        steps: [],
        counts: {},
        eta: fields.eta
      });
    default:
      throw new TypeError(`no message ${name}`);
  }
}

const MESSAGES: Record<string, { readonly id: number }> = {
  Log: client.Log,
  Add: client.Add,
  Divide: client.Divide,
  Reset: client.Reset,
  Count: client.Count,
  Sum: client.Sum,
  Confirm: provider.Confirm,
  Progress: provider.Progress
};

function parseQuotient(value: Json): Quotient {
  const [name, fields] = parseEntry(value);

  if (name === 'Exact') return new Quotient.Exact({ value: BigInt(fields.value) });
  if (name === 'WithRemainder')
    return new Quotient.WithRemainder({ value: BigInt(fields.value), remainder: BigInt(fields.remainder) });
  throw new TypeError(`no quotient ${name}`);
}

function toQuotientJson(value: client.Quotient): Json {
  if (value instanceof client.Quotient.WithRemainder)
    return { WithRemainder: { value: Number(value.value), remainder: Number(value.remainder) } };
  if (value instanceof client.Quotient.Exact) return { Exact: { value: Number(value.value) } };
  throw new TypeError('no quotient');
}

function toResponseJson(value: unknown): Json {
  return typeof value === 'bigint' ? Number(value) : value;
}

function toProgressJson(progress: client.Progress): Json {
  const fields: Json = { phase: client.Phase[progress.phase] };

  if (progress.eta !== undefined) fields.eta = progress.eta;

  return { Progress: fields };
}

function writeToHex(minor: number, write: (writer: BinaryWriter) => void): string {
  const writer = new BinaryWriter();

  writer.minor = minor;
  write(writer);

  return encodeHex(writer.getBytes());
}

function formatVersion(version: VersionNumber): string {
  return `${version.major}.${version.minor}`;
}

function findMessage(fields: Json): [string, Json] {
  const messageEntry = Object.entries(fields as object).find(([key]) => key !== 'id');

  if (messageEntry === undefined) throw new TypeError(`no message in ${JSON.stringify(fields)}`);

  return messageEntry;
}

function createFrame(value: Json, minor: number, subject: Subject): TestFrame {
  const [kind, fields] = parseEntry(value);

  switch (kind) {
    case 'Message': {
      if (fields.body !== undefined)
        return { kind: FrameKind.Message, typeId: MESSAGES[fields.message]!.id, id: fields.id, body: fields.body };

      const sentMessage = createMessage(Object.fromEntries([findMessage(fields)]), subject);

      return {
        kind: FrameKind.Message,
        typeId: parseId(sentMessage),
        id: fields.id,
        body: writeToHex(minor, (writer) => sentMessage.write(writer))
      };
    }

    case 'ResponseEnd': {
      const [name, response] = findMessage(fields);
      const body = writeToHex(minor, (writer) => {
        if (name === 'Whoami') login.Whoami.writeResponseEnd(writer, response);
        else if (name === 'Add') provider.Add.writeResponseEnd(writer, BigInt(response));
        else if (name === 'Divide') provider.Divide.writeResponseEnd(writer, parseQuotient(response));
        else if (name === 'Confirm') client.Confirm.writeResponseEnd(writer, response);
        else if (name === 'Count') provider.Count.writeResponseEnd(writer, BigInt(response));
        else if (name === 'Sum') provider.Sum.writeResponseEnd(writer, BigInt(response));
        else throw new TypeError(`${name} has no response`);
      });

      return { kind: FrameKind.ResponseEnd, id: fields.id, body };
    }

    case 'ResponseStart':
      return {
        kind: FrameKind.ResponseStart,
        id: fields.id,
        body: writeToHex(minor, (writer) =>
          provider.Count.writeResponseStart(writer, parseEnumMember<Phase>(Phase, fields.Count))
        )
      };
    case 'ResponseItem':
      return {
        kind: FrameKind.ResponseItem,
        id: fields.id,
        body: writeToHex(minor, (writer) => provider.Count.writeResponseItem(writer, fields.Count))
      };
    case 'ResponseItems': {
      const items = fields.Count as number[];

      return {
        kind: FrameKind.ResponseItems,
        id: fields.id,
        count: items.length,
        body: writeToHex(minor, (writer) => {
          for (const item of items) {
            const start = writer.size;

            writer.writeByte(0);
            provider.Count.writeResponseItem(writer, item);
            writer.finishLength(start);
          }
        })
      };
    }

    case 'MessageItem':
      return {
        kind: FrameKind.MessageItem,
        id: fields.id,
        body: fields.body ?? writeToHex(minor, (writer) => client.Sum.writeMessageItem(writer, BigInt(fields.Sum)))
      };
    case 'MessageItems': {
      const items = fields.Sum as number[];

      return {
        kind: FrameKind.MessageItems,
        id: fields.id,
        count: items.length,
        body: writeToHex(minor, (writer) => {
          for (const item of items) {
            const start = writer.size;

            writer.writeByte(0);
            client.Sum.writeMessageItem(writer, BigInt(item));
            writer.finishLength(start);
          }
        })
      };
    }

    case 'MessageEnd':
      return { kind: FrameKind.MessageEnd, id: fields.id, body: '' };
    case 'ResponseCredit':
      return { kind: FrameKind.ResponseCredit, id: fields.id, count: fields.count };
    case 'MessageCredit':
      return { kind: FrameKind.MessageCredit, id: fields.id, count: fields.count };
    case 'Cancel':
      return { kind: FrameKind.Cancel, id: fields.id };
    case 'Fragment': {
      const encodedFrameBytes = encodeFrame(createFrame(fields.of, minor, subject));
      const to = fields.to ?? encodedFrameBytes.length;

      return {
        kind: FrameKind.Fragment,
        ends: to === encodedFrameBytes.length,
        bytes: encodeHex(encodedFrameBytes.subarray(fields.from ?? 0, to))
      };
    }

    case 'Failure': {
      if (fields.rejected !== undefined) {
        const violation =
          fields.violation === undefined ? '' : encodeViolation(parseViolation(fields.violation), minor);

        return { kind: FrameKind.Failure, id: fields.id, code: parseErrorCode(fields.rejected), body: violation };
      }

      const [name, failure] = findMessage(fields);

      if (name !== 'Divide') throw new TypeError(`${name} declares no failure`);

      const declaredFailure = parseEnumMember<DivisionFailure>(DivisionFailure, failure);

      return {
        kind: FrameKind.Failure,
        id: fields.id,
        code: undefined,
        body: writeToHex(minor, (writer) => provider.Divide.writeFailure(writer, declaredFailure))
      };
    }

    case 'Listen':
      return { kind: FrameKind.Listen };
    case 'Ping':
      return { kind: FrameKind.Ping };
    case 'Pong':
      return { kind: FrameKind.Pong };
    case 'Open': {
      const protocol = parseVersion(fields.protocol, subject.version);

      return {
        kind: FrameKind.Open,
        id: fields.id,
        core: parseVersion(fields.core, CORE),
        protocol,
        fingerprint: fields.fingerprint ?? resolveFingerprint(protocol, subject),
        payload: encodePayload(kind, fields)
      };
    }

    case 'Ack': {
      const protocol = parseVersion(fields.protocol, subject.version);

      return {
        kind: FrameKind.Ack,
        id: fields.id,
        connection: fields.connection,
        core: parseVersion(fields.core, CORE),
        protocol,
        fingerprint: fields.fingerprint ?? resolveFingerprint(protocol, subject),
        deprecation: fields.deprecation ?? null,
        payload: encodePayload(kind, fields)
      };
    }

    case 'Refuse':
      return {
        kind: FrameKind.Refuse,
        id: fields.id,
        reason: parseErrorCode(fields.reason),
        core: parseVersion(fields.core, CORE),
        protocol: parseVersion(fields.protocol, subject.version),
        majors: fields.majors ?? [subject.version.major],
        payload: encodePayload(kind, fields)
      };
    case 'Close':
      return { kind: FrameKind.Close, reason: parseErrorCode(fields.reason) };
    case 'Unknown':
      return { kind: fields.kind, payload: fields.payload } as unknown as TestFrame;
    default:
      throw new TypeError(`no frame ${kind}`);
  }
}

function parseVersion(text: string | undefined, fallback: VersionNumber): VersionNumber {
  if (text === undefined) return fallback;

  const [major, minor] = text.split('.').map(Number);

  if (major === undefined || minor === undefined) throw new TypeError(`\`${text}\` is no version`);

  return { major, minor };
}

function resolveFingerprint(version: VersionNumber, subject: Subject): number {
  if (version.major !== subject.version.major) return 0;

  return subject.versions[version.minor]?.fingerprint ?? 0;
}

function encodePayload(kind: string, fields: Json): Uint8Array {
  if (fields.payloadBytes !== undefined) return decodeHex(fields.payloadBytes);
  if (fields.payload === undefined) return new Uint8Array(0);

  const writer = new BinaryWriter();

  if (kind === 'Open') loginMember.LoginHandshake.writeOpen(writer, new loginMember.Credentials(fields.payload));
  else if (kind === 'Ack') login.LoginHandshake.writeAck(writer, new login.Session(fields.payload));
  else login.LoginHandshake.writeRefusal(writer, parseEnumMember<login.Denial>(login.Denial, fields.payload));

  return writer.getBytes();
}

function encodeBatch(value: Json, from: Role, subject: Subject): Uint8Array {
  if (value.bytes !== undefined) return decodeHex(value.bytes);

  const knownFrames: TestFrame[] = [];
  const unknown: { at: number; kind: number; payload: string }[] = [];

  for (const item of value.frames as Json[]) {
    const [kind] = parseEntry(item);

    if (kind === 'Unknown')
      unknown.push({ at: knownFrames.length, kind: item.Unknown.kind, payload: item.Unknown.payload });
    else knownFrames.push(createFrame(item, value.minor ?? BinaryWriter.NEWEST_MINOR, subject));
  }

  const sender: ScenarioFile['peer'] | undefined = value.from;
  const test: TestBatch = {
    channel: value.channel ?? subject.channelId,
    from: sender === undefined ? from : ROLES[sender],
    connection: value.connection,
    frames: knownFrames
  };
  let bytes = encode(test, unknown);

  if (value.core !== undefined) bytes[CORE_OFFSET] = value.core;
  if (value.truncate !== undefined) bytes = bytes.slice(0, bytes.length - value.truncate);

  return bytes;
}

function createOutcomeReader(responsePromise: Promise<unknown>, formatResponse: (value: any) => Json): () => Json {
  let result: Json = 'pending';

  responsePromise.then(
    (value) => (result = { response: formatResponse(value) }),
    (error: unknown) => (result = toErrorJson(error))
  );

  return () => result;
}

enum PendingExchangeKind {
  Value,
  Count,
  Sum
}

type PendingExchange =
  | { kind: PendingExchangeKind.Value; readOutcome: () => Json; abort: AbortController }
  | {
      kind: PendingExchangeKind.Count;
      stream: ResponseStream<client.Phase, bigint, number>;
      start?: Json;
      items: Json[];
      endResult?: Json;
    }
  | { kind: PendingExchangeKind.Sum; terms: StreamWriter<void, bigint>; readOutcome: () => Json };

function toCountJson(pendingExchange: Extract<PendingExchange, { kind: PendingExchangeKind.Count }>): Json {
  return {
    ...(pendingExchange.start === undefined ? {} : { start: pendingExchange.start }),
    items: pendingExchange.items,
    ...(pendingExchange.endResult ?? {})
  };
}

function parseViolation(value: Json): Violation {
  return new Violation({
    path: value.path,
    requirement: (Requirement as unknown as Record<string, Requirement>)[value.requirement]!
  });
}

function toErrorJson(error: unknown): Json {
  if (!(error instanceof ChannelError)) return { error: String(error) };
  if (error.violation !== undefined) {
    return { invalid: { path: [...error.violation.path], requirement: Requirement[error.violation.requirement] } };
  }

  if (error.kind === ChannelErrorKind.Failure)
    return { failed: client.DivisionFailure[error.failure as client.DivisionFailure] ?? String(error.failure) };
  if (error.kind === ChannelErrorKind.Unavailable) return 'unsupported';

  const code = ErrorCode[error.code!];

  if (error.kind === ChannelErrorKind.Rejection) return { rejected: code };
  if (error.kind === ChannelErrorKind.ChannelEnd) return { closed: code };

  return { denied: code };
}

async function drain(): Promise<void> {
  for (let round = 0; round < 3; round++) await new Promise((resolve) => setImmediate(resolve));
}

class CalculatorScenarioRouter extends provider.CalculatorRouter {
  constructor(
    private readonly unhandledNames: string[],
    private readonly receivedMessages: Json[]
  ) {
    super();
  }

  override handleLog(message: provider.Log, next: NextHandler<void>): void {
    if (this.unhandledNames.includes('Log')) return next() as unknown as void;
    this.receivedMessages.push({ Log: { text: message.text } });
  }

  override handleAdd(message: provider.Add, next: NextHandler<bigint>): bigint | Promise<bigint> {
    if (this.unhandledNames.includes('Add')) return next();

    return message.a + message.b;
  }

  override async handleCount(
    message: provider.Count,
    stream: ResponseWriter<Phase, number>,
    next: NextHandler<bigint>
  ): Promise<bigint> {
    if (this.unhandledNames.includes('Count')) return next();
    stream.start(Phase.Active);
    for (let number = 1; number <= message.to; number++) await stream.send(number);

    return BigInt((message.to * (message.to + 1)) / 2);
  }

  override async handleSum(
    _message: provider.Sum,
    terms: IncomingStream<void, bigint>,
    next: NextHandler<bigint>
  ): Promise<bigint> {
    if (this.unhandledNames.includes('Sum')) return next();

    let sum = 0n;

    for await (const term of terms) sum += term;

    return sum;
  }

  override handleDivide(
    { dividend, divisor }: provider.Divide,
    next: NextHandler<Quotient>
  ): Quotient | Promise<Quotient> {
    if (this.unhandledNames.includes('Divide')) return next();
    if (divisor === 0n) throw ChannelError.fail(DivisionFailure.ByZero);

    const value = dividend / divisor;
    const remainder = dividend % divisor;

    return remainder === 0n ? new Quotient.Exact({ value }) : new Quotient.WithRemainder({ value, remainder });
  }
}

class UserScenarioRouter extends client.UserRouter {
  constructor(
    private readonly unhandledNames: string[],
    private readonly receivedMessages: Json[]
  ) {
    super();
  }

  override handleProgress(message: client.Progress, next: NextHandler<void>): void {
    if (this.unhandledNames.includes('Progress')) return next() as unknown as void;
    this.receivedMessages.push(toProgressJson(message));
  }

  override handleConfirm(message: client.Confirm, next: NextHandler<boolean>): boolean | Promise<boolean> {
    if (this.unhandledNames.includes('Confirm')) return next();

    return message.question.endsWith('?');
  }
}

class LoginAuthenticator implements HandshakeHandler<login.Credentials, login.Session> {
  constructor(private readonly unhandledNames: string[]) {}

  routeHandshake(open: login.Credentials): login.Session | Promise<login.Session> {
    if (this.unhandledNames.includes('Open')) throw ChannelError.reject(ErrorCode.UnhandledMessage);
    if (open.user !== 'ada') throw HandshakeDenial.create(login.Denial.UnknownUser);
    if (open.token !== 't0k') throw HandshakeDenial.create(login.Denial.WrongToken);

    return new login.Session({ greeting: `hello, ${open.user}` });
  }
}

class Directory extends login.ServiceRouter {
  constructor(private readonly unhandledNames: string[]) {
    super();
  }

  override handleWhoami(_message: login.Whoami, next: NextHandler<string>): string | Promise<string> {
    if (this.unhandledNames.includes('Whoami')) return next();

    return 'ada';
  }
}

class Upgrade extends CalculationMigration1 {
  override migrateAdd(message: provider.Add): v2.Add {
    return new v2.Add({ terms: [message.a, message.b] });
  }
}

class CalculatorV2ScenarioRouter extends v2.CalculatorRouter {
  constructor(
    private readonly unhandledNames: string[],
    private readonly receivedMessages: Json[]
  ) {
    super();
  }

  override handleLog(message: v2.Log, next: NextHandler<void>): void {
    if (this.unhandledNames.includes('Log')) return next() as unknown as void;
    this.receivedMessages.push({ Log: { text: message.text } });
  }

  override handleAdd(message: v2.Add, next: NextHandler<bigint>): bigint | Promise<bigint> {
    if (this.unhandledNames.includes('Add')) return next();

    return message.terms.reduce((sum, term) => sum + term, 0n);
  }

  override async handleCount(
    message: v2.Count,
    stream: ResponseWriter<v2.Phase, number>,
    next: NextHandler<bigint>
  ): Promise<bigint> {
    if (this.unhandledNames.includes('Count')) return next();
    stream.start(v2.Phase.Active);
    for (let number = 1; number <= message.to; number++) await stream.send(number);

    return BigInt((message.to * (message.to + 1)) / 2);
  }

  override async handleSum(
    _message: v2.Sum,
    terms: IncomingStream<void, bigint>,
    next: NextHandler<bigint>
  ): Promise<bigint> {
    if (this.unhandledNames.includes('Sum')) return next();

    let sum = 0n;

    for await (const term of terms) sum += term;

    return sum;
  }

  override handleDivide(
    { dividend, divisor }: v2.Divide,
    next: NextHandler<v2.Quotient>
  ): v2.Quotient | Promise<v2.Quotient> {
    if (this.unhandledNames.includes('Divide')) return next();
    if (divisor === 0n) throw ChannelError.fail(v2.DivisionFailure.ByZero);

    const value = dividend / divisor;
    const remainder = dividend % divisor;

    return remainder === 0n ? new v2.Quotient.Exact({ value }) : new v2.Quotient.WithRemainder({ value, remainder });
  }
}

type AnyChannel =
  | client.UserChannel
  | provider.CalculatorChannel
  | v2.CalculatorChannel
  | loginMember.MemberChannel
  | login.ServiceChannel
  | asker.AskerChannel
  | vault.KeeperChannel;

class Keeper extends vault.KeeperRouter {
  override handleReveal(message: vault.Reveal): string {
    return `the ${message.name}`;
  }
}

interface PairedChannel {
  readonly driver: MemoryDriver;
  readonly channel: AnyChannel;
  forge: boolean;
}

export class Scenario {
  readonly #driver = new MemoryDriver();
  readonly #role: Role;
  readonly #subject: Subject;
  readonly #channel: AnyChannel;
  readonly #receivedMessages: Json[] = [];
  readonly #deprecations: Json[] = [];
  readonly #pendingExchanges = new Map<string, PendingExchange>();

  readonly #pairedChannel: PairedChannel | undefined;
  readonly #neighbour: AnyChannel | undefined;

  private constructor(file: ScenarioFile, buildSecurity?: SecurityFactoryBuilder) {
    this.#role = ROLES[file.peer];
    this.#subject = PROTOCOLS[file.protocol ?? 'calculator'];

    const transport = Scenario.#transport(file, this.#role, 'channel', this.#driver, buildSecurity);

    this.#channel = Scenario.#findChannel(file, this.#role, transport, this.#receivedMessages);
    if (file.neighbour === true)
      this.#neighbour = Scenario.#findChannel(file, this.#remote, transport, this.#receivedMessages);
    this.#channel.subscribeAck((active) => {
      if (active.deprecation === undefined) return;
      this.#deprecations.push({ version: formatVersion(active.deprecation.version), note: active.deprecation.note });
    });
    if (file.security === undefined) return;

    const remote = this.#role === Role.Client ? Role.Provider : Role.Client;
    const driver = new MemoryDriver();
    const channel = Scenario.#findChannel(
      file,
      remote,
      Scenario.#transport(file, remote, 'remote', driver, buildSecurity),
      []
    );

    this.#pairedChannel = { driver, channel, forge: false };
  }

  static #findChannel(file: ScenarioFile, role: Role, transport: Transport, receivedMessages: Json[]): AnyChannel {
    const unhandledNames = file.unhandled ?? [];
    const checks: ChannelOptions = file.healthCheck === true ? { healthCheck: DEFAULT_HEALTH_CHECK } : NO_CHECKS;
    const {
      queued: queuedItems,
      pending: pendingItems,
      responding: activeResponses,
      waiting: readyItems,
      message: maxMessage
    } = file.limits ?? {};
    const limits = Object.fromEntries(
      Object.entries({
        queuedItems,
        pendingItems,
        activeResponses,
        readyItems
      }).filter(([, value]) => value !== undefined)
    );
    const options: ChannelOptions = {
      ...checks,
      limits,
      streamWindow: file.streamWindow,
      maxMessage,
      skipValidation: file.unvalidated
    };
    const isClient = role === Role.Client;

    if (file.protocol === 'login') {
      return isClient
        ? new loginMember.MemberChannel(transport, { ...options, open: new loginMember.Credentials(file.open!) })
        : new login.ServiceChannel(transport, {
            ...options,
            handshakeHandlers: [new LoginAuthenticator(unhandledNames)],
            routers: [new Directory(unhandledNames)]
          });
    }

    if (file.protocol === 'vault')
      return isClient
        ? new asker.AskerChannel(transport, options)
        : new vault.KeeperChannel(transport, { ...options, routers: [new Keeper()] });
    if (file.major === ProtocolMajor.V2) {
      return new v2.CalculatorChannel(transport, {
        ...options,
        routers: [new CalculatorV2ScenarioRouter(unhandledNames, receivedMessages)],
        migrations: file.migrates !== false ? [new Upgrade()] : []
      });
    }

    return isClient
      ? new client.UserChannel(transport, {
          ...options,
          routers: [new UserScenarioRouter(unhandledNames, receivedMessages)]
        })
      : new provider.CalculatorChannel(transport, {
          ...options,
          routers: [new CalculatorScenarioRouter(unhandledNames, receivedMessages)]
        });
  }

  static #transport(
    file: ScenarioFile,
    role: Role,
    end: keyof NonNullable<ScenarioFile['security']>,
    driver: MemoryDriver,
    buildSecurity?: SecurityFactoryBuilder
  ): Transport {
    const scheduler = new TaskScheduler();

    if (file.security === undefined) return startTransport(driver, { scheduler });
    if (buildSecurity === undefined) throw new Error('a secure scenario requires a security factory builder');

    return startTransport(driver, { security: buildSecurity(role, file.security[end]), scheduler });
  }

  static async run(file: ScenarioFile, buildSecurity?: SecurityFactoryBuilder): Promise<void> {
    zeroRandomValues();
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'setTimeout', 'clearTimeout', 'performance'] });
    try {
      const scenario = new Scenario(file, buildSecurity);

      await new Promise((resolve) => setImmediate(resolve));
      if (file.connected === true) await scenario.#connect();
      for (const [index, step] of file.steps.entries()) {
        try {
          await scenario.#perform(step);
        } catch (error) {
          throw new Error(`step ${index}, ${JSON.stringify(step)}:\n${(error as Error).message}`, { cause: error });
        }
      }
    } finally {
      vi.useRealTimers();
      vi.restoreAllMocks();
    }
  }

  async #perform(step: Json): Promise<void> {
    if (step.expect !== undefined) return this.#expect(step.expect);
    if (step.take !== undefined) return this.#take(step.of, step.take);
    this.#step(step);
  }

  get #remote(): Role {
    return this.#role === Role.Client ? Role.Provider : Role.Client;
  }

  async #connect(): Promise<void> {
    if (this.#pairedChannel !== undefined) {
      await this.#pass();
      if (this.#channel.connection === undefined) throw new Error("didn't connect");

      return;
    }

    await drain();
    this.#driver.take();

    const login = this.#subject !== client.Calculation;
    const frames =
      this.#role === Role.Client
        ? [{ Ack: { id: 0, connection: 1, ...(login ? { payload: { greeting: 'hello, ada' } } : {}) } }]
        : [{ Open: { id: 0, ...(login ? { payload: { user: 'ada', token: 't0k' } } : {}) } }];

    this.#receive({ connection: 0, frames });
    await drain();
    await this.#connectNeighbour();
    this.#driver.take();
    if (this.#channel.connection === undefined) throw new Error("didn't connect");
  }

  async #connectNeighbour(): Promise<void> {
    if (this.#neighbour === undefined) return;

    const isClient = this.#role === Role.Client;

    this.#receive({
      connection: 0,
      from: isClient ? 'client' : 'provider',
      frames: [isClient ? { Open: { id: 0 } } : { Ack: { id: 0, connection: 1 } }]
    });
    await drain();
    if (this.#neighbour.connection === undefined) throw new Error("the neighbour didn't connect");
  }

  async #pass(): Promise<void> {
    const pairedChannel = this.#pairedChannel;

    if (pairedChannel === undefined) return;
    for (;;) {
      await drain();

      const sentBatches = this.#driver.postedBatches.splice(0);

      for (const batch of sentBatches) pairedChannel.driver.dispatch(batch);
      await drain();

      const returnedBatches = pairedChannel.driver.postedBatches.splice(0);

      if (pairedChannel.forge && returnedBatches.length > 0) {
        const forgedBatch = returnedBatches[0]!.slice();

        forgedBatch[forgedBatch.length - 1]! ^= 1;
        returnedBatches[0] = forgedBatch;
        pairedChannel.forge = false;
      }

      for (const batch of returnedBatches) this.#driver.dispatch(batch);
      if (sentBatches.length === 0 && returnedBatches.length === 0) return;
    }
  }

  #receive(value: Json): void {
    this.#driver.dispatch(encodeBatch(value, this.#remote, this.#subject));
  }

  #step(step: Json): void {
    if (step.receive !== undefined) return this.#receive(step.receive);
    if (step.send !== undefined) {
      if (step.as === undefined) return this.#notify(step.send, step.fails);

      return this.#sendRequest(step.send, step.as);
    }

    if (step.drop !== undefined) return this.#drop(step.drop);
    if (step.item !== undefined) return this.#sendItem(step.into, step.item);
    if (step.end !== undefined) return this.#end(step.end);
    if (step.check !== undefined) {
      for (let check = 0; check < step.check; check++) vi.advanceTimersByTime(DEFAULT_HEALTH_CHECK.interval);

      return;
    }

    if (step.wait !== undefined) {
      vi.advanceTimersByTime(step.wait);

      return;
    }

    if (step.close !== undefined) return this.#channel.close(parseErrorCode(step.close));
    if (step.forge !== undefined) {
      if (this.#pairedChannel === undefined) throw new Error('no remote channel to forge for');
      this.#pairedChannel.forge = true;

      return;
    }

    if (step.disconnect !== undefined) return this.#driver.disconnect();
    throw new TypeError('no step');
  }

  #notify(value: Json, fails: Json): void {
    let outcome: Json;

    try {
      const notification = createMessage(value, this.#subject);

      if (this.#channel instanceof v2.CalculatorChannel)
        this.#channel.send(Scenario.#convertToV2Progress(notification as provider.Progress));
      else (this.#channel as client.UserChannel).send(notification as client.Log | client.Reset);
    } catch (error) {
      outcome = toErrorJson(error);
    }

    if (JSON.stringify(outcome) !== JSON.stringify(fails)) {
      throw new Error(`notified: ${JSON.stringify(outcome)}, expected ${JSON.stringify(fails)}`);
    }
  }

  static #convertToV2Progress(progress: provider.Progress): v2.Progress {
    return new v2.Progress({
      phase: progress.phase as unknown as v2.Phase,
      doneShare: null,
      steps: [],
      counts: {},
      eta: progress.eta
    });
  }

  #sendRequest(value: Json, name: string): void {
    if (this.#channel instanceof asker.AskerChannel) {
      const [kind, fields] = parseEntry(value);

      if (kind !== 'Reveal') throw new TypeError(`no message ${kind}`);

      const abort = new AbortController();
      const response = this.#channel.send(new asker.Reveal({ name: fields.name }), { signal: abort.signal });

      this.#pendingExchanges.set(name, {
        kind: PendingExchangeKind.Value,
        readOutcome: createOutcomeReader(response, (value) => value),
        abort
      });

      return;
    }

    const sentMessage = createMessage(value, this.#subject);
    const [kind] = parseEntry(value);
    const abort = new AbortController();
    const options = { signal: abort.signal };

    if (this.#channel instanceof v2.CalculatorChannel) {
      const response = this.#channel.send(
        new v2.Confirm({ question: (sentMessage as provider.Confirm).question }),
        options
      );

      this.#pendingExchanges.set(name, {
        kind: PendingExchangeKind.Value,
        readOutcome: createOutcomeReader(response, (value) => value),
        abort
      });

      return;
    }

    if (sentMessage instanceof client.Count) {
      const stream = (this.#channel as client.UserChannel).send(sentMessage);

      this.#pendingExchanges.set(name, { kind: PendingExchangeKind.Count, stream, items: [] });

      return;
    }

    if (sentMessage instanceof client.Sum) {
      const { stream, response } = (this.#channel as client.UserChannel).send(sentMessage);

      this.#pendingExchanges.set(name, {
        kind: PendingExchangeKind.Sum,
        terms: stream,
        readOutcome: createOutcomeReader(response, toResponseJson)
      });

      return;
    }

    const response = (this.#channel as client.UserChannel).send(sentMessage as client.Add, options) as Promise<unknown>;
    const json = kind === 'Divide' ? toQuotientJson : toResponseJson;

    this.#pendingExchanges.set(name, {
      kind: PendingExchangeKind.Value,
      readOutcome: createOutcomeReader(response, json),
      abort
    });
  }

  async #take(name: string, count: number): Promise<void> {
    const pendingExchange = this.#pendingExchanges.get(name);

    if (pendingExchange?.kind !== PendingExchangeKind.Count) throw new Error(`\`${name}\` is no stream`);

    const waitForValue = <T>(promise: Promise<T>, what: string) =>
      Promise.race([promise, drain().then(() => Promise.reject(new Error(`no ${what} yet`)))]);

    try {
      if (pendingExchange.start === undefined)
        pendingExchange.start = client.Phase[await waitForValue(pendingExchange.stream.start(), 'start')];

      const items = pendingExchange.stream[Symbol.asyncIterator]();

      for (let itemCount = 0; itemCount < count; itemCount++) {
        const next = await waitForValue(items.next(), `item ${pendingExchange.items.length}`);

        if (next.done === true) {
          pendingExchange.endResult = { end: toResponseJson(await waitForValue(pendingExchange.stream.end(), 'end')) };

          return;
        }

        pendingExchange.items.push(next.value);
      }
    } catch (error) {
      if (error instanceof ChannelError) pendingExchange.endResult = toErrorJson(error);
      else throw error;
    }
  }

  #drop(name: string): void {
    const pendingExchange = this.#pendingExchanges.get(name);

    if (pendingExchange === undefined) throw new Error(`no message ${name}`);
    this.#pendingExchanges.delete(name);
    if (pendingExchange.kind === PendingExchangeKind.Count) pendingExchange.stream.cancel();
    else if (pendingExchange.kind === PendingExchangeKind.Sum) pendingExchange.terms.cancel();
    else pendingExchange.abort.abort();
  }

  #sendItem(name: string, item: Json): void {
    const pendingExchange = this.#pendingExchanges.get(name);

    if (pendingExchange?.kind !== PendingExchangeKind.Sum) throw new Error(`\`${name}\` streams nothing`);
    void pendingExchange.terms.send(BigInt(item.Sum));
  }

  #end(name: string): void {
    const pendingExchange = this.#pendingExchanges.get(name);

    if (pendingExchange?.kind !== PendingExchangeKind.Sum) throw new Error(`\`${name}\` streams nothing`);
    pendingExchange.terms.end(undefined).catch(() => undefined);
  }

  async #expect(expectation: Json): Promise<void> {
    await drain();
    await this.#pass();
    if (this.#pairedChannel !== undefined && expectation.sent !== undefined)
      throw new Error("what a secure transport sends can't be read");

    const failures: string[] = [];
    const differ = (label: string, actual: unknown, expectedValue: unknown) => {
      if (JSON.stringify(actual) === JSON.stringify(expectedValue)) return;
      failures.push(`${label} ${JSON.stringify(actual, null, 1)}, expected ${JSON.stringify(expectedValue, null, 1)}`);
    };

    if (expectation.sent !== undefined) {
      const expectedBatches = (expectation.sent as Json[]).map((value) =>
        decode(encodeBatch(value, this.#role, this.#subject))
      );

      differ('sent', this.#driver.take(), expectedBatches);
    }

    if (expectation.received !== undefined) differ('received', this.#receivedMessages.splice(0), expectation.received);
    for (const [name, expectedValue] of Object.entries((expectation.settled ?? {}) as object)) {
      const pendingExchange = this.#pendingExchanges.get(name);

      if (pendingExchange === undefined) throw new Error(`no message ${name}`);
      differ(
        `\`${name}\` settled`,
        pendingExchange.kind === PendingExchangeKind.Count
          ? toCountJson(pendingExchange)
          : pendingExchange.readOutcome(),
        expectedValue
      );
    }

    if (expectation.health !== undefined)
      differ('health', Health[this.#channel.health].toLowerCase(), expectation.health);
    if (expectation.deprecated !== undefined)
      differ('deprecated', this.#deprecations.splice(0), expectation.deprecated);
    if (expectation.version !== undefined) {
      const version = this.#channel.version;

      differ('version', version === undefined ? null : formatVersion(version), expectation.version);
    }

    if (expectation.connection !== undefined)
      differ('connection', this.#channel.connection ?? null, expectation.connection);
    if (expectation.ack !== undefined) {
      const state = this.#channel instanceof loginMember.MemberChannel ? this.#channel.state : undefined;
      const ack = state?.kind === ConnectionStateKind.Active ? state.ack : undefined;

      differ('ack', ack === undefined ? null : { greeting: ack.greeting }, expectation.ack);
    }

    if (expectation.refusal !== undefined) {
      const state = this.#channel instanceof loginMember.MemberChannel ? this.#channel.state : undefined;
      const refusal = state?.kind === ConnectionStateKind.Failure ? state.refusal : undefined;

      differ('refusal', refusal === undefined ? null : login.Denial[refusal], expectation.refusal);
    }

    if (expectation.closed !== undefined) {
      const reason = this.#channel.closeReason;

      differ('closed', reason === undefined ? null : ErrorCode[reason], expectation.closed);
    }

    if (failures.length > 0) throw new Error(failures.join('\n'));
  }
}

export const SCENARIOS = join(inject('tests'), 'scenarios');

export const SCHEMA = join(inject('tests'), 'schema/scenario.schema.json');

export const validate = new Ajv2020({ allErrors: true }).compile(JSON.parse(readFileSync(SCHEMA, 'utf8')));

export const scenarios: [string, ScenarioFile][] = readdirSync(SCENARIOS)
  .filter((file) => file.endsWith('.json'))
  .sort()
  .map((file) => [
    file.slice(0, -'.json'.length),
    JSON.parse(readFileSync(join(SCENARIOS, file), 'utf8')) as ScenarioFile
  ]);

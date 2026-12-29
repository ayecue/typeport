import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

import { ConnectionStateKind } from '@typeport/duplex-channel';
import { ErrorCode } from '@typeport/duplex-core';
import {
  attachCalculatorClient,
  ConfirmationPolicy,
  Downstream,
  prepareHttpClient,
  prepareProcessClient,
  prepareTcpClient,
  prepareWebSocketClient,
  serveStdioProvider,
  startHttpProvider,
  startTcpProvider,
  startTcpRelay,
  startTcpV2Provider,
  startWebSocketProvider
} from '@typeport/duplex-test-support/drivers';
import {
  Add,
  Count,
  Divide,
  DivisionFailure,
  Log,
  Phase,
  Quotient,
  Sum,
  type UserChannel
} from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Credentials, Denial, MemberChannel, Whoami } from '@typeport/duplex-test-support/fixtures/login.client';
import { Echo, Event, ObserverChannel, Position } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { AskerChannel, Reveal } from '@typeport/duplex-test-support/fixtures/vault.client';
import { ChannelError, type Transport } from '@typeport/duplex-transport';

interface E2eVector {
  readonly add: { readonly a: number; readonly b: number; readonly expected: number };
  readonly postCancelAdd: { readonly a: number; readonly b: number; readonly expected: number };
  readonly approvedPrefix: string;
  readonly divide: {
    readonly success: {
      readonly dividend: number;
      readonly divisor: number;
      readonly precision: number;
      readonly value: number;
      readonly remainder: number;
    };
    readonly byZero: { readonly dividend: number; readonly divisor: number };
    readonly refused: { readonly dividend: number; readonly divisor: number };
    readonly expectedQuestions: readonly string[];
  };
  readonly largeNotificationBytes: number;
  readonly count: { readonly to: number; readonly expectedEnd: number };
  readonly cancelCount: { readonly to: number; readonly readBeforeCancel: number };
  readonly sum: { readonly count: number; readonly expected: number };
  readonly login: {
    readonly validUser: string;
    readonly validToken: string;
    readonly expectedGreeting: string;
    readonly wrongToken: string;
    readonly unknownUser: string;
  };
  readonly vault: { readonly secretName: string; readonly expectedSecret: string };
  readonly tracking: {
    readonly echoValue: number;
    readonly positions: readonly { readonly entityId: number; readonly text: string }[];
    readonly eventText: string;
  };
}

type Suite = 'full' | 'login-wrong-token' | 'login-unknown-user' | 'untrusted-key' | 'v2-migration' | 'version-refusal';

function loadVector(): E2eVector {
  return JSON.parse(readFileSync(resolve('tests/duplex/vectors/e2e.json'), 'utf8')) as E2eVector;
}

function parseHttpMode(value: string): Downstream {
  switch (value) {
    case 'long-poll':
      return Downstream.LongPoll;
    case 'events':
      return Downstream.Events;
    case 'stream':
      return Downstream.Stream;
    default:
      throw new Error(`Unknown HTTP mode: ${value}`);
  }
}

function parseSuite(value: string | undefined): Suite {
  if (
    value === 'full' ||
    value === 'login-wrong-token' ||
    value === 'login-unknown-user' ||
    value === 'untrusted-key' ||
    value === 'v2-migration' ||
    value === 'version-refusal'
  ) {
    return value;
  }

  throw new Error(`Unknown suite: ${String(value)}`);
}

function parseArgs(raw: readonly string[]): {
  secure: boolean;
  untrusted: boolean;
  tlsDir: string | undefined;
  suite: Suite;
  positional: string[];
} {
  let secure = false;
  let untrusted = false;
  let tlsDir: string | undefined;
  let suite: Suite = 'full';
  const positional: string[] = [];

  for (let i = 0; i < raw.length; i++) {
    const inStdioChild = positional.length >= 2 && positional[0] === 'client' && positional[1] === 'stdio';

    if (inStdioChild) {
      positional.push(raw[i]!);
      continue;
    }

    if (raw[i] === '--secure') {
      secure = true;
      continue;
    }

    if (raw[i] === '--untrusted') {
      untrusted = true;
      continue;
    }

    if (raw[i] === '--tls') {
      tlsDir = raw[++i];
      if (!tlsDir) throw new Error('--tls requires a directory');
      continue;
    }

    if (raw[i] === '--suite') {
      suite = parseSuite(raw[++i]);
      continue;
    }

    positional.push(raw[i]!);
  }

  return { secure, untrusted, tlsDir, suite, positional };
}

function waitForStdinEof(): Promise<void> {
  return new Promise((resolveDone) => {
    process.stdin.resume();
    process.stdin.once('end', () => resolveDone());
    process.stdin.once('close', () => resolveDone());
  });
}

async function runCalculatorWorkload(user: UserChannel, policy: ConfirmationPolicy, vector: E2eVector): Promise<void> {
  // 1. Unary Add
  const sum = await user.send(new Add({ a: BigInt(vector.add.a), b: BigInt(vector.add.b) }));

  assert.equal(sum, BigInt(vector.add.expected));

  // 2. Concurrent Divide + reverse Confirm + ByZero + Refusal
  const successCall = user.send(
    new Divide({
      dividend: BigInt(vector.divide.success.dividend),
      divisor: BigInt(vector.divide.success.divisor),
      precision: vector.divide.success.precision
    })
  );
  const byZeroCall = user.send(
    new Divide({ dividend: BigInt(vector.divide.byZero.dividend), divisor: BigInt(vector.divide.byZero.divisor) })
  );
  const refusedCall = user.send(
    new Divide({ dividend: BigInt(vector.divide.refused.dividend), divisor: BigInt(vector.divide.refused.divisor) })
  );

  const [success, byZero, refused] = await Promise.allSettled([successCall, byZeroCall, refusedCall]);

  assert.equal(success.status, 'fulfilled');
  assert.deepEqual(
    success.value,
    new Quotient.WithRemainder({
      value: BigInt(vector.divide.success.value),
      remainder: BigInt(vector.divide.success.remainder)
    })
  );
  assert.equal(byZero.status, 'rejected');
  assert.equal((byZero.reason as { failure?: unknown }).failure, DivisionFailure.ByZero);
  assert.equal(refused.status, 'rejected');
  assert.equal((refused.reason as { failure?: unknown }).failure, DivisionFailure.Refusal);
  assert.deepEqual([...policy.observed].sort(), [...vector.divide.expectedQuestions]);

  // 3. Large fragmented notification
  user.send(new Log({ text: 'x'.repeat(vector.largeNotificationBytes) }));

  // 4. Download stream exceeding streamWindow (64 > 8)
  const download = user.send(new Count({ to: vector.count.to }));

  assert.equal(await download.start(), Phase.Active);

  const items: number[] = [];

  for await (const item of download) items.push(item);
  assert.deepEqual(
    items,
    Array.from({ length: vector.count.to }, (_, index) => index + 1)
  );
  assert.equal(await download.end(), BigInt(vector.count.expectedEnd));

  // 5. Upload stream exceeding streamWindow (40 > 8)
  const { stream: upload, response: sumResponse } = user.send(new Sum());

  for (let term = 1n; term <= BigInt(vector.sum.count); term++) await upload.send(term);
  await upload.end(undefined);
  assert.equal(await sumResponse, BigInt(vector.sum.expected));

  // 6. Stream cancellation + recovery
  const cancelDl = user.send(new Count({ to: vector.cancelCount.to }));

  assert.equal(await cancelDl.start(), Phase.Active);

  let readCount = 0;

  for await (const item of cancelDl) {
    readCount++;
    assert.equal(item, readCount);
    if (readCount >= vector.cancelCount.readBeforeCancel) break;
  }

  cancelDl.cancel();

  const postCancel = await user.send(new Add({ a: BigInt(vector.postCancelAdd.a), b: BigInt(vector.postCancelAdd.b) }));

  assert.equal(postCancel, BigInt(vector.postCancelAdd.expected));
}

async function runSuite(
  transport: Transport,
  start: () => void,
  suite: Suite,
  secure: boolean,
  vector: E2eVector
): Promise<void> {
  if (suite === 'login-wrong-token' || suite === 'login-unknown-user') {
    const [loginUser, loginToken, expected] =
      suite === 'login-wrong-token'
        ? [vector.login.validUser, vector.login.wrongToken, Denial.WrongToken]
        : [vector.login.unknownUser, vector.login.validToken, Denial.UnknownUser];
    const login = new MemberChannel(transport, {
      healthCheck: false,
      streamWindow: 8,
      open: new Credentials({ user: loginUser, token: loginToken })
    });
    const failurePromise = new Promise<{ reason: ErrorCode; refusal: Denial | undefined }>((resolveFailure) => {
      login.subscribeFailure((failure) => {
        resolveFailure({ reason: failure.reason, refusal: failure.refusal });
      });
    });

    start();

    const failure = await failurePromise;

    assert.equal(failure.reason, ErrorCode.Denial);
    assert.equal(failure.refusal, expected);

    return;
  }

  if (suite === 'v2-migration') {
    const policy = new ConfirmationPolicy(vector.approvedPrefix);
    const user = attachCalculatorClient(transport, policy);

    start();
    await runCalculatorWorkload(user, policy, vector);
    user.close(ErrorCode.ClosedChannel);

    return;
  }

  if (suite === 'version-refusal') {
    const user = attachCalculatorClient(transport, new ConfirmationPolicy());
    const failurePromise = new Promise<{ reason: ErrorCode; hasVersionRefusal: boolean }>((resolveFailure) => {
      user.subscribeFailure((failure) => {
        resolveFailure({ reason: failure.reason, hasVersionRefusal: failure.versionRefusal !== undefined });
      });
    });

    start();

    const failure = await failurePromise;

    assert.equal(failure.reason, ErrorCode.VersionMismatch);
    assert.equal(failure.hasVersionRefusal, true);

    return;
  }

  if (suite === 'untrusted-key') {
    const user = attachCalculatorClient(transport, new ConfirmationPolicy());

    start();

    await assert.rejects(
      () => user.send(new Add({ a: 1n, b: 2n })),
      (error: unknown) =>
        error instanceof ChannelError && (error.code === ErrorCode.Insecure || error.code === ErrorCode.ConnectionLoss)
    );

    return;
  }

  const policy = new ConfirmationPolicy(vector.approvedPrefix);
  const user = attachCalculatorClient(transport, policy);
  const login = new MemberChannel(transport, {
    healthCheck: false,
    streamWindow: 8,
    open: new Credentials({ user: vector.login.validUser, token: vector.login.validToken })
  });
  const tracking = new ObserverChannel(transport, { healthCheck: false, streamWindow: 8 });
  const vault = new AskerChannel(transport, { healthCheck: false, streamWindow: 8 });

  start();

  await runCalculatorWorkload(user, policy, vector);

  // 7. Multiplexed Login handshake ack + Whoami
  const whoami = await login.send(new Whoami());

  assert.equal(whoami, vector.login.validUser);
  assert.equal(login.state.kind, ConnectionStateKind.Active);
  assert.equal(login.state.ack.greeting, vector.login.expectedGreeting);

  // 8. Multiplexed Tracking snapshots + Event + Echo
  for (const pos of vector.tracking.positions) {
    tracking.send(new Position({ entityId: pos.entityId, text: pos.text }));
  }

  tracking.send(new Event({ text: vector.tracking.eventText }));

  const echoed = await tracking.send(new Echo({ value: vector.tracking.echoValue }));

  assert.equal(echoed, vector.tracking.echoValue);

  // 9. Multiplexed Vault security enforcement
  if (secure) {
    const secret = await vault.send(new Reveal({ name: vector.vault.secretName }));

    assert.equal(secret, vector.vault.expectedSecret);
  } else {
    await assert.rejects(
      () => vault.send(new Reveal({ name: vector.vault.secretName })),
      (error: unknown) => error instanceof ChannelError && error.code === ErrorCode.Insecure
    );
  }

  user.close(ErrorCode.ClosedChannel);
  login.close(ErrorCode.ClosedChannel);
  tracking.close(ErrorCode.ClosedChannel);
  vault.close(ErrorCode.ClosedChannel);
}

async function main(): Promise<void> {
  const raw = process.argv.slice(2);
  const { secure, untrusted, tlsDir, suite, positional } = parseArgs(raw);
  const [role, transport, ...rest] = positional;

  if (role === 'provider' && transport === 'stdio') {
    const worker = serveStdioProvider({ secure });

    await worker.done;

    return;
  }

  if (role === 'provider' && transport === 'tcp') {
    const server = await startTcpProvider({ secure, ...(tlsDir ? { tlsDir } : {}) });

    process.stdout.write(`READY ${server.port}\n`);
    await waitForStdinEof();
    await server.close();

    return;
  }

  if (role === 'provider' && (transport === 'tcp-v2' || transport === 'tcp-v2-strict')) {
    const server = await startTcpV2Provider(transport === 'tcp-v2');

    process.stdout.write(`READY ${server.port}\n`);
    await waitForStdinEof();
    await server.close();

    return;
  }

  if (role === 'relay' && transport === 'tcp') {
    const upstreamPort = Number(rest[0]);
    const relay = await startTcpRelay(upstreamPort, { secure });

    process.stdout.write(`READY ${relay.port}\n`);
    await waitForStdinEof();
    await relay.close();

    return;
  }

  if (role === 'provider' && transport === 'http') {
    const [mode] = rest;
    const server = await startHttpProvider(parseHttpMode(mode!), { secure, allowOrigin: '*' });

    process.stdout.write(`READY ${server.url}\n`);
    await waitForStdinEof();
    await server.close();

    return;
  }

  if (role === 'provider' && transport === 'ws') {
    const server = await startWebSocketProvider({ secure, origin: '*' });

    process.stdout.write(`READY ${server.url}\n`);
    await waitForStdinEof();
    await server.close();

    return;
  }

  const vector = loadVector();

  if (role === 'client' && transport === 'stdio') {
    const [program, ...programArgs] = rest;
    const host = prepareProcessClient(program!, programArgs, { secure, untrusted });

    try {
      await runSuite(host.transport, () => host.start(), suite, secure, vector);

      const exit = await host.stop();

      assert.deepEqual(exit, { code: 0, signal: null, isKilled: false }, host.stderrTail);
    } finally {
      await host.kill();
    }

    return;
  }

  if (role === 'client' && transport === 'tcp') {
    const port = Number(rest[0]);
    const owner = await prepareTcpClient(port, { secure, untrusted, ...(tlsDir ? { tlsDir } : {}) });

    try {
      await runSuite(owner.transport, () => owner.start(), suite, secure, vector);
    } finally {
      owner.dispose();
    }

    return;
  }

  if (role === 'client' && transport === 'http') {
    const [mode, url] = rest;
    const owner = prepareHttpClient(url!, parseHttpMode(mode!), { secure, untrusted });

    try {
      await runSuite(owner.transport, () => owner.start(), suite, secure, vector);
    } finally {
      owner.dispose();
    }

    return;
  }

  if (role === 'client' && transport === 'ws') {
    const [url] = rest;
    const owner = prepareWebSocketClient(url!, { secure, untrusted });

    try {
      await runSuite(owner.transport, () => owner.start(), suite, secure, vector);
    } finally {
      owner.dispose();
    }

    return;
  }

  throw new Error(`Unsupported actor arguments: ${raw.join(' ')}`);
}

await main();

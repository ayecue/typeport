import { ConnectionStateKind } from '@typeport/duplex-channel';
import { Downstream, HttpDriver } from '@typeport/duplex-client-driver-http';
import { WebSocketConnector } from '@typeport/duplex-client-driver-websocket';
import { ErrorCode } from '@typeport/duplex-core';
import { ChannelError, Transport, type PreparedTransport } from '@typeport/duplex-transport';

import { attachCalculatorClient, ConfirmationPolicy } from '../drivers/calculator.js';
import { createClientNoise } from '../drivers/security.js';
import {
  Add,
  Count,
  Divide,
  DivisionFailure,
  Log,
  Phase,
  Quotient,
  Sum,
  UserChannel
} from '../fixtures/calculator.client.generated.js';
import { Credentials, MemberChannel, Whoami } from '../fixtures/login.client.generated.js';
import { Echo, Event, ObserverChannel, Position } from '../fixtures/tracking.client.generated.js';
import { AskerChannel, Reveal } from '../fixtures/vault.client.generated.js';

export interface BrowserE2eVector {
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
  };
  readonly vault: { readonly secretName: string; readonly expectedSecret: string };
  readonly tracking: {
    readonly echoValue: number;
    readonly positions: readonly { readonly entityId: number; readonly text: string }[];
    readonly eventText: string;
  };
}

export interface BrowserWorkloadRequest {
  readonly transport: 'ws' | 'http-long-poll' | 'http-events' | 'http-stream';
  readonly url: string;
  readonly secure: boolean;
  readonly vector: BrowserE2eVector;
}

function assertEqual(actual: unknown, expected: unknown, label: string): void {
  if (actual !== expected) throw new Error(`${label}: expected ${String(expected)}, got ${String(actual)}`);
}

export async function addOverWebSocket(url: string): Promise<bigint> {
  const owner = WebSocketConnector.connect({ url });

  try {
    const user = new UserChannel(owner.transport, { healthCheck: false });

    owner.start();

    return await user.send(new Add({ a: 20n, b: 22n }));
  } finally {
    owner.dispose();
  }
}

async function verifyVault(
  vault: AskerChannel,
  vaultVector: BrowserE2eVector['vault'],
  secure: boolean
): Promise<void> {
  if (secure) {
    assertEqual(await vault.send(new Reveal({ name: vaultVector.secretName })), vaultVector.expectedSecret, 'Vault');

    return;
  }

  let rejected = false;

  try {
    await vault.send(new Reveal({ name: vaultVector.secretName }));
  } catch (error) {
    if (error instanceof ChannelError && error.code === ErrorCode.Insecure) rejected = true;
    else throw error;
  }

  if (!rejected) throw new Error('Vault unexpectedly succeeded on cleartext browser transport');
}

function prepareBrowserTransport(request: BrowserWorkloadRequest): PreparedTransport {
  const security = request.secure ? createClientNoise(true) : undefined;

  if (request.transport === 'ws') {
    return WebSocketConnector.connect({
      url: request.url,
      ...(security ? { transport: { security } } : {})
    });
  }

  if (request.transport === 'http-long-poll') {
    return Transport.prepare(
      new HttpDriver({ url: request.url, downstream: Downstream.LongPoll }),
      security ? { security } : {}
    );
  }

  if (request.transport === 'http-events') {
    return Transport.prepare(
      new HttpDriver({ url: request.url, downstream: Downstream.Events }),
      security ? { security } : {}
    );
  }

  return Transport.prepare(
    new HttpDriver({ url: request.url, downstream: Downstream.Stream }),
    security ? { security } : {}
  );
}

export async function runBrowserWorkload(request: BrowserWorkloadRequest): Promise<void> {
  const { vector, secure } = request;
  const owner = prepareBrowserTransport(request);
  const policy = new ConfirmationPolicy(vector.approvedPrefix);
  const user = attachCalculatorClient(owner.transport, policy);
  const login = new MemberChannel(owner.transport, {
    healthCheck: false,
    streamWindow: 8,
    open: new Credentials({ user: vector.login.validUser, token: vector.login.validToken })
  });
  const tracking = new ObserverChannel(owner.transport, { healthCheck: false, streamWindow: 8 });
  const vault = new AskerChannel(owner.transport, { healthCheck: false, streamWindow: 8 });

  try {
    owner.start();

    // 1. Unary Add
    const sum = await user.send(new Add({ a: BigInt(vector.add.a), b: BigInt(vector.add.b) }));

    assertEqual(sum, BigInt(vector.add.expected), 'Add');

    // 2. Concurrent Divide + reverse Confirm + ByZero + Refusal
    const [success, byZero, refused] = await Promise.allSettled([
      user.send(
        new Divide({
          dividend: BigInt(vector.divide.success.dividend),
          divisor: BigInt(vector.divide.success.divisor),
          precision: vector.divide.success.precision
        })
      ),
      user.send(
        new Divide({
          dividend: BigInt(vector.divide.byZero.dividend),
          divisor: BigInt(vector.divide.byZero.divisor)
        })
      ),
      user.send(
        new Divide({
          dividend: BigInt(vector.divide.refused.dividend),
          divisor: BigInt(vector.divide.refused.divisor)
        })
      )
    ]);

    if (success.status !== 'fulfilled' || !(success.value instanceof Quotient.WithRemainder)) {
      throw new Error(`Divide success failed: ${String(success.status)}`);
    }

    assertEqual(success.value.value, BigInt(vector.divide.success.value), 'Divide value');
    assertEqual(success.value.remainder, BigInt(vector.divide.success.remainder), 'Divide remainder');
    if (byZero.status !== 'rejected' || (byZero.reason as { failure?: unknown }).failure !== DivisionFailure.ByZero) {
      throw new Error('Divide byZero mismatch');
    }

    if (
      refused.status !== 'rejected' ||
      (refused.reason as { failure?: unknown }).failure !== DivisionFailure.Refusal
    ) {
      throw new Error('Divide refused mismatch');
    }

    const sortedQuestions = [...policy.observed].sort();

    assertEqual(JSON.stringify(sortedQuestions), JSON.stringify(vector.divide.expectedQuestions), 'Confirm questions');

    // 3. Large fragmented notification
    user.send(new Log({ text: 'x'.repeat(vector.largeNotificationBytes) }));

    // 4. Download stream exceeding streamWindow
    const download = user.send(new Count({ to: vector.count.to }));

    assertEqual(await download.start(), Phase.Active, 'Count start');

    let countItems = 0;

    for await (const item of download) {
      countItems++;
      assertEqual(item, countItems, 'Count item');
    }

    assertEqual(countItems, vector.count.to, 'Count length');
    assertEqual(await download.end(), BigInt(vector.count.expectedEnd), 'Count end');

    // 5. Upload stream exceeding streamWindow
    const { stream: upload, response: sumResponse } = user.send(new Sum());

    for (let term = 1n; term <= BigInt(vector.sum.count); term++) await upload.send(term);
    await upload.end(undefined);
    assertEqual(await sumResponse, BigInt(vector.sum.expected), 'Sum');

    // 6. Stream cancellation + recovery
    const cancelDl = user.send(new Count({ to: vector.cancelCount.to }));

    assertEqual(await cancelDl.start(), Phase.Active, 'Cancel Count start');

    let read = 0;

    for await (const item of cancelDl) {
      read++;
      assertEqual(item, read, 'Cancel Count item');
      if (read >= vector.cancelCount.readBeforeCancel) break;
    }

    cancelDl.cancel();

    const postCancel = await user.send(
      new Add({ a: BigInt(vector.postCancelAdd.a), b: BigInt(vector.postCancelAdd.b) })
    );

    assertEqual(postCancel, BigInt(vector.postCancelAdd.expected), 'Post-cancel Add');

    // 7. Multiplexed Login handshake ack + Whoami
    const whoami = await login.send(new Whoami());

    assertEqual(whoami, vector.login.validUser, 'Whoami');
    if (login.state.kind !== ConnectionStateKind.Active) throw new Error('Expected active Login state');
    assertEqual(login.state.ack.greeting, vector.login.expectedGreeting, 'Login Ack');

    // 8. Multiplexed Tracking snapshots + Event + Echo
    for (const pos of vector.tracking.positions) {
      tracking.send(new Position({ entityId: pos.entityId, text: pos.text }));
    }

    tracking.send(new Event({ text: vector.tracking.eventText }));
    assertEqual(await tracking.send(new Echo({ value: vector.tracking.echoValue })), vector.tracking.echoValue, 'Echo');

    // 9. Multiplexed Vault security enforcement
    await verifyVault(vault, vector.vault, secure);

    user.close(ErrorCode.ClosedChannel);
    login.close(ErrorCode.ClosedChannel);
    tracking.close(ErrorCode.ClosedChannel);
    vault.close(ErrorCode.ClosedChannel);
  } finally {
    owner.dispose();
  }
}

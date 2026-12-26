import { startTransport } from '../../../duplex-channel/test/support/transport.js';
import { ErrorCode } from '@typeport/duplex-core';
import { ReceiveOutcomeKind, type Submission, type RecordSecurity } from '@typeport/duplex-transport';
import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import { providerWorkerAttachment } from '@typeport/duplex-provider-driver-worker';
import { PortDriver } from '@typeport/duplex-transport-worker';

import { Add, UserChannel } from '../../../duplex-channel/test/calculator.client.generated.js';
import {
  CalculatorChannel,
  CalculatorRouter,
  type Add as IncomingAdd
} from '../../../duplex-channel/test/calculator.provider.generated.js';
import { Security, SecurityRole } from '../../src/index.js';

const CLIENT_IDENTITY = new Uint8Array(32).fill(1);
const PROVIDER_IDENTITY = new Uint8Array(32).fill(2);

function encodeHex(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
}

function decodeHex(hex: string): Uint8Array {
  const bytes = new Uint8Array(hex.length / 2);

  for (let index = 0; index < bytes.length; index++) {
    bytes[index] = Number.parseInt(hex.slice(index * 2, index * 2 + 2), 16);
  }

  return bytes;
}

function fillZeros(bytes: Uint8Array): void {
  bytes.fill(0);
}

function unwrapReply(session: RecordSecurity, input: Uint8Array): Uint8Array {
  const outcome = session.unseal(input);

  if (outcome.kind !== ReceiveOutcomeKind.Reply) throw new Error(`expected reply, got ${outcome.kind}`);

  return outcome.reply;
}

function unwrapBatch(session: RecordSecurity, input: Uint8Array): Uint8Array {
  const outcome = session.unseal(input);

  if (outcome.kind !== ReceiveOutcomeKind.Batch) throw new Error(`expected batch, got ${outcome.kind}`);

  return outcome.batch;
}

class Calculator extends CalculatorRouter {
  override handleAdd({ a, b }: IncomingAdd): bigint {
    return a + b;
  }
}

class TestPort extends PortDriver {
  corruptNextRecord = false;

  override submit(batch: Uint8Array, sequence: number): Submission {
    if (this.corruptNextRecord) {
      this.corruptNextRecord = false;
      batch[batch.length - 1]! ^= 1;
    }

    return super.submit(batch, sequence);
  }
}

export interface BrowserFixtureReport {
  readonly hasNodeProcess: boolean;
  readonly first: string;
  readonly second: string;
  readonly third: string;
  readonly clientBatch: string;
  readonly providerBatch: string;
  readonly tamperedOutcome: number;
  readonly tamperedReady: boolean;
}

export interface BrowserPortReport {
  readonly sum: bigint;
  readonly tamperedCloseReason: number | undefined;
}

export function runFixtureTrace(clientBatchHex: string, providerBatchHex: string): BrowserFixtureReport {
  const clientSecurity = new Security({
    role: SecurityRole.Initiator,
    identity: CLIENT_IDENTITY,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(PROVIDER_IDENTITY)]),
    signBatches: true,
    fillRandomBytes: fillZeros
  });
  const providerSecurity = new Security({
    role: SecurityRole.Responder,
    identity: PROVIDER_IDENTITY,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(CLIENT_IDENTITY)]),
    signBatches: true,
    fillRandomBytes: fillZeros
  });
  const client = clientSecurity.createSession();
  const provider = providerSecurity.createSession();
  const first = client.startHandshake()!;
  const second = unwrapReply(provider, first);
  const third = unwrapReply(client, second);
  const done = provider.unseal(third);

  if (done.kind !== ReceiveOutcomeKind.NoOutput) throw new Error(`unexpected final outcome ${done.kind}`);

  const plainClientBatch = unwrapBatch(provider, decodeHex(clientBatchHex));
  const plainProviderBatch = unwrapBatch(client, decodeHex(providerBatchHex));
  const sealedClientBatch = client.seal(plainClientBatch)!;
  const sealedProviderBatch = provider.seal(plainProviderBatch)!;
  const tampered = sealedClientBatch.slice();

  tampered[tampered.length - 1]! ^= 1;

  const tamperedOutcome = provider.unseal(tampered);

  return {
    hasNodeProcess: typeof (globalThis as { process?: unknown }).process !== 'undefined',
    first: encodeHex(first),
    second: encodeHex(second),
    third: encodeHex(third),
    clientBatch: encodeHex(sealedClientBatch),
    providerBatch: encodeHex(sealedProviderBatch),
    tamperedOutcome: tamperedOutcome.kind,
    tamperedReady: provider.isReady
  };
}

export async function runPortExchange(): Promise<BrowserPortReport> {
  const clientSecurity = new Security({
    role: SecurityRole.Initiator,
    identity: CLIENT_IDENTITY,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(PROVIDER_IDENTITY)]),
    signBatches: true
  });
  const providerSecurity = new Security({
    role: SecurityRole.Responder,
    identity: PROVIDER_IDENTITY,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(CLIENT_IDENTITY)]),
    signBatches: true
  });
  const { port1, port2 } = new MessageChannel();
  const driver = new TestPort(port1, [clientWorkerAttachment]);
  const initiator = startTransport(driver, { security: clientSecurity });
  const responder = startTransport(new PortDriver(port2, [providerWorkerAttachment]), { security: providerSecurity });

  try {
    const calculator = new CalculatorChannel(responder, { healthCheck: false, routers: [new Calculator()] });
    const user = new UserChannel(initiator, { healthCheck: false });
    const sum = await user.send(new Add({ a: 10n, b: 20n }));

    if (initiator.endReason !== undefined || responder.endReason !== undefined)
      throw new Error('transport ended during the request');
    driver.corruptNextRecord = true;
    user.close();
    await calculator.closeEvent;

    return { sum, tamperedCloseReason: responder.endReason };
  } finally {
    initiator.closeAll(ErrorCode.ClosedChannel);
    responder.closeAll(ErrorCode.ClosedChannel);
    port1.close();
    port2.close();
  }
}

export async function runCrossRuntimeExchange(
  exchangeWithNode: (hex: string) => Promise<string | null>
): Promise<{ readonly decrypted: string; readonly tamperedKind: number }> {
  const clientSecurity = new Security({
    role: SecurityRole.Initiator,
    identity: CLIENT_IDENTITY,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(PROVIDER_IDENTITY)]),
    signBatches: true
  });
  const client = clientSecurity.createSession();
  const first = client.startHandshake()!;
  const secondHex = await exchangeWithNode(encodeHex(first));

  if (secondHex === null) throw new Error('missing second handshake message');

  const third = unwrapReply(client, decodeHex(secondHex));
  const payloadHex = await exchangeWithNode(encodeHex(third));

  if (payloadHex === null) throw new Error('missing encrypted batch from Node');

  const decrypted = encodeHex(unwrapBatch(client, decodeHex(payloadHex)));
  const tampered = decodeHex(payloadHex);

  tampered[tampered.length - 1]! ^= 1;

  return { decrypted, tamperedKind: client.unseal(tampered).kind };
}

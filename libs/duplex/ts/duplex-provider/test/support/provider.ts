import { CORE, ErrorCode, Role } from '@typeport/duplex-core';
import { Driver, Submission, type Receiver } from '@typeport/duplex-transport';
import { FrameKind } from '@typeport/duplex-channel/endpoint';
import { BinaryWriter } from '@typeport/typecast-binary';

import { Login, ServiceRouter, Whoami } from '../login.provider.generated.js';
import { type Ask, ProviderRouter } from '../peers.provider.generated.js';

export class LoopbackDriver extends Driver {
  readonly transport = 'memory';
  readonly sent: Uint8Array[] = [];
  receiver: Receiver | undefined;

  open(receiver: Receiver): () => void {
    this.receiver = receiver;

    return () => {
      this.receiver = undefined;
    };
  }

  submit(batch: Uint8Array): Submission {
    this.sent.push(batch.slice());

    return Submission.UNTRACKED;
  }
}

export class EchoProviderRouter extends ProviderRouter {
  override handleAsk(message: Ask): string {
    return `reply:${message.text}`;
  }
}

export class WhoamiRouter extends ServiceRouter {
  constructor(readonly identity: string) {
    super();
  }

  override handleWhoami(): string {
    return this.identity;
  }
}

function encodeSingleFrameBatch(
  from: Role,
  channelId: number,
  connection: number,
  kind: FrameKind,
  body: Uint8Array
): Uint8Array {
  const writer = new BinaryWriter();

  writer.writeU8(CORE.major);
  writer.writeU32(1);
  writer.writeU32(0);
  writer.writeByte(from);
  writer.writeFixed32(channelId);
  writer.writeFixed32(connection);
  writer.writeByte(kind | 0x80);
  writer.writeRaw(body);

  return writer.getBytes();
}

export function encodeOpen(
  channelId: number,
  fingerprint: number,
  openId: number,
  openPayload: Uint8Array = new Uint8Array(0)
): Uint8Array {
  const payload = new BinaryWriter();

  payload.writeFixed32(openId);
  payload.writeU16(CORE.major);
  payload.writeU16(CORE.minor);
  payload.writeU16(1);
  payload.writeU16(0);
  payload.writeFixed32(fingerprint);
  payload.writeRaw(openPayload);

  return encodeSingleFrameBatch(Role.Client, channelId, 0, FrameKind.Open, payload.getBytes());
}

export function encodeClose(channelId: number, connection: number, reason: ErrorCode): Uint8Array {
  const payload = new BinaryWriter();

  payload.writeU32(reason);

  return encodeSingleFrameBatch(Role.Client, channelId, connection, FrameKind.Close, payload.getBytes());
}

export function encodeWhoamiRequest(connection: number, exchangeId: number): Uint8Array {
  const body = new BinaryWriter();

  body.writeVaruint(Whoami.id * 2 + 1);
  body.writeVaruint(exchangeId);

  return encodeSingleFrameBatch(Role.Client, Login.channelId, connection, FrameKind.Message, body.getBytes());
}

export async function settle(): Promise<void> {
  for (let round = 0; round < 6; round++) await new Promise((resolve) => setTimeout(resolve, 0));
}

import { CORE, ErrorCode, Role } from '@typeport/duplex-core';
import { Driver, Submission, type Receiver } from '@typeport/duplex-transport';
import { FrameKind } from '@typeport/duplex-channel/endpoint';
import { BinaryWriter } from '@typeport/typecast-binary';

import { Login } from '@typeport/duplex-test-support/fixtures/login.client';
import { ClientRouter, type Notice } from '@typeport/duplex-test-support/fixtures/peers.client';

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

export class NoticeRecorder extends ClientRouter {
  readonly notices: string[] = [];

  override handleNotice(message: Notice): void {
    this.notices.push(message.text);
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

export function encodeAck(openId: number, connection: number, ackPayload: Uint8Array): Uint8Array {
  const payload = new BinaryWriter();

  payload.writeByte(0);
  payload.writeFixed32(openId);
  payload.writeFixed32(connection);
  payload.writeFixed32(Login.versions[0].fingerprint);
  payload.writeU16(CORE.major);
  payload.writeU16(CORE.minor);
  payload.writeU16(Login.version.major);
  payload.writeU16(Login.version.minor);
  payload.writeRaw(ackPayload);

  return encodeSingleFrameBatch(Role.Provider, Login.channelId, 0, FrameKind.Ack, payload.getBytes());
}

export function encodeRefuse(
  openId: number,
  reason: ErrorCode,
  major: number,
  refusalPayload: Uint8Array = new Uint8Array(0)
): Uint8Array {
  const payload = new BinaryWriter();

  payload.writeFixed32(openId);
  payload.writeU32(reason);
  payload.writeU16(CORE.major);
  payload.writeU16(CORE.minor);
  payload.writeU16(major);
  payload.writeU16(0);
  payload.writeLength(1);
  payload.writeU16(major);
  payload.writeRaw(refusalPayload);

  return encodeSingleFrameBatch(Role.Provider, Login.channelId, 0, FrameKind.Refuse, payload.getBytes());
}

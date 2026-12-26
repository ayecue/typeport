import type { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import type { IHandshake } from '@typeport/duplex-core';

export interface BinaryHandshake extends IHandshake {
  writeOpen?(writer: BinaryWriter, open: unknown): void;
  readOpen?(reader: BinaryReader): unknown;
  writeAck?(writer: BinaryWriter, ack: unknown): void;
  readAck?(reader: BinaryReader): unknown;
  writeRefusal?(writer: BinaryWriter, refusal: unknown): void;
  readRefusal?(reader: BinaryReader): unknown;
}

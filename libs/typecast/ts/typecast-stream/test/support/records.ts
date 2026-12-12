import { LengthEnvelope } from '@typeport/typecast-binary';

import { RecordStream } from '../../src/index.js';

export function encloseAll(...records: number[][]): number[] {
  return records.flatMap((record) => [...RecordStream.enclose(LengthEnvelope.instance, new Uint8Array(record))]);
}

export function collectRecords(stream: RecordStream, bytes: number[]): number[][] {
  const records: number[][] = [];

  stream.process(new Uint8Array(bytes), (record) => records.push([...record]));

  return records;
}

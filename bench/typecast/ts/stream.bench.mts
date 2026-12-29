import { LengthEnvelope } from '@typeport/typecast-binary';
import { ChunkAssembler, ChunkOutcomeKind, RecordStream } from '@typeport/typecast-stream';
import { test } from 'vitest';

import { createBytes } from './support/values.mjs';

const SOCKET_READ_BYTES = 64 * 1024;

function split(bytes: Uint8Array, size: number): Uint8Array[] {
  return Array.from({ length: Math.ceil(bytes.length / size) }, (_, index) =>
    bytes.subarray(index * size, (index + 1) * size)
  );
}

test.for([
  { count: 1000, bytes: 32, readBytes: SOCKET_READ_BYTES },
  { count: 1000, bytes: 32, readBytes: 100 },
  { count: 16, bytes: 64 * 1024, readBytes: SOCKET_READ_BYTES },
  { count: 1, bytes: 4 << 20, readBytes: SOCKET_READ_BYTES }
])('should read $count records of $bytes bytes in reads of $readBytes', async (sample, { bench }) => {
  const record = RecordStream.enclose(LengthEnvelope.instance, createBytes(sample.bytes));
  const reads = split(Buffer.concat(Array<Uint8Array>(sample.count).fill(record)), sample.readBytes);
  const stream = new RecordStream(LengthEnvelope.instance);

  await bench('RecordStream', () => {
    let count = 0;

    for (const bytes of reads) {
      stream.process(bytes, (recordBytes) => {
        if (recordBytes.length !== sample.bytes) throw new Error('incomplete record');
        count++;
      });
    }

    if (count !== sample.count || !stream.isEmpty) throw new Error('missing records');
  }).run();
});

test.for([256, 64 * 1024])('should assemble 4 MiB from chunks of %i bytes', async (chunkBytes, { bench }) => {
  const record = createBytes(4 << 20);
  const chunks = split(record, chunkBytes);
  const assembler = new ChunkAssembler();

  await bench('ChunkAssembler', () => {
    let length = 0;

    chunks.forEach((chunk, index) => {
      const outcome = assembler.add(chunk, index === chunks.length - 1, () => record.length);

      if (outcome.kind !== ChunkOutcomeKind.Complete) return;
      length = outcome.bytes.length;
    });
    if (length !== record.length) throw new Error('incomplete record');
  }).run();
});

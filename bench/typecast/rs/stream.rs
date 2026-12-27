use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use typecast_binary::LengthEnvelope;
use typecast_core::Envelope;
use typecast_stream::{ChunkAssembler, ChunkOutcome, RecordStream};

const SOCKET_READ_BYTES: usize = 64 * 1024;

fn benchmark_record_stream(criterion: &mut Criterion) {
    for (name, count, record_bytes, read_bytes) in [
        (
            "1000x32 in 64KiB reads",
            1000_usize,
            32_usize,
            SOCKET_READ_BYTES,
        ),
        ("1000x32 in 100B reads", 1000, 32, 100),
        ("16x64KiB in 64KiB reads", 16, 64 * 1024, SOCKET_READ_BYTES),
        ("1x4MiB in 64KiB reads", 1, 4 << 20, SOCKET_READ_BYTES),
    ] {
        let payload: Vec<u8> = (0..=255_u8).cycle().take(record_bytes).collect();
        let header = LengthEnvelope::create_header(payload.len());
        let mut framed = Vec::with_capacity((header.as_ref().len() + payload.len()) * count);

        for _ in 0..count {
            framed.extend_from_slice(header.as_ref());
            framed.extend_from_slice(&payload);
        }

        let mut group = criterion.benchmark_group(format!("record stream/{name}"));

        group.throughput(Throughput::Bytes((count * record_bytes) as u64));
        group.bench_function("process", |bench| {
            let mut stream = RecordStream::<LengthEnvelope>::default();

            bench.iter(|| {
                let mut received = 0_usize;
                let mut offset = 0_usize;

                while offset < framed.len() {
                    let target = stream.prepare_read_target();
                    let take = target.len().min(read_bytes).min(framed.len() - offset);

                    target[..take].copy_from_slice(&framed[offset..offset + take]);
                    offset += take;
                    stream
                        .read(take, |record| {
                            debug_assert_eq!(record.as_ref().len(), record_bytes);
                            black_box(record);
                            received += 1;
                        })
                        .unwrap();
                }

                assert_eq!(received, count);
                assert_eq!(stream.unread_bytes(), 0);
            });
        });
    }
}

fn benchmark_chunk_assembler(criterion: &mut Criterion) {
    const RECORD_BYTES: usize = 4 << 20;

    let record: Vec<u8> = (0..=255_u8).cycle().take(RECORD_BYTES).collect();

    for chunk_bytes in [256_usize, 64 * 1024] {
        let chunks: Vec<&[u8]> = record.chunks(chunk_bytes).collect();
        let mut group = criterion.benchmark_group(format!("chunk assembler/{chunk_bytes}B"));

        group.throughput(Throughput::Bytes(RECORD_BYTES as u64));
        group.bench_function("assemble 4MiB", |bench| {
            let mut assembler = ChunkAssembler::default();

            bench.iter(|| {
                let mut assembled = 0_usize;

                for (index, chunk) in chunks.iter().enumerate() {
                    let is_final = index + 1 == chunks.len();

                    if let ChunkOutcome::Complete(bytes) =
                        assembler.add(black_box(chunk), is_final, |_| Some(RECORD_BYTES))
                    {
                        assembled = bytes.len();
                        black_box(bytes);
                    }
                }

                assert_eq!(assembled, RECORD_BYTES);
            });
        });
    }
}

criterion_group!(stream, benchmark_record_stream, benchmark_chunk_assembler);
criterion_main!(stream);

use typecast_stream::{ChunkAssembler, ChunkOutcome};

#[test]
fn should_bound_growth_by_received_bytes_and_accept_a_short_final_chunk() {
    let mut assembler = ChunkAssembler::default();
    let chunk = [7; 4096];

    for limit in [usize::MAX, chunk.len() * 4 + 1] {
        for _ in 0..4 {
            assert_eq!(
                assembler.add(&chunk, false, |_| Some(limit)),
                ChunkOutcome::Incomplete
            );
        }

        let ChunkOutcome::Complete(bytes) = assembler.add(&[9], true, |_| unreachable!()) else {
            panic!("expected a complete record");
        };

        assert_eq!(&bytes[..chunk.len() * 4], chunk.repeat(4));
        assert_eq!(bytes.last(), Some(&9));
        assert!(bytes.capacity() <= bytes.len() * 2);
    }
}

#[test]
fn should_join_the_chunks_of_a_record() {
    let mut assembler = ChunkAssembler::default();

    let outcomes = [(&[1, 2][..], false), (&[3], false), (&[4], true)]
        .map(|(chunk, is_last_chunk)| assembler.add(chunk, is_last_chunk, |_| Some(4)));

    assert_eq!(
        outcomes,
        [
            ChunkOutcome::Incomplete,
            ChunkOutcome::Incomplete,
            ChunkOutcome::Complete(vec![1, 2, 3, 4])
        ]
    );
}

#[test]
fn should_read_the_limit_from_only_the_first_chunk_of_each_record() {
    let mut assembler = ChunkAssembler::default();
    let mut firsts = Vec::new();

    for (chunk, is_last_chunk) in [(&[1][..], false), (&[2], true), (&[3], true)] {
        assembler.add(chunk, is_last_chunk, |first| {
            firsts.push(first.to_vec());

            Some(8)
        });
    }

    assert_eq!(firsts, [vec![1], vec![3]]);
}

#[test]
fn should_drop_a_refused_record_up_to_its_last_chunk() {
    let mut assembler = ChunkAssembler::default();

    let outcomes = [(&[9][..], false), (&[9], true), (&[5], true)].map(|(chunk, is_last_chunk)| {
        assembler.add(chunk, is_last_chunk, |first| (first != [9]).then_some(8))
    });

    assert_eq!(
        outcomes,
        [
            ChunkOutcome::Refusal,
            ChunkOutcome::Refusal,
            ChunkOutcome::Complete(vec![5])
        ]
    );
}

#[test]
fn should_drop_a_record_that_outgrows_its_limit_up_to_its_last_chunk() {
    let mut assembler = ChunkAssembler::default();

    let outcomes = [
        (&[1, 2][..], false),
        (&[3, 4], false),
        (&[5], true),
        (&[6], true),
    ]
    .map(|(chunk, is_last_chunk)| assembler.add(chunk, is_last_chunk, |_| Some(3)));

    assert_eq!(
        outcomes,
        [
            ChunkOutcome::Incomplete,
            ChunkOutcome::Refusal,
            ChunkOutcome::Refusal,
            ChunkOutcome::Complete(vec![6])
        ]
    );
}

#[test]
fn should_start_a_new_record_once_cleared() {
    let mut assembler = ChunkAssembler::default();

    assembler.add(&[1], false, |_| Some(8));
    assembler.clear();

    assert_eq!(
        assembler.add(&[2], true, |_| Some(8)),
        ChunkOutcome::Complete(vec![2])
    );
}

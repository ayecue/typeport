use crate::Bundle;
use crate::output::batch::test_support::{BatchFixture, ROUTE};

#[test]
fn should_compact_complete_frames_and_a_fragment_after_commit() {
    let mut fixture = BatchFixture::default();
    let payloads = [
        vec![1; 40_000],
        vec![2; 40_000],
        vec![3; 40_000],
        vec![4; 120_000],
    ];

    for payload in &payloads {
        fixture.write(ROUTE, Bundle::Common, payload);
    }

    let batches = fixture.take_batches();

    assert_eq!(
        BatchFixture::collect_payloads(&batches, ROUTE.channel),
        payloads
    );
}

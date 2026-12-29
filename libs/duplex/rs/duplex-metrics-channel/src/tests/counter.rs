use super::Counter;

#[test]
fn should_report_saturation_at_and_beyond_the_limit() {
    let mut saturated = false;
    let mut count = u64::MAX - 2;

    Counter::add(&mut count, 1, &mut saturated);
    assert!(!saturated);
    Counter::add(&mut count, 2, &mut saturated);
    assert_eq!(count, u64::MAX);
    assert!(saturated);
    Counter::add(&mut count, 1, &mut saturated);
    assert_eq!(count, u64::MAX);
    assert!(saturated);
}

use super::DigitSeparator;

#[test]
fn should_group_the_digits_of_a_long_integer_from_the_right() {
    assert_eq!(
        DigitSeparator::group("4294967295", ""),
        Some("4_294_967_295".to_owned())
    );
    assert_eq!(
        DigitSeparator::group("1000000u64", "u64"),
        Some("1_000_000u64".to_owned())
    );
    assert_eq!(
        DigitSeparator::group("-1000000", ""),
        Some("-1_000_000".to_owned())
    );
}

#[test]
fn should_group_the_fraction_of_a_long_float_from_the_left() {
    assert_eq!(
        DigitSeparator::group("1.5707964", ""),
        Some("1.570_796_4".to_owned())
    );
    assert_eq!(
        DigitSeparator::group("1234.5678901f64", "f64"),
        Some("1_234.567_890_1f64".to_owned())
    );
    assert_eq!(
        DigitSeparator::group("1234567.5", ""),
        Some("1_234_567.5".to_owned())
    );
    assert_eq!(
        DigitSeparator::group("1.123456e1", ""),
        Some("1.123_456e1".to_owned())
    );
}

#[test]
fn should_leave_short_and_other_literals_as_they_are() {
    for literal in [
        "65535",
        "1.5708",
        "0.5",
        "1e100",
        "1.25e-7",
        "0xffffff",
        "1_000_000",
    ] {
        assert_eq!(DigitSeparator::group(literal, ""), None, "{literal}");
    }
}

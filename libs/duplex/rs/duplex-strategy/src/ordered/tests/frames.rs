#[path = "support/frames.rs"]
mod support;

use support::TestFrames;

use crate::{Bundle, OrderedFrames};

#[test]
fn should_report_a_single_bundle_only_when_every_run_shares_it() {
    assert_eq!(TestFrames::create(&[]).single_bundle(), None);
    assert_eq!(
        TestFrames::create(&[Bundle::Common]).single_bundle(),
        Some(Bundle::Common)
    );
    assert_eq!(
        TestFrames::create(&[Bundle::Key(7), Bundle::Key(7), Bundle::Key(7)]).single_bundle(),
        Some(Bundle::Key(7))
    );
    assert_eq!(
        TestFrames::create(&[Bundle::Common, Bundle::Key(7)]).single_bundle(),
        None
    );
    assert_eq!(
        TestFrames::create(&[Bundle::Key(0), Bundle::Key(1)]).single_bundle(),
        None
    );
    assert_eq!(
        TestFrames::create(&[Bundle::Key(1), Bundle::Key(1), Bundle::Common]).single_bundle(),
        None
    );
}

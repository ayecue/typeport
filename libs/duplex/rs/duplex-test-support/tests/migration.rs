use std::collections::BTreeMap;

use duplex_core::ErrorCode;
use duplex_test_support::fixtures::calculator_v2_provider::{Phase, Progress, Quotient, Step};
use duplex_test_support::fixtures::migration::CalculationMigration1;

use crate::support::migration::LimitedCalculator;

#[test]
fn should_map_direct_and_nested_conversion_errors_to_unsupported_version() {
    let quotient = Quotient::Exact { value: 1 };
    let progress = Progress {
        phase: Phase::Active,
        done_share: None,
        steps: vec![Step {
            name: "divide".to_owned(),
            result: Some(quotient),
            duration: None,
        }]
        .into(),
        counts: BTreeMap::new(),
        note: None,
        eta: None,
    };

    assert_eq!(
        LimitedCalculator.migrate_divide_response_end(quotient),
        Err(ErrorCode::UnsupportedVersion)
    );
    assert_eq!(
        LimitedCalculator.migrate_progress(progress),
        Err(ErrorCode::UnsupportedVersion)
    );
}

use crate::support::fill::{Level, Task};
use crate::support::values::decode;

#[test]
fn should_fill_mandatory_fields_absent_from_json() {
    let decoded = decode::<Task>(r#"{"client":"root","level":"High","isUrgent":true}"#)
        .expect("the task decodes");

    assert_eq!(decoded.client, "root");
    assert_eq!(decoded.level, Level::High);
    assert_eq!(decoded.owner, "root");
    assert_eq!(decoded.priority, 2);
    assert_eq!(decoded.retries, 3);
}

#[test]
fn should_map_both_bool_values() {
    for (is_urgent, effort) in [(true, 8), (false, 5)] {
        let text = format!(r#"{{"client":"root","level":"Low","isUrgent":{is_urgent}}}"#);
        let decoded = decode::<Task>(&text).expect("the task decodes");

        assert_eq!(decoded.effort, effort);
    }
}

use crate::support::fill::{Level, Task};
use crate::support::values::decode;

#[test]
fn should_fill_mandatory_fields_absent_from_json() {
    let decoded = decode::<Task>(r#"{"client":"root","level":"High"}"#).expect("the task decodes");

    assert_eq!(decoded.client, "root");
    assert_eq!(decoded.level, Level::High);
    assert_eq!(decoded.owner, "root");
    assert_eq!(decoded.priority, 2);
    assert_eq!(decoded.retries, 3);
}

use crate::support::handler_absence::HandlerNames;

#[test]
fn should_export_no_handler_types_without_their_feature() {
    for name in HandlerNames::resolve() {
        assert!(name.contains("handler_absence::names"), "{name}");
    }
}

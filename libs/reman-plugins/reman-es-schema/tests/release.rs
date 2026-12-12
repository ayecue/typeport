use crate::support::Fixture;
use crate::support::release::create_schemas;

#[test]
fn should_lock_a_planned_schema_after_the_schemas_it_imports() {
    let fixture = create_schemas();
    let repository = fixture.repository();
    let preparation = Fixture::prepare(&repository).unwrap();

    assert_eq!(
        Fixture::format_versions(&repository, &preparation.plan),
        ["schema/alpha 1.0 -> 1.0", "schema/zeta 1.0 -> 1.0"]
    );
    preparation.save(false).unwrap();
    assert_eq!(fixture.read("locked.txt"), "schemas/zeta\nschemas/alpha\n");
}

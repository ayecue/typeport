use std::path::Path;

use typedef_test_support::GeneratedFixture;

use crate::support::scene::create_scene;
use crate::support::values::encode;

#[test]
fn should_match_the_csharp_fixture() {
    let text = encode(&create_scene());
    let fixture = GeneratedFixture::with_path(
        "scene",
        Path::new(env!("TYPECAST")).join("dotnet/typecast-termbase/tests/Fixtures/Scene.termbase"),
        "UPDATE_FIXTURES",
        "typecast-termbase",
    );

    fixture.assert_up_to_date(&text);
}

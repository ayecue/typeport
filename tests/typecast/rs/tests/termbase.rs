use std::path::Path;
use std::{env, fs};

use typecast_test_support::termbase::minors::{
    self, MINOR_0_TEXT, MINOR_1_TEXT, create_minor_0_sample, create_minor_1_sample, decode_at,
    encode_at,
};
use typecast_test_support::termbase::scene::{Scene, create_scene};

#[test]
fn should_exchange_scene_and_minors_termbase_text_with_dotnet() {
    let scene = create_scene();
    let scene_text = encode_at(&scene, 0).unwrap();
    let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../termbase");

    assert_eq!(
        scene_text,
        fs::read_to_string(fixture_dir.join("Scene.termbase")).unwrap()
    );
    assert_eq!(decode_at::<Scene>(&scene_text, 0).unwrap(), scene);

    let minor0 = create_minor_0_sample();
    let minor0_text = encode_at(&minor0, 0).unwrap();

    assert_eq!(minor0_text, MINOR_0_TEXT);
    assert_eq!(
        decode_at::<minors::Sample>(&minor0_text, 0).unwrap(),
        minor0
    );

    let minor1 = create_minor_1_sample();
    let minor1_text = encode_at(&minor1, 1).unwrap();

    assert_eq!(minor1_text, MINOR_1_TEXT);
    assert_eq!(
        decode_at::<minors::Sample>(&minor1_text, 1).unwrap(),
        minor1
    );

    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        let root = Path::new(&folder);

        fs::write(root.join("scene.termbase"), &scene_text).unwrap();
        fs::write(root.join("minors.0.termbase"), &minor0_text).unwrap();
        fs::write(root.join("minors.1.termbase"), &minor1_text).unwrap();

        if env::var_os("TYPEPORT_EXCHANGE_VERIFY").is_some() {
            let dotnet_scene = fs::read_to_string(root.join("scene.dotnet.termbase")).unwrap();

            assert_eq!(dotnet_scene, scene_text);
            assert_eq!(decode_at::<Scene>(&dotnet_scene, 0).unwrap(), scene);

            let dotnet_m0 = fs::read_to_string(root.join("minors.0.dotnet.termbase")).unwrap();

            assert_eq!(dotnet_m0, minor0_text);
            assert_eq!(decode_at::<minors::Sample>(&dotnet_m0, 0).unwrap(), minor0);

            let dotnet_m1 = fs::read_to_string(root.join("minors.1.dotnet.termbase")).unwrap();

            assert_eq!(dotnet_m1, minor1_text);
            assert_eq!(decode_at::<minors::Sample>(&dotnet_m1, 1).unwrap(), minor1);
        }
    }
}

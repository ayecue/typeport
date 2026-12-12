use std::path::{Path, PathBuf};

use typecast_termbase::Error;
use typedef_test_support::GeneratedFixture;

use crate::support::minor_history::MinorHistory;
use crate::support::minors::{
    Note, Point, Report, Sample, Shape, Side, create_minor_0_sample, create_minor_1_sample,
    create_point, decode_at, encode_at,
};

#[test]
fn should_keep_the_fixture_the_history_recorder_writes() {
    let history_folder =
        MinorHistory::record(&PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("minor_history"));
    let fixture = MinorHistory::find_folder();

    for file in MinorHistory::FILES {
        let contents = std::fs::read(history_folder.join(file)).expect("the history file");

        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            std::fs::create_dir_all(fixture.join(file).parent().expect("a folder"))
                .expect("the fixture folder is created");
            std::fs::write(fixture.join(file), &contents).expect("the fixture is written");
        }

        assert!(
            std::fs::read(fixture.join(file)).ok() == Some(contents),
            "tests/fixtures/minors/{file} is out of date; run `UPDATE_FIXTURES=1 cargo nextest run -p typecast-termbase`"
        );
    }
}

const MINOR_0_TEXT: &str = "2,0,1,-2,1,3,4,1,1,0,4,0,1,1,5,6|a~tb";
const MINOR_1_TEXT: &str =
    "3,0,1,-2,-9,5,1,3,4,7,2,2,0,0,1,16384,2,0,4,0,0,5,9,0,0,1,4,1,5,6,7,0,1,3|a~tbotherhot";

#[test]
fn should_write_only_the_items_of_the_writers_minor() {
    let sample = create_minor_0_sample();
    let text = encode_at(&sample, 0).expect("minor 0 has every item of the sample");

    assert_eq!(text, MINOR_0_TEXT);
    assert_eq!(decode_at::<Sample>(&text, 0), Ok(sample));
}

#[test]
fn should_write_and_read_the_items_of_minor_1() {
    let sample = create_minor_1_sample();
    let text = encode_at(&sample, 1).expect("minor 1 has every item");

    assert_eq!(text, MINOR_1_TEXT);
    assert_eq!(decode_at::<Sample>(&text, 1), Ok(sample));
}

#[test]
fn should_give_the_fields_a_minor_lacks_their_default_or_fill() {
    let dot = Shape::Dot {
        at: Point { x: 1, y: -2, z: -9 },
        size: 5,
    };
    let note = Note {
        title: "t".to_owned(),
        side: Side::Bottom,
        is_wide: false,
        heading: "h".to_owned(),
        rank: 9,
        count: 0,
        tags: Vec::new(),
        limit: Some(1),
    };
    let dot_text = encode_at(&dot, 0).expect("minor 0 has `Shape.Dot`");
    let note_text = encode_at(&note, 0).expect("minor 0 has `Note`");

    assert_eq!(dot_text, "0,1,-2|");
    assert_eq!(
        decode_at::<Shape>(&dot_text, 0),
        Ok(Shape::Dot {
            at: create_point(1, -2),
            size: 1,
        })
    );
    assert_eq!(note_text, "1,1,0|t");
    assert_eq!(
        decode_at::<Note>(&note_text, 0),
        Ok(Note {
            heading: "t".to_owned(),
            rank: 1,
            count: 3,
            tags: vec!["new".to_owned()],
            limit: None,
            ..note
        })
    );
}

#[test]
fn should_name_the_item_and_both_minors_of_a_value_an_older_minor_lacks() {
    let mark = Shape::Mark {
        at: create_point(0, 0),
        side: Side::Left,
    };
    let ring = Shape::Ring {
        at: create_point(0, 0),
        radius: 1,
    };
    let alert = Report::Alert {
        message: String::new(),
    };
    let find_failure = |text: Result<String, Error>| text.expect_err("a failure").to_string();

    assert_eq!(
        find_failure(encode_at(&mark, 0)),
        "a value couldn't be encoded: `Side.Left` needs minor 1, but the writer writes minor 0"
    );
    assert_eq!(
        find_failure(encode_at(&ring, 0)),
        "a value couldn't be encoded: `Shape.Ring` needs minor 1, but the writer writes minor 0"
    );
    assert_eq!(
        find_failure(encode_at(&alert, 0)),
        "a value couldn't be encoded: `Report.Alert` needs minor 1, but the writer writes minor 0"
    );
    assert!(encode_at(&mark, 1).is_ok());
}

#[test]
fn should_match_the_csharp_fixtures() {
    let fixtures = [
        (0, encode_at(&create_minor_0_sample(), 0)),
        (1, encode_at(&create_minor_1_sample(), 1)),
    ];

    for (minor, text) in fixtures {
        GeneratedFixture::with_path(
            "minors",
            Path::new(env!("TYPECAST")).join(format!(
                "dotnet/typecast-termbase/tests/Fixtures/Minors.{minor}.termbase"
            )),
            "UPDATE_FIXTURES",
            "typecast-termbase",
        )
        .assert_up_to_date(&text.expect("the sample encodes"));
    }
}

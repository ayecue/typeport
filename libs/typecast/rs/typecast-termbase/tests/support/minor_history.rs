use std::path::{Path, PathBuf};

use typedef_schema::{MigrationResponseTable, ResponseSection, Schema, SchemaLibrary};
use typedef_test_support::HistoryRecorder;

const MINOR_0: &str = "// Items of each kind that minor 1 adds, for the Rust and C# tests of typecast-termbase's minors.

enum Side {
    Top,
    Bottom,
}

struct Point {
    x: i32,
    y: i32,
}

struct Note {
    title: string,
    side: Side,
    is_wide: bool,
}

union Shape {
    Dot { at: Point },
    Mark { at: Point, side: Side },
}

union Report {
    Status { note: Note, points: list<Point> },
}

struct Sample {
    shapes: list<Shape>,
    reports: list<Report>,
}
";
const MINOR_1: &str = "// Items of each kind that minor 1 adds, for the Rust and C# tests of typecast-termbase's minors.

enum Side {
    Top,
    Bottom,
    Left,
}

struct Point {
    x: i32,
    y: i32,
    z: i32 = 7,
}

struct Note {
    title: string,
    side: Side,
    is_wide: bool,
    heading: string,
    rank: u8,
    count: u32 = 3,
    tags: list<string> = [\"new\"],
    limit: u32? = null,
}

union Shape {
    Dot { at: Point, size: u32 = 1 },
    Mark { at: Point, side: Side },
    Ring { at: Point, radius: u32 },
}

union Report {
    Status { note: Note, points: list<Point>, level: Side = Bottom },
    Alert { message: string },
}

struct Sample {
    shapes: list<Shape>,
    reports: list<Report>,
}
";

pub struct MinorHistory;

impl MinorHistory {
    pub const FILES: &[&str] = &["model.schema", ".history/1.data", ".history/1.notes"];

    pub fn find_folder() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/minors")
    }

    pub fn record(root: &Path) -> PathBuf {
        let folder = root.join("minors");
        let mut responses = MigrationResponseTable::default();

        let _ = std::fs::remove_dir_all(root);

        responses.insert(ResponseSection::Up, "Note.heading", "copy title");
        responses.insert(
            ResponseSection::Up,
            "Note.rank",
            "map is_wide true=2,false=1",
        );
        HistoryRecorder::new(&mut SchemaLibrary::new([root.to_owned()]))
            .with_responses("1.1", responses)
            .record::<Schema>(&folder, &[("1.0", MINOR_0), ("1.1", MINOR_1)]);

        folder
    }
}

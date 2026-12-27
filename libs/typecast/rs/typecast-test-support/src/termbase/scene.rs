#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "scene.generated.rs"]
mod schema;

pub use schema::*;

pub fn create_scene() -> Scene {
    Scene {
        id: u64::MAX,
        small: -128,
        count: 16384,
        offset: -9_007_199_254_740_993,
        is_visible: true,
        side: Side::Bottom,
        origin: Point { x: -3, y: 4 },
        path: vec![Point { x: 0, y: 0 }, Point { x: 10, y: -20 }],
        grid: vec![vec![1, -2], vec![]],
        title: "a;b\u{1b}\u{7}\n\r~t\u{1f600}".to_owned(),
        notes: vec![Note {
            author: "root".to_owned(),
            lines: vec!["one".to_owned(), String::new()],
        }],
        shapes: vec![
            Shape::Empty,
            Shape::Dot {
                at: Point { x: 1, y: 2 },
                color: 0xff00_00ff,
            },
            Shape::Label {
                at: Point { x: 3, y: 4 },
                text: "hi".to_owned(),
            },
            Shape::Bitmap {
                width: 2,
                pixels: vec![0, 16384],
            },
        ],
        pixels: vec![3, 255, 4095, 16383],
        levels: vec![0, 255],
        turns: vec![
            Turn {
                x: 12.5,
                angle: 90.0,
                scale: 1.0,
            },
            Turn {
                x: -0.003_906_25,
                angle: 1e-7,
                scale: 0.1 + 0.2,
            },
        ],
        caption: Some(Note {
            author: "~".to_owned(),
            lines: vec!["caption".to_owned()],
        }),
        anchor: None,
        limits: vec![Some(9), None],
    }
}

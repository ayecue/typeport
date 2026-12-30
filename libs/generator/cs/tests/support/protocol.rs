pub const SERVICE: &str = r#"
use core 1.0;
protocol Service = "service" {
    client User {
        message Ping { text: string } -> string
    }
    provider Server {}
}
"#;

pub const SHELF_V1: &str = r#"
use core 2.0;
protocol Shelf = "shelf" {
    client User {}
    provider Server {
        message Store { id: u32 }
    }
}
"#;

pub const SHELF_V2: &str = r#"
use core 2.0;
protocol Shelf = "shelf" {
    client User {}
    provider Server {
        message Store { flatten origin: Origin, id: u32 }
    }
}
struct Origin { shelf: string, region: string }
"#;

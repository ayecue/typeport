pub const PROTO_V1: &str = r#"
use core 1.0;
protocol Link = "link" {
    client Caller {
        message Ping { text: string } -> string
    }
    provider Callee {}
}
"#;

pub const PROTO_V2: &str = r#"
use core 1.0;
protocol Link = "link" {
    client Caller {
        message Ping { text: string, count: u32 = 1 } -> string
    }
    provider Callee {}
}
"#;

pub const PROTO_OPEN_V1: &str = r#"
use core 1.0;
protocol Link = "link" {
    open string;
    client Caller {
        message Ping { text: string } -> string
    }
    provider Callee {}
}
"#;

pub const PROTO_OPEN_V2: &str = r#"
use core 1.0;
protocol Link = "link" {
    open u32;
    client Caller {
        message Ping { text: string } -> string
    }
    provider Callee {}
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

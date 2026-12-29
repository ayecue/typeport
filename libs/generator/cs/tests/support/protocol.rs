pub const SERVICE: &str = r#"
use core 1.0;
protocol Service = "service" {
    client User {
        message Ping { text: string } -> string
    }
    provider Server {}
}
"#;

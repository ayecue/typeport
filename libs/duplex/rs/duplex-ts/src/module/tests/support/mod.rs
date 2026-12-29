pub(super) const SOURCE: &str = r#"use core 1.0;
protocol Echo = "echo" {
    provider Server { message Ask { value: u32 } -> u32 }
    client Caller { message Notice { text: string } }
}"#;

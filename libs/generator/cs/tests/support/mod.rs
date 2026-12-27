pub mod protocol;

pub struct Support;

impl Support {
    pub fn codec_attributes(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|line| line.starts_with("[assembly: global::"))
            .collect()
    }
}

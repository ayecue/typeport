use typedef_schema::{MigrationResponseTable, MigrationSurvey, ResponseSection, Schema};

pub const OLDER: &str = "enum Level { Low, High }\nstruct Task { client: string, level: Level, optional?: string, defaulted: string = \"x\" }";
pub const NEWER: &str = "enum Level { Low, High }\nstruct Task { client: string, level: Level, optional?: string, defaulted: string = \"x\", owner: string, priority: u8, retries: u8 }";

pub struct Survey;

impl Survey {
    pub fn resolve_fill(path: &str, response: &str, older: &str, newer: &str) -> String {
        let older = Schema::parse(older).unwrap();
        let newer = Schema::parse(newer).unwrap();
        let mut responses = MigrationResponseTable::default();

        responses.insert(ResponseSection::Up, path, response);

        MigrationSurvey::new(&older, &newer, &responses)
            .resolve_fills(&[path.to_owned()])
            .expect_err("the fill is invalid")
            .to_string()
    }
}

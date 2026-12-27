use super::conversion::older;

pub struct TaskFixture;

impl TaskFixture {
    pub fn create_task(level: older::Level) -> older::Task {
        older::Task {
            client: "ada".to_owned(),
            level,
            legacy: 7,
            quiet: true,
        }
    }
}

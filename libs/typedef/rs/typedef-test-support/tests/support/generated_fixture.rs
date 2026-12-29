use std::process::{Command, Output, Stdio};

pub const UPDATE_VAR: &str = "TYPEPORT_TEST_SUPPORT_UPDATE_FIXTURE_FOR_UNIT_TEST";
pub const UNSET_UPDATE_VAR: &str = "TYPEPORT_TEST_SUPPORT_UNSET_UPDATE_VARIABLE_FOR_TESTS";
pub const UPDATE_MODE_ENV: &str = "TYPEPORT_TEST_SUPPORT_FIXTURE_UPDATE_CHILD";
pub const ROOT_ENV: &str = "TYPEPORT_TEST_SUPPORT_FIXTURE_CHILD_ROOT";
pub const OUTPUT_PATH_ENV: &str = "TYPEPORT_TEST_SUPPORT_FIXTURE_CHILD_OUTPUT";
pub const CONTENT_ENV: &str = "TYPEPORT_TEST_SUPPORT_FIXTURE_CHILD_CONTENT";

pub struct FixtureChild;

impl FixtureChild {
    pub fn assert_success(output: &Output) {
        assert!(
            output.status.success(),
            "child failed with status {:?}: stdout={} stderr={}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    pub fn create_command(test_name: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().expect("the test binary"));

        command
            .args(["--exact", test_name, "--nocapture"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        command
    }
}

use duplex_test_support::local::run_local;

use crate::support::worker::TestWorker;

#[test]
fn should_pass_only_the_variables_it_allows() {
    let names: Vec<_> = run_local(TestWorker::read_environment(
        TestWorker::command().env_allow(["PATH"]),
    ))
    .into_keys()
    .collect();
    let expectation: &[&str] = if cfg!(windows) {
        &["PATH", "SYSTEMROOT"]
    } else {
        &["PATH"]
    };

    assert_eq!(names, expectation);
}

#[test]
fn should_hide_the_variables_it_removes_and_add_those_it_sets() {
    let other_name = std::env::vars_os()
        .map(|(name, _)| name.to_string_lossy().to_uppercase())
        .find(|name| name != "PATH")
        .expect("the test has a variable beside PATH");
    let variables = run_local(TestWorker::read_environment(
        TestWorker::command()
            .env_remove(["PATH"])
            .env("GREYBEL_TASK", "7"),
    ));

    assert!(!variables.contains_key("PATH"), "{variables:?}");
    assert!(variables.contains_key(&other_name), "{variables:?}");
    assert_eq!(variables.get("GREYBEL_TASK").map(String::as_str), Some("7"));
}

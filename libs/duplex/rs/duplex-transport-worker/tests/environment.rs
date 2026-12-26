use duplex_test_support::local::LocalRuntime;

use crate::support::process::worker::TestWorker;

#[test]
fn should_pass_only_the_variables_it_allows() {
    let names: Vec<_> = LocalRuntime::run(TestWorker::read_environment(
        TestWorker::command().allow_env(["PATH"]),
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
    let variables = LocalRuntime::run(TestWorker::read_environment(
        TestWorker::command()
            .remove_env(["PATH"])
            .set_env("GREYBEL_TASK", "7"),
    ));

    assert!(!variables.contains_key("PATH"), "{variables:?}");
    assert!(variables.contains_key(&other_name), "{variables:?}");
    assert_eq!(variables.get("GREYBEL_TASK").map(String::as_str), Some("7"));
}

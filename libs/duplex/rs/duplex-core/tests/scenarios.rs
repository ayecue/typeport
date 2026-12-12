use crate::support::scenarios::read_scenario_files;
use crate::support::scenarios::requirements::collect_requirements;
use crate::support::scenarios::runner::Scenario;

#[test]
fn should_pass_every_shared_scenario() {
    let scenarios = read_scenario_files();

    let failures: Vec<String> = scenarios
        .iter()
        .filter_map(|(name, scenario)| {
            Scenario::run(scenario)
                .err()
                .map(|error| format!("{name}: {error}"))
        })
        .collect();

    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

#[test]
fn should_require_what_every_scenario_uses() {
    let scenarios = read_scenario_files();

    let mismatches: Vec<String> = scenarios
        .iter()
        .filter_map(|(name, scenario)| {
            let declared_requirements: Vec<&str> = scenario["requires"]
                .as_array()
                .map(|requirements| {
                    requirements
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .collect()
                })
                .unwrap_or_default();
            let used_requirements = collect_requirements(scenario);

            (declared_requirements != used_requirements).then(|| {
                format!("{name}: requires {declared_requirements:?}, uses {used_requirements:?}")
            })
        })
        .collect();

    assert!(mismatches.is_empty(), "\n{}", mismatches.join("\n"));
}

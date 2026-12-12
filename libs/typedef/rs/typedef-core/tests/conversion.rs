use crate::support::RuleConversion;
use crate::support::conversion::{Migration, newer, older};

fn create_task(level: older::Level) -> older::Task {
    older::Task {
        client: "ada".to_owned(),
        level,
        legacy: 7,
        quiet: true,
    }
}

#[test]
fn should_fill_copy_and_map_fields_going_up() {
    let job = RuleConversion
        .up_job(create_task(older::Level::Verbose))
        .unwrap();

    assert_eq!(
        job,
        newer::Job {
            client: "ada".to_owned(),
            owner: "ada".to_owned(),
            level: newer::Level::Debug,
            priority: 2,
            quiet: true,
        }
    );
}

#[test]
fn should_fill_a_constant_and_map_members_going_down() {
    let task = RuleConversion
        .down_job(newer::Job {
            client: "ada".to_owned(),
            owner: "root".to_owned(),
            level: newer::Level::Debug,
            priority: 9,
            quiet: false,
        })
        .unwrap();

    assert_eq!(
        task,
        older::Task {
            client: "ada".to_owned(),
            level: older::Level::Verbose,
            legacy: 0,
            quiet: false,
        }
    );
}

#[test]
fn should_convert_a_renamed_variant() {
    assert_eq!(
        RuleConversion.up_event(older::Event::Start { at: 3 }),
        Ok(newer::Event::Begin { at: 3 })
    );
}

#[test]
fn should_fail_an_unsupported_conversion() {
    let error = RuleConversion
        .up_secret(older::Secret {
            key: "k".to_owned(),
        })
        .unwrap_err();

    assert_eq!(error.description(), "`Secret` doesn't convert up");
}

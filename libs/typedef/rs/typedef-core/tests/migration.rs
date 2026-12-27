use typedef_core::MigrationError;
use typedef_test_support::fixtures::migration::{Migration, newer, older};
use typedef_test_support::fixtures::upgrade::{Upgrade, create_world};

#[test]
fn should_convert_renamed_types_fields_variants_and_members_up() {
    let daemon = Upgrade.up_daemon(create_world()).unwrap();

    assert_eq!(daemon.daemon_port, 41000);
    assert_eq!(
        daemon.channels,
        [newer::Channel::Screen, newer::Channel::Journal]
    );
    assert_eq!(
        daemon.output,
        Some(newer::Output::Append {
            path: "/log".to_owned(),
            append: true,
        })
    );
    assert_eq!(
        daemon.history,
        Some(vec![
            newer::Output::Text("hi".to_owned()),
            newer::Output::Nothing
        ])
    );
    assert_eq!(
        (daemon.limits.text_per_line, daemon.limits.tags_per_line),
        (80, Some(4))
    );
}

#[test]
fn should_default_the_fields_the_older_major_lacks() {
    assert_eq!(Upgrade.up_daemon(create_world()).unwrap().idle_timeout, 600);
}

#[test]
fn should_convert_back_down_without_the_fields_the_older_major_lacks() {
    let world = create_world();

    assert_eq!(
        Upgrade
            .down_daemon(Upgrade.up_daemon(world.clone()).unwrap())
            .unwrap(),
        world
    );
}

#[test]
fn should_convert_with_the_methods_written_by_hand() {
    let sum = Upgrade.up_sum(older::Pair { a: 2, b: 3 }).unwrap();

    assert_eq!(sum.terms, [2, 3]);
    assert_eq!(Upgrade.down_sum(sum).unwrap(), older::Pair { a: 2, b: 3 });
}

#[test]
fn should_fail_the_conversion_of_a_value_containing_one_the_other_major_lacks() {
    let mut daemon = Upgrade.up_daemon(create_world()).unwrap();

    daemon.channels.push(newer::Channel::Remote);

    assert_eq!(
        Upgrade.down_daemon(daemon),
        Err(MigrationError::new("1.x has no remote channel"))
    );
}

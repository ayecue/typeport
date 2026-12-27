use crate::local::LocalRuntime;

#[test]
fn should_run_local_tasks_to_completion_on_a_tokio_local_set() {
    let value = LocalRuntime::run(async {
        let handle = tokio::task::spawn_local(async { 21_u32 * 2 });

        handle.await.expect("local task joins")
    });

    assert_eq!(value, 42);
}

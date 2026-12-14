use std::io;
use std::sync::mpsc;

use duplex_tokio::ThreadSetup;

#[test]
fn should_return_the_thread_once_its_setup_succeeds() {
    let (setup_sender, setup) = mpsc::channel();
    let thread = ThreadSetup::spawn("setup", move |setup| {
        let _ = setup_sender.send(std::thread::current().name().map(str::to_owned));

        setup.succeed();
    })
    .expect("the setup succeeds");

    assert_eq!(setup.try_recv(), Ok(Some("setup".to_owned())));
    thread.join().expect("the thread ends");
}

#[test]
fn should_return_the_error_of_a_setup_that_fails() {
    let error = ThreadSetup::spawn("refusal", |setup| {
        setup.fail(io::Error::new(io::ErrorKind::NotFound, "no state"));
    })
    .expect_err("the setup fails");

    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[test]
fn should_name_the_thread_whose_setup_panics() {
    let error = ThreadSetup::spawn("broken", |_setup| panic!("the setup panics"))
        .expect_err("the setup fails");

    assert_eq!(
        error.to_string(),
        "the thread broken panicked while it set up its state"
    );
}

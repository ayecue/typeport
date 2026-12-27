use std::os::fd::AsFd;

use super::{Kind, SavedFlags, Stdio};

#[test]
fn should_skip_regular_files_and_adopt_unix_sockets_for_the_reactor() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime builds");
    let _context = runtime.enter();

    let path =
        std::env::temp_dir().join(format!("duplex-stream-stdio-test-{}", std::process::id()));
    let file = std::fs::File::create(&path).expect("regular file creates");

    let mut file_flags = SavedFlags(Vec::new());

    assert!(Stdio::take_reactor_fd(file.as_fd(), &mut file_flags).is_none());
    assert_eq!(file_flags.0.len(), 0);
    assert!(Stdio::open_writer(file.as_fd(), &mut file_flags).is_none());
    assert_eq!(file_flags.0.len(), 0);

    let (first_socket, second_socket) =
        std::os::unix::net::UnixStream::pair().expect("unix socket pair");
    let mut socket_flags = SavedFlags(Vec::new());
    let taken = Stdio::take_reactor_fd(first_socket.as_fd(), &mut socket_flags)
        .expect("socket fd is reactor-waitable");

    assert_eq!(socket_flags.0.len(), 1);
    assert!(matches!(taken.1, Kind::Socket));

    let adopted = Stdio::from_socket(taken.0).expect("socket converts to unix stream");

    assert!(Stdio::open_writer(second_socket.as_fd(), &mut SavedFlags(Vec::new())).is_some());

    drop(adopted);
    drop(socket_flags);
    drop(file);
    std::fs::remove_file(path).expect("temporary file removed");
}

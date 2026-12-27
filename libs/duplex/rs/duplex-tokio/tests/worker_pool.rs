use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use duplex_tokio::WorkerPool;
use tokio::sync::oneshot;

#[test]
fn should_start_with_at_least_one_worker_and_dispatch_jobs() {
    let min_pool = WorkerPool::start(0).expect("start pool with 0 clamps to 1");
    assert_eq!(min_pool.thread_count(), 1);
    drop(min_pool);

    let pool = WorkerPool::start(2).expect("start 2-thread pool");
    assert_eq!(pool.thread_count(), 2);

    let seen_threads = Arc::new(Mutex::new(BTreeSet::new()));
    let mut receivers = Vec::new();
    let mut assigned = Vec::new();

    for index in 0..6 {
        let (tx, rx) = oneshot::channel();
        let threads = Arc::clone(&seen_threads);
        let worker = pool.spawn(move || async move {
            threads
                .lock()
                .unwrap()
                .insert(std::thread::current().name().unwrap_or("").to_owned());
            let _ = tx.send(index * 2);
        });
        assigned.push(worker);
        receivers.push(rx);
    }

    assert_eq!(assigned, vec![0, 1, 0, 1, 0, 1]);

    // Targeted spawn_on worker 1
    let (targeted_tx, targeted_rx) = oneshot::channel();
    pool.spawn_on(1, move || async move {
        let _ = targeted_tx.send(std::thread::current().name().unwrap_or("").to_owned());
    });

    let results: Vec<usize> = receivers
        .into_iter()
        .map(|rx| rx.blocking_recv().expect("job completed"))
        .collect();
    assert_eq!(results, vec![0, 2, 4, 6, 8, 10]);
    assert_eq!(
        targeted_rx.blocking_recv().expect("targeted job"),
        "duplex-hub-1"
    );

    let names = seen_threads.lock().unwrap().clone();
    assert!(names.contains("duplex-hub-0"));
    assert!(names.contains("duplex-hub-1"));

    // Clean shutdown via Drop
    let start = std::time::Instant::now();
    drop(pool);
    assert!(start.elapsed() < Duration::from_secs(5));
}

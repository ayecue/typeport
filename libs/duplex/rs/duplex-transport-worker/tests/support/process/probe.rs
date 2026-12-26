use std::time::Duration;

pub struct ProcessProbe;

impl ProcessProbe {
    /// Uses runtime sleeps so the worker's supervisor continues running.
    pub async fn await_end(id: u32, timeout: Duration) -> bool {
        tokio::time::timeout(timeout, async {
            while Self::is_alive(id) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .is_ok()
    }

    #[cfg(unix)]
    pub fn is_alive(id: u32) -> bool {
        use rustix::process::{Pid, test_kill_process};

        let pid = i32::try_from(id)
            .ok()
            .and_then(Pid::from_raw)
            .expect("a process id");

        test_kill_process(pid).is_ok()
    }

    #[cfg(windows)]
    pub fn is_alive(id: u32) -> bool {
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {id}"), "/NH", "/FO", "CSV"])
            .output()
            .expect("tasklist runs");

        String::from_utf8_lossy(&output.stdout).contains(&format!("\"{id}\""))
    }
}

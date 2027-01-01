//! Exercise the private inherited pipes with a real native child on both
//! Windows and Linux, without invoking a shell, downloading or replacing files.
use ro_host_core::updater_shutdown::{
    read_decision, send_ready, ShutdownCoordinator, ShutdownDecision,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn peer(mode: &str, marker: &Path) {
    match mode {
        "silent" => thread::sleep(Duration::from_secs(5)),
        "invalid" => {
            let mut out = io::stdout().lock();
            out.write_all(b"NOT_A_VALID_READY_FRAME\n").unwrap();
            out.flush().unwrap();
        }
        _ => {
            send_ready(&mut io::stdout().lock()).unwrap();
            let decision = read_decision(&mut io::stdin().lock()).unwrap();
            fs::write(
                marker,
                match decision {
                    ShutdownDecision::Approved => "approved",
                    ShutdownDecision::Cancelled => "cancelled",
                },
            )
            .unwrap();
        }
    }
}

fn launch(mode: &str, marker: &Path) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .arg("--peer")
        .arg(mode)
        .arg(marker)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

fn wait_marker(path: &Path, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(value) = fs::read_to_string(path) {
            if !value.is_empty() {
                assert_eq!(value, expected);
                return;
            }
        }
        assert!(Instant::now() < deadline, "missing decision: {path:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn main() {
    let args = std::env::args_os().collect::<Vec<_>>();
    if args.get(1).is_some_and(|a| a == "--peer") {
        peer(&args[2].to_string_lossy(), &PathBuf::from(&args[3]));
        return;
    }
    let mut random = [0; 16];
    getrandom::fill(&mut random).unwrap();
    let root = std::env::temp_dir().join(format!(
        "ro-updater-test-{:032x}",
        u128::from_be_bytes(random)
    ));
    fs::create_dir(&root).unwrap();
    let state = ShutdownCoordinator::default();
    let ready = Duration::from_secs(5);
    let decision = Duration::from_secs(5);

    let first = root.join("first");
    let id = state
        .begin(launch("ready", &first), ready, decision)
        .unwrap();
    assert_eq!(state.pending_id().as_deref(), Some(id.as_str()));
    assert!(state.mark_closing("stale").is_err());
    state.cancel("stale");
    let duplicate = root.join("duplicate");
    assert!(state
        .begin(launch("ready", &duplicate), ready, decision)
        .is_err());
    wait_marker(&duplicate, "cancelled");
    assert_eq!(state.pending_id().as_deref(), Some(id.as_str()));
    state.mark_closing(&id).unwrap();
    assert!(!first.exists());
    assert!(state.pending_id().is_none());
    assert!(state.complete_close().unwrap());
    wait_marker(&first, "approved");
    assert!(state.pending_id().is_none());
    assert!(state.mark_closing(&id).is_err());

    let second = root.join("second");
    let id = state
        .begin(launch("ready", &second), ready, decision)
        .unwrap();
    state.cancel(&id);
    wait_marker(&second, "cancelled");
    assert!(state.pending_id().is_none());

    let dropped = root.join("dropped");
    let id = state
        .begin(launch("ready", &dropped), ready, decision)
        .unwrap();
    assert!(!state.complete_close().unwrap());
    assert!(state.mark_closing(&id).is_err());
    wait_marker(&dropped, "cancelled");

    let invalid = root.join("invalid");
    assert!(state
        .begin(launch("invalid", &invalid), ready, decision)
        .is_err());
    assert!(!invalid.exists());
    let timeout = root.join("timeout");
    assert!(state
        .begin(
            launch("silent", &timeout),
            Duration::from_millis(100),
            decision
        )
        .is_err());
    assert!(!timeout.exists());
    assert!(state.pending_id().is_none());

    fs::remove_dir_all(&root).unwrap();
    println!("updater_shutdown_process: approval, cancellation, stale/duplicate ID, drop, invalid frame and readiness timeout passed");
}

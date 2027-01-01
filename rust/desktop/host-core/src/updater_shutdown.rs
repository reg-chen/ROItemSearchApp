//! Private, parent-owned updater handshake. This is a process lifecycle
//! contract, not a network service, download source, or renderer capability.
//! Only the native updater launcher may supply an already verified child.
use std::{
    io::{self, Read, Write},
    process::{Child, ChildStdin},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const READY: &[u8] = b"RO_UPDATE_READY_V1\n";
const APPROVED: &[u8] = b"RO_UPDATE_ACCEPTED_V1\n";
const CANCELLED: &[u8] = b"RO_UPDATE_DECLINED_V1\n";

fn read_frame<const N: usize>(reader: &mut impl Read) -> io::Result<[u8; N]> {
    let mut frame = [0; N];
    reader.read_exact(&mut frame)?;
    Ok(frame)
}

fn send_frame(writer: &mut impl Write, frame: &[u8]) -> io::Result<()> {
    writer.write_all(frame)?;
    writer.flush()
}

/// Sent by the trusted helper only after it has prepared and validated the
/// candidate and acquired a handle to the exact running parent process.
pub fn send_ready(writer: &mut impl Write) -> io::Result<()> {
    send_frame(writer, READY)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShutdownDecision {
    Approved,
    Cancelled,
}

impl ShutdownDecision {
    fn frame(self) -> &'static [u8] {
        match self {
            Self::Approved => APPROVED,
            Self::Cancelled => CANCELLED,
        }
    }
}

/// EOF, truncation and unknown frames are never approval. Even an explicit
/// approval is not permission to replace files until the OS confirms that the
/// exact parent process has exited; the helper must impose its own deadline.
pub fn read_decision(reader: &mut impl Read) -> io::Result<ShutdownDecision> {
    // Both protocol decision frames deliberately have identical length.
    let bytes = read_frame::<{ APPROVED.len() }>(reader)?;
    if bytes == APPROVED {
        Ok(ShutdownDecision::Approved)
    } else if bytes == CANCELLED {
        Ok(ShutdownDecision::Cancelled)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid updater decision",
        ))
    }
}

fn receive_ready(reader: &mut impl Read) -> io::Result<()> {
    if read_frame::<{ READY.len() }>(reader)? == READY {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid updater readiness",
        ))
    }
}

fn stop_helper(child: &mut Child) {
    // Only the explicitly spawned, owned helper is stopped; never the app.
    if !matches!(child.try_wait(), Ok(Some(_))) && child.kill().is_ok() {
        let _ = child.wait();
    }
}

/// An approval can only be emitted once, after workspace persistence and
/// successful close initiation. Dropping an unresolved handoff cancels it.
struct PendingShutdown {
    child: Option<Child>,
    input: Option<ChildStdin>,
    deadline: Instant,
}

impl PendingShutdown {
    fn prepare(
        mut child: Child,
        ready_timeout: Duration,
        decision_timeout: Duration,
    ) -> Result<Self, String> {
        let (Some(input), Some(mut output)) = (child.stdin.take(), child.stdout.take()) else {
            stop_helper(&mut child);
            return Err("updater must have private stdin and stdout pipes".into());
        };
        let (send, receive) = mpsc::sync_channel(1);
        // Read only the fixed-sized readiness frame; never read arbitrary
        // stdout into memory. The trusted helper owns the only writer.
        if let Err(e) = thread::Builder::new().spawn(move || {
            let _ = send.send(receive_ready(&mut output));
        }) {
            stop_helper(&mut child);
            return Err(e.to_string());
        }
        match receive.recv_timeout(ready_timeout) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                stop_helper(&mut child);
                return Err(e.to_string());
            }
            Err(_) => {
                stop_helper(&mut child);
                return Err("updater readiness timed out".into());
            }
        }
        let Some(deadline) = Instant::now().checked_add(decision_timeout) else {
            stop_helper(&mut child);
            return Err("invalid updater decision deadline".into());
        };
        let mut pending = Self {
            child: Some(child),
            input: Some(input),
            deadline,
        };
        pending.ensure_live()?;
        Ok(pending)
    }

    fn ensure_live(&mut self) -> Result<(), String> {
        if Instant::now() >= self.deadline {
            return Err("updater shutdown request expired".into());
        }
        if self
            .child
            .as_mut()
            .ok_or("updater handoff already resolved")?
            .try_wait()
            .map_err(|e| e.to_string())?
            .is_some()
        {
            return Err("updater ended before shutdown".into());
        }
        Ok(())
    }

    fn approve(mut self) -> Result<(), String> {
        self.ensure_live()?;
        let mut input = self.input.take().ok_or("updater input unavailable")?;
        // If the pipe is broken, do not mark the helper approved.
        send_frame(&mut input, ShutdownDecision::Approved.frame()).map_err(|e| e.to_string())?;
        drop(self.child.take());
        Ok(())
    }
}

impl Drop for PendingShutdown {
    fn drop(&mut self) {
        if let Some(mut input) = self.input.take() {
            let _ = send_frame(&mut input, ShutdownDecision::Cancelled.frame());
        }
        if let Some(mut child) = self.child.take() {
            // Reap a cancelled helper even if it ignores cancellation, without
            // blocking the UI or leaving a child running indefinitely.
            thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(2);
                while Instant::now() < deadline {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                stop_helper(&mut child);
            });
        }
    }
}

struct Handoff {
    id: String,
    helper: PendingShutdown,
    closing: bool,
}

/// At most one native handoff per application. IDs correlate close and
/// cancellation callbacks; authority comes from the private child pipes, not
/// from a renderer-supplied ID. No IPC command can start a helper.
#[derive(Default)]
pub struct ShutdownCoordinator {
    pending: Mutex<Option<Handoff>>,
    sequence: AtomicU64,
}

impl ShutdownCoordinator {
    pub fn begin(
        &self,
        child: Child,
        ready_timeout: Duration,
        decision_timeout: Duration,
    ) -> Result<String, String> {
        let helper = PendingShutdown::prepare(child, ready_timeout, decision_timeout)?;
        let mut state = self.pending.lock().map_err(|_| "updater lock poisoned")?;
        if state
            .as_mut()
            .is_some_and(|existing| existing.helper.ensure_live().is_ok())
        {
            return Err("an updater shutdown request is already pending".into());
        }
        let id = self
            .sequence
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1)
            .to_string();
        *state = Some(Handoff {
            id: id.clone(),
            helper,
            closing: false,
        });
        Ok(id)
    }

    pub fn pending_id(&self) -> Option<String> {
        let mut state = self.pending.lock().ok()?;
        if state
            .as_mut()
            .is_some_and(|p| p.helper.ensure_live().is_err())
        {
            drop(state.take());
        }
        state.as_ref().filter(|p| !p.closing).map(|p| p.id.clone())
    }

    /// Called only after the native workspace save succeeds. This does not
    /// issue approval; destruction of the actual main window is still required.
    pub fn mark_closing(&self, id: &str) -> Result<(), String> {
        let mut state = self.pending.lock().map_err(|_| "updater lock poisoned")?;
        let entry = state
            .as_mut()
            .filter(|p| p.id == id && !p.closing)
            .ok_or("updater shutdown request no longer active")?;
        if let Err(error) = entry.helper.ensure_live() {
            drop(state.take());
            return Err(error);
        }
        entry.closing = true;
        Ok(())
    }

    /// Invoked by the native main-window Destroyed event, not by renderer IPC.
    /// An ordinary or abnormal close without a successful workspace save
    /// cancels any outstanding helper instead of granting approval.
    pub fn complete_close(&self) -> Result<bool, String> {
        let handoff = self
            .pending
            .lock()
            .map_err(|_| "updater lock poisoned")?
            .take();
        let Some(entry) = handoff else {
            return Ok(false);
        };
        if !entry.closing {
            return Ok(false);
        }
        entry.helper.approve()?;
        Ok(true)
    }

    pub fn cancel(&self, id: &str) {
        if let Ok(mut state) = self.pending.lock() {
            if state.as_ref().is_some_and(|p| p.id == id) {
                drop(state.take());
            }
        }
    }
    pub fn cancel_current(&self) {
        if let Ok(mut state) = self.pending.lock() {
            drop(state.take());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_framed_handshake_is_bounded() {
        let mut frame = Vec::new();
        send_ready(&mut frame).unwrap();
        assert_eq!(frame, READY);
        assert!(receive_ready(&mut frame.as_slice()).is_ok());
        assert!(receive_ready(&mut b"RO_UPDATE_READY".as_slice()).is_err());
        assert!(receive_ready(&mut b"RO_UPDATE_FAKE__V1\n".as_slice()).is_err());
    }

    #[test]
    fn only_explicit_complete_approval_is_approval() {
        assert_eq!(APPROVED.len(), CANCELLED.len());
        for choice in [ShutdownDecision::Approved, ShutdownDecision::Cancelled] {
            let mut frame = Vec::new();
            send_frame(&mut frame, choice.frame()).unwrap();
            assert_eq!(read_decision(&mut frame.as_slice()).unwrap(), choice);
        }
        for mut frame in [
            b"".as_slice(),
            b"RO_UPDATE_ACCEPTED",
            b"RO_UPDATE_WRONG___V1\n",
        ] {
            assert!(read_decision(&mut frame).is_err());
        }
    }

    #[test]
    fn unrequested_or_stale_id_cannot_authorize_shutdown() {
        let state = ShutdownCoordinator::default();
        assert!(state.pending_id().is_none());
        state.cancel("1");
        assert!(state.mark_closing("1").is_err());
        assert!(!state.complete_close().unwrap());
    }
}

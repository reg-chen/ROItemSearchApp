//! Native updater orchestration. The renderer can select a verified native
//! plan, never provide a URL, executable, path or process ID.
use crate::{
    commands::{lock, worker},
    native_http::UpdateTransport,
};
use ro_host_core::updater::{
    manifest::APP_EXE,
    service::{self, CheckResult, UpdateSession, UpdateView},
    transaction,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[derive(Default)]
pub struct UpdaterState {
    inner: Mutex<Option<UpdateSession>>,
    active: Mutex<Option<(String, Arc<AtomicBool>)>>,
}
struct Operation {
    app: AppHandle,
    cancel: Arc<AtomicBool>,
}
impl Operation {
    fn begin(app: &AppHandle, owner: &str) -> Result<Self, String> {
        let state = app.state::<UpdaterState>();
        let mut active = lock(&state.active)?;
        if active.is_some() {
            return Err("updater is busy".into());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *active = Some((owner.to_owned(), cancel.clone()));
        Ok(Self {
            app: app.clone(),
            cancel,
        })
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        if let Ok(mut active) = self.app.state::<UpdaterState>().active.lock() {
            *active = None;
        }
    }
}
fn install_root() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    exe.parent()
        .ok_or("application directory unavailable")?
        .canonicalize()
        .map_err(|e| e.to_string())
}
fn tool_only(window: &WebviewWindow) -> Result<(), String> {
    crate::standalone_windows::context(window, Some(crate::standalone_windows::Kind::Updater))?;
    Ok(())
}

pub fn closed(app: &AppHandle) {
    let state = app.state::<UpdaterState>();
    if let Ok(active) = state.active.lock() {
        if let Some((owner, cancel)) = active.as_ref() {
            if owner == "tool-updater" {
                cancel.store(true, Ordering::Release);
            }
        }
    }
    if let Ok(mut session) = state.inner.lock() {
        *session = None;
    };
}

#[tauri::command]
pub async fn updater_check(
    window: WebviewWindow,
    program_only: bool,
) -> Result<UpdateView, String> {
    if program_only {
        if window.label() != "main" {
            return Err("program check restricted to main window".into());
        }
    } else {
        tool_only(&window)?;
    }
    let app = window.app_handle().clone();
    let operation = Operation::begin(&app, window.label())?;
    worker(move || {
        let state = app.state::<UpdaterState>();
        if !program_only {
            *lock(&state.inner)? = None;
        }
        let root = install_root()?;
        transaction::recover(&root)?;
        match service::check(&root, &mut UpdateTransport, program_only, &operation.cancel)? {
            CheckResult::Disabled(view) | CheckResult::Offline(view) => Ok(view),
            CheckResult::Ready(session) => {
                let view = session.view();
                if !program_only {
                    let mut inner = lock(&state.inner)?;
                    if operation.cancel.load(Ordering::Acquire) {
                        return Err("update cancelled".into());
                    }
                    *inner = Some(*session);
                }
                Ok(view)
            }
        }
    })
    .await
}
#[tauri::command]
pub fn updater_toggle(
    window: WebviewWindow,
    id: String,
    checked: bool,
) -> Result<UpdateView, String> {
    tool_only(&window)?;
    let state = window.state::<UpdaterState>();
    if lock(&state.active)?.is_some() {
        return Err("updater is busy".into());
    }
    let mut session = lock(&state.inner)?;
    session
        .as_mut()
        .ok_or("check updates first")?
        .toggle(&id, checked)
}
#[tauri::command]
pub fn updater_cancel(window: WebviewWindow) -> Result<(), String> {
    tool_only(&window)?;
    let state = window.state::<UpdaterState>();
    if let Some((owner, cancel)) = lock(&state.active)?.as_ref() {
        if owner == window.label() {
            cancel.store(true, Ordering::Release);
        }
    }
    Ok(())
}
#[tauri::command]
pub async fn updater_apply(window: WebviewWindow) -> Result<String, String> {
    tool_only(&window)?;
    let app = window.app_handle().clone();
    let operation = Operation::begin(&app, window.label())?;
    let handle = app.clone();
    let (stage, child, operation) = worker(move || {
        let state = handle.state::<UpdaterState>();
        let session = lock(&state.inner)?.take().ok_or("check updates first")?;
        let candidate = session.prepare(
            &mut UpdateTransport,
            &operation.cancel,
            |path, done, total| {
                let _ = handle.emit_to(
                    "tool-updater",
                    "ro-update-progress",
                    serde_json::json!({"path":path,"done":done,"total":total}),
                );
            },
            validate_candidate,
        )?;
        if operation.cancel.load(Ordering::Acquire) {
            transaction::abandon(&candidate.stage);
            return Err("update cancelled".into());
        }
        let child = match spawn_helper(&candidate.stage) {
            Ok(child) => child,
            Err(e) => {
                transaction::abandon(&candidate.stage);
                return Err(e);
            }
        };
        Ok((candidate.stage, child, operation))
    })
    .await?;
    let result = crate::updater_shutdown::request_verified_shutdown(&app, child).await;
    if result.is_err() {
        transaction::abandon(&stage);
    }
    drop(operation);
    result
}
fn check_data(candidate: &Path) -> Result<(), String> {
    // This compatibility table is still embedded in Host. A data-only
    // update must not silently install different bytes; a new verified
    // executable runs this same check against its own embedded table.
    let prefixes = ro_core::core::io::bounded_file::read_regular_bounded(
        &candidate.join("data/ruleset/json/damage_job_prefixes.json"),
        1024 * 1024,
    )?;
    if prefixes != include_bytes!("../../../data/json/damage_job_prefixes.json") {
        return Err("damage job prefix rules require a compatible application update".into());
    }
    let data = ro_host_core::startup::LoadedData::load_portable(
        &candidate.join("data"),
        candidate.join("validation-overlay.json"),
    )?;
    if data.persistence_catalogs.is_none() || data.legacy_error.is_some() {
        return Err(data
            .legacy_error
            .unwrap_or("candidate data is incomplete".into()));
    }
    Ok(())
}
fn validate_candidate(candidate: &Path, plan: &transaction::Plan) -> Result<(), String> {
    if plan
        .entries
        .iter()
        .any(|r| r.path == APP_EXE && r.after.is_some())
    {
        platform::validate_program(candidate)
    } else {
        check_data(candidate)
    }
}
fn spawn_helper(stage: &Path) -> Result<std::process::Child, String> {
    platform::spawn_helper(stage)
}

pub fn early_mode() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next()?;
    if flag == "--validate-update-data" {
        let result = install_root().and_then(|root| check_data(&root));
        return Some(if result.is_ok() { 0 } else { 1 });
    }
    if flag == "--updater-worker" {
        let result = args
            .next()
            .and_then(|p| p.to_str()?.parse::<u32>().ok())
            .ok_or("invalid parent process ID".into())
            .and_then(platform::run_helper);
        if let Err(error) = result {
            platform::report_error(&error);
            return Some(1);
        }
        return Some(0);
    }
    None
}

#[cfg(windows)]
mod platform {
    use super::*;
    use ro_host_core::updater_shutdown::{read_decision, send_ready, ShutdownDecision};
    use std::{
        fs,
        os::windows::process::CommandExt,
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, CREATE_NO_WINDOW,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        },
    };
    struct Process(HANDLE);
    impl Drop for Process {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    impl Process {
        fn open(pid: u32, expected: &Path) -> Result<Self, String> {
            let handle = unsafe {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                    0,
                    pid,
                )
            };
            if handle.is_null() {
                return Err("cannot acquire update parent process".into());
            }
            let process = Self(handle);
            let mut buffer = vec![0u16; 32768];
            let mut size = buffer.len() as u32;
            if unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size) } == 0
            {
                return Err("cannot identify update parent process".into());
            }
            let actual = PathBuf::from(String::from_utf16_lossy(&buffer[..size as usize]))
                .canonicalize()
                .map_err(|e| e.to_string())?;
            if actual != expected.canonicalize().map_err(|e| e.to_string())? {
                return Err("unexpected update parent executable".into());
            }
            Ok(process)
        }
        fn wait(&self) -> Result<(), String> {
            if unsafe { WaitForSingleObject(self.0, 120_000) } != WAIT_OBJECT_0 {
                return Err("main process did not exit; update cancelled".into());
            }
            Ok(())
        }
    }
    pub fn validate_program(candidate: &Path) -> Result<(), String> {
        let mut child = Command::new(candidate.join(APP_EXE))
            .arg("--validate-update-data")
            .current_dir(candidate)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        let until = Instant::now() + Duration::from_secs(90);
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                return if status.success() {
                    Ok(())
                } else {
                    Err("candidate executable could not load the candidate ruleset".into())
                };
            }
            if Instant::now() >= until {
                let _ = child.kill();
                let _ = child.wait();
                return Err("candidate validation timed out".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    pub fn spawn_helper(stage: &Path) -> Result<Child, String> {
        let current = std::env::current_exe().map_err(|e| e.to_string())?;
        let helper = stage.join("update-helper.exe");
        fs::copy(&current, &helper).map_err(|e| e.to_string())?;
        // The helper is an exact copy of the currently running, trusted app.
        if transaction::Fingerprint::capture(&current)?
            != transaction::Fingerprint::capture(&helper)?
        {
            return Err("helper copy verification failed".into());
        }
        Command::new(&helper)
            .arg("--updater-worker")
            .arg(std::process::id().to_string())
            .current_dir(stage)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())
    }
    fn launch(root: &Path) -> Result<(), String> {
        Command::new(root.join(APP_EXE))
            .current_dir(root)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    pub fn run_helper(pid: u32) -> Result<(), String> {
        let stage = install_root()?;
        let work = stage.parent().ok_or("missing update work directory")?;
        if work.file_name().and_then(|p| p.to_str()) != Some(".ro-update") {
            return Err("invalid update helper location".into());
        }
        let root = work.parent().ok_or("missing installation directory")?;
        let plan = transaction::read_plan(&stage)?;
        if transaction::stage_dir(root, &plan.stage_id)? != stage {
            return Err("invalid stage".into());
        }
        let process = Process::open(pid, &root.join(APP_EXE))?;
        transaction::verify_plan(root, &stage, &plan)?;
        send_ready(&mut std::io::stdout().lock()).map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(read_decision(&mut std::io::stdin().lock()));
        });
        if !matches!(
            rx.recv_timeout(Duration::from_secs(125)),
            Ok(Ok(ShutdownDecision::Approved))
        ) {
            transaction::abandon(&stage);
            return Ok(());
        }
        if let Err(e) = process.wait() {
            transaction::abandon(&stage);
            return Err(e);
        }
        // Only after the exact parent exits may disk publication occur.
        match transaction::apply_and_launch(root, &stage, &plan, || launch(root)) {
            Ok(()) => Ok(()),
            Err(error) => {
                // Recover first; never launch a partially restored installation.
                transaction::recover(root)?;
                launch(root)?;
                Err(error)
            }
        }
    }
    pub fn report_error(error: &str) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let title = crate::native_http::wide("ROItemSearchApp Updater");
        let text = crate::native_http::wide(error);
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}
#[cfg(not(windows))]
mod platform {
    use super::*;
    pub fn validate_program(_: &Path) -> Result<(), String> {
        Err("Windows updater required".into())
    }
    pub fn spawn_helper(_: &Path) -> Result<std::process::Child, String> {
        Err("Windows updater required".into())
    }
    pub fn run_helper(_: u32) -> Result<(), String> {
        Err("Windows updater required".into())
    }
    pub fn report_error(error: &str) {
        eprintln!("{error}");
    }
}

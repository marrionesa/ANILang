mod projects;
use anilang_desktop::{ServerConfig, ServerController, ServerStatus};
use std::sync::Mutex;
use std::time::Instant;
use tauri::Manager;

struct AppState(Mutex<ServerController>);

#[derive(serde::Serialize)]
struct RuntimeState {
    status: &'static str,
    address: String,
    document_root: String,
    message: String,
    uptime_seconds: Option<u64>,
}

#[derive(serde::Serialize)]
struct BinaryInfo {
    path: String,
    version: String,
    source: String,
}

#[derive(serde::Serialize)]
struct ExampleResult {
    output: String,
    exit_code: Option<i32>,
    duration_ms: u128,
    success: bool,
}

#[tauri::command]
fn server_logs(state: tauri::State<'_, AppState>, clear: bool) -> Vec<anilang_desktop::LogEntry> {
    state.0.lock().expect("desktop state lock").logs(clear)
}

#[tauri::command]
fn runtime_state(state: tauri::State<'_, AppState>) -> RuntimeState {
    let mut controller = state.0.lock().expect("desktop state lock");
    let running = controller.status() == ServerStatus::Running;
    RuntimeState {
        status: if running { "running" } else { "stopped" },
        address: controller.config().address(),
        document_root: controller.document_root().display().to_string(),
        message: if running {
            "Server is running."
        } else {
            "Ready to start the server."
        }
        .into(),
        uptime_seconds: controller.uptime_seconds(),
    }
}

#[tauri::command]
fn start_server(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state
        .0
        .lock()
        .map_err(|_| "state lock poisoned".into())
        .and_then(|mut c| c.start().map_err(|e| format!("{e:?}")))
}

#[tauri::command]
fn stop_server(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state
        .0
        .lock()
        .map_err(|_| "state lock poisoned".into())
        .and_then(|mut c| c.stop().map_err(|e| format!("{e:?}")))
}

#[tauri::command]
fn restart_server(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state
        .0
        .lock()
        .map_err(|_| "state lock poisoned".into())
        .and_then(|mut c| c.restart().map_err(|e| format!("{e:?}")))
}

#[tauri::command]
fn set_document_root(path: String, state: tauri::State<'_, AppState>) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("document root cannot be empty".into());
    }
    state
        .0
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?
        .set_document_root(std::path::PathBuf::from(path))
        .map_err(|error| format!("{error:?}"))
}

#[tauri::command]
fn set_port(port: u16, state: tauri::State<'_, AppState>) -> Result<(), String> {
    state
        .0
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?
        .set_port(port)
        .map_err(|error| format!("{error:?}"))
}

#[tauri::command]
fn detect_anilang() -> Result<BinaryInfo, String> {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let local_name = if cfg!(target_os = "windows") {
        "anilang.exe"
    } else {
        "anilang"
    };
    let candidates = [
        std::path::PathBuf::from(local_name),
        manifest.join("../../../target/release").join(local_name),
        manifest.join("../../../target/debug").join(local_name),
    ];
    for candidate in candidates {
        let mut command = if candidate.components().count() == 1 {
            std::process::Command::new(local_name)
        } else {
            std::process::Command::new(&candidate)
        };
        if let Ok(output) = command.arg("--version").output() {
            if output.status.success() {
                let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                let source = if candidate.components().count() == 1 {
                    "PATH"
                } else {
                    "local build"
                };
                return Ok(BinaryInfo {
                    path: candidate.display().to_string(),
                    version,
                    source: source.into(),
                });
            }
        }
    }
    Err(
        "No se encontró un binario ANILang ejecutable. Instálalo por APT o compílalo localmente."
            .into(),
    )
}

#[tauri::command]
async fn select_folder() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Seleccionar carpeta de proyectos")
            .pick_folder()
            .map(|path| path.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
fn list_examples() -> Result<Vec<String>, String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples = std::fs::read_dir(root)
        .map_err(|error| error.to_string())?
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "php"))
        .filter_map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .collect::<Vec<_>>();
    examples.sort();
    Ok(examples)
}

#[tauri::command]
fn read_example(name: String) -> Result<String, String> {
    if !name.ends_with(".php") || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid example name".into());
    }
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(&name);
    std::fs::read_to_string(example).map_err(|error| error.to_string())
}

#[tauri::command]
fn open_example(name: String) -> Result<(), String> {
    if !name.ends_with(".php") || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid example name".into());
    }
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(&name);
    if !example.is_file() {
        return Err("example not found".into());
    }
    let folder = example
        .parent()
        .ok_or_else(|| "example directory not found".to_string())?;
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("explorer");
        command.arg(folder);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(folder);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(folder);
        command
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn run_example(name: String, check_only: bool) -> Result<ExampleResult, String> {
    if !name.ends_with(".php") || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid example name".into());
    }
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(&name);
    if !example.is_file() {
        return Err("example not found".into());
    }
    let command = if check_only { "check" } else { "run" };
    let started = Instant::now();
    let output = std::process::Command::new("anilang")
        .arg(command)
        .arg(&example)
        .output()
        .map_err(|error| error.to_string())?;
    let mut result = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.stderr.is_empty() {
        result.push_str(&String::from_utf8_lossy(&output.stderr));
    }
    Ok(ExampleResult {
        output: result,
        exit_code: output.status.code(),
        duration_ms: started.elapsed().as_millis(),
        success: output.status.success(),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let controller = ServerController::new(ServerConfig::default()).expect("default server config");
    tauri::Builder::default()
        .manage(AppState(Mutex::new(controller)))
        .setup(|app| {
            let show = tauri::menu::MenuItemBuilder::with_id("show", "Show ANILang").build(app)?;
            let start =
                tauri::menu::MenuItemBuilder::with_id("start", "Start server").build(app)?;
            let stop = tauri::menu::MenuItemBuilder::with_id("stop", "Stop server").build(app)?;
            let restart =
                tauri::menu::MenuItemBuilder::with_id("restart", "Restart server").build(app)?;
            let quit = tauri::menu::MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let menu = tauri::menu::MenuBuilder::new(app)
                .items(&[&show, &start, &stop, &restart, &quit])
                .build()?;
            tauri::tray::TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("ANILang Desktop")
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "start" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            if let Ok(mut controller) = state.0.lock() {
                                let _ = controller.start();
                            }
                        }
                    }
                    "stop" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            if let Ok(mut controller) = state.0.lock() {
                                let _ = controller.stop();
                            }
                        }
                    }
                    "restart" => {
                        if let Some(state) = app.try_state::<AppState>() {
                            if let Ok(mut controller) = state.0.lock() {
                                let _ = controller.restart();
                            }
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            projects::inspect_project,
            projects::explore_project,
            projects::create_project,
            runtime_state,
            server_logs,
            start_server,
            stop_server,
            restart_server,
            set_document_root,
            set_port,
            detect_anilang,
            select_folder,
            list_examples,
            read_example,
            open_example,
            run_example
        ])
        .run(tauri::generate_context!())
        .expect("error while running ANILang Desktop");
}

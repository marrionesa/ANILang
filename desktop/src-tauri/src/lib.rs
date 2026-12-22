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
    compatible: bool,
    compatibility_message: String,
}

#[derive(Debug, serde::Serialize)]
struct ExampleResult {
    output: String,
    exit_code: Option<i32>,
    duration_ms: u128,
    success: bool,
}

const ALLOWED_CLI_OPERATIONS: [&str; 4] = ["run", "check", "compile", "test"];

fn cli_compatibility(version: &str) -> (bool, String) {
    let normalized = version.to_ascii_lowercase();
    let has_identity = normalized.contains("anilang");
    let has_semver = normalized.split_whitespace().any(|token| {
        let token = token.trim_matches(|character: char| !character.is_ascii_digit() && character != '.');
        let mut parts = token.split('.');
        parts.next().is_some_and(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
            && parts.next().is_some_and(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
            && parts.next().is_some_and(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    });
    if has_identity && has_semver {
        (true, "CLI compatible".into())
    } else if !has_identity {
        (false, "El binario no identifica ANILang en --version".into())
    } else {
        (false, "El binario no devuelve una versión semántica válida".into())
    }
}

#[tauri::command]
fn server_logs(state: tauri::State<'_, AppState>, clear: bool) -> Vec<anilang_desktop::LogEntry> {
    state.0.lock().expect("desktop state lock").logs(clear)
}

#[tauri::command]
fn runtime_state(state: tauri::State<'_, AppState>) -> RuntimeState {
    let mut controller = state.0.lock().expect("desktop state lock");
    let status = match controller.status() {
        ServerStatus::Stopped => "stopped",
        ServerStatus::Running => "running",
    };
    RuntimeState {
        status,
        address: controller.config().address(),
        document_root: controller.document_root().display().to_string(),
        message: match status {
            "running" => "Server is running.",
            _ => "Ready to start the server.",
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
fn open_server_url(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let address = state
        .0
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?
        .config()
        .address();
    let url = format!("http://{address}");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "start", "", &url]);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(&url);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(&url);
        command
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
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
fn set_executable(path: String, state: tauri::State<'_, AppState>) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("executable cannot be empty".into());
    }
    state
        .0
        .lock()
        .map_err(|_| "state lock poisoned".to_string())?
        .set_executable(std::path::PathBuf::from(path))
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
                let (compatible, compatibility_message) = cli_compatibility(&version);
                return Ok(BinaryInfo {
                    path: candidate.display().to_string(),
                    version,
                    source: source.into(),
                    compatible,
                    compatibility_message,
                });
            }
        }
    }
    Err(
        "No se encontró un binario ANILang ejecutable. Instálalo por APT o compílalo localmente."
            .into(),
    )
}

fn anilang_command() -> Result<std::path::PathBuf, String> {
    let binary = detect_anilang()?;
    if binary.source == "PATH" {
        Ok(std::path::PathBuf::from("anilang"))
    } else {
        Ok(std::path::PathBuf::from(binary.path))
    }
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
        .join(name);
    std::fs::read_to_string(example).map_err(|error| error.to_string())
}

#[tauri::command]
fn open_example(name: String) -> Result<(), String> {
    if !name.ends_with(".php") || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid example name".into());
    }
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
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
    let command = if check_only { "check" } else { "run" };
    run_native_example(command, &name)
}

#[tauri::command]
fn run_cli_operation(operation: String, name: String) -> Result<ExampleResult, String> {
    if !ALLOWED_CLI_OPERATIONS.contains(&operation.as_str()) {
        return Err("unsupported ANILang CLI operation".into());
    }
    run_native_example(&operation, &name)
}

fn run_native_example(operation: &str, name: &str) -> Result<ExampleResult, String> {
    if !name.ends_with(".php") || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("invalid example name".into());
    }
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    if !example.is_file() {
        return Err("example not found".into());
    }
    let executable = anilang_command()?;
    let started = Instant::now();
    let output = std::process::Command::new(&executable)
        .arg(operation)
        .arg(&example)
        .output()
        .map_err(|error| native_command_error(&executable, &error))?;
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

fn native_command_error(path: &std::path::Path, error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => {
            format!("No se encontró el binario ANILang: {}", path.display())
        }
        std::io::ErrorKind::PermissionDenied => format!(
            "El binario ANILang no tiene permisos de ejecución: {}",
            path.display()
        ),
        _ => format!("No se pudo ejecutar ANILang ({}): {error}", path.display()),
    }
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
            projects::check_project,
            projects::run_project,
            projects::create_project,
            runtime_state,
            server_logs,
            start_server,
            stop_server,
            open_server_url,
            restart_server,
            set_document_root,
            set_port,
            set_executable,
            detect_anilang,
            select_folder,
            list_examples,
            read_example,
            open_example,
            run_example,
            run_cli_operation
        ])
        .run(tauri::generate_context!())
        .expect("error while running ANILang Desktop");
}

#[cfg(test)]
mod tests {
    use super::{cli_compatibility, native_command_error, run_cli_operation, run_native_example};
    use std::{io::{Error, ErrorKind}, path::Path};

    #[test]
    fn native_example_rejects_path_traversal() {
        let error =
            run_native_example("check", "../secrets.php").expect_err("path traversal must fail");
        assert_eq!(error, "invalid example name");
    }

    #[test]
    fn native_example_rejects_non_php_names() {
        let error = run_native_example("run", "hello.txt").expect_err("non-PHP example must fail");
        assert_eq!(error, "invalid example name");
    }

    #[test]
    fn native_example_reports_missing_examples() {
        let error = run_native_example("check", "does-not-exist.php")
            .expect_err("missing example must fail");
        assert_eq!(error, "example not found");
    }

    #[test]
    fn cli_operation_rejects_unknown_commands_before_resolving_examples() {
        let error = run_cli_operation("shell".into(), "hello.php".into())
            .expect_err("arbitrary CLI operations must be rejected");
        assert_eq!(error, "unsupported ANILang CLI operation");
    }

    #[test]
    fn cli_operation_rejects_option_injection_as_an_example_name() {
        let error = run_cli_operation("run".into(), "--help.php".into())
            .expect_err("option-like names must not reach the native CLI");
        assert_eq!(error, "example not found");
    }

    #[test]
    fn native_command_errors_explain_missing_binary() {
        let error = native_command_error(
            Path::new("/tmp/anilang-missing"),
            &Error::new(ErrorKind::NotFound, "missing"),
        );
        assert_eq!(error, "No se encontró el binario ANILang: /tmp/anilang-missing");
    }

    #[test]
    fn native_command_errors_explain_missing_execute_permission() {
        let error = native_command_error(
            Path::new("/tmp/anilang-noexec"),
            &Error::new(ErrorKind::PermissionDenied, "denied"),
        );
        assert_eq!(
            error,
            "El binario ANILang no tiene permisos de ejecución: /tmp/anilang-noexec"
        );
    }

    #[test]
    fn cli_version_is_compatible_when_identity_and_semver_are_present() {
        let result = cli_compatibility("Anilang 0.1.0");
        assert_eq!(result, (true, "CLI compatible".into()));
    }

    #[test]
    fn cli_version_rejects_another_program() {
        let (compatible, message) = cli_compatibility("PHP 8.4.0");
        assert!(!compatible);
        assert!(message.contains("no identifica ANILang"));
    }

    #[test]
    fn cli_version_rejects_missing_semver() {
        let (compatible, message) = cli_compatibility("Anilang development build");
        assert!(!compatible);
        assert!(message.contains("versión semántica"));
    }

    #[test]
    fn real_cli_executes_a_checked_and_run_example_when_available() {
        if super::detect_anilang().is_err() {
            eprintln!("Skipping real CLI integration test: anilang is not installed");
            return;
        }

        let checked = run_native_example("check", "hello.php")
            .expect("the detected native CLI must execute check");
        assert!(checked.success, "check failed: {}", checked.output);

        let executed = run_native_example("run", "hello.php")
            .expect("the detected native CLI must execute run");
        assert!(executed.success, "run failed: {}", executed.output);
    }
}

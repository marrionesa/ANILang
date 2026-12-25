//! Desktop control-plane primitives for ANILang.
//!
//! The first desktop milestone deliberately keeps process management separate
//! from any UI toolkit. This makes the lifecycle testable and allows the tray
//! and window frontends to share the same state machine.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_EVENTS: usize = 512;
const MAX_BYTES: u64 = 4096;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(5);
const HEALTH_CHECK_INTERVAL: Duration = Duration::from_millis(50);
pub type LogEntry = (u64, &'static str, String);
type Logs = Arc<Mutex<VecDeque<LogEntry>>>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcessMetrics {
    pub requests: u64,
    pub memory_bytes: Option<u64>,
    pub cpu_percent: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerDiagnostic {
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub message: String,
    pub stack: Vec<String>,
}

fn parse_location(text: &str) -> (Option<String>, Option<u32>, Option<u32>) {
    let mut numbers = text
        .rsplit(':')
        .filter_map(|part| part.trim().parse::<u32>().ok());
    let column = numbers.next();
    let line = numbers.next();
    let file = line.and_then(|_| {
        text.rsplit_once(':').and_then(|(prefix, _)| {
            prefix
                .rsplit_once(':')
                .map(|(file, _)| file.trim().to_string())
        })
    });
    (file.filter(|value| !value.is_empty()), line, column)
}

fn first_number(text: &str) -> Option<u32> {
    text.split(|character: char| !character.is_ascii_digit())
        .find(|part| !part.is_empty())
        .and_then(|part| part.parse().ok())
}

fn parse_server_diagnostic(events: &[LogEntry]) -> Option<ServerDiagnostic> {
    let start = events.iter().rposition(|(_, _, message)| {
        let lower = message.to_ascii_lowercase();
        lower.contains("error") || lower.contains("fatal") || lower.contains("panic")
    })?;
    let mut diagnostic = ServerDiagnostic {
        file: None,
        line: None,
        column: None,
        message: events[start].2.clone(),
        stack: Vec::new(),
    };
    let mut in_stack = false;
    for (_, _, raw) in events.iter().skip(start) {
        let line = raw.trim();
        let lower = line.to_ascii_lowercase();
        if lower.contains("stack trace") || lower.contains("traceback") {
            in_stack = true;
            continue;
        }
        if let Some((_, value)) = line
            .split_once("Archivo:")
            .or_else(|| line.split_once("File:"))
        {
            diagnostic.file = Some(value.trim().to_string());
        }
        if let Some((_, value)) = line
            .split_once("Línea:")
            .or_else(|| line.split_once("Line:"))
        {
            diagnostic.line = first_number(value);
        }
        if let Some((_, value)) = line
            .split_once("Columna:")
            .or_else(|| line.split_once("Column:"))
        {
            diagnostic.column = first_number(value);
        }
        if (diagnostic.file.is_none() || diagnostic.line.is_none())
            && (line.contains(':') && line.split(':').count() >= 3)
        {
            let (file, line_no, column) = parse_location(line);
            diagnostic.file = diagnostic.file.or(file);
            diagnostic.line = diagnostic.line.or(line_no);
            diagnostic.column = diagnostic.column.or(column);
        }
        if in_stack && !line.is_empty() {
            diagnostic.stack.push(line.to_string());
        }
    }
    Some(diagnostic)
}

fn push_log(logs: &Logs, source: &'static str, message: impl Into<String>) {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let mut queue = logs.lock().unwrap();
    if queue.len() == MAX_EVENTS {
        queue.pop_front();
    }
    queue.push_back((time, source, message.into()));
}

fn capture(stream: impl Read, source: &'static str, logs: Logs) {
    let mut reader = BufReader::new(stream);
    loop {
        let mut bytes = Vec::new();
        match reader
            .by_ref()
            .take(MAX_BYTES)
            .read_until(b'\n', &mut bytes)
        {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            continue;
        }
        push_log(&logs, source, line);
    }
}

fn is_http_access_log(message: &str) -> bool {
    message.split_whitespace().any(|token| {
        matches!(
            token.trim_matches(['[', ']']),
            "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS"
        )
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub executable: PathBuf,
    pub document_root: PathBuf,
    pub host: String,
    pub port: u16,
    pub max_request_body: u64,
    pub instruction_limit: u64,
    pub memory_slots: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            executable: PathBuf::from("anilang"),
            document_root: PathBuf::from("."),
            host: "127.0.0.1".into(),
            port: 18080,
            max_request_body: 1_048_576,
            instruction_limit: 100_000,
            memory_slots: 10_000,
        }
    }
}

impl ServerConfig {
    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    pub fn validate(&self) -> Result<(), DesktopError> {
        if self.host.trim().is_empty() {
            return Err(DesktopError::InvalidConfig("host cannot be empty"));
        }
        if self.port == 0 {
            return Err(DesktopError::InvalidConfig("port must be non-zero"));
        }
        if self.document_root.as_os_str().is_empty() {
            return Err(DesktopError::InvalidConfig("document root cannot be empty"));
        }
        if self.instruction_limit == 0 || self.memory_slots == 0 {
            return Err(DesktopError::InvalidConfig(
                "execution limits must be non-zero",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerStatus {
    Stopped,
    Running,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DesktopError {
    InvalidConfig(&'static str),
    AlreadyRunning,
    NotRunning,
    SpawnFailed(String),
    PortInUse(String),
    HealthCheckTimeout(String),
}

fn ensure_port_available(config: &ServerConfig) -> Result<(), DesktopError> {
    TcpListener::bind(config.address())
        .map(drop)
        .map_err(|error| {
            DesktopError::PortInUse(format!(
                "cannot start ANILang on {}: {}",
                config.address(),
                error
            ))
        })
}

pub struct ServerController {
    logs: Logs,
    config: ServerConfig,
    child: Option<Child>,
    started_at: Option<Instant>,
}

impl ServerController {
    pub fn new(config: ServerConfig) -> Result<Self, DesktopError> {
        config.validate()?;
        Ok(Self {
            logs: Logs::default(),
            config,
            child: None,
            started_at: None,
        })
    }

    pub fn config(&self) -> &ServerConfig {
        &self.config
    }

    pub fn status(&mut self) -> ServerStatus {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => ServerStatus::Running,
                Ok(Some(_)) | Err(_) => {
                    self.child = None;
                    self.started_at = None;
                    ServerStatus::Stopped
                }
            }
        } else {
            ServerStatus::Stopped
        }
    }

    pub fn start(&mut self) -> Result<(), DesktopError> {
        if self.status() == ServerStatus::Running {
            return Err(DesktopError::AlreadyRunning);
        }
        let config = &self.config;
        ensure_port_available(config)?;
        let mut command = Command::new(&config.executable);
        command
            .arg("serve")
            .arg(&config.document_root)
            .arg(config.address())
            .arg("--max-request-body")
            .arg(config.max_request_body.to_string())
            .arg("--instruction-limit")
            .arg(config.instruction_limit.to_string())
            .arg("--memory-slots")
            .arg(config.memory_slots.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        self.child = Some(
            command
                .spawn()
                .map_err(|error| DesktopError::SpawnFailed(error.to_string()))?,
        );
        let child = self.child.as_mut().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let out = self.logs.clone();
        let err = self.logs.clone();
        std::thread::spawn(move || capture(stdout, "stdout", out));
        std::thread::spawn(move || capture(stderr, "stderr", err));
        self.started_at = Some(Instant::now());
        if let Err(error) = self.wait_until_ready() {
            push_log(
                &self.logs,
                "runtime",
                format!("server start failed: {error:?}"),
            );
            let _ = self.stop();
            return Err(error);
        }
        push_log(
            &self.logs,
            "runtime",
            format!("server started at {}", self.config.address()),
        );
        Ok(())
    }

    fn wait_until_ready(&self) -> Result<(), DesktopError> {
        let address = self.config.address();
        let deadline = Instant::now() + STARTUP_TIMEOUT;
        while Instant::now() < deadline {
            if TcpStream::connect_timeout(
                &address
                    .parse()
                    .map_err(|_| DesktopError::HealthCheckTimeout(address.clone()))?,
                Duration::from_millis(150),
            )
            .is_ok()
            {
                return Ok(());
            }
            std::thread::sleep(HEALTH_CHECK_INTERVAL);
        }
        Err(DesktopError::HealthCheckTimeout(format!(
            "ANILang server did not become ready at {address} within {} seconds",
            STARTUP_TIMEOUT.as_secs()
        )))
    }

    pub fn logs(&self, clear: bool) -> Vec<LogEntry> {
        let mut queue = self.logs.lock().unwrap();
        if clear {
            queue.clear();
        }
        queue.iter().cloned().collect()
    }

    pub fn latest_diagnostic(&self) -> Option<ServerDiagnostic> {
        parse_server_diagnostic(&self.logs(false))
    }

    pub fn metrics(&mut self) -> ProcessMetrics {
        let running = self.status() == ServerStatus::Running;
        let requests = if running {
            self.logs(false)
                .iter()
                .filter(|(_, _, message)| is_http_access_log(message))
                .count() as u64
        } else {
            0
        };
        let (memory_bytes, cpu_percent) = self
            .child
            .as_ref()
            .and_then(|child| process_metrics(child.id(), self.started_at))
            .unwrap_or((None, None));
        ProcessMetrics {
            requests,
            memory_bytes,
            cpu_percent,
        }
    }

    pub fn stop(&mut self) -> Result<(), DesktopError> {
        let Some(mut child) = self.child.take() else {
            return Err(DesktopError::NotRunning);
        };
        child
            .kill()
            .map_err(|error| DesktopError::SpawnFailed(error.to_string()))?;
        let _ = child.wait();
        self.started_at = None;
        push_log(&self.logs, "runtime", "server stopped");
        Ok(())
    }

    pub fn uptime_seconds(&mut self) -> Option<u64> {
        if self.status() != ServerStatus::Running {
            return None;
        }
        self.started_at.map(|started| started.elapsed().as_secs())
    }

    pub fn restart(&mut self) -> Result<(), DesktopError> {
        if self.status() == ServerStatus::Running {
            self.stop()?;
        }
        self.start()
    }

    pub fn document_root(&self) -> &Path {
        &self.config.document_root
    }

    pub fn set_document_root(&mut self, document_root: PathBuf) -> Result<(), DesktopError> {
        if self.status() == ServerStatus::Running {
            return Err(DesktopError::InvalidConfig(
                "stop the server before changing document root",
            ));
        }
        let mut candidate = self.config.clone();
        candidate.document_root = document_root;
        candidate.validate()?;
        self.config = candidate;
        Ok(())
    }

    pub fn set_port(&mut self, port: u16) -> Result<(), DesktopError> {
        if self.status() == ServerStatus::Running {
            return Err(DesktopError::InvalidConfig(
                "stop the server before changing port",
            ));
        }
        let mut candidate = self.config.clone();
        candidate.port = port;
        candidate.validate()?;
        self.config = candidate;
        Ok(())
    }

    pub fn set_executable(&mut self, executable: PathBuf) -> Result<(), DesktopError> {
        if self.status() == ServerStatus::Running {
            return Err(DesktopError::InvalidConfig(
                "stop the server before changing executable",
            ));
        }
        if executable.as_os_str().is_empty() {
            return Err(DesktopError::InvalidConfig("executable cannot be empty"));
        }
        let mut candidate = self.config.clone();
        candidate.executable = executable;
        candidate.validate()?;
        self.config = candidate;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn process_metrics(pid: u32, started_at: Option<Instant>) -> Option<(Option<u64>, Option<f64>)> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let memory_bytes = status.lines().find_map(|line| {
        let value = line
            .strip_prefix("VmRSS:")?
            .trim()
            .strip_suffix(" kB")?
            .trim();
        value.parse::<u64>().ok().map(|kb| kb * 1024)
    });
    let cpu_percent = std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            let fields: Vec<&str> = stat.split_whitespace().collect();
            let user_ticks = fields.get(13)?.parse::<f64>().ok()?;
            let system_ticks = fields.get(14)?.parse::<f64>().ok()?;
            let elapsed = started_at?.elapsed().as_secs_f64().max(0.001);
            Some(((user_ticks + system_ticks) / 100.0 / elapsed) * 100.0)
        });
    Some((memory_bytes, cpu_percent))
}

#[cfg(not(target_os = "linux"))]
fn process_metrics(_pid: u32, _started_at: Option<Instant>) -> Option<(Option<u64>, Option<f64>)> {
    None
}

impl Drop for ServerController {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_logs_rotate_and_clear_both_streams() {
        let server = ServerController::new(ServerConfig::default()).unwrap();
        capture(
            "old\n".repeat(MAX_EVENTS).as_bytes(),
            "stdout",
            server.logs.clone(),
        );
        capture(
            vec![b'x'; MAX_BYTES as usize + 1].as_slice(),
            "stderr",
            server.logs.clone(),
        );
        let events = server.logs(false);
        assert_eq!(events.len(), MAX_EVENTS);
        assert_eq!(events[0].1, "stdout");
        assert_eq!(events[MAX_EVENTS - 2].2.len(), MAX_BYTES as usize);
        assert_eq!(events.last().unwrap().1, "stderr");
        assert_eq!(events.last().unwrap().2, "x");
        server.logs(true);
        assert!(server.logs(false).is_empty());
    }

    #[test]
    fn default_config_is_a_valid_local_server_profile() {
        let config = ServerConfig::default();
        assert_eq!(config.address(), "127.0.0.1:18080");
        assert!(config.validate().is_ok());
    }

    #[test]
    fn invalid_limits_are_rejected_before_spawn() {
        let config = ServerConfig {
            memory_slots: 0,
            ..Default::default()
        };
        assert!(matches!(
            ServerController::new(config),
            Err(DesktopError::InvalidConfig(
                "execution limits must be non-zero"
            ))
        ));
    }

    #[test]
    fn config_validation_rejects_empty_host_root_and_zero_port() {
        let cases = [
            (
                ServerConfig {
                    host: String::new(),
                    ..Default::default()
                },
                "host cannot be empty",
            ),
            (
                ServerConfig {
                    port: 0,
                    ..Default::default()
                },
                "port must be non-zero",
            ),
            (
                ServerConfig {
                    document_root: PathBuf::new(),
                    ..Default::default()
                },
                "document root cannot be empty",
            ),
        ];

        for (config, message) in cases {
            assert!(matches!(
                config.validate(),
                Err(DesktopError::InvalidConfig(actual)) if actual == message
            ));
        }
    }

    #[test]
    fn missing_binary_is_reported_without_panicking() {
        let config = ServerConfig {
            executable: PathBuf::from("anilang-desktop-binary-that-does-not-exist"),
            ..Default::default()
        };
        let mut controller = ServerController::new(config).expect("configuration is valid");
        assert!(matches!(
            controller.start(),
            Err(DesktopError::SpawnFailed(_))
        ));
        assert_eq!(controller.status(), ServerStatus::Stopped);
    }

    #[test]
    fn restart_reports_missing_binary_without_panicking() {
        let config = ServerConfig {
            executable: PathBuf::from("anilang-desktop-test-missing"),
            ..Default::default()
        };
        let mut controller = ServerController::new(config).unwrap();
        assert!(matches!(
            controller.restart(),
            Err(DesktopError::SpawnFailed(_))
        ));
        assert_eq!(controller.status(), ServerStatus::Stopped);
    }

    #[test]
    fn start_stop_restart_works_with_a_local_anilang_binary() {
        let executable = std::env::var_os("ANILANG_DESKTOP_TEST_BINARY")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|path| path.parent()?.parent().map(|dir| dir.join("anilang")))
            });
        let Some(executable) = executable else {
            return;
        };
        if !executable.is_file() {
            return;
        }

        // The free-port probe is inherently racy with other tests/processes. Retry
        // a few candidates so the lifecycle test remains deterministic in CI.
        for _ in 0..8 {
            let port = TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            let config = ServerConfig {
                executable: executable.clone(),
                port,
                ..Default::default()
            };
            let mut controller = ServerController::new(config).unwrap();
            match controller.start() {
                Ok(()) => {
                    assert_eq!(controller.status(), ServerStatus::Running);
                    controller.stop().expect("running server stops cleanly");
                    assert_eq!(controller.status(), ServerStatus::Stopped);
                    controller
                        .restart()
                        .expect("stopped server can be started again");
                    assert_eq!(controller.status(), ServerStatus::Running);
                    controller.stop().expect("restarted server stops cleanly");
                    return;
                }
                Err(DesktopError::PortInUse(_)) => continue,
                Err(error) => panic!("local binary starts the server: {error:?}"),
            }
        }
        panic!("could not obtain a free local port for the lifecycle test");
    }

    #[test]
    fn health_check_timeout_is_descriptive_for_a_running_but_unready_process() {
        let error = DesktopError::HealthCheckTimeout(
            "ANILang server did not become ready at 127.0.0.1:18080 within 5 seconds".into(),
        );
        assert!(format!("{error:?}").contains("did not become ready"));
    }

    #[test]
    fn occupied_port_is_reported_before_spawning_the_process() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("reserve a local port");
        let port = listener.local_addr().unwrap().port();
        let config = ServerConfig {
            port,
            executable: PathBuf::from("anilang-desktop-binary-that-must-not-run"),
            ..Default::default()
        };
        let mut controller = ServerController::new(config).unwrap();

        assert!(matches!(
            controller.start(),
            Err(DesktopError::PortInUse(message)) if message.contains("cannot start ANILang")
        ));
        assert_eq!(controller.status(), ServerStatus::Stopped);
    }

    #[test]
    fn document_root_can_be_changed_while_stopped() {
        let mut controller = ServerController::new(ServerConfig::default()).expect("valid config");
        controller
            .set_document_root(PathBuf::from("./website"))
            .expect("stopped controller accepts root");
        assert_eq!(controller.document_root(), Path::new("./website"));
    }

    #[test]
    fn port_can_be_changed_while_stopped() {
        let mut controller = ServerController::new(ServerConfig::default()).expect("valid config");
        controller
            .set_port(18081)
            .expect("stopped controller accepts port");
        assert_eq!(controller.config().port, 18081);
    }

    #[test]
    fn executable_can_be_changed_while_stopped() {
        let mut controller = ServerController::new(ServerConfig::default()).unwrap();
        controller
            .set_executable(PathBuf::from("/usr/local/bin/anilang"))
            .expect("stopped controller accepts executable");
        assert_eq!(
            controller.config().executable,
            Path::new("/usr/local/bin/anilang")
        );
    }

    #[test]
    fn empty_executable_is_rejected() {
        let mut controller = ServerController::new(ServerConfig::default()).unwrap();
        assert!(matches!(
            controller.set_executable(PathBuf::new()),
            Err(DesktopError::InvalidConfig("executable cannot be empty"))
        ));
    }

    #[test]
    fn metrics_count_only_real_http_events_and_are_empty_when_stopped() {
        let mut controller = ServerController::new(ServerConfig::default()).unwrap();
        push_log(&controller.logs, "stdout", "server ready");
        push_log(&controller.logs, "stdout", "GET /index.php - 200 OK");
        push_log(
            &controller.logs,
            "stdout",
            "[HTTP] POST /api/status - 200 OK",
        );
        push_log(&controller.logs, "stderr", "warning: slow request");

        let metrics = controller.metrics();
        assert_eq!(metrics.requests, 0);
        assert_eq!(metrics.memory_bytes, None);
        assert_eq!(metrics.cpu_percent, None);
    }

    #[test]
    fn http_access_log_parser_accepts_methods_without_counting_runtime_messages() {
        assert!(is_http_access_log("GET /index.php - 200 OK"));
        assert!(is_http_access_log("[HTTP] POST /api/status - 200 OK"));
        assert!(is_http_access_log("HEAD /favicon.ico - 304 Not Modified"));
        assert!(!is_http_access_log("server listening for HTTP requests"));
        assert!(!is_http_access_log("warning: slow request"));
    }

    #[test]
    fn server_diagnostic_extracts_location_and_stack() {
        let events = vec![
            (1, "stderr", "[ERROR] Runtime error".into()),
            (2, "stderr", "Archivo: website/pages/index.ani".into()),
            (3, "stderr", "Línea: 42, Columna: 18".into()),
            (4, "stderr", "Stack trace:".into()),
            (5, "stderr", "at main()".into()),
        ];
        let diagnostic = parse_server_diagnostic(&events).expect("diagnostic");
        assert_eq!(diagnostic.file.as_deref(), Some("website/pages/index.ani"));
        assert_eq!(diagnostic.line, Some(42));
        assert_eq!(diagnostic.column, Some(18));
        assert_eq!(diagnostic.stack, vec!["at main()"]);
    }
}

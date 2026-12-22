//! Desktop control-plane primitives for ANILang.
//!
//! The first desktop milestone deliberately keeps process management separate
//! from any UI toolkit. This makes the lifecycle testable and allows the tray
//! and window frontends to share the same state machine.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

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
}

pub struct ServerController {
    config: ServerConfig,
    child: Option<Child>,
    started_at: Option<Instant>,
}

impl ServerController {
    pub fn new(config: ServerConfig) -> Result<Self, DesktopError> {
        config.validate()?;
        Ok(Self {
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
        self.started_at = Some(Instant::now());
        Ok(())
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
    fn default_config_is_a_valid_local_server_profile() {
        let config = ServerConfig::default();
        assert_eq!(config.address(), "127.0.0.1:18080");
        assert!(config.validate().is_ok());
    }

    #[test]
    fn invalid_limits_are_rejected_before_spawn() {
        let mut config = ServerConfig::default();
        config.memory_slots = 0;
        assert!(matches!(
            ServerController::new(config),
            Err(DesktopError::InvalidConfig(
                "execution limits must be non-zero"
            ))
        ));
    }

    #[test]
    fn missing_binary_is_reported_without_panicking() {
        let mut config = ServerConfig::default();
        config.executable = PathBuf::from("anilang-desktop-binary-that-does-not-exist");
        let mut controller = ServerController::new(config).expect("configuration is valid");
        assert!(matches!(
            controller.start(),
            Err(DesktopError::SpawnFailed(_))
        ));
        assert_eq!(controller.status(), ServerStatus::Stopped);
    }

    #[test]
    fn restart_reports_missing_binary_without_panicking() {
        let mut config = ServerConfig::default();
        config.executable = PathBuf::from("anilang-desktop-test-missing");
        let mut controller = ServerController::new(config).unwrap();
        assert!(matches!(
            controller.restart(),
            Err(DesktopError::SpawnFailed(_))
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
}

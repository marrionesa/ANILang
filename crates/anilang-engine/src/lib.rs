use anilang_streams::Stream;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

type CacheEntry = (u64, Arc<anilang_bytecode::Unit>);

thread_local! {
    static COMPILED_CACHE: RefCell<HashMap<PathBuf, CacheEntry>> = RefCell::new(HashMap::new());
}

pub struct RequestContext {
    vm: anilang_vm::Vm,
    source_path: Option<PathBuf>,
    finished: bool,
    error: Option<String>,
    warnings: Vec<String>,
    memory_streams: HashMap<String, anilang_streams::MemoryStream>,
    file_streams: HashMap<String, anilang_streams::FileStream>,
    temp_streams: HashMap<String, anilang_streams::TempStream>,
    input_stream: anilang_streams::MemoryStream,
    filesystem_root: Option<PathBuf>,
    read_limit: Option<usize>,
    write_limit: Option<usize>,
    bytes_read: usize,
    bytes_written: usize,
    capabilities: Capabilities,
    resources: HashMap<u64, String>,
    next_resource: u64,
}

#[derive(Debug, Clone, Default)]
pub struct RuntimeConfig {
    pub instruction_limit: Option<usize>,
    pub heap_slot_limit: Option<usize>,
    pub filesystem_root: Option<PathBuf>,
    pub read_limit: Option<usize>,
    pub write_limit: Option<usize>,
    pub capabilities: Capabilities,
    pub allowed_classes: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Capabilities {
    pub filesystem_read: bool,
    pub filesystem_write: bool,
    pub network: bool,
    pub process: bool,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            filesystem_read: true,
            filesystem_write: true,
            network: false,
            process: false,
        }
    }
}

impl RequestContext {
    pub fn new() -> Self {
        Self {
            vm: anilang_vm::Vm::new(),
            source_path: None,
            finished: false,
            error: None,
            warnings: Vec::new(),
            memory_streams: HashMap::new(),
            file_streams: HashMap::new(),
            temp_streams: HashMap::new(),
            input_stream: anilang_streams::MemoryStream::new("php://input"),
            filesystem_root: None,
            read_limit: None,
            write_limit: None,
            bytes_read: 0,
            bytes_written: 0,
            capabilities: Capabilities::default(),
            resources: HashMap::new(),
            next_resource: 1,
        }
    }
    pub fn with_config(config: RuntimeConfig) -> Self {
        let mut context = Self::new();
        context.filesystem_root = config.filesystem_root.clone();
        context.read_limit = config.read_limit;
        context.write_limit = config.write_limit;
        context.capabilities = config.capabilities;
        context.vm.set_filesystem_root(config.filesystem_root);
        context.vm.set_allowed_classes(config.allowed_classes);
        context
            .vm
            .set_limits(config.instruction_limit, config.heap_slot_limit);
        context
    }
    pub fn execute_source(&mut self, source: &str) -> Result<(), String> {
        match anilang_compiler::compile(source) {
            Ok(unit) => self.execute_unit(unit),
            Err(error) => {
                self.error = Some(error.clone());
                self.finished = true;
                Err(error)
            }
        }
    }
    pub fn execute_file(&mut self, path: impl AsRef<Path>) -> Result<(), String> {
        let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
        let source = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        self.source_path = Some(path.clone());
        match anilang_compiler::compile_file(&source, path) {
            Ok(unit) => self.execute_unit(unit),
            Err(error) => {
                self.error = Some(error.clone());
                self.finished = true;
                Err(error)
            }
        }
    }
    pub fn output(&self) -> &str {
        &self.vm.output
    }
    pub fn require_network_capability(&self) -> Result<(), String> {
        self.capabilities
            .network
            .then_some(())
            .ok_or_else(|| "network capability is disabled".into())
    }
    pub fn require_process_capability(&self) -> Result<(), String> {
        self.capabilities
            .process
            .then_some(())
            .ok_or_else(|| "process capability is disabled".into())
    }
    pub fn take_output(&mut self) -> String {
        std::mem::take(&mut self.vm.output)
    }
    pub fn is_finished(&self) -> bool {
        self.finished
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn add_warning(&mut self, warning: impl Into<String>) {
        self.warnings.push(warning.into());
    }

    pub fn allocated_heap_slots(&self) -> usize {
        self.vm.heap_slots()
    }
    pub fn open_memory_stream(&mut self, uri: impl Into<String>) -> Result<(), String> {
        let uri = uri.into();
        if !uri.starts_with("php://memory/") {
            return Err("memory streams require a php://memory/ URI".into());
        }
        self.memory_streams
            .entry(uri.clone())
            .or_insert_with(|| anilang_streams::MemoryStream::new(uri));
        Ok(())
    }

    pub fn open_memory_resource(
        &mut self,
        uri: impl Into<String>,
    ) -> Result<anilang_value::Value, String> {
        let uri = uri.into();
        self.open_memory_stream(uri.clone())?;
        let handle = self.next_resource;
        self.next_resource = self.next_resource.saturating_add(1);
        self.resources.insert(handle, uri);
        Ok(anilang_value::Value::Resource(handle))
    }

    pub fn close_resource(&mut self, resource: &anilang_value::Value) -> bool {
        let anilang_value::Value::Resource(handle) = resource else {
            return false;
        };
        self.resources
            .remove(handle)
            .is_some_and(|uri| self.close_stream(&uri))
    }
    pub fn memory_stream(&self, uri: &str) -> Option<&anilang_streams::MemoryStream> {
        self.memory_streams.get(uri)
    }

    pub fn close_stream(&mut self, uri: &str) -> bool {
        self.memory_streams.remove(uri).is_some()
            || self.file_streams.remove(uri).is_some()
            || self.temp_streams.remove(uri).is_some()
    }
    pub fn write_memory_stream(&mut self, uri: &str, data: &[u8]) -> Result<usize, String> {
        self.check_write_limit(data.len())?;
        let stream = self
            .memory_streams
            .get_mut(uri)
            .ok_or_else(|| format!("memory stream not found: {uri}"))?;
        let count = stream.write(data).map_err(|error| error.to_string())?;
        self.bytes_written += count;
        Ok(count)
    }
    pub fn read_memory_stream(&mut self, uri: &str) -> Result<Vec<u8>, String> {
        let stream = self
            .memory_streams
            .get_mut(uri)
            .ok_or_else(|| format!("memory stream not found: {uri}"))?;
        stream.rewind();
        let mut output = Vec::new();
        stream
            .read_to_end(&mut output)
            .map_err(|error| error.to_string())?;
        self.account_read(output.len())?;
        Ok(output)
    }
    pub fn open_file_stream(&mut self, path: impl AsRef<Path>) -> Result<String, String> {
        if !self.capabilities.filesystem_read {
            return Err("filesystem read capability is disabled".into());
        }
        let path = path.as_ref();
        if let Some(root) = &self.filesystem_root {
            let canonical_root = fs::canonicalize(root).map_err(|error| error.to_string())?;
            let candidate = if path.exists() {
                fs::canonicalize(path).map_err(|error| error.to_string())?
            } else {
                path.to_path_buf()
            };
            if !candidate.starts_with(&canonical_root) {
                return Err("filesystem path is outside the configured root".into());
            }
        }
        let stream = anilang_streams::FileStream::open(path).map_err(|error| error.to_string())?;
        let uri = stream.uri().to_string();
        self.file_streams.insert(uri.clone(), stream);
        Ok(uri)
    }

    pub fn open_file_resource(
        &mut self,
        path: impl AsRef<Path>,
    ) -> Result<anilang_value::Value, String> {
        let uri = self.open_file_stream(path)?;
        let handle = self.next_resource;
        self.next_resource = self.next_resource.saturating_add(1);
        self.resources.insert(handle, uri);
        Ok(anilang_value::Value::Resource(handle))
    }
    pub fn write_file_stream(&mut self, uri: &str, data: &[u8]) -> Result<usize, String> {
        if !self.capabilities.filesystem_write {
            return Err("filesystem write capability is disabled".into());
        }
        self.check_write_limit(data.len())?;
        let stream = self
            .file_streams
            .get_mut(uri)
            .ok_or_else(|| format!("file stream not found: {uri}"))?;
        let count = stream.write(data).map_err(|error| error.to_string())?;
        self.bytes_written += count;
        Ok(count)
    }
    pub fn read_file_stream(&mut self, uri: &str) -> Result<Vec<u8>, String> {
        let stream = self
            .file_streams
            .get_mut(uri)
            .ok_or_else(|| format!("file stream not found: {uri}"))?;
        stream.rewind().map_err(|error| error.to_string())?;
        let mut output = Vec::new();
        stream
            .read_to_end(&mut output)
            .map_err(|error| error.to_string())?;
        self.account_read(output.len())?;
        Ok(output)
    }
    pub fn open_temp_stream(
        &mut self,
        uri: impl Into<String>,
        max_memory: usize,
    ) -> Result<(), String> {
        let uri = uri.into();
        if !uri.starts_with("php://temp") {
            return Err("temporary streams require a php://temp URI".into());
        }
        self.temp_streams
            .entry(uri.clone())
            .or_insert_with(|| anilang_streams::TempStream::new(uri, max_memory));
        Ok(())
    }

    pub fn open_temp_resource(
        &mut self,
        uri: impl Into<String>,
        max_memory: usize,
    ) -> Result<anilang_value::Value, String> {
        let uri = uri.into();
        self.open_temp_stream(uri.clone(), max_memory)?;
        let handle = self.next_resource;
        self.next_resource = self.next_resource.saturating_add(1);
        self.resources.insert(handle, uri);
        Ok(anilang_value::Value::Resource(handle))
    }
    pub fn write_temp_stream(&mut self, uri: &str, data: &[u8]) -> Result<usize, String> {
        self.check_write_limit(data.len())?;
        let stream = self
            .temp_streams
            .get_mut(uri)
            .ok_or_else(|| format!("temporary stream not found: {uri}"))?;
        let count = stream.write(data).map_err(|error| error.to_string())?;
        self.bytes_written += count;
        Ok(count)
    }
    pub fn read_temp_stream(&mut self, uri: &str) -> Result<Vec<u8>, String> {
        let stream = self
            .temp_streams
            .get_mut(uri)
            .ok_or_else(|| format!("temporary stream not found: {uri}"))?;
        stream.rewind().map_err(|error| error.to_string())?;
        let mut output = Vec::new();
        stream
            .read_to_end(&mut output)
            .map_err(|error| error.to_string())?;
        self.account_read(output.len())?;
        Ok(output)
    }
    pub fn set_input(&mut self, data: &[u8]) -> Result<usize, String> {
        self.input_stream
            .write(data)
            .map_err(|error| error.to_string())
    }
    pub fn read_input(&mut self) -> Result<Vec<u8>, String> {
        self.input_stream.rewind();
        let mut output = Vec::new();
        self.input_stream
            .read_to_end(&mut output)
            .map_err(|error| error.to_string())?;
        Ok(output)
    }
    pub fn write_output(&mut self, data: &str) {
        self.vm.output.push_str(data);
    }
    pub fn set_global(&mut self, name: impl Into<String>, value: anilang_value::Value) {
        self.vm.set_global(name, value);
    }
    fn check_write_limit(&self, size: usize) -> Result<(), String> {
        if self
            .write_limit
            .is_some_and(|limit| self.bytes_written.saturating_add(size) > limit)
        {
            return Err("stream write limit exceeded".into());
        }
        Ok(())
    }
    fn account_read(&mut self, size: usize) -> Result<(), String> {
        if self
            .read_limit
            .is_some_and(|limit| self.bytes_read.saturating_add(size) > limit)
        {
            return Err("stream read limit exceeded".into());
        }
        self.bytes_read += size;
        Ok(())
    }
    fn execute_unit(&mut self, unit: anilang_bytecode::Unit) -> Result<(), String> {
        self.finished = false;
        self.error = None;
        self.warnings.clear();
        let result = self.vm.run(&unit);
        self.warnings.extend(self.vm.warnings.iter().cloned());
        if let Err(error) = &result {
            self.error = Some(error.clone());
        }
        self.finished = true;
        result
    }
}
impl Default for RequestContext {
    fn default() -> Self {
        Self::new()
    }
}

pub fn execute_file(path: &str) -> Result<String, String> {
    let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let source = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    let content_hash = hasher.finish();
    let unit = COMPILED_CACHE.with(|cache| -> Result<Arc<anilang_bytecode::Unit>, String> {
        let mut cache = cache.borrow_mut();
        if let Some((cached_hash, unit)) = cache.get(&path)
            && *cached_hash == content_hash
            && unit.version == anilang_bytecode::BYTECODE_VERSION
        {
            Ok(Arc::clone(unit))
        } else {
            // Units currently contain request-local PHP values (Rc/RefCell), so this
            // Arc is an immutable intra-worker cache handle rather than a cross-thread
            // transport. Cross-worker sharing requires the future Send value model.
            #[allow(clippy::arc_with_non_send_sync)]
            let unit = Arc::new(anilang_compiler::compile_file(&source, &path)?);
            cache.insert(path.clone(), (content_hash, Arc::clone(&unit)));
            Ok(unit)
        }
    })?;
    let mut context = RequestContext::new();
    context.execute_unit((*unit).clone())?;
    Ok(context.take_output())
}

#[cfg(test)]
mod tests {
    use super::{Capabilities, RequestContext, RuntimeConfig, execute_file};
    #[test]
    fn context_integrates_vm_and_output_lifecycle() {
        let mut context = RequestContext::new();
        context.execute_source("<?php echo 'hello';").unwrap();
        assert!(context.is_finished());
        assert_eq!(context.output(), "hello");
        assert_eq!(context.take_output(), "hello");
        assert_eq!(context.output(), "");
    }

    #[test]
    fn context_executes_plain_anilang_source_without_php_tags() {
        let mut context = RequestContext::new();
        context
            .execute_source("$message = \"hello ani\"; print $message;")
            .unwrap();
        assert!(context.is_finished());
        assert_eq!(context.take_output(), "hello ani\n");
    }

    #[test]
    fn context_exposes_allocated_heap_slots_for_measurement() {
        let mut context = RequestContext::new();
        assert_eq!(context.allocated_heap_slots(), 0);
        context.execute_source("<?php $value = 1;").unwrap();
        assert!(context.allocated_heap_slots() > 0);
    }
    #[test]
    fn separate_contexts_are_isolated() {
        let mut first = RequestContext::new();
        let mut second = RequestContext::new();
        first
            .execute_source("<?php $value = 'first'; echo $value;")
            .unwrap();
        second
            .execute_source("<?php echo isset($value) ? $value : 'empty';")
            .unwrap();
        assert_eq!(first.output(), "first");
        assert_eq!(second.output(), "empty");
    }

    #[test]
    fn compiled_file_cache_reuses_and_invalidates_units() {
        let path =
            std::env::temp_dir().join(format!("anilang-engine-cache-{}.php", std::process::id()));
        std::fs::write(&path, "<?php echo 'one';").unwrap();
        assert_eq!(execute_file(path.to_str().unwrap()).unwrap(), "one");
        assert_eq!(execute_file(path.to_str().unwrap()).unwrap(), "one");
        std::fs::write(&path, "<?php echo 'two';").unwrap();
        assert_eq!(execute_file(path.to_str().unwrap()).unwrap(), "two");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn failed_requests_finish_and_expose_the_runtime_error() {
        let mut context = RequestContext::new();
        let result = context.execute_source("<?php echo unknown_function();");
        assert!(result.is_err());
        assert!(context.is_finished());
        assert!(
            context
                .error()
                .is_some_and(|error| error.contains("unknown function"))
        );
    }

    #[test]
    fn request_context_preserves_global_local_scope_rules() {
        let mut context = RequestContext::new();
        context
            .execute_source("<?php $value = 7; function local_value($value) { $value = 3; return $value; } echo local_value(9) . ':' . $value;")
            .unwrap();
        assert_eq!(context.output(), "3:7");
    }

    #[test]
    fn request_context_enforces_execution_and_heap_limits() {
        let mut execution = RequestContext::with_config(RuntimeConfig {
            instruction_limit: Some(12),
            heap_slot_limit: None,
            filesystem_root: None,
            read_limit: None,
            write_limit: None,
            ..RuntimeConfig::default()
        });
        assert!(execution.execute_source("<?php while (true) { }").is_err());
        assert!(
            execution
                .error()
                .is_some_and(|error| error.contains("execution limit"))
        );

        let mut memory = RequestContext::with_config(RuntimeConfig {
            instruction_limit: None,
            heap_slot_limit: Some(0),
            filesystem_root: None,
            read_limit: None,
            write_limit: None,
            ..RuntimeConfig::default()
        });
        assert!(memory.execute_source("<?php $value = 1;").is_err());
        assert!(
            memory
                .error()
                .is_some_and(|error| error.contains("memory limit"))
        );
    }

    #[test]
    fn request_context_owns_isolated_memory_stream_registry() {
        let mut first = RequestContext::new();
        first.open_memory_stream("php://memory/first").unwrap();
        assert!(first.memory_stream("php://memory/first").is_some());
        assert_eq!(
            first
                .write_memory_stream("php://memory/first", b"anilang")
                .unwrap(),
            7
        );
        assert_eq!(
            first.read_memory_stream("php://memory/first").unwrap(),
            b"anilang"
        );
        assert!(
            RequestContext::new()
                .memory_stream("php://memory/first")
                .is_none()
        );
        assert!(first.open_memory_stream("file://not-memory").is_err());
    }

    #[test]
    fn request_context_integrates_file_streams() {
        let path =
            std::env::temp_dir().join(format!("anilang-engine-stream-{}", std::process::id()));
        let mut context = RequestContext::new();
        let uri = context.open_file_stream(&path).unwrap();
        context.write_file_stream(&uri, b"engine-file").unwrap();
        assert_eq!(context.read_file_stream(&uri).unwrap(), b"engine-file");
        assert!(context.close_stream(&uri));
        assert!(!context.close_stream(&uri));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn request_context_integrates_isolated_temp_streams() {
        let mut context = RequestContext::new();
        context.open_temp_stream("php://temp/request", 4).unwrap();
        context
            .write_temp_stream("php://temp/request", b"12345")
            .unwrap();
        assert_eq!(
            context.read_temp_stream("php://temp/request").unwrap(),
            b"12345"
        );
        assert!(
            RequestContext::new()
                .read_temp_stream("php://temp/request")
                .is_err()
        );
    }

    #[test]
    fn request_context_integrates_input_and_output_streams() {
        let mut first = RequestContext::new();
        first.set_input(b"request-body").unwrap();
        assert_eq!(first.read_input().unwrap(), b"request-body");
        first.write_output("direct-output");
        assert_eq!(first.output(), "direct-output");
        assert!(RequestContext::new().read_input().unwrap().is_empty());
    }

    #[test]
    fn filesystem_root_policy_rejects_paths_outside_root() {
        let root = std::env::temp_dir().join(format!("anilang-root-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut context = RequestContext::with_config(RuntimeConfig {
            filesystem_root: Some(root.clone()),
            ..RuntimeConfig::default()
        });
        assert!(context.open_file_stream(root.join("allowed.txt")).is_ok());
        assert!(
            context
                .open_file_stream(std::env::temp_dir().join("outside.txt"))
                .is_err()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn capability_policy_can_disable_filesystem_access() {
        let mut context = RequestContext::with_config(RuntimeConfig {
            capabilities: Capabilities {
                filesystem_read: false,
                filesystem_write: false,
                network: false,
                process: false,
            },
            ..RuntimeConfig::default()
        });
        assert!(context.open_file_stream(std::env::temp_dir()).is_err());
    }

    #[test]
    fn network_and_process_capabilities_are_denied_by_default() {
        let context = RequestContext::new();
        assert_eq!(
            context.require_network_capability(),
            Err("network capability is disabled".into())
        );
        assert_eq!(
            context.require_process_capability(),
            Err("process capability is disabled".into())
        );
    }

    #[test]
    fn allowed_classes_reject_unlisted_exception_classes() {
        let mut context = RequestContext::with_config(RuntimeConfig {
            allowed_classes: Some(vec!["Exception".into()]),
            ..RuntimeConfig::default()
        });
        let result = context.execute_source("<?php throw new RuntimeException('blocked');");
        assert!(result.is_err());
        assert!(
            context
                .error()
                .is_some_and(|error| error.contains("not allowed"))
        );
    }

    #[test]
    fn request_context_keeps_warnings_separate_from_errors() {
        let mut context = RequestContext::new();
        context.add_warning("deprecated construct");
        assert_eq!(context.warnings(), &["deprecated construct"]);
        assert!(context.error().is_none());
        context.execute_source("<?php echo 'ok';").unwrap();
        assert!(context.warnings().is_empty());
    }

    #[test]
    fn resources_have_identity_and_close_the_owned_stream() {
        let mut context = RequestContext::new();
        let first = context
            .open_memory_resource("php://memory/resource")
            .unwrap();
        assert!(matches!(first, anilang_value::Value::Resource(_)));
        assert!(context.close_resource(&first));
        assert!(!context.close_resource(&first));
    }

    #[test]
    fn file_and_temp_streams_can_be_owned_by_resource_handles() {
        let path = std::env::temp_dir().join(format!("anilang-resource-{}", std::process::id()));
        let mut context = RequestContext::new();
        let file = context.open_file_resource(&path).unwrap();
        let temp = context
            .open_temp_resource("php://temp/resource", 16)
            .unwrap();
        assert!(matches!(file, anilang_value::Value::Resource(_)));
        assert!(matches!(temp, anilang_value::Value::Resource(_)));
        assert!(context.close_resource(&file));
        assert!(context.close_resource(&temp));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn non_required_include_records_a_warning_and_continues() {
        let mut context = RequestContext::new();
        context
            .execute_source("<?php include 'missing-warning.php'; echo 'ok';")
            .unwrap();
        assert_eq!(context.output(), "ok");
        assert_eq!(context.warnings().len(), 1);
        assert!(context.warnings()[0].contains("include(): failed to open"));
    }

    #[test]
    fn include_policy_rejects_files_outside_root() {
        let root =
            std::env::temp_dir().join(format!("anilang-include-root-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let main = root.join("main.php");
        let outside = std::env::temp_dir().join("outside-anilang.php");
        std::fs::write(&outside, "<?php echo 'outside';").unwrap();
        std::fs::write(&main, "<?php include '../outside-anilang.php';").unwrap();
        let mut context = RequestContext::with_config(RuntimeConfig {
            filesystem_root: Some(root.clone()),
            ..RuntimeConfig::default()
        });
        assert!(context.execute_file(&main).is_err());
        let _ = std::fs::remove_file(outside);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn stream_limits_reject_excess_read_and_write() {
        let mut context = RequestContext::with_config(RuntimeConfig {
            read_limit: Some(3),
            write_limit: Some(3),
            ..RuntimeConfig::default()
        });
        context.open_memory_stream("php://memory/limited").unwrap();
        assert!(
            context
                .write_memory_stream("php://memory/limited", b"1234")
                .is_err()
        );
        context
            .write_memory_stream("php://memory/limited", b"123")
            .unwrap();
        assert!(context.read_memory_stream("php://memory/limited").is_ok());
        assert!(context.read_memory_stream("php://memory/limited").is_err());
    }
}

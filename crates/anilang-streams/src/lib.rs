use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub trait Stream: Read + Write {
    fn uri(&self) -> &str;
}

pub trait StreamWrapper: Send + Sync {
    fn scheme(&self) -> &str;
    fn open(&self, uri: &str) -> io::Result<Box<dyn Stream>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpStreamRequest {
    pub method: String,
    pub uri: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Phar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveStreamRequest {
    pub archive: String,
    pub entry: String,
    pub format: ArchiveFormat,
}

impl ArchiveStreamRequest {
    pub fn new(
        archive: impl Into<String>,
        entry: impl Into<String>,
        format: ArchiveFormat,
    ) -> Self {
        Self {
            archive: archive.into(),
            entry: entry.into(),
            format,
        }
    }

    /// Archive metadata never grants permission to execute a PHAR stub or
    /// deserialize its manifest. Those operations require an explicit future
    /// policy and are denied by this request descriptor.
    pub fn allows_implicit_deserialization(&self) -> bool {
        false
    }
}

impl HttpStreamRequest {
    pub fn new(method: impl Into<String>, uri: impl Into<String>) -> Self {
        Self {
            method: method.into(),
            uri: uri.into(),
            headers: Vec::new(),
        }
    }

    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

#[derive(Default)]
pub struct StreamRegistry {
    wrappers: Vec<Box<dyn StreamWrapper>>,
}

impl StreamRegistry {
    pub fn register(&mut self, wrapper: impl StreamWrapper + 'static) {
        self.wrappers.push(Box::new(wrapper));
    }

    pub fn open(&self, uri: &str) -> io::Result<Box<dyn Stream>> {
        let scheme = uri
            .split_once("://")
            .map(|(scheme, _)| scheme)
            .unwrap_or("");
        self.wrappers
            .iter()
            .find(|wrapper| wrapper.scheme() == scheme)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "stream wrapper not registered")
            })?
            .open(uri)
    }
}

#[derive(Debug, Default, Clone)]
pub struct MemoryStream {
    uri: String,
    data: Vec<u8>,
    cursor: usize,
}

impl MemoryStream {
    pub fn new(uri: impl Into<String>) -> Self {
        Self {
            uri: uri.into(),
            data: Vec::new(),
            cursor: 0,
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn rewind(&mut self) {
        self.cursor = 0;
    }
}

impl Stream for MemoryStream {
    fn uri(&self) -> &str {
        &self.uri
    }
}

impl Read for MemoryStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let available = self.data.len().saturating_sub(self.cursor);
        let count = available.min(buffer.len());
        buffer[..count].copy_from_slice(&self.data[self.cursor..self.cursor + count]);
        self.cursor += count;
        Ok(count)
    }
}

impl Write for MemoryStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.data.extend_from_slice(bytes);
        self.cursor = self.data.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct FileStream {
    uri: String,
    file: File,
    _path: PathBuf,
}

pub struct TempStream {
    uri: String,
    max_memory: usize,
    memory: Vec<u8>,
    cursor: usize,
    spill: Option<FileStream>,
}

impl TempStream {
    pub fn new(uri: impl Into<String>, max_memory: usize) -> Self {
        Self {
            uri: uri.into(),
            max_memory,
            memory: Vec::new(),
            cursor: 0,
            spill: None,
        }
    }

    pub fn is_spilled(&self) -> bool {
        self.spill.is_some()
    }

    fn spill_to_disk(&mut self) -> io::Result<()> {
        let path = std::env::temp_dir().join(format!(
            "anilang-temp-{}-{}",
            std::process::id(),
            self.memory.len()
        ));
        let mut file = FileStream::open(path)?;
        file.write_all(&self.memory)?;
        file.rewind()?;
        self.spill = Some(file);
        self.memory.clear();
        self.cursor = 0;
        Ok(())
    }
}

impl Stream for TempStream {
    fn uri(&self) -> &str {
        &self.uri
    }
}

impl Read for TempStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if let Some(file) = &mut self.spill {
            return file.read(buffer);
        }
        let count = self
            .memory
            .len()
            .saturating_sub(self.cursor)
            .min(buffer.len());
        buffer[..count].copy_from_slice(&self.memory[self.cursor..self.cursor + count]);
        self.cursor += count;
        Ok(count)
    }
}

impl Write for TempStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(file) = &mut self.spill {
            return file.write(bytes);
        }
        self.memory.extend_from_slice(bytes);
        self.cursor = self.memory.len();
        if self.memory.len() > self.max_memory {
            self.spill_to_disk()?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(file) = &mut self.spill {
            file.flush()
        } else {
            Ok(())
        }
    }
}

impl TempStream {
    pub fn rewind(&mut self) -> io::Result<()> {
        if let Some(file) = &mut self.spill {
            file.rewind()
        } else {
            self.cursor = 0;
            Ok(())
        }
    }
}

impl FileStream {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&path)?;
        Ok(Self {
            uri: format!("file://{}", path.display()),
            file,
            _path: path,
        })
    }
}

impl Stream for FileStream {
    fn uri(&self) -> &str {
        &self.uri
    }
}

impl Read for FileStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl Write for FileStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl FileStream {
    pub fn rewind(&mut self) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(0)).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ArchiveFormat, ArchiveStreamRequest, FileStream, HttpStreamRequest, MemoryStream, Stream,
        StreamRegistry, StreamWrapper, TempStream,
    };
    use std::io::{self, Read, Write};

    #[test]
    fn memory_stream_round_trips_bytes_and_exposes_uri() {
        let mut stream = MemoryStream::new("php://memory");
        stream.write_all(b"anilang").unwrap();
        assert_eq!(stream.uri(), "php://memory");
        let mut output = Vec::new();
        stream.cursor = 0;
        stream.read_to_end(&mut output).unwrap();
        assert_eq!(output, b"anilang");
    }

    #[test]
    fn file_stream_round_trips_bytes() {
        let path = std::env::temp_dir().join(format!("anilang-stream-{}", std::process::id()));
        let mut stream = FileStream::open(&path).unwrap();
        stream.write_all(b"file-data").unwrap();
        stream.flush().unwrap();
        stream.rewind().unwrap();
        let mut output = Vec::new();
        stream.read_to_end(&mut output).unwrap();
        assert_eq!(output, b"file-data");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn temp_stream_spills_after_memory_limit() {
        let mut stream = TempStream::new("php://temp", 4);
        stream.write_all(b"12345").unwrap();
        assert!(stream.is_spilled());
        stream.rewind().unwrap();
        let mut output = Vec::new();
        stream.read_to_end(&mut output).unwrap();
        assert_eq!(output, b"12345");
    }

    struct TestWrapper;
    impl StreamWrapper for TestWrapper {
        fn scheme(&self) -> &str {
            "test"
        }
        fn open(&self, uri: &str) -> io::Result<Box<dyn Stream>> {
            Ok(Box::new(MemoryStream::new(uri)))
        }
    }

    #[test]
    fn registry_dispatches_custom_wrappers_by_scheme() {
        let mut registry = StreamRegistry::default();
        registry.register(TestWrapper);
        assert_eq!(registry.open("test://value").unwrap().uri(), "test://value");
        assert!(registry.open("missing://value").is_err());
    }

    #[test]
    fn http_stream_request_preserves_request_metadata() {
        let request = HttpStreamRequest::new("POST", "https://example.test/input")
            .with_header("content-type", "application/octet-stream");
        assert_eq!(request.method, "POST");
        assert_eq!(request.headers.len(), 1);
    }

    #[test]
    fn archive_stream_request_preserves_zip_and_phar_metadata() {
        let zip = ArchiveStreamRequest::new("package.zip", "src/main.php", ArchiveFormat::Zip);
        let phar = ArchiveStreamRequest::new("package.phar", "index.php", ArchiveFormat::Phar);
        assert_eq!(zip.format, ArchiveFormat::Zip);
        assert_eq!(phar.entry, "index.php");
        assert!(!phar.allows_implicit_deserialization());
    }
}

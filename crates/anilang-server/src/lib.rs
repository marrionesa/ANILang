use anilang_engine::{RequestContext, RuntimeConfig};
use anilang_value::{ArrayKey, OrderedArray, SharedArray, Value};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use std::convert::Infallible;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub document_root: PathBuf,
    pub index_script: String,
    pub max_request_body: Option<usize>,
    pub runtime: RuntimeConfig,
    pub session_store: Arc<Mutex<SessionStore>>,
    pub transport: Transport,
    pub max_concurrent_requests: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Http1,
    Http2,
    HttpsRustls,
}

#[derive(Debug, Clone)]
pub struct WorkerPool {
    permits: Arc<tokio::sync::Semaphore>,
}

impl WorkerPool {
    pub fn new(workers: usize) -> Self {
        Self {
            permits: Arc::new(tokio::sync::Semaphore::new(workers.max(1))),
        }
    }

    async fn acquire(&self) -> Result<tokio::sync::OwnedSemaphorePermit, ()> {
        Arc::clone(&self.permits)
            .acquire_owned()
            .await
            .map_err(|_| ())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Head,
}

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub path: String,
    pub body: Vec<u8>,
    pub cookies: Vec<(String, String)>,
    pub content_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedFile {
    pub field: String,
    pub filename: String,
    pub content_type: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct SessionStore {
    values: Vec<(String, String)>,
}

pub fn parse_multipart(body: &[u8], boundary: &str) -> Result<Vec<UploadedFile>, String> {
    let delimiter = format!("--{boundary}").into_bytes();
    let mut uploads = Vec::new();
    let mut offset = 0;
    while let Some(relative) = body[offset..]
        .windows(delimiter.len())
        .position(|window| window == delimiter)
    {
        let boundary_start = offset + relative;
        let mut start = boundary_start + delimiter.len();
        if body.get(start..start + 2) == Some(b"--") {
            break;
        }
        if body.get(start..start + 2) == Some(b"\r\n") {
            start += 2;
        }
        let header_end = body[start..]
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .ok_or("invalid multipart part")?;
        let headers = std::str::from_utf8(&body[start..start + header_end])
            .map_err(|_| "invalid multipart headers")?;
        let content_start = start + header_end + 4;
        let next = body[content_start..]
            .windows(delimiter.len())
            .position(|window| window == delimiter)
            .ok_or("multipart boundary missing")?;
        let mut content_end = content_start + next;
        if content_end >= 2 && &body[content_end - 2..content_end] == b"\r\n" {
            content_end -= 2;
        }
        let content = &body[content_start..content_end];
        let disposition = headers
            .lines()
            .find(|line| {
                line.to_ascii_lowercase()
                    .starts_with("content-disposition:")
            })
            .ok_or("multipart part missing content-disposition")?;
        let field = disposition
            .split("name=\"")
            .nth(1)
            .and_then(|value| value.split('"').next())
            .ok_or("multipart field name missing")?;
        let filename = disposition
            .split("filename=\"")
            .nth(1)
            .and_then(|value| value.split('"').next())
            .unwrap_or("");
        if filename.is_empty() {
            continue;
        }
        let content_type = headers
            .lines()
            .find_map(|line| line.strip_prefix("Content-Type:"))
            .map(str::trim)
            .unwrap_or("application/octet-stream");
        uploads.push(UploadedFile {
            field: field.into(),
            filename: filename.into(),
            content_type: content_type.into(),
            data: content.to_vec(),
        });
        offset = content_start + next;
    }
    Ok(uploads)
}

impl SessionStore {
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.values.push((key.into(), value.into()));
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    pub fn set_for(&mut self, session_id: &str, key: impl Into<String>, value: impl Into<String>) {
        let key = key.into();
        self.values
            .push((format!("{session_id}:{key}"), value.into()));
    }

    pub fn get_for(&self, session_id: &str, key: &str) -> Option<&str> {
        let name = format!("{session_id}:{key}");
        self.values
            .iter()
            .rev()
            .find(|(stored, _)| stored == &name)
            .map(|(_, value)| value.as_str())
    }

    fn as_array_for(&self, session_id: Option<&str>) -> SharedArray {
        let mut array = OrderedArray::new();
        for (key, value) in &self.values {
            let matches = match session_id {
                Some(id) => key.strip_prefix(&format!("{id}:")),
                None => Some(key.as_str()).filter(|key| !key.contains(':')),
            };
            if let Some(key) = matches {
                array.set(ArrayKey::Str(key.to_owned()), Value::Str(value.clone()));
            }
        }
        SharedArray::new(array)
    }
}

pub fn execute_request(
    config: &ServerConfig,
    request: HttpRequest,
) -> Result<HttpResponse, String> {
    if config
        .max_request_body
        .is_some_and(|limit| request.body.len() > limit)
    {
        return Err("request body limit exceeded".into());
    }
    let (path, query) = request.path.split_once('?').unwrap_or((&request.path, ""));
    let resolved = config.resolve_path(path)?;
    if !matches!(
        resolved.extension().and_then(|value| value.to_str()),
        Some("php") | Some("ani")
    ) {
        let body = fs::read(&resolved).map_err(|error| error.to_string())?;
        let length = body.len();
        return Ok(HttpResponse {
            status: 200,
            body: if request.method == HttpMethod::Head {
                Vec::new()
            } else {
                body
            },
            headers: vec![
                ("content-type".into(), mime_type(&resolved).into()),
                ("content-length".into(), length.to_string()),
                ("x-content-type-options".into(), "nosniff".into()),
            ],
        });
    }
    // Static exports historically keep the `.php` suffix for compatibility,
    // but an HTML document without a PHP opening tag must not be compiled.
    if resolved.extension().and_then(|value| value.to_str()) == Some("php") {
        let source = fs::read_to_string(&resolved).map_err(|error| error.to_string())?;
        let trimmed = source.trim_start().to_ascii_lowercase();
        if trimmed.starts_with("<!doctype html") || trimmed.starts_with("<html") {
            let body = source.into_bytes();
            let length = body.len();
            return Ok(HttpResponse {
                status: 200,
                body: if request.method == HttpMethod::Head {
                    Vec::new()
                } else {
                    body
                },
                headers: vec![
                    ("content-type".into(), "text/html; charset=utf-8".into()),
                    ("content-length".into(), length.to_string()),
                    ("x-content-type-options".into(), "nosniff".into()),
                ],
            });
        }
    }
    let script = resolved;
    let mut context = RequestContext::with_config(config.runtime.clone());
    context.set_input(&request.body)?;
    let get = parse_parameters(query);
    let post = parse_parameters(std::str::from_utf8(&request.body).unwrap_or(""));
    let uploads = request
        .content_type
        .as_deref()
        .and_then(|content_type| content_type.split("boundary=").nth(1))
        .and_then(|boundary| parse_multipart(&request.body, boundary.trim_matches('"')).ok())
        .unwrap_or_default();
    let mut files = OrderedArray::new();
    let mut temp_uploads = Vec::new();
    for upload in uploads {
        let temp_name = std::env::temp_dir().join(format!(
            "anilang-upload-{}-{}",
            std::process::id(),
            files.len()
        ));
        fs::write(&temp_name, &upload.data).map_err(|error| error.to_string())?;
        temp_uploads.push(temp_name.clone());
        let mut metadata = OrderedArray::new();
        metadata.set(ArrayKey::Str("name".into()), Value::Str(upload.filename));
        metadata.set(
            ArrayKey::Str("type".into()),
            Value::Str(upload.content_type),
        );
        metadata.set(
            ArrayKey::Str("size".into()),
            Value::Int(upload.data.len() as i64),
        );
        metadata.set(ArrayKey::Str("error".into()), Value::Int(0));
        metadata.set(
            ArrayKey::Str("tmp_name".into()),
            Value::Str(temp_name.to_string_lossy().into()),
        );
        files.set(
            ArrayKey::Str(upload.field),
            Value::Array(SharedArray::new(metadata)),
        );
    }
    let cookies = parse_cookie_parameters(&request.cookies);
    context.set_global("_GET", Value::Array(get.clone()));
    context.set_global("_POST", Value::Array(post.clone()));
    context.set_global("_FILES", Value::Array(SharedArray::new(files)));
    let session_id = request
        .cookies
        .iter()
        .find(|(name, _)| name == "ANILANG_SESSION")
        .map(|(_, value)| value.as_str());
    let session = config
        .session_store
        .lock()
        .map_err(|_| "session store poisoned")?
        .as_array_for(session_id);
    context.set_global("_SESSION", Value::Array(session));
    context.set_global("_COOKIE", Value::Array(cookies.clone()));
    let mut request_values = get;
    request_values.merge_from(&post);
    request_values.merge_from(&cookies);
    context.set_global("_REQUEST", Value::Array(request_values));
    let mut server = OrderedArray::new();
    server.set(
        ArrayKey::Str("REQUEST_METHOD".into()),
        Value::Str(
            match request.method {
                HttpMethod::Get => "GET",
                HttpMethod::Post => "POST",
                HttpMethod::Head => "HEAD",
            }
            .into(),
        ),
    );
    server.set(
        ArrayKey::Str("REQUEST_URI".into()),
        Value::Str(request.path.clone()),
    );
    context.set_global("_SERVER", Value::Array(SharedArray::new(server)));
    let result = context.execute_file(script);
    // Temporary upload files are request-scoped and must not survive the handler.
    for path in temp_uploads {
        let _ = fs::remove_file(path);
    }
    result?;
    let body = context.take_output().into_bytes();
    let length = body.len();
    Ok(HttpResponse {
        status: 200,
        body: if request.method == HttpMethod::Head {
            Vec::new()
        } else {
            body
        },
        headers: vec![
            ("content-type".into(), "text/html; charset=utf-8".into()),
            ("content-length".into(), length.to_string()),
            ("x-content-type-options".into(), "nosniff".into()),
        ],
    })
}

pub async fn serve_connection(
    stream: tokio::net::TcpStream,
    config: ServerConfig,
) -> Result<(), hyper::Error> {
    let service = service_fn(move |request: Request<Incoming>| {
        let config = config.clone();
        async move {
            let method = match *request.method() {
                hyper::Method::GET => HttpMethod::Get,
                hyper::Method::POST => HttpMethod::Post,
                hyper::Method::HEAD => HttpMethod::Head,
                _ => {
                    return Ok::<_, Infallible>(
                        Response::builder()
                            .status(StatusCode::METHOD_NOT_ALLOWED)
                            .body(Full::new(Bytes::new()))
                            .unwrap(),
                    );
                }
            };
            let requested_path = request.uri().to_string();
            let is_fragment_navigation = request
                .headers()
                .get("x-anilang-navigation")
                .and_then(|value| value.to_str().ok())
                == Some("fragment")
                && request
                    .headers()
                    .get("sec-fetch-dest")
                    .and_then(|value| value.to_str().ok())
                    != Some("document");
            let should_bootstrap_shell = config.resolve_path(&requested_path).is_ok();
            let path = if !is_fragment_navigation
                && requested_path != "/"
                && !requested_path.starts_with("/assets/")
                && requested_path != "/favicon.ico"
                && should_bootstrap_shell
            {
                "/".to_owned()
            } else {
                requested_path
            };
            let cookies = request
                .headers()
                .get("cookie")
                .and_then(|value| value.to_str().ok())
                .map(parse_cookie_header)
                .unwrap_or_default();
            let content_type = request
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let body = request
                .into_body()
                .collect()
                .await
                .map(|body| body.to_bytes().to_vec())
                .unwrap_or_default();
            let response = match execute_request(
                &config,
                HttpRequest {
                    method,
                    path,
                    body,
                    cookies,
                    content_type,
                },
            ) {
                Ok(response) => {
                    let mut builder = Response::builder().status(response.status);
                    let has_content_length = response
                        .headers
                        .iter()
                        .any(|(name, _)| name == "content-length");
                    for (name, value) in response.headers {
                        builder = builder.header(name, value);
                    }
                    if !has_content_length {
                        builder = builder.header("content-length", response.body.len());
                    }
                    builder.body(Full::new(Bytes::from(response.body))).unwrap()
                }
                Err(error) => {
                    let status = if error.contains("No such file")
                        || error.contains("not a file")
                        || error.contains("escapes document root")
                    {
                        StatusCode::NOT_FOUND
                    } else {
                        StatusCode::INTERNAL_SERVER_ERROR
                    };
                    Response::builder()
                        .status(status)
                        .body(Full::new(Bytes::new()))
                        .unwrap()
                }
            };
            Ok::<_, Infallible>(response)
        }
    });
    http1::Builder::new()
        .serve_connection(TokioIo::new(stream), service)
        .await
}

pub async fn serve(listener: tokio::net::TcpListener, config: ServerConfig) -> std::io::Result<()> {
    let workers = WorkerPool::new(config.max_concurrent_requests);
    loop {
        let (stream, _) = listener.accept().await?;
        let Ok(permit) = workers.acquire().await else {
            return Ok(());
        };
        let config = config.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let _ = serve_connection(stream, config).await;
        });
    }
}

fn parse_parameters(input: &str) -> SharedArray {
    let mut output = OrderedArray::new();
    for part in input.split('&').filter(|part| !part.is_empty()) {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        output.set(
            ArrayKey::Str(decode_component(key)),
            Value::Str(decode_component(value)),
        );
    }
    SharedArray::new(output)
}

fn decode_component(value: &str) -> String {
    let mut output = String::new();
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'+' {
            output.push(' ');
        } else if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&value[index + 1..index + 3], 16) {
                output.push(byte as char);
                index += 2;
            } else {
                output.push('%');
            }
        } else {
            output.push(bytes[index] as char);
        }
        index += 1;
    }
    output
}

fn parse_cookie_parameters(cookies: &[(String, String)]) -> SharedArray {
    let mut output = OrderedArray::new();
    for (name, value) in cookies {
        output.set(ArrayKey::Str(name.clone()), Value::Str(value.clone()));
    }
    SharedArray::new(output)
}

fn parse_cookie_header(header: &str) -> Vec<(String, String)> {
    header
        .split(';')
        .filter_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            Some((name.trim().into(), value.trim().into()))
        })
        .collect()
}

impl ServerConfig {
    pub fn new(document_root: impl Into<PathBuf>) -> Self {
        Self {
            document_root: document_root.into(),
            index_script: "index.ani".into(),
            max_request_body: None,
            runtime: RuntimeConfig::default(),
            session_store: Arc::new(Mutex::new(SessionStore::default())),
            transport: Transport::Http1,
            max_concurrent_requests: 256,
        }
    }

    pub fn transport_is_ready(&self) -> bool {
        matches!(self.transport, Transport::Http1)
    }

    pub fn resolve_script(&self, request_path: &str) -> Result<PathBuf, String> {
        let path = self.resolve_path(request_path)?;
        if !matches!(
            path.extension().and_then(|value| value.to_str()),
            Some("php") | Some("ani")
        ) {
            return Err("resolved request is not an ANILang script".into());
        }
        Ok(path)
    }

    pub fn resolve_path(&self, request_path: &str) -> Result<PathBuf, String> {
        let root = fs::canonicalize(&self.document_root).map_err(|e| e.to_string())?;
        let relative = request_path.trim_start_matches('/');
        if relative.split('/').any(|part| part == "..") {
            return Err("request path escapes document root".into());
        }
        let mut candidate = root.join(relative);
        if candidate.is_dir() {
            let php_index = candidate.join(&self.index_script);
            let legacy_index = candidate.join("index.php");
            let public_index = candidate.join("public").join("index.ani");
            let public_legacy_index = candidate.join("public").join("index.php");
            let html_index = candidate.join("index.html");
            candidate = if php_index.is_file() {
                php_index
            } else if legacy_index.is_file() {
                legacy_index
            } else if public_index.is_file() {
                public_index
            } else if public_legacy_index.is_file() {
                public_legacy_index
            } else {
                html_index
            };
        }
        let canonical = fs::canonicalize(&candidate).map_err(|e| e.to_string())?;
        if !canonical.starts_with(&root) {
            return Err("request path escapes document root".into());
        }
        if !canonical.is_file() {
            return Err("resolved request is not a file".into());
        }
        Ok(canonical)
    }
}

fn mime_type(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::{
        HttpMethod, HttpRequest, ServerConfig, SessionStore, Transport, UploadedFile, WorkerPool,
        execute_request,
    };

    #[test]
    fn transport_defaults_to_http1_and_reserves_http2_tls_modes() {
        let config = ServerConfig::new(std::env::temp_dir());
        assert_eq!(config.transport, Transport::Http1);
        assert!(config.transport_is_ready());
        assert!(!matches!(Transport::Http2, Transport::Http1));
        assert!(!matches!(Transport::HttpsRustls, Transport::Http1));
    }

    #[tokio::test]
    async fn worker_pool_distributes_only_bounded_execution_slots() {
        let pool = WorkerPool::new(1);
        let first = pool.acquire().await.unwrap();
        assert_eq!(pool.permits.available_permits(), 0);
        drop(first);
        assert_eq!(pool.permits.available_permits(), 1);
    }

    #[test]
    fn document_root_resolves_index_and_rejects_traversal() {
        let root = std::env::temp_dir().join(format!("anilang-server-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.php"), "<?php echo 'ok';").unwrap();
        let config = ServerConfig::new(&root);
        assert!(config.resolve_script("/").unwrap().ends_with("index.php"));
        assert!(config.resolve_script("/../../etc/passwd").is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn project_root_resolves_public_php_as_legacy_fallback() {
        let root = std::env::temp_dir().join(format!("anilang-public-php-{}", std::process::id()));
        std::fs::create_dir_all(root.join("public")).unwrap();
        std::fs::write(root.join("public/index.php"), "<?php echo 'legacy';").unwrap();
        let config = ServerConfig::new(&root);
        assert!(
            config
                .resolve_script("/")
                .unwrap()
                .ends_with("public/index.php")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn ani_index_is_executed_as_anilang_source() {
        let root = std::env::temp_dir().join(format!("anilang-ani-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::write(root.join("index.ani"), "echo \"ani-ok\";").unwrap();
        std::fs::write(root.join("assets/app.css"), "body { color: #5361b6; }\n").unwrap();
        let response = execute_request(
            &ServerConfig::new(&root),
            HttpRequest {
                method: HttpMethod::Get,
                path: "/".into(),
                body: Vec::new(),
                cookies: Vec::new(),
                content_type: None,
            },
        )
        .unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"ani-ok");

        let asset = execute_request(
            &ServerConfig::new(&root),
            HttpRequest {
                method: HttpMethod::Get,
                path: "/assets/app.css".into(),
                body: Vec::new(),
                cookies: Vec::new(),
                content_type: None,
            },
        )
        .unwrap();
        assert_eq!(asset.status, 200);
        assert_eq!(asset.body, b"body { color: #5361b6; }\n");
        assert!(
            asset.headers.iter().any(|(name, value)| {
                name == "content-type" && value == "text/css; charset=utf-8"
            })
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn html_content_with_php_suffix_is_served_without_compilation() {
        let root = std::env::temp_dir().join(format!("anilang-static-php-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("index.php"),
            "<!doctype html><html><body>static</body></html>",
        )
        .unwrap();
        let response = execute_request(
            &ServerConfig::new(&root),
            HttpRequest {
                method: HttpMethod::Get,
                path: "/".into(),
                body: Vec::new(),
                cookies: Vec::new(),
                content_type: None,
            },
        )
        .unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(
            response.body,
            b"<!doctype html><html><body>static</body></html>"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn request_handler_executes_get_post_and_head() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-handler-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.php"), "<?php echo 'hello';").unwrap();
        let config = ServerConfig::new(&root);
        for method in [HttpMethod::Get, HttpMethod::Post, HttpMethod::Head] {
            let response = execute_request(
                &config,
                HttpRequest {
                    method: method.clone(),
                    path: "/".into(),
                    body: Vec::new(),
                    cookies: Vec::new(),
                    content_type: None,
                },
            )
            .unwrap();
            assert_eq!(response.status, 200);
            if method == HttpMethod::Head {
                assert!(response.body.is_empty());
                assert!(
                    response
                        .headers
                        .iter()
                        .any(|(name, value)| { name == "content-length" && value == "5" })
                );
            } else {
                assert_eq!(response.body, b"hello");
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn static_assets_use_mime_types_and_keep_head_length() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-static-{}", std::process::id()));
        std::fs::create_dir_all(root.join("assets/css")).unwrap();
        std::fs::write(root.join("index.html"), "<h1>home</h1>").unwrap();
        std::fs::write(root.join("assets/css/main.css"), "body{}\n").unwrap();
        let config = ServerConfig::new(&root);
        let response = execute_request(
            &config,
            HttpRequest {
                method: HttpMethod::Get,
                path: "/assets/css/main.css?v=1".into(),
                body: Vec::new(),
                cookies: Vec::new(),
                content_type: None,
            },
        )
        .unwrap();
        assert_eq!(response.body, b"body{}\n");
        assert!(
            response.headers.iter().any(|(name, value)| {
                name == "content-type" && value == "text/css; charset=utf-8"
            })
        );
        let head = execute_request(
            &config,
            HttpRequest {
                method: HttpMethod::Head,
                path: "/assets/css/main.css".into(),
                body: Vec::new(),
                cookies: Vec::new(),
                content_type: None,
            },
        )
        .unwrap();
        assert!(head.body.is_empty());
        assert!(
            head.headers
                .iter()
                .any(|(name, value)| { name == "content-length" && value == "7" })
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn directory_index_prefers_php_then_html_and_rejects_dot_segments() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-index-{}", std::process::id()));
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(root.join("docs/index.html"), "docs").unwrap();
        let config = ServerConfig::new(&root);
        assert!(
            config
                .resolve_path("/docs/")
                .unwrap()
                .ends_with("index.html")
        );
        assert!(config.resolve_path("/%2e%2e/etc/passwd").is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn request_handler_injects_query_post_and_server_maps() {
        let root = std::env::temp_dir().join(format!(
            "anilang-server-superglobals-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("index.php"),
            "<?php echo $_GET['name'] . ':' . $_POST['value'] . ':' . $_SERVER['REQUEST_METHOD'];",
        )
        .unwrap();
        let response = execute_request(
            &ServerConfig::new(&root),
            HttpRequest {
                method: HttpMethod::Post,
                path: "/?name=Ada+Lovelace".into(),
                body: b"value=42".to_vec(),
                cookies: Vec::new(),
                content_type: None,
            },
        )
        .unwrap();
        assert_eq!(response.body, b"Ada Lovelace:42:POST");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn request_handler_injects_cookie_and_request_maps() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-cookie-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("index.php"),
            "<?php echo $_COOKIE['session'] . ':' . $_REQUEST['session'];",
        )
        .unwrap();
        let response = execute_request(
            &ServerConfig::new(&root),
            HttpRequest {
                method: HttpMethod::Get,
                path: "/".into(),
                body: Vec::new(),
                cookies: vec![("session".into(), "abc".into())],
                content_type: None,
            },
        )
        .unwrap();
        assert_eq!(response.body, b"abc:abc");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn upload_and_session_descriptors_preserve_metadata() {
        let upload = UploadedFile {
            field: "avatar".into(),
            filename: "photo.png".into(),
            content_type: "image/png".into(),
            data: vec![1, 2],
        };
        assert_eq!(upload.filename, "photo.png");
        let mut session = SessionStore::default();
        session.set("user", "ada");
        assert_eq!(session.get("user"), Some("ada"));
        session.set_for("second", "user", "grace");
        assert_eq!(session.get_for("second", "user"), Some("grace"));
        assert_eq!(session.get_for("first", "user"), None);
    }

    #[test]
    fn multipart_parser_extracts_uploaded_file_metadata() {
        let body = b"--boundary\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"a.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--boundary--\r\n";
        let uploads = super::parse_multipart(body, "boundary").unwrap();
        assert_eq!(uploads[0].field, "avatar");
        assert_eq!(uploads[0].filename, "a.txt");
        assert_eq!(uploads[0].data, b"hello");
        let binary = b"--boundary\r\nContent-Disposition: form-data; name=\"bin\"; filename=\"x.bin\"\r\n\r\n\x00\xff\x01\r\n--boundary--\r\n";
        assert_eq!(
            super::parse_multipart(binary, "boundary").unwrap()[0].data,
            vec![0, 255, 1]
        );
    }

    #[test]
    fn request_handler_injects_multipart_files() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-files-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("index.php"),
            "<?php echo $_FILES['avatar']['name'];",
        )
        .unwrap();
        let body = b"--boundary\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"a.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--boundary--\r\n";
        let response = execute_request(
            &ServerConfig::new(&root),
            HttpRequest {
                method: HttpMethod::Post,
                path: "/".into(),
                body: body.to_vec(),
                cookies: Vec::new(),
                content_type: Some("multipart/form-data; boundary=boundary".into()),
            },
        )
        .unwrap();
        assert_eq!(response.body, b"a.txt");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn request_handler_injects_session_store() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-session-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.php"), "<?php echo $_SESSION['user'];").unwrap();
        let config = ServerConfig::new(&root);
        config.session_store.lock().unwrap().set("user", "ada");
        let response = execute_request(
            &config,
            HttpRequest {
                method: HttpMethod::Get,
                path: "/".into(),
                body: Vec::new(),
                cookies: Vec::new(),
                content_type: None,
            },
        )
        .unwrap();
        assert_eq!(response.body, b"ada");
        config
            .session_store
            .lock()
            .unwrap()
            .set_for("second", "user", "grace");
        let isolated = execute_request(
            &config,
            HttpRequest {
                method: HttpMethod::Get,
                path: "/".into(),
                body: Vec::new(),
                cookies: vec![("ANILANG_SESSION".into(), "second".into())],
                content_type: None,
            },
        )
        .unwrap();
        assert_eq!(isolated.body, b"grace");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn request_handler_rejects_body_over_configured_limit() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-limit-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.php"), "<?php echo 'ok';").unwrap();
        let mut config = ServerConfig::new(&root);
        config.max_request_body = Some(3);
        let result = execute_request(
            &config,
            HttpRequest {
                method: HttpMethod::Post,
                path: "/".into(),
                body: b"1234".to_vec(),
                cookies: Vec::new(),
                content_type: None,
            },
        );
        assert!(result.is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn request_handler_applies_runtime_execution_limit() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-runtime-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.php"), "<?php while (true) { }").unwrap();
        let mut config = ServerConfig::new(&root);
        config.runtime.instruction_limit = Some(8);
        assert!(
            execute_request(
                &config,
                HttpRequest {
                    method: HttpMethod::Get,
                    path: "/".into(),
                    body: Vec::new(),
                    cookies: Vec::new(),
                    content_type: None,
                }
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn simultaneous_requests_keep_contexts_isolated() {
        let root =
            std::env::temp_dir().join(format!("anilang-server-concurrent-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.php"), "<?php echo $_GET['id'];").unwrap();
        let config = ServerConfig::new(&root);
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for id in ["one", "two", "three", "four"] {
                let config = config.clone();
                handles.push(scope.spawn(move || {
                    execute_request(
                        &config,
                        HttpRequest {
                            method: HttpMethod::Get,
                            path: format!("/?id={id}"),
                            body: Vec::new(),
                            cookies: Vec::new(),
                            content_type: None,
                        },
                    )
                    .unwrap()
                    .body
                }));
            }
            let mut responses: Vec<_> = handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect();
            responses.sort();
            assert_eq!(
                responses,
                [b"four".as_slice(), b"one", b"three", b"two"]
                    .into_iter()
                    .map(Vec::from)
                    .collect::<Vec<_>>()
            );
        });
        let _ = std::fs::remove_dir_all(root);
    }
}

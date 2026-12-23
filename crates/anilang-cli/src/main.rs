use std::{env, fs, process};
fn main() {
    let mut a = env::args().skip(1);
    match a.next().as_deref() {
        Some("--version") => println!("Anilang 0.1.0"),
        Some("run") => match a.next() {
            Some(p) => {
                let mut context = anilang_engine::RequestContext::new();
                match context.execute_file(&p) {
                    Ok(()) => {
                        print!("{}", context.take_output());
                        for warning in context.warnings() {
                            eprintln!("Anilang warning: {warning}");
                        }
                    }
                    Err(e) => {
                        eprintln!("Anilang error: {e}");
                        process::exit(1)
                    }
                }
            }
            None => usage(),
        },
        Some("check") => match a.next() {
            Some(p) => match fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|s| {
                    anilang_compiler::compile_with_diagnostics(&s)
                        .map(|_| ())
                        .map_err(|d| render_diagnostic(&p, &s, &d))
                }) {
                Ok(()) => println!("No syntax errors: {p}"),
                Err(e) => {
                    eprintln!("Anilang error: {e}");
                    process::exit(1)
                }
            },
            None => usage(),
        },
        Some("compile") => match a.next() {
            Some(p) => match fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|s| anilang_compiler::compile(&s))
            {
                Ok(u) => println!(
                    "Anilang bytecode v{} ({} instructions)",
                    u.version,
                    u.code.len()
                ),
                Err(e) => {
                    eprintln!("Anilang error: {e}");
                    process::exit(1)
                }
            },
            None => usage(),
        },
        Some("test") => {
            let status = std::process::Command::new("./scripts/differential-test.sh")
                .status()
                .unwrap_or_else(|e| {
                    eprintln!("Anilang test error: {e}");
                    process::exit(1)
                });
            if !status.success() {
                process::exit(status.code().unwrap_or(1));
            }
        }
        Some("package") => match (a.next().as_deref(), a.next()) {
            (Some("checksum"), Some(path)) => match fs::read(&path) {
                Ok(bytes) => println!("{}  {}", anilang_package::sha256_hex(&bytes), path),
                Err(error) => {
                    eprintln!("Anilang package error: {error}");
                    process::exit(1)
                }
            },
            (Some("lock-check"), Some(path)) => match fs::read_to_string(&path)
                .map_err(|error| error.to_string())
                .and_then(|contents| anilang_package::Lockfile::decode(&contents).map(|_| ()))
            {
                Ok(()) => println!("Valid Anilang lockfile: {path}"),
                Err(error) => {
                    eprintln!("Anilang package error: {error}");
                    process::exit(1)
                }
            },
            (Some("manifest-check"), Some(path)) => match fs::read_to_string(&path)
                .map_err(|error| error.to_string())
                .and_then(|contents| {
                    anilang_package::PackageManifest::decode(&contents).map(|_| ())
                }) {
                Ok(()) => println!("Valid Anilang package manifest: {path}"),
                Err(error) => {
                    eprintln!("Anilang package error: {error}");
                    process::exit(1)
                }
            },
            (Some("install-cache"), Some(checksum)) => match a.next() {
                Some(destination) => {
                    let cache_root = env::var_os("ANILANG_PACKAGE_CACHE")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| env::temp_dir().join("anilang-package-cache"));
                    match anilang_package::LocalCache::new(cache_root)
                        .install_verified(&checksum, &destination)
                    {
                        Ok(true) => println!("Installed package artifact: {destination}"),
                        Ok(false) => {
                            eprintln!("Anilang package error: checksum not found");
                            process::exit(1)
                        }
                        Err(error) => {
                            eprintln!("Anilang package error: {error}");
                            process::exit(1)
                        }
                    }
                }
                None => usage(),
            },
            (Some("cache-put"), Some(path)) => match fs::read(&path) {
                Ok(bytes) => {
                    let cache_root = env::var_os("ANILANG_PACKAGE_CACHE")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| env::temp_dir().join("anilang-package-cache"));
                    match anilang_package::LocalCache::new(cache_root).put(&bytes) {
                        Ok(checksum) => println!("{checksum}  {path}"),
                        Err(error) => {
                            eprintln!("Anilang package error: {error}");
                            process::exit(1)
                        }
                    }
                }
                Err(error) => {
                    eprintln!("Anilang package error: {error}");
                    process::exit(1)
                }
            },
            (Some("lock-add"), Some(lock_path)) => {
                let values = [a.next(), a.next(), a.next(), a.next()];
                match values {
                    [Some(package), Some(version), Some(source), Some(checksum)] => {
                        let mut lockfile = fs::read_to_string(&lock_path)
                            .ok()
                            .map(|contents| anilang_package::Lockfile::decode(&contents))
                            .transpose()
                            .unwrap_or_else(|error| {
                                eprintln!("Anilang package error: {error}");
                                process::exit(1)
                            })
                            .unwrap_or_default();
                        lockfile.upsert(anilang_package::LockEntry {
                            package,
                            version,
                            source,
                            checksum,
                        });
                        if let Err(error) = fs::write(&lock_path, lockfile.encode()) {
                            eprintln!("Anilang package error: {error}");
                            process::exit(1)
                        }
                        println!("Updated Anilang lockfile: {lock_path}");
                    }
                    _ => usage(),
                }
            }
            _ => usage(),
        },
        Some("serve") => {
            let root = a.next().unwrap_or_else(|| ".".into());
            let address = a.next().unwrap_or_else(|| "127.0.0.1:8080".into());
            let mut config = anilang_server::ServerConfig::new(root);
            while let Some(option) = a.next() {
                let value = a.next().unwrap_or_else(|| {
                    eprintln!("Anilang server error: missing value for {option}");
                    process::exit(2)
                });
                let parsed = value.parse::<usize>().unwrap_or_else(|_| {
                    eprintln!("Anilang server error: invalid value for {option}: {value}");
                    process::exit(2)
                });
                match option.as_str() {
                    "--max-request-body" => config.max_request_body = Some(parsed),
                    "--instruction-limit" => config.runtime.instruction_limit = Some(parsed),
                    "--memory-slots" => config.runtime.heap_slot_limit = Some(parsed),
                    _ => {
                        eprintln!("Anilang server error: unknown option {option}");
                        process::exit(2)
                    }
                }
            }
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_io()
                .enable_time()
                .build()
                .unwrap_or_else(|e| {
                    eprintln!("Anilang server error: {e}");
                    process::exit(1)
                });
            runtime.block_on(async move {
                let listener = tokio::net::TcpListener::bind(&address)
                    .await
                    .unwrap_or_else(|e| {
                        eprintln!("Anilang server error: cannot bind {address}: {e}");
                        process::exit(1)
                    });
                println!("Anilang server listening on http://{address}");
                if let Err(e) = anilang_server::serve(listener, config).await {
                    eprintln!("Anilang server error: {e}");
                    process::exit(1);
                }
            });
        }
        _ => usage(),
    }
}
fn usage() {
    eprintln!(
        "Anilang — native language & runtime ecosystem\nUsage: anilang [--version|run|check|compile|test] script.ani|script.php\n       anilang serve [document-root] [address] [--max-request-body N] [--instruction-limit N] [--memory-slots N]\n       anilang package [checksum|lock-check|manifest-check] file\n       anilang package install-cache checksum destination\n       anilang package cache-put artifact\n       anilang package lock-add lockfile package version source checksum"
    );
    process::exit(2)
}

fn render_diagnostic(path: &str, source: &str, diagnostic: &anilang_syntax::Diagnostic) -> String {
    let (line, column) = diagnostic.span.line_col(source);
    let line_text = source.lines().nth(line.saturating_sub(1)).unwrap_or("");
    format!(
        "error: {}\n --> {path}:{line}:{column}\n  |\n{line:>3} | {line_text}\n  | {:>width$}^",
        diagnostic.message,
        "",
        width = column
    )
}

use anilang_server::{HttpMethod, HttpRequest, ServerConfig, execute_request};
use criterion::{Criterion, criterion_group, criterion_main};

fn benchmark_http(c: &mut Criterion) {
    let root = std::env::temp_dir().join(format!("anilang-http-bench-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("index.php"), "<?php echo $_GET['name'];").unwrap();
    let config = ServerConfig::new(&root);
    c.bench_function("anilang_http_execute_request", |b| {
        b.iter(|| {
            std::hint::black_box(execute_request(
                &config,
                HttpRequest {
                    method: HttpMethod::Get,
                    path: "/?name=Ada".into(),
                    body: Vec::new(),
                    cookies: Vec::new(),
                    content_type: None,
                },
            ))
        })
    });
    c.bench_function("anilang_http_concurrent_batch", |b| {
        b.iter(|| {
            std::thread::scope(|scope| {
                let mut handles = Vec::new();
                for _ in 0..8 {
                    let config = config.clone();
                    handles.push(scope.spawn(move || {
                        execute_request(
                            &config,
                            HttpRequest {
                                method: HttpMethod::Get,
                                path: "/?name=Concurrent".into(),
                                body: Vec::new(),
                                cookies: Vec::new(),
                                content_type: None,
                            },
                        )
                        .unwrap()
                        .body
                    }));
                }
                std::hint::black_box(
                    handles
                        .into_iter()
                        .map(|handle| handle.join().unwrap())
                        .collect::<Vec<_>>(),
                )
            })
        })
    });
    let _ = std::fs::remove_dir_all(root);
}

criterion_group!(benches, benchmark_http);
criterion_main!(benches);

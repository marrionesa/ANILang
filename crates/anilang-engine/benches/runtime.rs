use anilang_value::{ArrayKey, OrderedArray, SharedArray, Value};
use criterion::{Criterion, criterion_group, criterion_main};

fn benchmark_runtime(c: &mut Criterion) {
    let source = "<?php function add($a, $b) { return $a + $b; } echo add(20, 22);";
    c.bench_function("anilang_parse", |b| {
        b.iter(|| std::hint::black_box(anilang_syntax::lex(std::hint::black_box(source))))
    });
    c.bench_function("anilang_compile", |b| {
        b.iter(|| std::hint::black_box(anilang_compiler::compile(std::hint::black_box(source))))
    });
    c.bench_function("anilang_execute_vm", |b| {
        b.iter(|| {
            let mut context = anilang_engine::RequestContext::new();
            std::hint::black_box(context.execute_source(std::hint::black_box(source)))
        })
    });
    c.bench_function("anilang_strings", |b| {
        b.iter(|| std::hint::black_box(format!("{}:{}", "anilang", std::hint::black_box(42))))
    });
    c.bench_function("anilang_arrays", |b| {
        b.iter(|| {
            let mut array = OrderedArray::new();
            for index in 0..32 {
                array.set(ArrayKey::Int(index), Value::Int(index));
            }
            std::hint::black_box(SharedArray::new(array))
        })
    });
    c.bench_function("anilang_copy_on_write", |b| {
        b.iter(|| {
            let mut first = SharedArray::from_values(vec![Value::Int(1); 32]);
            let second = first.clone();
            first.mutate(|array| array.set_index(0, Value::Int(2)));
            std::hint::black_box((first, second))
        })
    });
    c.bench_function("anilang_function_calls", |b| {
        b.iter(|| {
            let mut context = anilang_engine::RequestContext::new();
            std::hint::black_box(context.execute_source(std::hint::black_box(
                "<?php function add($a, $b) { return $a + $b; } echo add(20, 22);",
            )))
        })
    });
    c.bench_function("anilang_initialization", |b| {
        b.iter(|| std::hint::black_box(anilang_engine::RequestContext::new()))
    });
}

criterion_group!(benches, benchmark_runtime);
criterion_main!(benches);

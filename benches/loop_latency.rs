//! Loop Latency Benchmark
//!
//! Measures the internal loop latency target: <10ms

use criterion::{black_box, criterion_group, criterion_main, Criterion};

fn loop_latency_benchmark(c: &mut Criterion) {
    c.bench_function("core_loop_overhead", |b| {
        b.iter(|| {
            // Simulate core loop overhead without LLM call
            let start = std::time::Instant::now();
            
            // Simulate context building (should be <1ms)
            let _context = black_box("test context".to_string());
            
            // Simulate prompt building (should be <1ms)
            let _prompt = black_box(format!("System: test\nContext: {}\nUser: query", _context));
            
            start.elapsed()
        });
    });
}

criterion_group!(benches, loop_latency_benchmark);
criterion_main!(benches);

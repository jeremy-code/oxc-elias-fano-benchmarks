//! Criterion microbenchmark suite comparing `oxc` `main` (`Vec<Translation>`)
//! against `dev/elias-fano` (`NonAsciiIndex`).
//!
//! Run with: `cargo bench`

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};

use oxc_elias_fano_benchmarks::fixtures::load_criterion_fixtures;
use oxc_elias_fano_benchmarks::impls::{baseline, elias_fano};
use oxc_elias_fano_benchmarks::workload::build_workload;

fn bench_build(c: &mut Criterion) {
    let fixtures = load_criterion_fixtures();
    let mut group = c.benchmark_group("01_build");
    for f in &fixtures {
        group.throughput(Throughput::Bytes(f.source.len() as u64));
        group.bench_with_input(BenchmarkId::new("main_vec", &f.id), &f.source, |b, src| {
            b.iter(|| black_box(baseline::Utf8ToUtf16::new(black_box(src))));
        });
        group.bench_with_input(BenchmarkId::new("elias_fano", &f.id), &f.source, |b, src| {
            b.iter(|| black_box(elias_fano::Utf8ToUtf16::new(black_box(src))));
        });
    }
    group.finish();
}

fn bench_ascending(c: &mut Criterion) {
    let fixtures = load_criterion_fixtures();
    let mut group = c.benchmark_group("02_ascending_lookup");
    for f in &fixtures {
        let wl = build_workload(f);
        let base_idx = baseline::Utf8ToUtf16::new(&f.source);
        let ef_idx = elias_fano::Utf8ToUtf16::new(&f.source);
        group.throughput(Throughput::Elements(wl.ascending_utf8_offsets.len() as u64));

        group.bench_function(BenchmarkId::new("main_vec", &f.id), |b| {
            b.iter(|| {
                let mut acc = 0u64;
                if let Some(mut conv) = base_idx.converter() {
                    for &off in &wl.ascending_utf8_offsets {
                        let mut v = off;
                        conv.convert_offset(&mut v);
                        acc = acc.wrapping_add(u64::from(v));
                    }
                }
                black_box(acc)
            });
        });

        group.bench_function(BenchmarkId::new("elias_fano", &f.id), |b| {
            b.iter(|| {
                let mut acc = 0u64;
                if let Some(mut conv) = ef_idx.converter() {
                    for &off in &wl.ascending_utf8_offsets {
                        let mut v = off;
                        conv.convert_offset(&mut v);
                        acc = acc.wrapping_add(u64::from(v));
                    }
                }
                black_box(acc)
            });
        });
    }
    group.finish();
}

fn bench_random(c: &mut Criterion) {
    let fixtures = load_criterion_fixtures();
    let mut group = c.benchmark_group("03_random_lookup");
    for f in &fixtures {
        let wl = build_workload(f);
        let base_idx = baseline::Utf8ToUtf16::new(&f.source);
        let ef_idx = elias_fano::Utf8ToUtf16::new(&f.source);
        group.throughput(Throughput::Elements(wl.random_utf8_offsets.len() as u64));

        group.bench_function(BenchmarkId::new("main_vec_stateless", &f.id), |b| {
            b.iter(|| {
                let mut acc = 0u64;
                for &off in &wl.random_utf8_offsets {
                    acc = acc.wrapping_add(u64::from(base_idx.utf16_offset(off)));
                }
                black_box(acc)
            });
        });

        group.bench_function(BenchmarkId::new("elias_fano_stateless", &f.id), |b| {
            b.iter(|| {
                let mut acc = 0u64;
                for &off in &wl.random_utf8_offsets {
                    acc = acc.wrapping_add(u64::from(ef_idx.utf16_offset(off)));
                }
                black_box(acc)
            });
        });
    }
    group.finish();
}

fn bench_reverse(c: &mut Criterion) {
    let fixtures = load_criterion_fixtures();
    let mut group = c.benchmark_group("04_reverse_lookup");
    for f in &fixtures {
        let wl = build_workload(f);
        let base_idx = baseline::Utf8ToUtf16::new(&f.source);
        let ef_idx = elias_fano::Utf8ToUtf16::new(&f.source);
        group.throughput(Throughput::Elements(wl.random_utf16_offsets.len() as u64));

        group.bench_function(BenchmarkId::new("main_vec", &f.id), |b| {
            b.iter(|| {
                let mut acc = 0u64;
                for &off in &wl.random_utf16_offsets {
                    acc = acc.wrapping_add(u64::from(base_idx.utf8_offset(off)));
                }
                black_box(acc)
            });
        });

        group.bench_function(BenchmarkId::new("elias_fano", &f.id), |b| {
            b.iter(|| {
                let mut acc = 0u64;
                for &off in &wl.random_utf16_offsets {
                    acc = acc.wrapping_add(u64::from(ef_idx.utf8_offset(off)));
                }
                black_box(acc)
            });
        });
    }
    group.finish();
}

fn bench_ast_spans(c: &mut Criterion) {
    let fixtures = load_criterion_fixtures();
    let mut group = c.benchmark_group("05_ast_spans_convert");
    for f in &fixtures {
        let wl = build_workload(f);
        let base_idx = baseline::Utf8ToUtf16::new(&f.source);
        let ef_idx = elias_fano::Utf8ToUtf16::new(&f.source);
        group.throughput(Throughput::Elements(
            (wl.ast_spans.len() + wl.comment_spans.len()) as u64,
        ));

        group.bench_function(BenchmarkId::new("main_vec", &f.id), |b| {
            b.iter(|| {
                let mut acc = 0u64;
                if let Some(mut conv) = base_idx.converter() {
                    for &sp in &wl.ast_spans {
                        let mut s = sp;
                        conv.convert_span(&mut s);
                        acc = acc.wrapping_add(u64::from(s.start) ^ u64::from(s.end));
                    }
                    conv.reset();
                    for &sp in &wl.comment_spans {
                        let mut s = sp;
                        conv.convert_span(&mut s);
                        acc = acc.wrapping_add(u64::from(s.start) ^ u64::from(s.end));
                    }
                }
                black_box(acc)
            });
        });

        group.bench_function(BenchmarkId::new("elias_fano", &f.id), |b| {
            b.iter(|| {
                let mut acc = 0u64;
                if let Some(mut conv) = ef_idx.converter() {
                    for &sp in &wl.ast_spans {
                        let mut s = sp;
                        conv.convert_span(&mut s);
                        acc = acc.wrapping_add(u64::from(s.start) ^ u64::from(s.end));
                    }
                    conv.reset();
                    for &sp in &wl.comment_spans {
                        let mut s = sp;
                        conv.convert_span(&mut s);
                        acc = acc.wrapping_add(u64::from(s.start) ^ u64::from(s.end));
                    }
                }
                black_box(acc)
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_build,
    bench_ascending,
    bench_random,
    bench_reverse,
    bench_ast_spans
);
criterion_main!(benches);

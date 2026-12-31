//! Comprehensive verification, exact memory profiling, and performance benchmarking
//! comparing `oxc` `main` (`Vec<Translation>`) vs `dev/elias-fano` (`NonAsciiIndex`).
//!
//! Run with: `cargo run --release --bin bench-report`

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use oxc_allocator::Allocator;
use oxc_ast_visit::VisitMut;
use oxc_parser::Parser;
use serde::Serialize;

use oxc_elias_fano_benchmarks::ast_visitor::AstOffsetVisitor;
use oxc_elias_fano_benchmarks::alloc_tracker::{TrackingAllocator, measure_alloc};
use oxc_elias_fano_benchmarks::fixtures::{Fixture, FixtureGroup, FixtureStats, load_all_fixtures};
use oxc_elias_fano_benchmarks::impls::{baseline, elias_fano};
use oxc_elias_fano_benchmarks::workload::{
    build_workload, verify_equivalence,
};

#[global_allocator]
static GLOBAL: TrackingAllocator = TrackingAllocator;

#[derive(Debug, Clone, Serialize)]
struct MemoryMetrics {
    stack_bytes: usize,
    live_heap_bytes: usize,
    peak_heap_bytes: usize,
    alloc_count: usize,
    total_allocated_bytes: usize,
    total_retained_bytes: usize,
    bytes_per_non_ascii_char: f64,
    bytes_per_utf16_delta: f64,
}

#[derive(Debug, Clone, Serialize)]
struct TimingPair {
    baseline_ns: f64,
    /// Interquartile range (Q3 - Q1) of `baseline` sample medians (ns).
    baseline_iqr_ns: f64,
    elias_fano_ns: f64,
    /// Interquartile range (Q3 - Q1) of `elias_fano` sample medians (ns).
    elias_fano_iqr_ns: f64,
    /// `elias_fano_ns / baseline_ns` (< 1.0 means Elias-Fano is faster; > 1.0 means slower).
    ratio: f64,
    /// `baseline_ns / elias_fano_ns` (> 1.0 means Elias-Fano speedup).
    speedup: f64,
}

impl TimingPair {
    fn new(baseline_ns: f64, baseline_iqr_ns: f64, elias_fano_ns: f64, elias_fano_iqr_ns: f64) -> Self {
        let ratio = if baseline_ns > 0.0 { elias_fano_ns / baseline_ns } else { 1.0 };
        let speedup = if elias_fano_ns > 0.0 { baseline_ns / elias_fano_ns } else { 1.0 };
        Self { baseline_ns, baseline_iqr_ns, elias_fano_ns, elias_fano_iqr_ns, ratio, speedup }
    }
}

#[derive(Debug, Clone, Serialize)]
struct FixtureReport {
    id: String,
    group: FixtureGroup,
    description: String,
    stats: FixtureStats,
    ast_span_count: usize,
    comment_span_count: usize,
    lookup_sample_count: usize,
    memory_baseline: MemoryMetrics,
    memory_elias_fano: MemoryMetrics,
    /// `elias_fano.total_retained_bytes / baseline.total_retained_bytes`
    memory_retained_ratio: f64,
    /// `elias_fano.peak_heap_bytes / baseline.peak_heap_bytes`
    memory_peak_ratio: f64,
    /// `Utf8ToUtf16::new` total build time (ns).
    build: TimingPair,
    /// Stateful `Utf8ToUtf16Converter::convert_offset` on ascending offsets (ns / lookup).
    ascending_lookup_per_op: TimingPair,
    /// Stateful `Utf8ToUtf16Converter::convert_offset` on random offsets (ns / lookup).
    random_converter_per_op: TimingPair,
    /// Stateless `utf16_offset` random lookup (ns / lookup).
    random_stateless_per_op: TimingPair,
    /// Reverse lookup `utf8_offset` on random UTF-16 offsets (ns / lookup).
    reverse_random_per_op: TimingPair,
    /// Reverse lookup `utf8_offset` on ascending UTF-16 offsets (ns / lookup).
    reverse_ascending_per_op: TimingPair,
    /// Conversion of all real `oxc_parser` AST + comment spans (total ns).
    ast_spans_convert_total: TimingPair,
    /// End-to-end: `Parser::parse` + `Utf8ToUtf16::new` + `VisitMut` AST + comment conversion (total ns).
    e2e_parse_and_convert_total: TimingPair,
}

const TARGET_TRIPLE: &str = env!("TARGET");

#[derive(Debug, Serialize)]
struct FullReport {
    target_triple: String,
    rustc_target_bmi2: bool,
    rustc_target_popcnt: bool,
    baseline_struct_size: usize,
    elias_fano_struct_size: usize,
    baseline_converter_size: usize,
    elias_fano_converter_size: usize,
    fixtures: Vec<FixtureReport>,
}

fn median_and_iqr(timings: &mut [f64]) -> (f64, f64) {
    timings.sort_by(|a, b| a.total_cmp(b));
    let n = timings.len();
    let median = timings[n / 2];
    let q1 = timings[n / 4];
    let q3 = timings[(3 * n) / 4];
    (median, q3 - q1)
}

/// Measure `f_base` and `f_ef` over `samples` interleaved batches (alternating which
/// implementation runs first on each round) and return median + IQR divided by `divisor`.
fn bench_pair_interleaved(
    min_batch_time: Duration,
    samples: usize,
    divisor: f64,
    mut f_base: impl FnMut(),
    mut f_ef: impl FnMut(),
) -> TimingPair {
    // Interleaved warmup
    let warm_start = Instant::now();
    let mut iters = 0usize;
    while warm_start.elapsed() < Duration::from_millis(20) && iters < 200 {
        f_base();
        f_ef();
        iters += 1;
    }

    // Calibrate iterations per sample independently for each implementation
    let t0 = Instant::now();
    f_base();
    let single_base = t0.elapsed().max(Duration::from_nanos(1));
    let iters_base = ((min_batch_time.as_nanos() / single_base.as_nanos()) as usize).clamp(1, 50_000);

    let t1 = Instant::now();
    f_ef();
    let single_ef = t1.elapsed().max(Duration::from_nanos(1));
    let iters_ef = ((min_batch_time.as_nanos() / single_ef.as_nanos()) as usize).clamp(1, 50_000);

    let mut base_timings = Vec::with_capacity(samples);
    let mut ef_timings = Vec::with_capacity(samples);
    for round in 0..samples {
        if round % 2 == 0 {
            let start = Instant::now();
            for _ in 0..iters_base {
                f_base();
            }
            base_timings.push(start.elapsed().as_nanos() as f64 / iters_base as f64 / divisor);

            let start = Instant::now();
            for _ in 0..iters_ef {
                f_ef();
            }
            ef_timings.push(start.elapsed().as_nanos() as f64 / iters_ef as f64 / divisor);
        } else {
            let start = Instant::now();
            for _ in 0..iters_ef {
                f_ef();
            }
            ef_timings.push(start.elapsed().as_nanos() as f64 / iters_ef as f64 / divisor);

            let start = Instant::now();
            for _ in 0..iters_base {
                f_base();
            }
            base_timings.push(start.elapsed().as_nanos() as f64 / iters_base as f64 / divisor);
        }
    }

    let (base_med, base_iqr) = median_and_iqr(&mut base_timings);
    let (ef_med, ef_iqr) = median_and_iqr(&mut ef_timings);
    TimingPair::new(base_med, base_iqr, ef_med, ef_iqr)
}

fn measure_memory(fixture: &Fixture) -> (MemoryMetrics, MemoryMetrics) {
    let na = fixture.stats.non_ascii_chars.max(1) as f64;
    let deltas = fixture.stats.utf16_delta_total.max(1) as f64;

    let (base_idx, base_alloc) = measure_alloc(|| baseline::Utf8ToUtf16::new(&fixture.source));
    let base_stack = std::mem::size_of::<baseline::Utf8ToUtf16>();
    let base_total = base_stack + base_alloc.live_bytes;
    let mem_base = MemoryMetrics {
        stack_bytes: base_stack,
        live_heap_bytes: base_alloc.live_bytes,
        peak_heap_bytes: base_alloc.peak_bytes,
        alloc_count: base_alloc.alloc_count,
        total_allocated_bytes: base_alloc.total_allocated_bytes,
        total_retained_bytes: base_total,
        bytes_per_non_ascii_char: if fixture.stats.non_ascii_chars > 0 {
            base_alloc.live_bytes as f64 / na
        } else {
            0.0
        },
        bytes_per_utf16_delta: if fixture.stats.utf16_delta_total > 0 {
            base_alloc.live_bytes as f64 / deltas
        } else {
            0.0
        },
    };
    drop(base_idx);

    let (ef_idx, ef_alloc) = measure_alloc(|| elias_fano::Utf8ToUtf16::new(&fixture.source));
    let ef_stack = std::mem::size_of::<elias_fano::Utf8ToUtf16>();
    let ef_total = ef_stack + ef_alloc.live_bytes;
    let mem_ef = MemoryMetrics {
        stack_bytes: ef_stack,
        live_heap_bytes: ef_alloc.live_bytes,
        peak_heap_bytes: ef_alloc.peak_bytes,
        alloc_count: ef_alloc.alloc_count,
        total_allocated_bytes: ef_alloc.total_allocated_bytes,
        total_retained_bytes: ef_total,
        bytes_per_non_ascii_char: if fixture.stats.non_ascii_chars > 0 {
            ef_alloc.live_bytes as f64 / na
        } else {
            0.0
        },
        bytes_per_utf16_delta: if fixture.stats.utf16_delta_total > 0 {
            ef_alloc.live_bytes as f64 / deltas
        } else {
            0.0
        },
    };
    drop(ef_idx);

    (mem_base, mem_ef)
}

fn benchmark_fixture(fixture: &Fixture) -> FixtureReport {
    let workload = build_workload(fixture);
    verify_equivalence(fixture, &workload);

    let (mem_base, mem_ef) = measure_memory(fixture);

    let batch_short = Duration::from_millis(8);
    let batch_e2e = Duration::from_millis(20);
    let samples = 9usize;
    let e2e_samples = 5usize;

    // 1. Build time
    let build = bench_pair_interleaved(
        batch_short,
        samples,
        1.0,
        || {
            black_box(baseline::Utf8ToUtf16::new(black_box(&fixture.source)));
        },
        || {
            black_box(elias_fano::Utf8ToUtf16::new(black_box(&fixture.source)));
        },
    );

    // Prebuild indices for lookup benchmarks
    let base_idx = baseline::Utf8ToUtf16::new(&fixture.source);
    let ef_idx = elias_fano::Utf8ToUtf16::new(&fixture.source);
    let n_ops = workload.ascending_utf8_offsets.len().max(1) as f64;

    // 2. Ascending iterative lookup via converter
    let ascending_lookup_per_op = bench_pair_interleaved(
        batch_short,
        samples,
        n_ops,
        || {
            let mut acc = 0u64;
            if let Some(mut conv) = base_idx.converter() {
                for &off in &workload.ascending_utf8_offsets {
                    let mut v = off;
                    conv.convert_offset(&mut v);
                    acc = acc.wrapping_add(u64::from(v));
                }
            } else {
                for &off in &workload.ascending_utf8_offsets {
                    acc = acc.wrapping_add(u64::from(off));
                }
            }
            black_box(acc);
        },
        || {
            let mut acc = 0u64;
            if let Some(mut conv) = ef_idx.converter() {
                for &off in &workload.ascending_utf8_offsets {
                    let mut v = off;
                    conv.convert_offset(&mut v);
                    acc = acc.wrapping_add(u64::from(v));
                }
            } else {
                for &off in &workload.ascending_utf8_offsets {
                    acc = acc.wrapping_add(u64::from(off));
                }
            }
            black_box(acc);
        },
    );

    // 3. Random lookup via stateful converter
    let random_converter_per_op = bench_pair_interleaved(
        batch_short,
        samples,
        n_ops,
        || {
            let mut acc = 0u64;
            if let Some(mut conv) = base_idx.converter() {
                for &off in &workload.random_utf8_offsets {
                    let mut v = off;
                    conv.convert_offset(&mut v);
                    acc = acc.wrapping_add(u64::from(v));
                }
            } else {
                for &off in &workload.random_utf8_offsets {
                    acc = acc.wrapping_add(u64::from(off));
                }
            }
            black_box(acc);
        },
        || {
            let mut acc = 0u64;
            if let Some(mut conv) = ef_idx.converter() {
                for &off in &workload.random_utf8_offsets {
                    let mut v = off;
                    conv.convert_offset(&mut v);
                    acc = acc.wrapping_add(u64::from(v));
                }
            } else {
                for &off in &workload.random_utf8_offsets {
                    acc = acc.wrapping_add(u64::from(off));
                }
            }
            black_box(acc);
        },
    );

    // 4. Random lookup via stateless utf16_offset
    let random_stateless_per_op = bench_pair_interleaved(
        batch_short,
        samples,
        n_ops,
        || {
            let mut acc = 0u64;
            for &off in &workload.random_utf8_offsets {
                acc = acc.wrapping_add(u64::from(base_idx.utf16_offset(off)));
            }
            black_box(acc);
        },
        || {
            let mut acc = 0u64;
            for &off in &workload.random_utf8_offsets {
                acc = acc.wrapping_add(u64::from(ef_idx.utf16_offset(off)));
            }
            black_box(acc);
        },
    );

    // 5. Reverse lookup (UTF-16 -> UTF-8): random
    let reverse_random_per_op = bench_pair_interleaved(
        batch_short,
        samples,
        n_ops,
        || {
            let mut acc = 0u64;
            for &off in &workload.random_utf16_offsets {
                acc = acc.wrapping_add(u64::from(base_idx.utf8_offset(off)));
            }
            black_box(acc);
        },
        || {
            let mut acc = 0u64;
            for &off in &workload.random_utf16_offsets {
                acc = acc.wrapping_add(u64::from(ef_idx.utf8_offset(off)));
            }
            black_box(acc);
        },
    );

    // 6. Reverse lookup (UTF-16 -> UTF-8): ascending
    let reverse_ascending_per_op = bench_pair_interleaved(
        batch_short,
        samples,
        n_ops,
        || {
            let mut acc = 0u64;
            for &off in &workload.ascending_utf16_offsets {
                acc = acc.wrapping_add(u64::from(base_idx.utf8_offset(off)));
            }
            black_box(acc);
        },
        || {
            let mut acc = 0u64;
            for &off in &workload.ascending_utf16_offsets {
                acc = acc.wrapping_add(u64::from(ef_idx.utf8_offset(off)));
            }
            black_box(acc);
        },
    );

    // 7. Real AST + comment span conversion (conversion-only, zero parser noise)
    let ast_spans_convert_total = bench_pair_interleaved(
        batch_short,
        samples,
        1.0,
        || {
            let mut acc = 0u64;
            if let Some(mut conv) = base_idx.converter() {
                for &off in &workload.ast_offsets {
                    let mut v = off;
                    conv.convert_offset(&mut v);
                    acc = acc.wrapping_add(u64::from(v));
                }
                conv.reset();
                for &sp in &workload.comment_spans {
                    let mut s = sp;
                    conv.convert_span(&mut s);
                    acc = acc.wrapping_add(u64::from(s.start) ^ u64::from(s.end));
                }
            }
            black_box(acc);
        },
        || {
            let mut acc = 0u64;
            if let Some(mut conv) = ef_idx.converter() {
                for &off in &workload.ast_offsets {
                    let mut v = off;
                    conv.convert_offset(&mut v);
                    acc = acc.wrapping_add(u64::from(v));
                }
                conv.reset();
                for &sp in &workload.comment_spans {
                    let mut s = sp;
                    conv.convert_span(&mut s);
                    acc = acc.wrapping_add(u64::from(s.start) ^ u64::from(s.end));
                }
            }
            black_box(acc);
        },
    );

    // 8. End-to-end: Parser::parse + Utf8ToUtf16::new + VisitMut AST + comments conversion
    let e2e_parse_and_convert_total = bench_pair_interleaved(
        batch_e2e,
        e2e_samples,
        1.0,
        || {
            let allocator = Allocator::default();
            let mut parsed = Parser::new(&allocator, &fixture.source, fixture.source_type).parse();
            let table = baseline::Utf8ToUtf16::new(&fixture.source);
            if let Some(mut conv) = table.converter() {
                let mut visitor = AstOffsetVisitor(&mut conv);
                visitor.visit_program(&mut parsed.program);
                conv.reset();
                for comment in &mut parsed.program.comments {
                    conv.convert_span(&mut comment.span);
                }
            }
            black_box(&parsed.program);
        },
        || {
            let allocator = Allocator::default();
            let mut parsed = Parser::new(&allocator, &fixture.source, fixture.source_type).parse();
            let table = elias_fano::Utf8ToUtf16::new(&fixture.source);
            if let Some(mut conv) = table.converter() {
                let mut visitor = AstOffsetVisitor(&mut conv);
                visitor.visit_program(&mut parsed.program);
                conv.reset();
                for comment in &mut parsed.program.comments {
                    conv.convert_span(&mut comment.span);
                }
            }
            black_box(&parsed.program);
        },
    );

    let memory_retained_ratio = if mem_base.total_retained_bytes > 0 {
        mem_ef.total_retained_bytes as f64 / mem_base.total_retained_bytes as f64
    } else {
        1.0
    };
    let memory_peak_ratio = if mem_base.peak_heap_bytes > 0 {
        mem_ef.peak_heap_bytes as f64 / mem_base.peak_heap_bytes as f64
    } else {
        1.0
    };

    FixtureReport {
        id: fixture.id.clone(),
        group: fixture.group,
        description: fixture.description.clone(),
        stats: fixture.stats.clone(),
        ast_span_count: workload.ast_offsets.len() / 2,
        comment_span_count: workload.comment_spans.len(),
        lookup_sample_count: workload.ascending_utf8_offsets.len(),
        memory_baseline: mem_base,
        memory_elias_fano: mem_ef,
        memory_retained_ratio,
        memory_peak_ratio,
        build,
        ascending_lookup_per_op,
        random_converter_per_op,
        random_stateless_per_op,
        reverse_random_per_op,
        reverse_ascending_per_op,
        ast_spans_convert_total,
        e2e_parse_and_convert_total,
    }
}

fn main() {
    let mut output_dir = PathBuf::from("results").join(TARGET_TRIPLE);
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--output-dir" && i + 1 < args.len() {
            output_dir = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            i += 1;
        }
    }

    fs::create_dir_all(&output_dir).expect("create output dir");

    let fixtures = load_all_fixtures();
    eprintln!("Loaded {} fixtures. Verifying equivalence and running benchmarks...", fixtures.len());

    let mut reports = Vec::with_capacity(fixtures.len());
    for (idx, fixture) in fixtures.iter().enumerate() {
        eprintln!(
            "[{:2}/{}] {:34} ({:>9} B, {:>7} non-ASCII chars, {:5.2}% bytes)",
            idx + 1,
            fixtures.len(),
            fixture.id,
            fixture.stats.size_bytes,
            fixture.stats.non_ascii_chars,
            fixture.stats.non_ascii_byte_pct,
        );
        reports.push(benchmark_fixture(fixture));
    }

    let full = FullReport {
        target_triple: TARGET_TRIPLE.to_string(),
        rustc_target_bmi2: cfg!(all(target_arch = "x86_64", target_feature = "bmi2")),
        rustc_target_popcnt: cfg!(all(target_arch = "x86_64", target_feature = "popcnt")),
        baseline_struct_size: std::mem::size_of::<baseline::Utf8ToUtf16>(),
        elias_fano_struct_size: std::mem::size_of::<elias_fano::Utf8ToUtf16>(),
        baseline_converter_size: std::mem::size_of::<baseline::Utf8ToUtf16Converter<'_>>(),
        elias_fano_converter_size: std::mem::size_of::<elias_fano::Utf8ToUtf16Converter<'_>>(),
        fixtures: reports,
    };

    // Write JSON
    let json_path = output_dir.join("benchmark_results.json");
    let json = serde_json::to_string_pretty(&full).expect("serialize json");
    fs::write(&json_path, json).expect("write json");

    // Write CSV
    let csv_path = output_dir.join("summary.csv");
    let mut csv = String::from(
        "fixture,group,size_bytes,non_ascii_chars,non_ascii_byte_pct,utf16_deltas,ast_spans,\
         base_heap_B,ef_heap_B,base_peak_B,ef_peak_B,retained_ratio,\
         build_base_us,build_ef_us,build_ratio,\
         asc_base_ns,asc_ef_ns,asc_ratio,\
         rand_stateless_base_ns,rand_stateless_ef_ns,rand_stateless_ratio,\
         rand_conv_base_ns,rand_conv_ef_ns,rand_conv_ratio,\
         rev_rand_base_ns,rev_rand_ef_ns,rev_rand_ratio,\
         ast_base_us,ast_ef_us,ast_ratio,\
         e2e_base_ms,e2e_ef_ms,e2e_ratio\n",
    );
    for r in &full.fixtures {
        csv.push_str(&format!(
            "{},{:?},{},{},{:.4},{},{},{},{},{},{},{:.4},{:.2},{:.2},{:.3},{:.2},{:.2},{:.3},{:.2},{:.2},{:.3},{:.2},{:.2},{:.3},{:.2},{:.2},{:.3},{:.2},{:.2},{:.3},{:.3},{:.3},{:.3}\n",
            r.id,
            r.group,
            r.stats.size_bytes,
            r.stats.non_ascii_chars,
            r.stats.non_ascii_byte_pct,
            r.stats.utf16_delta_total,
            r.ast_span_count,
            r.memory_baseline.live_heap_bytes,
            r.memory_elias_fano.live_heap_bytes,
            r.memory_baseline.peak_heap_bytes,
            r.memory_elias_fano.peak_heap_bytes,
            r.memory_retained_ratio,
            r.build.baseline_ns / 1e3,
            r.build.elias_fano_ns / 1e3,
            r.build.ratio,
            r.ascending_lookup_per_op.baseline_ns,
            r.ascending_lookup_per_op.elias_fano_ns,
            r.ascending_lookup_per_op.ratio,
            r.random_stateless_per_op.baseline_ns,
            r.random_stateless_per_op.elias_fano_ns,
            r.random_stateless_per_op.ratio,
            r.random_converter_per_op.baseline_ns,
            r.random_converter_per_op.elias_fano_ns,
            r.random_converter_per_op.ratio,
            r.reverse_random_per_op.baseline_ns,
            r.reverse_random_per_op.elias_fano_ns,
            r.reverse_random_per_op.ratio,
            r.ast_spans_convert_total.baseline_ns / 1e3,
            r.ast_spans_convert_total.elias_fano_ns / 1e3,
            r.ast_spans_convert_total.ratio,
            r.e2e_parse_and_convert_total.baseline_ns / 1e6,
            r.e2e_parse_and_convert_total.elias_fano_ns / 1e6,
            r.e2e_parse_and_convert_total.ratio,
        ));
    }
    fs::write(&csv_path, csv).expect("write csv");

    println!("Verification passed on all {} fixtures!", full.fixtures.len());
    println!(
        "Target: {} (bmi2={}, popcnt={}) | Struct sizes: Utf8ToUtf16 base={}B ef={}B | Converter base={}B ef={}B",
        full.target_triple,
        full.rustc_target_bmi2,
        full.rustc_target_popcnt,
        full.baseline_struct_size,
        full.elias_fano_struct_size,
        full.baseline_converter_size,
        full.elias_fano_converter_size,
    );
    println!("Wrote {} and {}", json_path.display(), csv_path.display());
}

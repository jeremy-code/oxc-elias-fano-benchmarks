//! Workload extraction, AST span collection via `oxc_parser`, lookup pattern generation,
//! and strict equivalence verification between `baseline` (`Vec<Translation>`) and `elias_fano` (`NonAsciiIndex`).

use oxc_allocator::Allocator;
use oxc_ast_visit::{Visit, VisitMut};
use oxc_parser::Parser;
use oxc_span::Span;

use crate::fixtures::Fixture;
use crate::impls::{baseline, elias_fano};

/// Extracted workloads for a single fixture.
pub struct FixtureWorkload {
    /// Real AST spans in exact `oxc_ast_visit` traversal order.
    pub ast_spans: Vec<Span>,
    /// Real comment spans in source order.
    pub comment_spans: Vec<Span>,
    /// Valid UTF-8 character boundary offsets in ascending order (capped to a representative sample).
    pub ascending_utf8_offsets: Vec<u32>,
    /// Shuffled valid UTF-8 character boundary offsets for random-access benchmarks.
    pub random_utf8_offsets: Vec<u32>,
    /// Valid UTF-16 code-unit boundary offsets in ascending order.
    pub ascending_utf16_offsets: Vec<u32>,
    /// Shuffled valid UTF-16 code-unit boundary offsets for reverse-lookup benchmarks.
    pub random_utf16_offsets: Vec<u32>,
}

struct SpanCollector {
    spans: Vec<Span>,
}

impl<'a> Visit<'a> for SpanCollector {
    fn visit_span(&mut self, span: &Span) {
        self.spans.push(*span);
    }
}

/// Generic `VisitMut` adapter to convert an `oxc_ast::ast::Program` using either converter.
pub struct BaselineProgramConverter<'a, 't> {
    pub converter: &'a mut baseline::Utf8ToUtf16Converter<'t>,
}

impl<'a> VisitMut<'a> for BaselineProgramConverter<'_, '_> {
    fn visit_span(&mut self, span: &mut Span) {
        self.converter.convert_span(span);
    }
}

pub struct EliasFanoProgramConverter<'a, 't> {
    pub converter: &'a mut elias_fano::Utf8ToUtf16Converter<'t>,
}

impl<'a> VisitMut<'a> for EliasFanoProgramConverter<'_, '_> {
    fn visit_span(&mut self, span: &mut Span) {
        self.converter.convert_span(span);
    }
}

/// Deterministic xorshift64* PRNG for reproducible shuffles without extra dependencies.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}

/// Extract AST/comment spans and deterministic lookup patterns for a fixture.
pub fn build_workload(fixture: &Fixture) -> FixtureWorkload {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, &fixture.source, fixture.source_type).parse();

    let mut collector = SpanCollector { spans: Vec::new() };
    collector.visit_program(&parsed.program);
    let ast_spans = collector.spans;
    let comment_spans: Vec<Span> = parsed.program.comments.iter().map(|c| c.span).collect();

    // Collect valid UTF-8 and UTF-16 char boundary offsets (stride-sampled to ~4,096 points for
    // uniform microbenchmark timing across small and multi-MB files).
    let target_samples = 4096usize;
    let approx_chars = fixture.stats.total_chars.max(1);
    let stride = (approx_chars / target_samples).max(1);

    let mut ascending_utf8_offsets = Vec::with_capacity(target_samples + 2);
    let mut ascending_utf16_offsets = Vec::with_capacity(target_samples + 2);

    let mut utf16_pos = 0u32;
    for (idx, (utf8_pos, ch)) in fixture.source.char_indices().enumerate() {
        if idx % stride == 0 {
            ascending_utf8_offsets.push(utf8_pos as u32);
            ascending_utf16_offsets.push(utf16_pos);
        }
        utf16_pos += ch.len_utf16() as u32;
    }
    // Always include EOF boundary
    ascending_utf8_offsets.push(fixture.source.len() as u32);
    ascending_utf16_offsets.push(utf16_pos);

    let mut rng = Rng::new(0x5EED_CAFE_BABE_1234 ^ (fixture.source.len() as u64));
    let mut random_utf8_offsets = ascending_utf8_offsets.clone();
    rng.shuffle(&mut random_utf8_offsets);

    let mut random_utf16_offsets = ascending_utf16_offsets.clone();
    rng.shuffle(&mut random_utf16_offsets);

    FixtureWorkload {
        ast_spans,
        comment_spans,
        ascending_utf8_offsets,
        random_utf8_offsets,
        ascending_utf16_offsets,
        random_utf16_offsets,
    }
}

/// Strictly verify that `baseline` (`main`) and `elias_fano` (`dev/elias-fano`) produce
/// 100% identical outputs for `non_ascii_offsets`, forward lookup, iterative lookup,
/// reverse lookup, and AST + comment span conversion.
pub fn verify_equivalence(fixture: &Fixture, workload: &FixtureWorkload) {
    let base = baseline::Utf8ToUtf16::new(&fixture.source);
    let ef = elias_fano::Utf8ToUtf16::new(&fixture.source);

    assert_eq!(
        base.non_ascii_offsets(),
        ef.non_ascii_offsets(),
        "non_ascii_offsets mismatch on {}",
        fixture.id
    );

    // 1. Stateless random forward & reverse lookups
    for &u8_off in &workload.random_utf8_offsets {
        assert_eq!(
            base.utf16_offset(u8_off),
            ef.utf16_offset(u8_off),
            "utf16_offset mismatch on {} at utf8={u8_off}",
            fixture.id
        );
    }
    for &u16_off in &workload.random_utf16_offsets {
        assert_eq!(
            base.utf8_offset(u16_off),
            ef.utf8_offset(u16_off),
            "utf8_offset mismatch on {} at utf16={u16_off}",
            fixture.id
        );
    }

    // 2. Stateful converter (ascending + random + AST spans)
    match (base.converter(), ef.converter()) {
        (None, None) => {}
        (Some(mut bc), Some(mut ec)) => {
            for &u8_off in &workload.ascending_utf8_offsets {
                let mut a = u8_off;
                let mut b = u8_off;
                bc.convert_offset(&mut a);
                ec.convert_offset(&mut b);
                assert_eq!(a, b, "ascending convert_offset mismatch on {} at {u8_off}", fixture.id);
            }
            for &u8_off in &workload.random_utf8_offsets {
                let mut a = u8_off;
                let mut b = u8_off;
                bc.convert_offset(&mut a);
                ec.convert_offset(&mut b);
                assert_eq!(a, b, "random convert_offset mismatch on {} at {u8_off}", fixture.id);
            }
            bc.reset();
            ec.reset();
            for &sp in &workload.ast_spans {
                let mut sa = sp;
                let mut sb = sp;
                bc.convert_span(&mut sa);
                ec.convert_span(&mut sb);
                assert_eq!(sa, sb, "AST span mismatch on {} at {sp:?}", fixture.id);
            }
            bc.reset();
            ec.reset();
            for &sp in &workload.comment_spans {
                let mut sa = sp;
                let mut sb = sp;
                bc.convert_span(&mut sa);
                ec.convert_span(&mut sb);
                assert_eq!(sa, sb, "comment span mismatch on {} at {sp:?}", fixture.id);
            }
        }
        (a, b) => panic!(
            "converter Some/None mismatch on {}: baseline={} elias_fano={}",
            fixture.id,
            a.is_some(),
            b.is_some()
        ),
    }

    // 3. Also verify `new_with_offset` (BOM = 3 bytes)
    let base_bom = baseline::Utf8ToUtf16::new_with_offset(&fixture.source, 3);
    let ef_bom = elias_fano::Utf8ToUtf16::new_with_offset(&fixture.source, 3);
    assert_eq!(
        base_bom.non_ascii_offsets(),
        ef_bom.non_ascii_offsets(),
        "BOM non_ascii_offsets mismatch on {}",
        fixture.id
    );
    for &u8_off in workload.random_utf8_offsets.iter().take(256) {
        let shifted = u8_off + 3;
        assert_eq!(
            base_bom.utf16_offset(shifted),
            ef_bom.utf16_offset(shifted),
            "BOM utf16_offset mismatch on {} at {shifted}",
            fixture.id
        );
    }
}

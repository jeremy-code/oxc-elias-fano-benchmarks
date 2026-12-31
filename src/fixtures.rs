//! Fixture catalog: existing `oxc` benchmark files, real-world non-ASCII JS/TS
//! (`moment`, `@faker-js/faker`, `iconv-lite`, `@formatjs/intl-displaynames`,
//! `niconicomments`, `otak-lsp`), and deterministic synthetic JS fixtures spanning
//! scripts, densities, sizes, and distributions.

use std::fs;
use std::path::{Path, PathBuf};

use oxc_span::SourceType;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FixtureGroup {
    /// Existing oxc benchmark fixtures (`TestFiles::complicated()`).
    OxcExisting,
    /// Real-world internationalized JS/TS files.
    RealWorld,
    /// Deterministically generated valid JavaScript covering controlled axes.
    Synthetic,
}

#[derive(Debug, Clone, Serialize)]
pub struct FixtureStats {
    pub size_bytes: usize,
    pub total_chars: usize,
    pub non_ascii_chars: usize,
    pub non_ascii_bytes: usize,
    pub non_ascii_byte_pct: f64,
    pub utf16_delta_total: usize,
    pub two_byte_chars: usize,
    pub three_byte_chars: usize,
    pub four_byte_chars: usize,
}

#[derive(Debug, Clone)]
pub struct Fixture {
    pub id: String,
    pub group: FixtureGroup,
    pub description: String,
    pub source_type: SourceType,
    pub source: String,
    pub stats: FixtureStats,
}

impl Fixture {
    pub fn from_source(
        id: impl Into<String>,
        group: FixtureGroup,
        description: impl Into<String>,
        source_type: SourceType,
        source: String,
    ) -> Self {
        let stats = compute_stats(&source);
        Self {
            id: id.into(),
            group,
            description: description.into(),
            source_type,
            source,
            stats,
        }
    }
}

pub fn compute_stats(source: &str) -> FixtureStats {
    let size_bytes = source.len();
    let mut total_chars = 0usize;
    let mut non_ascii_chars = 0usize;
    let mut non_ascii_bytes = 0usize;
    let mut utf16_delta_total = 0usize;
    let mut two_byte_chars = 0usize;
    let mut three_byte_chars = 0usize;
    let mut four_byte_chars = 0usize;

    for ch in source.chars() {
        total_chars += 1;
        let len8 = ch.len_utf8();
        if len8 > 1 {
            non_ascii_chars += 1;
            non_ascii_bytes += len8;
            let len16 = ch.len_utf16();
            utf16_delta_total += len8 - len16;
            match len8 {
                2 => two_byte_chars += 1,
                3 => three_byte_chars += 1,
                4 => four_byte_chars += 1,
                _ => {}
            }
        }
    }

    let non_ascii_byte_pct = if size_bytes == 0 {
        0.0
    } else {
        (non_ascii_bytes as f64 / size_bytes as f64) * 100.0
    };

    FixtureStats {
        size_bytes,
        total_chars,
        non_ascii_chars,
        non_ascii_bytes,
        non_ascii_byte_pct,
        utf16_delta_total,
        two_byte_chars,
        three_byte_chars,
        four_byte_chars,
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load_file_if_present(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// Load all fixtures (oxc existing + real-world + synthetic).
pub fn load_all_fixtures() -> Vec<Fixture> {
    let root = repo_root();
    let mut fixtures = Vec::new();

    // 1. Existing oxc benchmark fixtures (`TestFiles::complicated()`)
    let oxc_files = [
        (
            "oxc/checker.ts",
            "checker.ts",
            "TypeScript compiler checker (sole file in bench_estree)",
        ),
        ("oxc/App.tsx", "App.tsx", "Excalidraw App.tsx"),
        (
            "oxc/RadixUIAdoptionSection.jsx",
            "RadixUIAdoptionSection.jsx",
            "Small JSX component",
        ),
        ("oxc/pdf.mjs", "pdf.mjs", "pdfjs-dist build (class-heavy)"),
        ("oxc/antd.js", "antd.js", "Ant Design ES5 bundle (6.7 MB)"),
        (
            "oxc/binder.ts",
            "binder.ts",
            "TypeScript compiler binder (pure ASCII)",
        ),
        (
            "oxc/kitchen-sink.tsx",
            "kitchen-sink.tsx",
            "oxc synthetic kitchen-sink TSX",
        ),
    ];
    for (id, filename, desc) in oxc_files {
        let path = root.join("fixtures/oxc").join(filename);
        if let Some(source) = load_file_if_present(&path) {
            let st = SourceType::from_path(filename).unwrap_or_default();
            fixtures.push(Fixture::from_source(
                id,
                FixtureGroup::OxcExisting,
                desc,
                st,
                source,
            ));
        } else {
            eprintln!(
                "Warning: missing oxc fixture '{}' (run `just fetch` or `./scripts/fetch_fixtures.sh` to download)",
                path.display()
            );
        }
    }

    // 2. Real-world non-ASCII JS/TS fixtures
    let real_files = [
        (
            "real/moment-locales.js",
            "moment-locales.js",
            "moment@2.29.1 all locales (mixed scripts)",
        ),
        (
            "real/faker-en.js",
            "faker-en.js",
            "@faker-js/faker en locale (sparse 0.2%)",
        ),
        (
            "real/faker-fr.js",
            "faker-fr.js",
            "@faker-js/faker fr locale (accented Latin 4.9%)",
        ),
        (
            "real/faker-cs_CZ.js",
            "faker-cs_CZ.js",
            "@faker-js/faker cs_CZ locale (accented Latin 21.4%)",
        ),
        (
            "real/faker-zh_CN.js",
            "faker-zh_CN.js",
            "@faker-js/faker zh_CN locale (CJK 3-byte 47.5%)",
        ),
        (
            "real/faker-ja.js",
            "faker-ja.js",
            "@faker-js/faker ja locale (CJK 3-byte 59.1%)",
        ),
        (
            "real/faker-ru.js",
            "faker-ru.js",
            "@faker-js/faker ru locale (Cyrillic 2-byte 84.7%)",
        ),
        (
            "real/faker-th.js",
            "faker-th.js",
            "@faker-js/faker th locale (Thai 3-byte 93.7%)",
        ),
        (
            "real/iconv-lite-sbcs-data-generated.js",
            "iconv-lite-sbcs-data-generated.js",
            "iconv-lite@0.7.4 SBCS tables (mixed 2-/3-byte 71.9%)",
        ),
        (
            "real/intl-displaynames-th.js",
            "intl-displaynames-th.js",
            "@formatjs/intl-displaynames th locale (Thai 3-byte 54.8%)",
        ),
        (
            "real/intl-displaynames-ff-Adlm-BF.js",
            "intl-displaynames-ff-Adlm-BF.js",
            "@formatjs/intl-displaynames ff-Adlm-BF locale (Adlam 4-byte 65.5%)",
        ),
        (
            "real/intl-displaynames-zh-Hant-HK.js",
            "intl-displaynames-zh-Hant-HK.js",
            "@formatjs/intl-displaynames zh-Hant-HK locale (CJK 3-byte 36.8%)",
        ),
        (
            "real/niconicomments-BaseComment.ts",
            "niconicomments-BaseComment.ts",
            "niconicomments@v0.5.0 BaseComment.ts (Japanese comments 8.9%)",
        ),
        (
            "real/otak-lsp-extension.ts",
            "otak-lsp-extension.ts",
            "otak-lsp@v1.0.37 extension.ts (Japanese comments & strings 24.0%)",
        ),
    ];
    for (id, filename, desc) in real_files {
        let path = root.join("fixtures/real").join(filename);
        if let Some(source) = load_file_if_present(&path) {
            let st = if filename.ends_with(".ts") || filename.ends_with(".tsx") {
                SourceType::from_path(filename).unwrap_or_default()
            } else {
                SourceType::mjs()
            };
            fixtures.push(Fixture::from_source(
                id,
                FixtureGroup::RealWorld,
                desc,
                st,
                source,
            ));
        } else {
            eprintln!(
                "Warning: missing real-world fixture '{}' (run `just fetch` or `./scripts/fetch_fixtures.sh` to download)",
                path.display()
            );
        }
    }

    // 3. Deterministic synthetic JS fixtures (valid JS so oxc_parser parses every file!)
    fixtures.extend(generate_synthetic_fixtures());

    fixtures
}

/// Generate a curated subset of fixtures suitable for quick Criterion runs.
pub fn load_criterion_fixtures() -> Vec<Fixture> {
    let keep = [
        "oxc/checker.ts",
        "oxc/antd.js",
        "real/moment-locales.js",
        "real/faker-cs_CZ.js",
        "real/faker-zh_CN.js",
        "real/faker-th.js",
        "real/intl-displaynames-ff-Adlm-BF.js",
        "real/otak-lsp-extension.ts",
        "synth/ascii-large-2mb.js",
        "synth/latin-sparse-large-2mb.js",
        "synth/latin-dense-large-2mb.js",
        "synth/cjk-sparse-large-2mb.js",
        "synth/cjk-dense-large-2mb.js",
        "synth/emoji-dense-100kb.js",
        "synth/clustered-tail-500kb.js",
    ];
    load_all_fixtures()
        .into_iter()
        .filter(|f| keep.contains(&f.id.as_str()))
        .collect()
}

fn generate_synthetic_fixtures() -> Vec<Fixture> {
    let js = SourceType::mjs();
    vec![
        // ASCII-only controls
        Fixture::from_source(
            "synth/ascii-small-4kb.js",
            FixtureGroup::Synthetic,
            "Pure ASCII JS (4 KB control)",
            js,
            gen_uniform_js(4 * 1024, "", 0),
        ),
        Fixture::from_source(
            "synth/ascii-large-2mb.js",
            FixtureGroup::Synthetic,
            "Pure ASCII JS (2 MB control)",
            js,
            gen_uniform_js(2 * 1024 * 1024, "", 0),
        ),
        // Accented Latin (2-byte UTF-8, 1 delta/char)
        Fixture::from_source(
            "synth/latin-sparse-small-4kb.js",
            FixtureGroup::Synthetic,
            "Accented Latin sparse (~1% bytes, 4 KB)",
            js,
            gen_uniform_js(4 * 1024, "é", 12),
        ),
        Fixture::from_source(
            "synth/latin-sparse-large-2mb.js",
            FixtureGroup::Synthetic,
            "Accented Latin sparse (~1% bytes, 2 MB)",
            js,
            gen_uniform_js(2 * 1024 * 1024, "é", 12),
        ),
        Fixture::from_source(
            "synth/latin-dense-small-4kb.js",
            FixtureGroup::Synthetic,
            "Accented Latin dense (~81% bytes, 4 KB)",
            js,
            gen_dense_js(4 * 1024, "éàüñçöîêôâÉÀÜÑÇÖÎÊÔÂ"),
        ),
        Fixture::from_source(
            "synth/latin-dense-large-2mb.js",
            FixtureGroup::Synthetic,
            "Accented Latin dense (~77% bytes, 2 MB)",
            js,
            gen_dense_js(2 * 1024 * 1024, "éàüñçöîêôâÉÀÜÑÇÖÎÊÔÂ"),
        ),
        // CJK (3-byte UTF-8, 2 deltas/char)
        Fixture::from_source(
            "synth/cjk-sparse-small-4kb.js",
            FixtureGroup::Synthetic,
            "CJK 3-byte sparse (~1% bytes, 4 KB)",
            js,
            gen_uniform_js(4 * 1024, "漢", 18),
        ),
        Fixture::from_source(
            "synth/cjk-sparse-large-2mb.js",
            FixtureGroup::Synthetic,
            "CJK 3-byte sparse (~1% bytes, 2 MB)",
            js,
            gen_uniform_js(2 * 1024 * 1024, "漢", 18),
        ),
        Fixture::from_source(
            "synth/cjk-dense-small-4kb.js",
            FixtureGroup::Synthetic,
            "CJK 3-byte dense (~88% bytes, 4 KB)",
            js,
            gen_dense_js(4 * 1024, "日本語のテスト文字列漢字仮名交じり文性能測定"),
        ),
        Fixture::from_source(
            "synth/cjk-dense-large-2mb.js",
            FixtureGroup::Synthetic,
            "CJK 3-byte dense (~85% bytes, 2 MB)",
            js,
            gen_dense_js(
                2 * 1024 * 1024,
                "日本語のテスト文字列漢字仮名交じり文性能測定",
            ),
        ),
        // Emoji / Surrogate Pairs (4-byte UTF-8 -> 2 UTF-16 code units, 2 deltas/char)
        Fixture::from_source(
            "synth/emoji-sparse-100kb.js",
            FixtureGroup::Synthetic,
            "Emoji 4-byte sparse (~1% bytes, 100 KB)",
            js,
            gen_uniform_js(100 * 1024, "🚀", 24),
        ),
        Fixture::from_source(
            "synth/emoji-dense-100kb.js",
            FixtureGroup::Synthetic,
            "Emoji 4-byte dense (~80% bytes, 100 KB)",
            js,
            gen_dense_js(100 * 1024, "🚀🔥🎉✨🧠⚡🛠️📦🌍🎯"),
        ),
        // Adversarial / Skewed Distributions
        Fixture::from_source(
            "synth/clustered-tail-500kb.js",
            FixtureGroup::Synthetic,
            "95% ASCII + dense CJK cluster at tail (500 KB)",
            js,
            gen_clustered_js(500 * 1024, false),
        ),
        Fixture::from_source(
            "synth/clustered-head-500kb.js",
            FixtureGroup::Synthetic,
            "Dense CJK cluster at head + 95% ASCII (500 KB)",
            js,
            gen_clustered_js(500 * 1024, true),
        ),
        Fixture::from_source(
            "synth/single-char-early-500kb.js",
            FixtureGroup::Synthetic,
            "Single CJK char near start of 500 KB ASCII file",
            js,
            gen_single_char_early_js(500 * 1024),
        ),
    ]
}

/// Generates valid JS with `every_n_lines` having a non-ASCII token (or pure ASCII when `every_n_lines == 0`).
fn gen_uniform_js(target_bytes: usize, non_ascii_token: &str, every_n_lines: usize) -> String {
    let mut out = String::with_capacity(target_bytes + 256);
    out.push_str("export const records = [\n");
    let mut idx = 0usize;
    while out.len() + 64 < target_bytes {
        if every_n_lines > 0 && idx % every_n_lines == 0 {
            out.push_str(&format!(
                "  {{ id: {idx}, label: \"item_{idx}_{non_ascii_token}_val\" }},\n"
            ));
        } else {
            out.push_str(&format!(
                "  {{ id: {idx}, label: \"item_{idx}_ascii_val\" }},\n"
            ));
        }
        idx += 1;
    }
    out.push_str("];\n");
    out
}

/// Generates valid JS where ~50-65% of bytes are non-ASCII strings/comments.
fn gen_dense_js(target_bytes: usize, payload: &str) -> String {
    let mut out = String::with_capacity(target_bytes + 256);
    out.push_str("export const table = [\n");
    let mut idx = 0usize;
    while out.len() + payload.len() + 32 < target_bytes {
        out.push_str(&format!("  \"{payload}_{idx}\",\n"));
        idx += 1;
    }
    out.push_str("];\n");
    out
}

/// Generates a 500 KB JS file where 95% is pure ASCII and 5% is a dense CJK cluster at head or tail.
fn gen_clustered_js(target_bytes: usize, at_head: bool) -> String {
    let ascii_target = (target_bytes * 95) / 100;
    let cjk_target = target_bytes - ascii_target;
    let mut out = String::with_capacity(target_bytes + 256);
    out.push_str("export const data = [\n");

    let push_cjk = |buf: &mut String, limit: usize| {
        let start = buf.len();
        let mut i = 0usize;
        while buf.len() - start < limit {
            buf.push_str(&format!("  \"日本語データ項目_{i}_漢字仮名文字列\",\n"));
            i += 1;
        }
    };
    let push_ascii = |buf: &mut String, limit: usize| {
        let start = buf.len();
        let mut i = 0usize;
        while buf.len() - start < limit {
            buf.push_str(&format!(
                "  \"ascii_record_entry_{i}_standard_identifier\",\n"
            ));
            i += 1;
        }
    };

    if at_head {
        push_cjk(&mut out, cjk_target);
        push_ascii(&mut out, ascii_target);
    } else {
        push_ascii(&mut out, ascii_target);
        push_cjk(&mut out, cjk_target);
    }
    out.push_str("];\n");
    out
}

/// Generates a 500 KB pure-ASCII JS file with a single 3-byte CJK character near byte offset 32.
fn gen_single_char_early_js(target_bytes: usize) -> String {
    let mut out = String::with_capacity(target_bytes + 256);
    out.push_str("// header comment with 漢\nexport const items = [\n");
    let mut i = 0usize;
    while out.len() + 48 < target_bytes {
        out.push_str(&format!("  {{ id: {i}, key: \"record_{i}\" }},\n"));
        i += 1;
    }
    out.push_str("];\n");
    out
}

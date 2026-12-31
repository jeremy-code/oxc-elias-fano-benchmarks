# `oxc-elias-fano-benchmarks`: Code Review, Impact Analysis & Benchmark Report

Comprehensive review and benchmark suite evaluating the Elias-Fano `NonAsciiIndex` replacement for `oxc`'s UTF-8-to-UTF-16 offset conversion (`jeremy-code/oxc`, branch `dev/elias-fano` at commit `8ebcf3752b7f` — including `BLOCK_SIZE = 128`, simplified `count_deltas`, `advance_to` `trailing_zeros` fast path, `seek_range` leading-ASCII fast path, `utf8_offset` trailing-ASCII fast path, and pre-merge hardening fixes — vs. its pre-Elias-Fano upstream base at commit `d791631d40`).

## Running This Benchmark Suite Locally

### Prerequisites

- Rust `1.99.0+` (`cargo`, `rustc`)
- [just](https://github.com/casey/just)
- `curl` (to fetch the 7 upstream `oxc` fixtures and 14 real-world non-ASCII fixtures from [jsDelivr](https://www.jsdelivr.com/))
- Python 3, [cogapp](https://pypi.org/project/cogapp/) (if updating README.md)

### Quickstart

```bash
# List all recipes
just

# Fetch fixtures, verify equivalence, run exact memory + latency benchmarks, writes results/<target-triple>/benchmark_results.json & summary.csv
just report

# Regenerate all README.md benchmark tables from results/<target-triple>/benchmark_results.json
just readme

# Run Criterion microbenchmarks (HTML reports in target/criterion/)
just criterion

just test # Run all unit tests for BitVec, EliasFano, and NonAsciiIndex
```

## Executive Summary

Replacing `Vec<Translation>` (8 bytes per non-ASCII character, doubling capacity up to 16 bytes/char) with a quasi-succinct Elias-Fano index (`NonAsciiIndex`) in `crates/oxc_data_structures` is primarily a **memory optimization** delivering **68.8%–100% live heap reduction (up to 21.4× smaller)** and 100% equivalence across all 36 test fixtures (including BOM offset mode). On ascending AST conversion, it matches `main` on `oxc`'s own fixtures (`1.007×` ARM64 / `1.053×` x86-64), delivers large speedups on multi-MB dense files (`0.22×–0.33×`) and random converter lookups (`0.774×–0.842×`), and trades a modest slowdown on L2-resident real-world locale bundles (`1.099×` ARM64 / `1.152×` x86-64 AST Convert across the 14 real-world fixtures, `+50.0 µs` / `1.014×` summed E2E on ARM64 and `+357.0 µs` / `1.086×` on x86-64):

<!--[[[cog
import pathlib, sys; sys.path.insert(0, str(pathlib.Path(cog.inFile).resolve().parent / "scripts"))
import readme_tables
cog.outl(readme_tables.executive_summary_table())
]]]-->
| Platform & Fixture Slice | Build | AscLookup | AST Convert | RandConv | RandStateless | RevRand | E2E Parse+Conv |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| **ARM64 Default** (`aarch64-apple-darwin`) — All (36 / 33) | **0.846×** | 1.268× | **0.918×** | **0.774×** | 1.452× | 3.320× | **0.982×** |
| ↳ `oxc` existing (7 / 6) | **0.555×** | 1.092× | 1.007× | 1.204× | 1.158× | 2.257× | **0.997×** |
| ↳ Real-world (14) | **0.964×** | 1.973× | 1.099× | **0.710×** | 1.716× | 4.656× | 1.022× |
| ↳ Synthetic (15 / 13) | **0.913×** | **0.844×** | **0.724×** | **0.693×** | 1.348× | 2.757× | **0.939×** |
| **x86-64 Default** (`x86_64-unknown-linux-gnu`, SSE2) — All (36 / 33) | 1.382× | 1.401× | **0.940×** | **0.842×** | 1.551× | 3.675× | 1.029× |
| ↳ `oxc` existing (7 / 6) | 1.246× | 1.176× | 1.053× | 1.330× | 1.238× | 2.635× | 1.012× |
| ↳ Real-world (14) | 1.366× | 2.179× | 1.152× | **0.767×** | 1.799× | 5.008× | 1.104× |
| ↳ Synthetic (15 / 13) | 1.467× | **0.944×** | **0.717×** | **0.754×** | 1.467× | 3.071× | **0.970×** |
<!--[[[end]]]-->

_(Geometric means of `elias_fano / main`; `< 1.00×` = Elias-Fano is faster. Counts shown as `all / non-ASCII`; Build and E2E use all fixtures in each slice, while lookup and AST Convert columns exclude pure-ASCII fixtures. Both implementations use verbatim `oxc` `Utf8ToUtf16Converter` hot paths and ascending `convert_program` traversal.)_ Notice how the overall `0.918×–0.940×` `AST Convert` geomean is driven by the synthetic dense files (`0.717×–0.724×`, especially the two 2 MB dense files at `0.22×–0.33×`; excluding those two gives `0.985×` ARM64 / `1.029×` x86-64). On the 14 real-world fixtures, ARM64 has 5 `> 5%` faster, 3 within ±5%, and 6 `> 5%` slower (x86-64: 4 / 3 / 7), with summed AST Convert `433.6 → 525.9 µs` on ARM64 and `399.8 → 495.8 µs` on x86-64 (summed Build + AST Convert: `1.030×` ARM64 / `1.251×` x86-64).

Key highlights from the 36-fixture evaluation on `dev/elias-fano` (`8ebcf3752b7f`):

- **Real-world non-ASCII in both strings and TypeScript comments**: Across all 14 real-world JS/TS fixtures — including locale tables (`moment`, `@faker-js/faker`, `@formatjs/intl-displaynames` with 4-byte Adlam surrogate pairs), encoding tables (`iconv-lite`), and Japanese-commented TypeScript (`niconicomments-BaseComment.ts`, `otak-lsp-extension.ts`) — Elias-Fano cuts live heap by **80.5%–95.3%** and speeds up AST span conversion on both `otak-lsp-extension.ts` (`0.87×` ARM64 / `0.92×` SSE2) and `intl-displaynames-ff-Adlm-BF.js` (`0.79×` ARM64 / `0.73×` SSE2), while keeping `niconicomments-BaseComment.ts` at parity (`0.96×` ARM64 / `1.01×` SSE2).

- **Random converter lookups (`RandConv`) are 16%–23% faster overall**: `0.774×` on ARM64 and `0.842×` on x86-64 SSE2. Adding the `seek_range` leading-ASCII fast path (`cursor_after_first()`) keeps single-non-ASCII files fast (`oxc/checker.ts` `3.3 ns` ARM64 / `2.8 ns` SSE2, `oxc/pdf.mjs` `0.9 ns` ARM64 / `0.9 ns` SSE2) while dense files run up to 5×–11× faster (`latin-dense-large-2mb` `0.18×` ARM64 / `0.09×` SSE2).

- **Reverse lookups (`RevRand`) drop 10%–14% vs. prior `dev/elias-fano` and 10×+ on trailing-ASCII files**: to `3.320×` vs. `main` on ARM64 and `3.675×` vs. `main` on x86-64 SSE2. Adding the `utf8_offset` trailing-ASCII fast path keeps `clustered-head-500kb.js` at **`3.2 ns`** (`0.20×` on ARM64) and **`3.0 ns`** (`0.20×` on x86-64 SSE2), and `single-char-early-500kb.js` at `2.0 ns` on both architectures.

- **`advance_to` `trailing_zeros` fast path**: Avoiding `select_zero_after` when `local_cursor.word` already sits at or past the target bucket brings `AscLookup` to `1.268×` on ARM64 and `1.401×` on x86-64 SSE2, adding only 5 lines with no extra `count_ones()` or loop duplication.

- **Large sparse-file build regression reduced (resolved on ARM64, `BLOCK_SIZE = 512 → 128`)**: Build time averages **`0.846×`** on ARM64 (\~15% faster than `main`) and **`1.382×`** on x86-64 SSE2, with pure-ASCII files **2.3×–2.9× faster on ARM64** (`0.34×–0.44×`) and large sparse files near parity on ARM64 (`0.92×–1.05×` ARM64; `1.74×–1.79×` on the reference x86-64 SSE2 VM).

Remaining trade-offs:

1. **Reverse lookup (`utf8_offset` / `convert_offset_back`) is 1.57×–9.68× slower** on non-ASCII files outside leading/trailing ASCII regions (excluding `pdf.mjs`, `clustered-head-500kb.js`, and `clustered-tail-500kb.js`, which are `0.20×–0.97×`) because `partition_point_by_index` scans up to `SKIP_QUANTUM = 256` elements after jumping via `forward_pointers`. In practice, `convert_offset_back` is only invoked per reported diagnostic, autofix, and suggestion in `oxlint` JS plugins (never per AST node or token), so ~90 ns per lookup is negligible.

2. **L2-resident mixed/CJK locale files (50–444 KB) with short non-ASCII runs show ascending AST conversion slowdowns on both architectures**: on ARM64 (`moment-locales` `1.27×`, `faker-ja` `1.58×`, `faker-zh_CN` `1.60×`, `intl-displaynames-zh-Hant-HK` `2.31×`, adding ~10–43 µs per file) and x86-64 SSE2 (`moment-locales` `1.43×`, `faker-ja` `1.51×`, `faker-zh_CN` `1.66×`, `intl-displaynames-zh-Hant-HK` `2.44×`, adding ~7–51 µs per file), because short 1–4 char strings land inside `main`'s 8-element L1/L2 linear-scan window.

3. **Stack footprint increases** from `32 B` to `104 B` for `Utf8ToUtf16` (and `32 B` to `48 B` for `Utf8ToUtf16Converter`), while pure-ASCII heap allocation drops from `128 B` to `0 B`.

4. **Adversarial packed non-ASCII clusters in very large ASCII files**: When a small non-ASCII cluster (e.g., a few KB) sits near the end of a multi-MB ASCII file, Elias-Fano's bucket width (`2^l`) grows with `U / n`, so hundreds or thousands of deltas can share a single upper bucket and get walked linearly on random lookups inside the cluster (ascending conversion is affected far less).

## Existing `oxc` Benchmarks

In `tasks/benchmark/benches/parser.rs`, both `bench_estree` and `bench_estree_tokens` (the relevant benchmarks for `Utf8ToUtf16`) run exclusively on `checker.ts`. Moreover, since five of seven files in `TestFiles::complicated()` have 0-2 non-ASCII characters (and never populate a second `SKIP_QUANTUM` stride beyond index 0), the existing `oxc` benchmarks will not effectively measure non-ASCII indexing.

<!--[[[cog
cog.outl(readme_tables.oxc_complicated_table())
]]]-->
| `TestFiles::complicated()` Fixture | Size (Bytes) | Non-ASCII Chars | Non-ASCII Bytes | Byte Density | UTF-16 Deltas | Populates `SKIP_QUANTUM` (256)? |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| `checker.ts` *(sole `bench_estree` file)* | 2,922,154 | 1 | 3 | 0.000% | 2 | No |
| `App.tsx` | 415,342 | 1 | 3 | 0.001% | 2 | No |
| `RadixUIAdoptionSection.jsx` | 2,520 | 1 | 3 | 0.119% | 2 | No |
| `pdf.mjs` | 567,296 | 2 | 5 | 0.001% | 3 | No |
| `antd.js` | 6,686,316 | 1,342 | 4,029 | 0.060% | 2,683 | Minimal (10 quanta) |
| `binder.ts` | 193,077 | 0 | 0 | 0.000% | 0 | No (pure ASCII) |
| `kitchen-sink.tsx` | 732,898 | 413 | 1,092 | 0.149% | 676 | Barely (2 quanta) |
<!--[[[end]]]-->

## Scope & Project Impact Analysis

### Direct Diff (`d791631d40...8ebcf3752b7f`)

| File | Change | Role |
| ----- | ----- | ----- |
| `crates/oxc_data_structures/src/bit_vec.rs` | \~363 lines | Fixed-size `Box<[u64]>` bit array, Vigna 2008 `select_in_word` (2 KiB LUT), `select_from`, `get_negated_unary_bits`, unit tests for both `select_in_word` and `select_in_word_generic`. |
| `crates/oxc_data_structures/src/elias_fano.rs` | \~765 lines | Quasi-succinct Elias-Fano sequence (`SKIP_QUANTUM = 256`), `skip_pointers`, `forward_pointers`, `Cursor`, `cursor_after_first`, `advance_to` (with `trailing_zeros` fast path), `rank`, `select`, `partition_point_by_index`, `pub(crate) EliasFanoBuilder` with `assert_eq!` length check and debug monotonicity/bounds assertions. |
| `crates/oxc_data_structures/src/non_ascii_index.rs` | \~680 lines | Two-pass UTF-8/UTF-16 delta index (`BLOCK_SIZE = 128`, simplified single-pass `count_deltas`), SWAR `push_deltas`, `utf16_offset`, `utf8_offset` (with trailing-ASCII fast path), `RangeState`, `seek_range` (with leading-ASCII `cursor_after_first()` fast path) / `seek_range_forward`. |
| `crates/oxc_data_structures/src/lib.rs`, `Cargo.toml`, `README.md` | +15 lines | Feature flag `non_ascii_index` and module exports. |
| `crates/oxc_ast_visit/Cargo.toml` | +1 line | Enables `oxc_data_structures/non_ascii_index`. |
| `crates/oxc_ast_visit/src/utf8_to_utf16/mod.rs` | +45 / -103 lines | Replaces `Vec<Translation>` + offsets with `NonAsciiIndex`. |
| `crates/oxc_ast_visit/src/utf8_to_utf16/converter.rs` | +26 / -186 lines | Replaces linear/binary search state with `RangeState`. |
| `crates/oxc_ast_visit/src/utf8_to_utf16/translation.rs` | \-209 lines | Removed. |

### Downstream `oxc` Consumers Affected

Although `crates/oxc_ast_visit/src/utf8_to_utf16` is the only direct consumer of `NonAsciiIndex`, the `Utf8ToUtf16` API sits on the hot path of every UTF-16 consumer in `oxc`:

- **Generated AST visitor** (`crates/oxc_ast_visit/src/generated/utf8_to_utf16_converter.rs`, generated by `tasks/ast_tools/src/generators/utf8_to_utf16.rs`): Calls `convert_offset` on every AST node's `span.start` (pre-order) and `span.end` (post-order) in strictly ascending traversal order (while `convert_span` is used on comments and `ModuleRecord`).

- **Node.js bindings (`oxc_napi`, `napi/parser`, `napi/playground`)**: `crates/oxc_napi/src/lib.rs` (`convert_utf8_to_utf16`) and `napi/parser/src/raw_transfer.rs` convert full ASTs, comments, and module records to UTF-16 for JS/TS consumers.

- **ESTree token serialization** (`crates/oxc_estree_tokens/src/json/mod.rs`, `raw_transfer/mod.rs`): Uses `Utf8ToUtf16Converter` during token emission.

- **Oxlint JS plugins** (`crates/oxc_linter/src/lib.rs`, `external_linter.rs`, `apps/oxlint/src/js_plugins/parse.rs`, `fix.rs`): Uses forward conversion when sending ASTs to JS plugins and **reverse conversion (`convert_offset_back` / `convert_span_back`)** when translating JS plugin diagnostic, autofix, and suggestion spans back to UTF-8.

- **ESTree conformance & benchmarks** (`tasks/coverage/src/tools.rs`, `tasks/benchmark/benches/parser.rs`).

## Code Review Findings

The implementation is panic-safe on edge cases and passes all 31 unit tests plus full cross-implementation equivalence verification across all 36 fixtures (including 2-byte, 3-byte, 4-byte surrogate pairs, empty inputs, and BOM `trimmed_prefix = 3`).

### Strengths & Applied Optimizations

1. **Zero heap allocation for pure-ASCII inputs**: Baseline's `Vec::with_capacity(16)` always allocates 128 B on the heap even when a file is pure ASCII (`clear()` keeps capacity). `NonAsciiIndex::build` checks `non_ascii_blocks.is_empty()` and returns `EliasFano::default()` with **0 heap bytes** and **0 allocations**.

2. **`BLOCK_SIZE = 128` + simplified single-pass `count_deltas`**: Reducing `BLOCK_SIZE` from `512` to `128` cuts sparse-file over-scanning by 4× in Pass 2 (`push_deltas`). Because a 128-byte valid UTF-8 block can contain at most 86 UTF-16 deltas (well below `u8::MAX = 255`), `count_deltas` auto-vectorizes cleanly in a single pass across both x86-64 and ARM64.

3. **`advance_to` `trailing_zeros` fast path**: When `local_cursor.word != 0` and `next_position - local_cursor.index >= bucket`, `advance_to` skips `select_zero_after` entirely (since `values_before_bucket == local_cursor.index` is a guaranteed no-op), without invoking `count_ones()` or duplicating the stepping loop.

4. **Leading- and trailing-ASCII fast paths (`seek_range` & `utf8_offset`)**: `seek_range` handles offsets before `first_non_ascii_start + 2` via `cursor_after_first()`, and `utf8_offset` short-circuits offsets `>= last_non_ascii_end - total_shift` in O(1) (cutting `clustered-head-500kb.js` `RevRand` by **\~78% vs. `main`**).

5. **Pre-merge builder & contract hardening**: `EliasFanoBuilder` is `pub(crate)` with a release `assert_eq!(self.index, self.len)` in `finish()`, debug monotonicity/bounds checks in `push()`/`finish()`, documented `advance_to` invariants, `seek_range_forward` `debug_assert!`, and unit test coverage for `select_in_word_generic`.

### Remaining Areas for Improvement & Potential Optimizations

1. **Reverse lookup (`utf8_offset`) inside `SKIP_QUANTUM = 256` (`elias_fano.rs`)**: `partition_point_by_index` binary-searches `forward_pointers` (stride 256), skips whole words via `count_ones()` + `leading_zeros()`, then linearly scans the final word. Reducing `forward_pointers` stride (e.g., 64) would cut worst-case mid-file reverse lookup latency at modest memory cost if `convert_offset_back` ever becomes hot. _(Note: prototyping a binary search inside the final 64-bit word regressed real-world `RevRand` by \~10% due to unpredictable branches and repeated `select_in_word` calls, so the linear final-word scan is faster.)_

2. **Pointer width in `EliasFano` (`Box<[usize]>` vs. `Box<[u32]>`)**: `forward_pointers` and `skip_pointers` store `usize` (8 bytes on 64-bit). Because `oxc_parser` bounds source length well below `u32::MAX`, bit positions in `upper_bits` fit in `u32` for files up to \~1 GiB, which would halve pointer table overhead. Because `EliasFano` is currently a general-purpose `pub struct` accepting arbitrary `&[u32]` slices (with duplicates), switching to `Box<[u32]>` would require asserting `len + max_upper < u32::MAX as usize` in `EliasFanoBuilder::new`.

3. **Small-file allocation count**: On small non-ASCII files (1–10 non-ASCII characters), `NonAsciiIndex::build` performs **5–7 separate heap allocations** (`non_ascii_blocks`, `lower_bits`, `upper_bits`, `forward_pointers`, `skip_pointers`) vs. baseline's **1 allocation**. A small inline stack buffer for `non_ascii_blocks` (or packing `EliasFano`'s slices into a single allocation) would eliminate those allocations.

4. **Struct size (`104 B` vs. `32 B`)**: `Utf8ToUtf16` grows from 32 B to 104 B because `NonAsciiIndex` embeds `EliasFano` inline (four `Box<[_]>` fat pointers = 64 B plus metadata).

## Benchmark Methodology

- **Reference x86-64 VM**: Intel Xeon Platinum 8481C (2 vCPU, default x86-64 SSE2 target matching `oxc` release binaries, 48 KiB L1d / 32 KiB L1i), 7.8 GiB RAM, Linux.

- **Reference ARM64 Machine**: Apple Silicon (`aarch64`, baseline NEON + hardware `cnt`).

- **Toolchain**: `rustc 1.101.0 (4fe83d837 2026-12-22)`, `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, `oxc_parser 0.165.1`.

- **Memory measurement**: Custom `#[global_allocator]` (`TrackingAllocator`) recording exact live retained heap bytes, peak heap bytes during `Utf8ToUtf16::new`, and allocation count.

- **Timing**: Interleaved warmed-up batches (9 rounds; 5 rounds for end-to-end parse + convert), alternating whether `main` or `dev/elias-fano` runs first on each round, recording median and interquartile range (IQR) with `std::hint::black_box`. `AST Convert` measures ascending AST node boundaries via `convert_program` (not token serialization). `AscLookup` samples ~4,096 evenly spaced characters, so its stride grows with file size. A small non-ASCII cluster in a very large ASCII file is not covered and can make random lookups much slower.

- **Correctness gate**: Every fixture asserts exact equality between `main` and `dev/elias-fano` on `non_ascii_offsets()`, all sampled forward/reverse lookups, all real `oxc_parser` AST + comment spans, and `new_with_offset(source, 3)` (BOM).

- **Fixture corpus (36 fixtures)**:
  - **7 existing `oxc` fixtures** (`TestFiles::complicated()`), fetched from jsDelivr.

  - **14 real-world non-ASCII JS/TS fixtures**: `moment@2.29.1/min/locales.js` (444 KB, mixed global scripts), 7 locales from `@faker-js/faker@10.6.0` (`en`, `fr`, `cs_CZ`, `zh_CN`, `ja`, `ru`, `th`), `iconv-lite@0.7.4/encodings/sbcs-data-generated.js` (32 KB, mixed 2-/3-byte tables), 3 `@formatjs/intl-displaynames@8.0.8` locales (`th`, `ff-Adlm-BF` 4-byte Adlam surrogate pairs, `zh-Hant-HK`), and 2 Japanese-commented TypeScript source files (`niconicomments@v0.5.0` `BaseComment.ts`, `otak-lsp@v1.0.37` `extension.ts`), fetched from jsDelivr.

  - **15 synthetic valid-JS fixtures**: Pure ASCII controls (4 KB, 2 MB), accented Latin 2-byte (sparse/dense × 4 KB/2 MB), CJK 3-byte (sparse/dense × 4 KB/2 MB), Emoji 4-byte surrogate pairs (sparse/dense × 100 KB), and adversarial skewed distributions (clustered head, clustered tail, single char early in 500 KB).

## Block Size Optimization (`512 → 256 → 128`) & Cross-Platform Impact

To isolate the impact of `BLOCK_SIZE` and simplified `count_deltas` on build latency, a controlled single-binary sweep (`512`, `256`, `128`, and `64` back-to-back in the same process on the initial 30-fixture corpus) was run on default x86-64 SSE2, alongside full `bench-report` runs at `512`, `256`, and `128` (simplified) on ARM64. All ratios are `elias_fano / main` (`< 1.00×` = faster than `main`).

### Build Time Geometric Means by Category

| Target & Configuration | All 30 Fixtures | Real-World (8) | Sparse (5) | Large Sparse (3) | Dense (5) | Sparse vs. `512` |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| **x86-64 SSE2** — `BLOCK_SIZE = 512` | 1.152× | **0.930×** | 2.651× | 2.565× | 1.184× | 1.000× |
| **x86-64 SSE2** — `BLOCK_SIZE = 256` *(simplified)* | 1.043× | **0.882×** | 1.762× | 1.702× | 1.132× | **0.665×** |
| **x86-64 SSE2** — `BLOCK_SIZE = 128` *(simplified)* | 1.044× | 0.948× | 1.199× | 1.070× | 1.200× | **0.452×** |
| **x86-64 SSE2** — `BLOCK_SIZE = 64` *(simplified)* | 1.104× | 0.974× | 1.009× | **0.895×** | 1.260× | **0.381×** |
| **ARM64** — `BLOCK_SIZE = 512` | **0.909×** | **0.852×** | 2.573× | 2.179× | 1.075× | 1.000× |
| **ARM64** — `BLOCK_SIZE = 256` *(unsimplified)* | **0.811×** | **0.808×** | 1.566× | 1.251× | 1.096× | **0.609×** |
| **ARM64** — `BLOCK_SIZE = 128` *(simplified)* | **0.798×** | **0.852×** | 1.170× | **0.901×** | 1.141× | **0.455×** |

Why **`BLOCK_SIZE = 128` + simplified `count_deltas`** was chosen:

- **`256` still regresses on large sparse files** (`1.52×–1.87×` on `latin-sparse-large-2mb.js`) because one non-ASCII character per \~600 bytes still marks \~43% of 256-byte blocks as non-ASCII.

- **`128` eliminates the sparse regression** across default x86-64 (`1.00×–1.20×`) and ARM64 (`0.78×–0.99×`), achieves the best overall build geometric mean on ARM64 (`0.798×–0.846×`), and ties `256` overall on SSE2 (`1.044×` vs. `1.043×`) while cutting the worst-case sparse slowdown in half.

- **`64` regresses overall build time** (`1.104×` SSE2) because 4× more loop iterations and `non_ascii_blocks` pushes slow down dense and ASCII-heavy files for marginal extra sparse gain.

## Memory Usage Results (`BLOCK_SIZE = 128`)

Stack struct sizes: `Utf8ToUtf16` is **32 B** (`main`) vs. **104 B** (`dev/elias-fano`); `Utf8ToUtf16Converter` is **32 B** (`main`) vs. **48 B** (`dev/elias-fano`). Memory usage is 100% unchanged by the `8ebcf3752b7f` lookup optimizations.

<!--[[[cog
cog.outl(readme_tables.memory_table())
]]]-->
| Fixture | Size (B) | Non-ASCII Chars | UTF-16 Deltas | `main` Live Heap (B) | `EF` Live Heap (B) | Heap Savings | `main` Peak Heap (B) | `EF` Peak Heap (B) | Allocs (`main`/`EF`) |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| `oxc/checker.ts` | 2,922,154 | 1 | 2 | 128 | 32 | **-75.0%** | 128 | 32 | 1 / 5 |
| `oxc/App.tsx` | 415,342 | 1 | 2 | 128 | 32 | **-75.0%** | 128 | 32 | 1 / 5 |
| `oxc/RadixUIAdoptionSection.jsx` | 2,520 | 1 | 2 | 128 | 32 | **-75.0%** | 128 | 32 | 1 / 5 |
| `oxc/pdf.mjs` | 567,296 | 2 | 3 | 128 | 32 | **-75.0%** | 128 | 32 | 1 / 5 |
| `oxc/antd.js` | 6,686,316 | 1,342 | 2,683 | 16,384 | 4,624 | **-71.8%** | 16,384 | 5,456 | 8 / 11 |
| `oxc/binder.ts` | 193,077 | 0 | 0 | 128 | 0 | **-100.0%** | 128 | 0 | 1 / 0 |
| `oxc/kitchen-sink.tsx` | 732,898 | 413 | 676 | 4,096 | 1,072 | **-73.8%** | 4,096 | 2,048 | 6 / 11 |
| `real/moment-locales.js` | 444,378 | 24,523 | 34,958 | 262,144 | 27,256 | **-89.6%** | 262,144 | 32,616 | 12 / 14 |
| `real/faker-en.js` | 288,142 | 204 | 244 | 2,048 | 392 | **-80.9%** | 2,048 | 1,400 | 5 / 11 |
| `real/faker-fr.js` | 94,303 | 2,296 | 2,344 | 32,768 | 2,312 | **-92.9%** | 32,768 | 6,232 | 9 / 13 |
| `real/faker-cs_CZ.js` | 139,369 | 14,931 | 14,931 | 131,072 | 10,648 | **-91.9%** | 131,072 | 17,824 | 11 / 14 |
| `real/faker-zh_CN.js` | 68,055 | 10,798 | 21,529 | 131,072 | 11,384 | **-91.3%** | 131,072 | 13,736 | 11 / 13 |
| `real/faker-ja.js` | 50,553 | 9,974 | 19,912 | 131,072 | 9,560 | **-92.7%** | 131,072 | 10,192 | 11 / 12 |
| `real/faker-ru.js` | 62,893 | 26,631 | 26,632 | 262,144 | 12,384 | **-95.3%** | 262,144 | 12,616 | 12 / 12 |
| `real/faker-th.js` | 62,021 | 19,372 | 38,744 | 262,144 | 15,696 | **-94.0%** | 262,144 | 15,696 | 12 / 11 |
| `real/iconv-lite-sbcs-data-generated.js` | 32,034 | 9,874 | 13,169 | 131,072 | 6,216 | **-95.3%** | 131,072 | 6,320 | 11 / 11 |
| `real/intl-displaynames-th.js` | 112,091 | 20,492 | 40,984 | 262,144 | 20,296 | **-92.3%** | 262,144 | 21,352 | 12 / 13 |
| `real/intl-displaynames-ff-Adlm-BF.js` | 108,441 | 17,766 | 35,532 | 262,144 | 18,472 | **-93.0%** | 262,144 | 19,760 | 12 / 13 |
| `real/intl-displaynames-zh-Hant-HK.js` | 81,444 | 10,004 | 20,008 | 131,072 | 11,328 | **-91.4%** | 131,072 | 14,152 | 11 / 13 |
| `real/niconicomments-BaseComment.ts` | 16,633 | 496 | 992 | 4,096 | 800 | **-80.5%** | 4,096 | 840 | 6 / 8 |
| `real/otak-lsp-extension.ts` | 39,629 | 3,171 | 6,341 | 32,768 | 4,120 | **-87.4%** | 32,768 | 4,632 | 9 / 11 |
| `synth/ascii-small-4kb.js` | 4,040 | 0 | 0 | 128 | 0 | **-100.0%** | 128 | 0 | 1 / 0 |
| `synth/ascii-large-2mb.js` | 2,097,104 | 0 | 0 | 128 | 0 | **-100.0%** | 128 | 0 | 1 / 0 |
| `synth/latin-sparse-small-4kb.js` | 4,055 | 9 | 9 | 128 | 40 | **-68.8%** | 128 | 88 | 1 / 7 |
| `synth/latin-sparse-large-2mb.js` | 2,097,095 | 3,699 | 3,699 | 32,768 | 5,392 | **-83.5%** | 32,768 | 21,528 | 9 / 15 |
| `synth/latin-dense-small-4kb.js` | 4,034 | 1,640 | 1,640 | 16,384 | 792 | **-95.2%** | 16,384 | 800 | 8 / 8 |
| `synth/latin-dense-large-2mb.js` | 2,097,100 | 810,840 | 810,840 | 8,388,608 | 391,896 | **-95.3%** | 8,388,608 | 399,320 | 17 / 17 |
| `synth/cjk-sparse-small-4kb.js` | 4,070 | 6 | 12 | 128 | 40 | **-68.8%** | 128 | 56 | 1 / 6 |
| `synth/cjk-sparse-large-2mb.js` | 2,097,130 | 2,459 | 4,918 | 32,768 | 6,976 | **-78.7%** | 32,768 | 22,944 | 9 / 15 |
| `synth/cjk-dense-small-4kb.js` | 4,066 | 1,188 | 2,376 | 16,384 | 1,016 | **-93.8%** | 16,384 | 1,016 | 8 / 7 |
| `synth/cjk-dense-large-2mb.js` | 2,097,100 | 594,616 | 1,189,232 | 8,388,608 | 513,496 | **-93.9%** | 8,388,608 | 513,496 | 17 / 16 |
| `synth/emoji-sparse-100kb.js` | 102,363 | 95 | 190 | 1,024 | 288 | **-71.9%** | 1,024 | 784 | 4 / 10 |
| `synth/emoji-dense-100kb.js` | 102,344 | 21,879 | 43,758 | 262,144 | 20,312 | **-92.3%** | 262,144 | 21,440 | 12 / 13 |
| `synth/clustered-tail-500kb.js` | 512,115 | 6,900 | 13,800 | 65,536 | 13,296 | **-79.7%** | 65,536 | 13,384 | 10 / 11 |
| `synth/clustered-head-500kb.js` | 512,115 | 6,900 | 13,800 | 65,536 | 6,176 | **-90.6%** | 65,536 | 6,176 | 10 / 10 |
| `synth/single-char-early-500kb.js` | 511,961 | 1 | 2 | 128 | 32 | **-75.0%** | 128 | 32 | 1 / 5 |
<!--[[[end]]]-->

Key memory observations:

- **Zero retained-memory cost from `BLOCK_SIZE = 128`**: `live_heap_bytes` is 100% identical to `BLOCK_SIZE = 512` across all fixtures. Only transient build-time peak heap (`non_ascii_blocks: Vec<u32>`) increases slightly (up to `+7.4 KB` max on `latin-dense-large-2mb.js`, where peak heap is still 21× smaller than `main`).

- **Dense non-ASCII JS**: Elias-Fano uses **\~0.43–1.13 bytes per non-ASCII character** (3.5–9.0 bits/char) compared to baseline's **8.8–14.8 bytes/char** (due to 8-byte `Translation` + `Vec` doubling). On 2 MB dense files, index memory drops from **8.39 MB (4× the source file itself)** to **392–513 KB** — small enough to fit in L2/L3 cache.

- **Clustered head vs. clustered tail**: `clustered-head-500kb.js` uses less than half the heap of `clustered-tail-500kb.js` (6.2 KB vs. 13.3 KB) because `EliasFano`'s universe `u` is bounded by `last_delta + 1` (\~25 KB when clustered at the head vs. \~512 KB when clustered at the tail, requiring \~4 fewer lower bits per delta).

## Performance Results: ARM64 (Apple Silicon, `8ebcf3752b7f`)

All ratios below are `elias_fano / main` (**`< 1.00×` = Elias-Fano is faster**, **`> 1.00×` = Elias-Fano is slower**).

<!--[[[cog
cog.outl(readme_tables.compact_perf_table("aarch64-apple-darwin"))
]]]-->
| Fixture | Build `main`/`EF` (µs, Ratio) | AST Convert `main`/`EF` (µs, Ratio) | RandConv `main`/`EF` (ns, Ratio) | RevRand `main`/`EF` (ns, Ratio) | E2E Ratio |
| ----- | ----- | ----- | ----- | ----- | ----- |
| `oxc/checker.ts` | 90.6 / 38.2 (**0.42×**) | 338.4 / 340.0 (1.00×) | 2.1 / 3.3 (1.54×) | 1.3 / 2.5 (2.01×) | 1.01× |
| `oxc/App.tsx` | 12.9 / 5.5 (**0.43×**) | 59.9 / 60.3 (1.01×) | 1.9 / 3.2 (1.64×) | 1.3 / 2.4 (1.92×) | 0.98× |
| `oxc/RadixUIAdoptionSection.jsx` | 0.1 / 0.2 (1.88×) | 0.4 / 0.4 (1.02×) | 1.8 / 2.7 (1.47×) | 1.3 / 2.2 (1.75×) | 1.00× |
| `oxc/pdf.mjs` | 17.4 / 7.4 (**0.43×**) | 119.8 / 118.6 (0.99×) | 1.1 / 0.9 (**0.82×**) | 1.9 / 1.4 (**0.75×**) | 1.00× |
| `oxc/antd.js` | 217.7 / 100.2 (**0.46×**) | 702.1 / 704.3 (1.00×) | 35.6 / 35.5 (1.00×) | 12.9 / 48.8 (3.79×) | 1.00× |
| `oxc/binder.ts` | 6.2 / 2.7 (**0.44×**) | 0.0 / 0.0 (—) | — | — | 0.98× |
| `oxc/kitchen-sink.tsx` | 29.0 / 16.2 (**0.56×**) | 169.8 / 173.5 (1.02×) | 33.9 / 34.3 (1.01×) | 9.3 / 64.0 (6.90×) | 1.00× |
| `real/moment-locales.js` | 196.9 / 185.2 (0.94×) | 126.9 / 161.6 (1.27×) | 63.2 / 39.8 (**0.63×**) | 20.1 / 97.0 (4.84×) | 1.01× |
| `real/faker-en.js` | 11.8 / 7.2 (**0.61×**) | 23.4 / 23.7 (1.01×) | 27.8 / 28.7 (1.03×) | 8.1 / 35.4 (4.36×) | 0.98× |
| `real/faker-fr.js` | 39.3 / 21.8 (**0.56×**) | 6.0 / 6.0 (1.00×) | 42.5 / 36.7 (**0.86×**) | 14.2 / 79.3 (5.60×) | **0.88×** |
| `real/faker-cs_CZ.js` | 168.3 / 99.1 (**0.59×**) | 1.4 / 1.2 (0.91×) | 52.1 / 38.7 (**0.74×**) | 17.4 / 92.6 (5.31×) | **0.69×** |
| `real/faker-zh_CN.js` | 57.2 / 54.1 (0.95×) | 31.8 / 50.9 (1.60×) | 51.0 / 37.3 (**0.73×**) | 17.4 / 93.4 (5.35×) | 1.04× |
| `real/faker-ja.js` | 45.1 / 41.8 (0.93×) | 16.4 / 26.0 (1.58×) | 48.9 / 38.6 (**0.79×**) | 17.3 / 90.3 (5.23×) | 1.07× |
| `real/faker-ru.js` | 70.8 / 76.1 (1.08×) | 34.6 / 31.1 (0.90×) | 72.0 / 34.2 (**0.47×**) | 21.3 / 95.8 (4.51×) | 1.03× |
| `real/faker-th.js` | 54.6 / 76.3 (1.40×) | 2.3 / 2.7 (1.18×) | 61.8 / 33.4 (**0.54×**) | 20.4 / 63.8 (3.12×) | 1.26× |
| `real/iconv-lite-sbcs-data-generated.js` | 22.7 / 32.0 (1.41×) | 5.2 / 3.8 (**0.73×**) | 48.5 / 38.2 (**0.79×**) | 17.6 / 79.0 (4.48×) | 1.11× |
| `real/intl-displaynames-th.js` | 91.6 / 111.7 (1.22×) | 70.0 / 75.4 (1.08×) | 62.3 / 36.1 (**0.58×**) | 19.7 / 95.8 (4.87×) | 1.13× |
| `real/intl-displaynames-ff-Adlm-BF.js` | 86.8 / 92.9 (1.07×) | 66.2 / 52.5 (**0.79×**) | 57.4 / 33.5 (**0.58×**) | 20.6 / 96.6 (4.69×) | 0.99× |
| `real/intl-displaynames-zh-Hant-HK.js` | 63.6 / 56.0 (**0.88×**) | 33.1 / 76.5 (2.31×) | 50.5 / 35.6 (**0.70×**) | 17.2 / 90.8 (5.29×) | 1.20× |
| `real/niconicomments-BaseComment.ts` | 2.4 / 2.8 (1.16×) | 4.0 / 3.8 (0.96×) | 35.0 / 28.8 (**0.82×**) | 9.8 / 35.2 (3.58×) | 1.04× |
| `real/otak-lsp-extension.ts` | 10.6 / 13.6 (1.28×) | 12.4 / 10.8 (**0.87×**) | 43.2 / 37.3 (**0.86×**) | 14.2 / 66.6 (4.70×) | 1.01× |
| `synth/ascii-small-4kb.js` | 0.2 / 0.1 (**0.34×**) | 0.0 / 0.0 (—) | — | — | 0.97× |
| `synth/ascii-large-2mb.js` | 67.1 / 27.8 (**0.41×**) | 0.0 / 0.0 (—) | — | — | 0.96× |
| `synth/latin-sparse-small-4kb.js` | 0.3 / 0.5 (1.77×) | 0.9 / 0.9 (1.04×) | 11.3 / 19.0 (1.67×) | 3.6 / 25.1 (7.03×) | 1.06× |
| `synth/latin-sparse-large-2mb.js` | 104.7 / 109.9 (1.05×) | 441.5 / 453.6 (1.03×) | 44.4 / 36.7 (**0.83×**) | 13.8 / 85.8 (6.21×) | 0.99× |
| `synth/latin-dense-small-4kb.js` | 3.1 / 4.1 (1.35×) | 3.3 / 2.3 (**0.68×**) | 63.4 / 39.1 (**0.62×**) | 12.1 / 67.7 (5.60×) | 0.98× |
| `synth/latin-dense-large-2mb.js` | 2,817.1 / 1,912.4 (**0.68×**) | 3,465.0 / 1,140.1 (**0.33×**) | 221.9 / 40.6 (**0.18×**) | 65.3 / 134.7 (2.06×) | **0.60×** |
| `synth/cjk-sparse-small-4kb.js` | 0.2 / 0.4 (1.64×) | 0.9 / 1.0 (1.06×) | 9.0 / 18.5 (2.06×) | 2.7 / 25.1 (9.29×) | 1.01× |
| `synth/cjk-sparse-large-2mb.js` | 91.5 / 83.9 (0.92×) | 404.5 / 425.6 (1.05×) | 43.2 / 32.5 (**0.75×**) | 13.8 / 78.9 (5.73×) | 1.01× |
| `synth/cjk-dense-small-4kb.js` | 3.0 / 4.5 (1.51×) | 2.1 / 1.2 (**0.57×**) | 39.2 / 23.6 (**0.60×**) | 12.3 / 38.3 (3.12×) | 1.08× |
| `synth/cjk-dense-large-2mb.js` | 1,989.3 / 2,213.3 (1.11×) | 2,321.9 / 656.7 (**0.28×**) | 173.2 / 38.5 (**0.22×**) | 42.0 / 86.0 (2.05×) | **0.70×** |
| `synth/emoji-sparse-100kb.js` | 5.1 / 4.0 (**0.78×**) | 20.7 / 21.6 (1.05×) | 28.1 / 35.2 (1.26×) | 6.9 / 57.0 (8.29×) | 1.03× |
| `synth/emoji-dense-100kb.js` | 64.6 / 80.6 (1.25×) | 103.2 / 54.8 (**0.53×**) | 65.6 / 37.9 (**0.58×**) | 19.9 / 99.4 (5.00×) | **0.87×** |
| `synth/clustered-tail-500kb.js` | 31.3 / 31.5 (1.01×) | 34.5 / 32.2 (0.93×) | 2.8 / 1.9 (**0.68×**) | 15.4 / 3.6 (**0.24×**) | 1.01× |
| `synth/clustered-head-500kb.js` | 31.2 / 31.8 (1.02×) | 34.9 / 24.1 (**0.69×**) | 2.8 / 1.4 (**0.52×**) | 15.7 / 3.2 (**0.20×**) | 0.97× |
| `synth/single-char-early-500kb.js` | 15.9 / 6.7 (**0.42×**) | 128.5 / 126.4 (0.98×) | 0.7 / 0.7 (1.01×) | 1.2 / 2.0 (1.57×) | 1.01× |
<!--[[[end]]]-->

## Performance Results: Default x86-64 Target (`8ebcf3752b7f`)

All ratios below are `elias_fano / main` (**`< 1.00×` = Elias-Fano is faster**, **`> 1.00×` = Elias-Fano is slower**).

### Index Construction, AST Span Conversion & End-to-End Parse + Convert

<!--[[[cog
cog.outl(readme_tables.detailed_perf_table("x86_64-unknown-linux-gnu"))
]]]-->
| Fixture | Build `main` (µs) | Build `EF` (µs) | Build Ratio | AST Convert `main` (µs) | AST Convert `EF` (µs) | AST Ratio | E2E Parse+Conv `main` (ms) | E2E Parse+Conv `EF` (ms) | E2E Ratio |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| `oxc/checker.ts` | 76.5 | 76.2 | 1.00× | 330.1 | 330.5 | 1.00× | 11.37 | 11.43 | 1.01× |
| `oxc/App.tsx` | 6.2 | 6.5 | 1.05× | 56.2 | 56.3 | 1.00× | 2.02 | 2.01 | 1.00× |
| `oxc/RadixUIAdoptionSection.jsx` | 0.1 | 0.2 | 3.43× | 0.5 | 0.6 | 1.28× | 0.01 | 0.01 | 1.08× |
| `oxc/pdf.mjs` | 8.5 | 8.8 | 1.03× | 111.2 | 115.3 | 1.04× | 3.73 | 3.74 | 1.00× |
| `oxc/antd.js` | 211.7 | 212.9 | 1.01× | 672.0 | 672.1 | 1.00× | 24.31 | 24.48 | 1.01× |
| `oxc/binder.ts` | 2.9 | 2.9 | 1.01× | 0.0 | 0.0 | — | 0.49 | 0.49 | 0.99× |
| `oxc/kitchen-sink.tsx` | 15.9 | 19.6 | 1.23× | 173.0 | 177.4 | 1.03× | 5.68 | 5.72 | 1.01× |
| `real/moment-locales.js` | 220.2 | 269.5 | 1.22× | 119.3 | 170.3 | 1.43× | 1.50 | 1.61 | 1.07× |
| `real/faker-en.js` | 7.1 | 8.8 | 1.25× | 23.3 | 24.4 | 1.05× | 0.46 | 0.46 | 1.01× |
| `real/faker-fr.js` | 40.6 | 27.6 | **0.68×** | 5.4 | 5.9 | 1.08× | 0.15 | 0.14 | 0.92× |
| `real/faker-cs_CZ.js` | 220.1 | 155.2 | **0.71×** | 1.1 | 1.4 | 1.30× | 0.30 | 0.24 | **0.81×** |
| `real/faker-zh_CN.js` | 53.3 | 86.1 | 1.61× | 26.8 | 44.5 | 1.66× | 0.29 | 0.33 | 1.11× |
| `real/faker-ja.js` | 40.7 | 65.7 | 1.62× | 13.9 | 20.9 | 1.51× | 0.18 | 0.20 | 1.12× |
| `real/faker-ru.js` | 71.9 | 102.9 | 1.43× | 31.6 | 26.7 | **0.85×** | 0.19 | 0.21 | 1.10× |
| `real/faker-th.js` | 53.2 | 83.9 | 1.58× | 1.8 | 2.6 | 1.47× | 0.09 | 0.13 | 1.36× |
| `real/iconv-lite-sbcs-data-generated.js` | 19.3 | 34.4 | 1.78× | 5.1 | 3.3 | **0.64×** | 0.05 | 0.06 | 1.30× |
| `real/intl-displaynames-th.js` | 91.5 | 159.9 | 1.75× | 64.5 | 66.8 | 1.04× | 0.29 | 0.38 | 1.30× |
| `real/intl-displaynames-ff-Adlm-BF.js` | 96.0 | 139.4 | 1.45× | 64.4 | 46.9 | **0.73×** | 0.24 | 0.27 | 1.14× |
| `real/intl-displaynames-zh-Hant-HK.js` | 64.9 | 88.5 | 1.36× | 28.0 | 68.1 | 2.44× | 0.22 | 0.28 | 1.26× |
| `real/niconicomments-BaseComment.ts` | 2.0 | 3.2 | 1.62× | 3.9 | 3.9 | 1.01× | 0.06 | 0.06 | 1.03× |
| `real/otak-lsp-extension.ts` | 9.9 | 18.1 | 1.84× | 10.9 | 10.0 | 0.92× | 0.14 | 0.15 | 1.07× |
| `synth/ascii-small-4kb.js` | 0.1 | 0.1 | 0.97× | 0.0 | 0.0 | — | 0.01 | 0.01 | 0.97× |
| `synth/ascii-large-2mb.js` | 42.3 | 40.4 | 0.96× | 0.0 | 0.0 | — | 4.28 | 4.18 | 0.98× |
| `synth/latin-sparse-small-4kb.js` | 0.2 | 0.4 | 2.16× | 1.0 | 1.1 | 1.10× | 0.01 | 0.01 | 1.07× |
| `synth/latin-sparse-large-2mb.js` | 79.8 | 143.0 | 1.79× | 462.0 | 490.1 | 1.06× | 5.92 | 6.01 | 1.01× |
| `synth/latin-dense-small-4kb.js` | 3.2 | 4.9 | 1.53× | 2.8 | 2.0 | **0.73×** | 0.01 | 0.01 | 1.14× |
| `synth/latin-dense-large-2mb.js` | 1,694.5 | 2,333.8 | 1.38× | 4,200.1 | 995.5 | **0.24×** | 6.98 | 4.44 | **0.64×** |
| `synth/cjk-sparse-small-4kb.js` | 0.1 | 0.3 | 2.52× | 0.9 | 1.0 | 1.08× | 0.01 | 0.01 | 1.08× |
| `synth/cjk-sparse-large-2mb.js` | 69.5 | 120.7 | 1.74× | 411.8 | 440.9 | 1.07× | 5.87 | 5.97 | 1.02× |
| `synth/cjk-dense-small-4kb.js` | 2.9 | 4.4 | 1.53× | 1.9 | 1.3 | **0.72×** | 0.01 | 0.01 | 1.15× |
| `synth/cjk-dense-large-2mb.js` | 1,637.6 | 2,069.9 | 1.26× | 2,779.6 | 622.7 | **0.22×** | 5.05 | 3.47 | **0.69×** |
| `synth/emoji-sparse-100kb.js` | 2.6 | 4.2 | 1.62× | 20.7 | 21.2 | 1.03× | 0.24 | 0.24 | 1.00× |
| `synth/emoji-dense-100kb.js` | 71.3 | 104.6 | 1.47× | 100.1 | 48.3 | **0.48×** | 0.23 | 0.21 | 0.92× |
| `synth/clustered-tail-500kb.js` | 26.7 | 40.9 | 1.53× | 33.8 | 32.9 | 0.97× | 0.35 | 0.38 | 1.09× |
| `synth/clustered-head-500kb.js` | 24.6 | 32.0 | 1.30× | 32.8 | 23.6 | **0.72×** | 0.33 | 0.32 | 0.99× |
| `synth/single-char-early-500kb.js` | 7.6 | 7.8 | 1.03× | 144.5 | 148.9 | 1.03× | 1.76 | 1.75 | 1.00× |
<!--[[[end]]]-->


### Lookup Microbenchmarks (ns / Lookup, Default x86-64)

<!--[[[cog
cog.outl(readme_tables.lookup_microbench_table("x86_64-unknown-linux-gnu"))
]]]-->
| Fixture | Ascending `main`/`EF` (ns) | Asc Ratio | Random Stateless `main`/`EF` (ns) | RandS Ratio | Random Converter `main`/`EF` (ns) | RandC Ratio | Reverse Random `main`/`EF` (ns) | RevR Ratio |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| `oxc/checker.ts` | 0.6 / 0.7 | 1.02× | 1.1 / 1.1 | 1.04× | 2.1 / 2.8 | 1.36× | 1.2 / 3.1 | 2.51× |
| `oxc/App.tsx` | 0.7 / 0.7 | 1.00× | 1.1 / 1.1 | 1.03× | 2.1 / 2.9 | 1.42× | 1.3 / 3.3 | 2.60× |
| `oxc/RadixUIAdoptionSection.jsx` | 0.6 / 0.6 | 1.01× | 1.1 / 1.1 | 1.00× | 2.1 / 2.7 | 1.29× | 1.3 / 2.5 | 2.02× |
| `oxc/pdf.mjs` | 0.6 / 0.6 | 0.99× | 1.6 / 0.7 | **0.43×** | 0.8 / 0.9 | 1.14× | 2.0 / 1.9 | 0.97× |
| `oxc/antd.js` | 1.0 / 1.7 | 1.69× | 10.2 / 22.2 | 2.17× | 31.6 / 44.1 | 1.39× | 11.8 / 45.6 | 3.86× |
| `oxc/kitchen-sink.tsx` | 0.8 / 1.3 | 1.53× | 7.7 / 27.7 | 3.59× | 28.7 / 40.0 | 1.40× | 9.9 / 67.8 | 6.84× |
| `real/moment-locales.js` | 13.1 / 12.8 | 0.97× | 17.2 / 24.5 | 1.42× | 67.1 / 45.5 | **0.68×** | 22.9 / 120.5 | 5.25× |
| `real/faker-en.js` | 0.8 / 1.0 | 1.29× | 7.2 / 22.2 | 3.08× | 23.9 / 30.0 | 1.25× | 8.1 / 43.1 | 5.30× |
| `real/faker-fr.js` | 2.3 / 5.6 | 2.47× | 11.6 / 31.4 | 2.72× | 38.1 / 44.3 | 1.16× | 13.0 / 85.4 | 6.56× |
| `real/faker-cs_CZ.js` | 10.1 / 25.8 | 2.54× | 16.7 / 32.0 | 1.91× | 64.3 / 44.8 | **0.70×** | 21.1 / 108.5 | 5.14× |
| `real/faker-zh_CN.js` | 6.2 / 13.5 | 2.19× | 14.9 / 26.2 | 1.76× | 54.2 / 41.1 | **0.76×** | 19.7 / 110.9 | 5.62× |
| `real/faker-ja.js` | 3.8 / 13.9 | 3.69× | 15.1 / 29.1 | 1.92× | 52.0 / 45.1 | **0.87×** | 18.9 / 101.1 | 5.34× |
| `real/faker-ru.js` | 8.4 / 24.4 | 2.91× | 19.3 / 27.6 | 1.43× | 75.8 / 39.2 | **0.52×** | 23.5 / 109.2 | 4.64× |
| `real/faker-th.js` | 6.8 / 23.3 | 3.45× | 18.1 / 22.2 | 1.23× | 65.5 / 34.7 | **0.53×** | 22.7 / 86.6 | 3.82× |
| `real/iconv-lite-sbcs-data-generated.js` | 3.6 / 13.6 | 3.78× | 15.1 / 28.9 | 1.91× | 52.5 / 40.1 | **0.76×** | 19.6 / 90.8 | 4.63× |
| `real/intl-displaynames-th.js` | 17.0 / 22.4 | 1.32× | 18.8 / 26.7 | 1.42× | 72.0 / 41.7 | **0.58×** | 22.9 / 112.2 | 4.90× |
| `real/intl-displaynames-ff-Adlm-BF.js` | 14.7 / 18.9 | 1.28× | 18.9 / 24.7 | 1.31× | 67.4 / 36.3 | **0.54×** | 22.6 / 113.4 | 5.03× |
| `real/intl-displaynames-zh-Hant-HK.js` | 5.9 / 16.9 | 2.84× | 16.0 / 26.8 | 1.68× | 57.9 / 39.9 | **0.69×** | 20.8 / 113.1 | 5.43× |
| `real/niconicomments-BaseComment.ts` | 0.8 / 1.4 | 1.76× | 8.1 / 16.9 | 2.09× | 28.9 / 30.9 | 1.07× | 9.9 / 37.6 | 3.81× |
| `real/otak-lsp-extension.ts` | 1.6 / 4.2 | 2.66× | 11.3 / 24.6 | 2.18× | 39.7 / 44.9 | 1.13× | 13.0 / 68.6 | 5.29× |
| `synth/latin-sparse-small-4kb.js` | 0.7 / 0.7 | 1.04× | 3.3 / 15.9 | 4.85× | 9.3 / 23.3 | 2.52× | 3.7 / 28.9 | 7.71× |
| `synth/latin-sparse-large-2mb.js` | 3.3 / 10.2 | 3.11× | 11.7 / 30.2 | 2.57× | 38.8 / 42.0 | 1.08× | 13.2 / 93.3 | 7.04× |
| `synth/latin-dense-small-4kb.js` | 2.8 / 6.7 | 2.43× | 10.5 / 22.5 | 2.15× | 34.5 / 34.0 | 0.98× | 12.0 / 83.5 | 6.93× |
| `synth/latin-dense-large-2mb.js` | 462.9 / 26.6 | **0.06×** | 49.8 / 35.1 | **0.70×** | 528.6 / 46.2 | **0.09×** | 65.2 / 166.7 | 2.56× |
| `synth/cjk-sparse-small-4kb.js` | 0.6 / 0.7 | 1.03× | 2.4 / 13.5 | 5.56× | 7.7 / 21.3 | 2.77× | 2.9 / 27.8 | 9.68× |
| `synth/cjk-sparse-large-2mb.js` | 2.5 / 13.6 | 5.52× | 11.8 / 28.4 | 2.41× | 38.4 / 37.1 | 0.96× | 13.1 / 95.4 | 7.29× |
| `synth/cjk-dense-small-4kb.js` | 2.7 / 6.9 | 2.55× | 10.2 / 15.8 | 1.55× | 33.2 / 27.5 | **0.83×** | 11.8 / 45.2 | 3.85× |
| `synth/cjk-dense-large-2mb.js` | 356.7 / 23.7 | **0.07×** | 41.7 / 28.4 | **0.68×** | 440.2 / 45.8 | **0.10×** | 56.4 / 133.4 | 2.37× |
| `synth/emoji-sparse-100kb.js` | 0.7 / 0.9 | 1.18× | 5.8 / 31.9 | 5.50× | 23.8 / 34.8 | 1.46× | 7.3 / 65.5 | 9.04× |
| `synth/emoji-dense-100kb.js` | 12.4 / 23.6 | 1.90× | 19.3 / 28.7 | 1.48× | 71.7 / 43.3 | **0.60×** | 23.6 / 114.9 | 4.88× |
| `synth/clustered-tail-500kb.js` | 2.0 / 1.6 | **0.81×** | 12.4 / 2.0 | **0.16×** | 2.4 / 2.5 | 1.04× | 15.4 / 3.7 | **0.24×** |
| `synth/clustered-head-500kb.js` | 1.9 / 1.1 | **0.60×** | 12.4 / 2.6 | **0.21×** | 2.4 / 1.2 | **0.52×** | 15.0 / 3.0 | **0.20×** |
| `synth/single-char-early-500kb.js` | 0.6 / 0.6 | 0.99× | 1.1 / 2.1 | 1.97× | 0.6 / 0.6 | 0.99× | 1.3 / 2.0 | 1.63× |
<!--[[[end]]]-->

## Recommendations Before Merging into `oxc`

1. **Ready to ship**: With `BLOCK_SIZE = 128`, simplified `count_deltas`, the `trailing_zeros` / leading-ASCII / trailing-ASCII lookup fast paths, and pre-merge hardening landed on `dev/elias-fano` (`8ebcf3752b7f`), `NonAsciiIndex` delivers 69%–95% heap savings (100% on pure ASCII), near-parity on `oxc`'s own fixtures (`1.007×` ARM64 / `1.053×` x86-64 AST Convert), large speedups on multi-MB dense files (`0.22×–0.33×`) and random converter lookups (`0.774×–0.842×`), and `0.846×` ARM64 / `1.382×` x86-64 SSE2 build times, in exchange for a `1.10×–1.15×` ascending AST Convert trade-off (`+1.4%` ARM64 / `+8.6%` x86-64 summed E2E) across the 14 locale-heavy real-world fixtures.

2. **Speed up mid-file reverse lookup (`utf8_offset`) only if hot-path usage grows**: Consider reducing `forward_pointers` stride from 256 to 64 if `convert_offset_back` shows up in `oxlint` autofix profiles.

3. **Add non-ASCII fixtures to `oxc`'s `bench_estree`**: Add at least `moment/min/locales.js`, a dense CJK file (such as `faker/zh_CN`), a 4-byte surrogate-pair file (`intl-displaynames/ff-Adlm-BF`), and a non-ASCII-commented TypeScript file (`otak-lsp/extension.ts`) to `tasks/benchmark/benches/parser.rs` so future changes to `utf8_to_utf16` are continuously regression-tested on non-ASCII workloads.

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

Replacing `Vec<Translation>` (8 bytes per non-ASCII character, doubling capacity up to 16 bytes/char) with a quasi-succinct Elias-Fano index (`NonAsciiIndex`) in `crates/oxc_data_structures` is primarily a **memory optimization** delivering **68.8%–100% live heap reduction (up to 21.4× smaller)** and 100% equivalence across all 36 test fixtures (including BOM offset mode). On ascending AST conversion, it matches `main` on `oxc`'s own fixtures (`0.984×–1.007×`), delivers large speedups on multi-MB dense files (`0.24×–0.35×`) and random converter lookups (`0.744×–0.820×`), and trades a modest slowdown on L2-resident real-world locale bundles (`1.167×` ARM64 / `1.131×` x86-64 AST Convert across the 14 real-world fixtures, `+49.5 µs` / `1.015×` summed E2E on ARM64 and `+175.0 µs` / `1.037×` on x86-64):

<!--[[[cog
import pathlib, sys; sys.path.insert(0, str(pathlib.Path(cog.inFile).resolve().parent / "scripts"))
import readme_tables
cog.outl(readme_tables.executive_summary_table())
]]]-->
| Platform & Fixture Slice | Build | AscLookup | AST Convert | RandConv | RandStateless | RevRand | E2E Parse+Conv |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| **ARM64 Default** (`aarch64-apple-darwin`) — All (36 / 33) | **0.835×** | 1.288× | **0.944×** | **0.744×** | 1.363× | 3.283× | **0.985×** |
| ↳ `oxc` existing (7 / 6) | **0.560×** | 1.103× | 1.007× | 1.089× | 1.079× | 2.099× | 1.019× |
| ↳ Real-world (14) | **0.936×** | 2.026× | 1.167× | **0.670×** | 1.600× | 4.564× | 1.016× |
| ↳ Synthetic (15 / 13) | **0.904×** | **0.849×** | **0.729×** | **0.699×** | 1.279× | 2.830× | **0.942×** |
| **x86-64 Default** (`x86_64-unknown-linux-gnu`, SSE2) — All (36 / 33) | 1.239× | 1.411× | **0.912×** | **0.820×** | 1.569× | 3.599× | 1.009× |
| ↳ `oxc` existing (7 / 6) | 1.174× | 1.192× | **0.984×** | 1.198× | 1.318× | 2.394× | **0.997×** |
| ↳ Real-world (14) | 1.107× | 2.174× | 1.131× | **0.724×** | 1.766× | 4.928× | 1.047× |
| ↳ Synthetic (15 / 13) | 1.413× | **0.958×** | **0.698×** | **0.787×** | 1.498× | 3.097× | **0.981×** |
<!--[[[end]]]-->

_(Geometric means of `elias_fano / main`; `< 1.00×` = Elias-Fano is faster. Counts shown as `all / non-ASCII`; Build and E2E use all fixtures in each slice, while lookup and AST Convert columns exclude pure-ASCII fixtures. Both implementations use verbatim `oxc` `Utf8ToUtf16Converter` hot paths and ascending `convert_program` traversal.)_ Notice how the overall `0.912×–0.944×` `AST Convert` geomean is driven by the synthetic dense files (`0.698×–0.729×`, especially the two 2 MB dense files at `0.24×–0.35×`; excluding those two gives `1.014×` ARM64 / `0.993×` x86-64). On the 14 real-world fixtures, 4 are `> 5%` faster, 3 are within ±5%, and 7 are `> 5%` slower (summed AST Convert: `400.2 → 512.5 µs` on ARM64, `432.4 → 536.5 µs` on x86-64; summed Build + AST Convert: `1.024×` ARM64 / `1.057×` x86-64).

Key highlights from the 36-fixture evaluation on `dev/elias-fano` (`8ebcf3752b7f`):

- **Real-world non-ASCII in both strings and TypeScript comments**: Across all 14 real-world JS/TS fixtures — including locale tables (`moment`, `@faker-js/faker`, `@formatjs/intl-displaynames` with 4-byte Adlam surrogate pairs), encoding tables (`iconv-lite`), and Japanese-commented TypeScript (`niconicomments-BaseComment.ts`, `otak-lsp-extension.ts`) — Elias-Fano cuts live heap by **80.5%–95.3%** and speeds up AST span conversion on both `otak-lsp-extension.ts` (`0.88×` ARM64 / `0.88×` SSE2) and `intl-displaynames-ff-Adlm-BF.js` (`0.79×` ARM64 / `0.69×` SSE2), while keeping `niconicomments-BaseComment.ts` at `0.99×` on both architectures.

- **Random converter lookups (`RandConv`) are 18%–26% faster overall**: `0.744×` on ARM64 and `0.820×` on x86-64 SSE2. Adding the `seek_range` leading-ASCII fast path (`cursor_after_first()`) keeps single-non-ASCII files fast (`oxc/checker.ts` `2.8 ns` ARM64 / `2.7 ns` SSE2, `oxc/pdf.mjs` `0.9 ns` ARM64 / `0.9 ns` SSE2) while dense files run up to 4×–10× faster (`latin-dense-large-2mb` `0.24×` ARM64 / `0.10×` SSE2).

- **Reverse lookups (`RevRand`) drop 10%–14% vs. prior `dev/elias-fano` and 10×+ on trailing-ASCII files**: to `3.283×` vs. `main` on ARM64 and `3.599×` vs. `main` on x86-64 SSE2. Adding the `utf8_offset` trailing-ASCII fast path keeps `clustered-head-500kb.js` at **`3.1 ns`** (`0.20×` on ARM64) and **`3.3 ns`** (`0.19×` on x86-64 SSE2), and `single-char-early-500kb.js` at `1.9 ns` (ARM64) / `2.0 ns` (SSE2).

- **`advance_to` `trailing_zeros` fast path**: Avoiding `select_zero_after` when `local_cursor.word` already sits at or past the target bucket brings `AscLookup` to `1.288×` on ARM64 and `1.411×` on x86-64 SSE2, adding only 5 lines with no extra `count_ones()` or loop duplication.

- **Large sparse-file build regression resolved (`BLOCK_SIZE = 512 → 128`)**: Build time averages **`0.835×`** on ARM64 (\~16% faster than `main`) and **`1.239×`** on x86-64 SSE2, with pure-ASCII files **2.3×–2.8× faster on ARM64** (`0.36×–0.43×`) and large sparse files faster on ARM64 (`0.84×–0.99×` ARM64; `1.64×–1.67×` on the reference x86-64 SSE2 VM).

Remaining trade-offs:

1. **Reverse lookup (`utf8_offset` / `convert_offset_back`) is 1.41×–10.16× slower** on non-ASCII files outside leading/trailing ASCII regions (excluding `pdf.mjs`, `clustered-head-500kb.js`, and `clustered-tail-500kb.js`, which are `0.19×–0.96×`) because `partition_point_by_index` scans up to `SKIP_QUANTUM = 256` elements after jumping via `forward_pointers`. In practice, `convert_offset_back` is only invoked per reported diagnostic, autofix, and suggestion in `oxlint` JS plugins (never per AST node or token), so ~90 ns per lookup is negligible.

2. **L2-resident mixed/CJK locale files (50–444 KB) with short non-ASCII runs show ascending AST conversion slowdowns on both architectures**: on ARM64 (`moment-locales` `1.39×`, `faker-zh_CN` `1.76×`, `faker-ja` `1.78×`, `intl-displaynames-zh-Hant-HK` `2.66×`, adding ~11–46 µs per file) and x86-64 SSE2 (`moment-locales` `1.42×`, `faker-ja` `1.54×`, `faker-zh_CN` `1.62×`, `intl-displaynames-zh-Hant-HK` `2.57×`, adding ~8–52 µs per file), because short 1–4 char strings land inside `main`'s 8-element L1/L2 linear-scan window.

3. **Stack footprint increases** from `32 B` to `104 B` for `Utf8ToUtf16` (and `32 B` to `48 B` for `Utf8ToUtf16Converter`), while pure-ASCII heap allocation drops from `128 B` to `0 B`.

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

- **Timing**: Warmed-up median across 9 batches (5 batches for end-to-end parse + convert), with `std::hint::black_box`.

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

- **`128` eliminates the sparse regression** across default x86-64 (`1.00×–1.20×`) and ARM64 (`0.78×–0.99×`), achieves the best overall build geometric mean on ARM64 (`0.798×–0.835×`), and ties `256` overall on SSE2 (`1.044×` vs. `1.043×`) while cutting the worst-case sparse slowdown in half.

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

- **Dense non-ASCII JS**: Elias-Fano uses **\~0.43–1.13 bytes per non-ASCII character** (3.5–9.0 bits/char) compared to baseline's **8.8–14.8 bytes/char** (due to 8-byte `Translation` + `Vec` doubling). On 2 MB dense files, index memory drops from **8.39 MB (4× the source file itself)** to **392–513 KB** — keeping the entire index inside L2/L3 cache.

- **Clustered head vs. clustered tail**: `clustered-head-500kb.js` uses less than half the heap of `clustered-tail-500kb.js` (6.2 KB vs. 13.3 KB) because `EliasFano`'s universe `u` is bounded by `last_delta + 1` (\~25 KB when clustered at the head vs. \~512 KB when clustered at the tail, requiring \~4 fewer lower bits per delta).

## Performance Results: ARM64 (Apple Silicon, `8ebcf3752b7f`)

All ratios below are `elias_fano / main` (**`< 1.00×` = Elias-Fano is faster**, **`> 1.00×` = Elias-Fano is slower**).

<!--[[[cog
cog.outl(readme_tables.compact_perf_table("aarch64-apple-darwin"))
]]]-->
| Fixture | Build `main`/`EF` (µs, Ratio) | AST Convert `main`/`EF` (µs, Ratio) | RandConv `main`/`EF` (ns, Ratio) | RevRand `main`/`EF` (ns, Ratio) | E2E Ratio |
| ----- | ----- | ----- | ----- | ----- | ----- |
| `oxc/checker.ts` | 93.6 / 40.0 (**0.43×**) | 345.8 / 348.3 (1.01×) | 1.9 / 2.8 (1.45×) | 1.3 / 2.1 (1.67×) | 1.06× |
| `oxc/App.tsx` | 13.7 / 5.7 (**0.42×**) | 60.1 / 60.1 (1.00×) | 2.0 / 2.7 (1.34×) | 1.3 / 2.5 (1.99×) | 1.03× |
| `oxc/RadixUIAdoptionSection.jsx` | 0.1 / 0.2 (1.85×) | 0.5 / 0.4 (0.94×) | 1.9 / 2.4 (1.26×) | 1.4 / 1.9 (1.41×) | 1.02× |
| `oxc/pdf.mjs` | 18.2 / 7.8 (**0.43×**) | 118.8 / 118.8 (1.00×) | 1.1 / 0.9 (**0.80×**) | 2.1 / 1.5 (**0.73×**) | 1.04× |
| `oxc/antd.js` | 223.8 / 117.2 (**0.52×**) | 703.6 / 705.9 (1.00×) | 35.9 / 31.6 (**0.88×**) | 12.3 / 47.1 (3.84×) | 0.95× |
| `oxc/binder.ts` | 6.1 / 2.7 (**0.44×**) | 0.0 / 0.0 (—) | — | — | 1.00× |
| `oxc/kitchen-sink.tsx` | 30.2 / 16.1 (**0.53×**) | 171.8 / 188.9 (1.10×) | 33.8 / 32.7 (0.97×) | 9.2 / 59.8 (6.52×) | 1.03× |
| `real/moment-locales.js` | 198.8 / 177.0 (**0.89×**) | 112.6 / 156.3 (1.39×) | 63.7 / 38.7 (**0.61×**) | 19.4 / 93.7 (4.83×) | 1.02× |
| `real/faker-en.js` | 11.9 / 7.2 (**0.60×**) | 22.9 / 23.5 (1.03×) | 27.5 / 28.1 (1.02×) | 8.0 / 34.5 (4.32×) | 0.99× |
| `real/faker-fr.js` | 38.1 / 19.2 (**0.50×**) | 5.4 / 5.9 (1.09×) | 42.1 / 32.3 (**0.77×**) | 13.7 / 75.4 (5.49×) | **0.85×** |
| `real/faker-cs_CZ.js` | 165.8 / 92.6 (**0.56×**) | 1.2 / 1.2 (1.00×) | 50.8 / 36.5 (**0.72×**) | 17.1 / 90.7 (5.29×) | **0.69×** |
| `real/faker-zh_CN.js` | 53.8 / 49.3 (0.92×) | 27.9 / 49.2 (1.76×) | 49.1 / 35.8 (**0.73×**) | 17.1 / 90.5 (5.30×) | 1.10× |
| `real/faker-ja.js` | 42.2 / 40.0 (0.95×) | 14.0 / 25.0 (1.78×) | 48.6 / 35.9 (**0.74×**) | 17.1 / 87.2 (5.11×) | 1.07× |
| `real/faker-ru.js` | 67.9 / 78.2 (1.15×) | 33.1 / 30.3 (0.91×) | 72.1 / 32.2 (**0.45×**) | 20.3 / 91.2 (4.49×) | 0.99× |
| `real/faker-th.js` | 54.0 / 74.9 (1.39×) | 2.0 / 2.7 (1.33×) | 60.4 / 28.6 (**0.47×**) | 19.5 / 60.2 (3.09×) | 1.27× |
| `real/iconv-lite-sbcs-data-generated.js` | 21.0 / 29.4 (1.40×) | 4.9 / 3.5 (**0.72×**) | 48.6 / 35.1 (**0.72×**) | 17.1 / 76.1 (4.46×) | 1.13× |
| `real/intl-displaynames-th.js` | 91.6 / 102.8 (1.12×) | 68.2 / 75.6 (1.11×) | 61.6 / 36.9 (**0.60×**) | 19.5 / 94.5 (4.83×) | 1.09× |
| `real/intl-displaynames-ff-Adlm-BF.js` | 84.7 / 87.2 (1.03×) | 64.0 / 50.7 (**0.79×**) | 56.3 / 31.0 (**0.55×**) | 19.3 / 91.0 (4.71×) | 0.98× |
| `real/intl-displaynames-zh-Hant-HK.js` | 64.5 / 52.0 (**0.81×**) | 27.8 / 74.0 (2.66×) | 48.6 / 31.8 (**0.65×**) | 17.1 / 90.4 (5.27×) | 1.16× |
| `real/niconicomments-BaseComment.ts` | 2.1 / 2.4 (1.13×) | 4.0 / 3.9 (0.99×) | 33.3 / 24.4 (**0.73×**) | 9.3 / 31.1 (3.35×) | 1.03× |
| `real/otak-lsp-extension.ts` | 10.1 / 13.0 (1.28×) | 12.2 / 10.7 (**0.88×**) | 43.3 / 36.2 (**0.84×**) | 15.5 / 64.6 (4.17×) | 0.99× |
| `synth/ascii-small-4kb.js` | 0.2 / 0.1 (**0.36×**) | 0.0 / 0.0 (—) | — | — | 0.95× |
| `synth/ascii-large-2mb.js` | 65.2 / 27.6 (**0.42×**) | 0.0 / 0.0 (—) | — | — | 0.99× |
| `synth/latin-sparse-small-4kb.js` | 0.3 / 0.5 (1.76×) | 0.9 / 0.9 (1.04×) | 10.6 / 18.4 (1.74×) | 3.6 / 25.2 (6.98×) | 1.04× |
| `synth/latin-sparse-large-2mb.js` | 114.6 / 112.9 (0.99×) | 422.6 / 424.7 (1.01×) | 46.1 / 35.2 (**0.76×**) | 14.7 / 89.2 (6.05×) | 0.98× |
| `synth/latin-dense-small-4kb.js` | 3.1 / 4.2 (1.34×) | 3.3 / 2.3 (**0.70×**) | 41.8 / 26.7 (**0.64×**) | 12.4 / 70.0 (5.64×) | 0.99× |
| `synth/latin-dense-large-2mb.js` | 2,139.1 / 1,846.8 (**0.86×**) | 3,362.1 / 1,173.7 (**0.35×**) | 154.0 / 37.0 (**0.24×**) | 43.7 / 133.8 (3.06×) | **0.63×** |
| `synth/cjk-sparse-small-4kb.js` | 0.2 / 0.4 (1.67×) | 0.9 / 0.9 (1.06×) | 9.4 / 18.3 (1.96×) | 2.7 / 24.8 (9.20×) | 1.06× |
| `synth/cjk-sparse-large-2mb.js` | 102.9 / 86.9 (**0.84×**) | 404.0 / 423.6 (1.05×) | 43.2 / 31.9 (**0.74×**) | 13.8 / 79.2 (5.75×) | 1.03× |
| `synth/cjk-dense-small-4kb.js` | 3.2 / 4.5 (1.42×) | 2.1 / 1.2 (**0.57×**) | 39.1 / 22.1 (**0.56×**) | 12.3 / 37.8 (3.09×) | 1.07× |
| `synth/cjk-dense-large-2mb.js` | 2,206.3 / 2,237.5 (1.01×) | 2,293.1 / 639.7 (**0.28×**) | 142.4 / 37.0 (**0.26×**) | 41.8 / 85.8 (2.05×) | **0.69×** |
| `synth/emoji-sparse-100kb.js` | 5.3 / 3.9 (**0.74×**) | 20.4 / 21.4 (1.05×) | 27.8 / 32.4 (1.16×) | 6.7 / 56.3 (8.35×) | 0.99× |
| `synth/emoji-dense-100kb.js` | 59.8 / 75.3 (1.26×) | 108.8 / 57.7 (**0.53×**) | 64.5 / 34.1 (**0.53×**) | 20.7 / 103.1 (4.98×) | **0.87×** |
| `synth/clustered-tail-500kb.js` | 31.4 / 31.0 (0.99×) | 34.9 / 32.8 (0.94×) | 2.8 / 1.9 (**0.67×**) | 15.4 / 3.6 (**0.24×**) | 1.01× |
| `synth/clustered-head-500kb.js` | 33.6 / 30.3 (0.90×) | 34.9 / 23.9 (**0.69×**) | 2.8 / 1.5 (**0.53×**) | 15.4 / 3.1 (**0.20×**) | 0.98× |
| `synth/single-char-early-500kb.js` | 15.9 / 6.8 (**0.43×**) | 128.1 / 128.0 (1.00×) | 0.6 / 0.7 (1.00×) | 1.3 / 1.9 (1.54×) | 1.02× |
<!--[[[end]]]-->

## Performance Results: Default x86-64 Target (`8ebcf3752b7f`)

All ratios below are `elias_fano / main` (**`< 1.00×` = Elias-Fano is faster**, **`> 1.00×` = Elias-Fano is slower**).

### Index Construction, AST Span Conversion & End-to-End Parse + Convert

<!--[[[cog
cog.outl(readme_tables.detailed_perf_table("x86_64-unknown-linux-gnu"))
]]]-->
| Fixture | Build `main` (µs) | Build `EF` (µs) | Build Ratio | AST Convert `main` (µs) | AST Convert `EF` (µs) | AST Ratio | E2E Parse+Conv `main` (ms) | E2E Parse+Conv `EF` (ms) | E2E Ratio |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| `oxc/checker.ts` | 84.4 | 84.2 | 1.00× | 357.0 | 357.0 | 1.00× | 14.44 | 12.73 | **0.88×** |
| `oxc/App.tsx` | 6.9 | 6.8 | 0.99× | 63.0 | 63.3 | 1.00× | 2.32 | 2.35 | 1.01× |
| `oxc/RadixUIAdoptionSection.jsx` | 0.1 | 0.2 | 2.92× | 0.6 | 0.5 | **0.89×** | 0.01 | 0.01 | 1.05× |
| `oxc/pdf.mjs` | 9.3 | 9.2 | 0.99× | 127.4 | 123.1 | 0.97× | 4.13 | 4.14 | 1.00× |
| `oxc/antd.js` | 232.2 | 237.7 | 1.02× | 732.7 | 738.6 | 1.01× | 32.30 | 33.68 | 1.04× |
| `oxc/binder.ts` | 3.2 | 3.0 | 0.95× | 0.0 | 0.0 | — | 0.52 | 0.52 | 1.00× |
| `oxc/kitchen-sink.tsx` | 18.4 | 20.5 | 1.12× | 186.8 | 195.2 | 1.04× | 6.13 | 6.13 | 1.00× |
| `real/moment-locales.js` | 265.2 | 269.9 | 1.02× | 125.3 | 177.7 | 1.42× | 1.71 | 1.80 | 1.05× |
| `real/faker-en.js` | 8.0 | 9.1 | 1.14× | 25.7 | 26.4 | 1.03× | 0.54 | 0.52 | 0.96× |
| `real/faker-fr.js` | 62.3 | 23.8 | **0.38×** | 5.7 | 6.3 | 1.11× | 0.17 | 0.13 | **0.76×** |
| `real/faker-cs_CZ.js` | 262.9 | 135.6 | **0.52×** | 1.3 | 1.4 | 1.07× | 0.34 | 0.22 | **0.64×** |
| `real/faker-zh_CN.js` | 75.8 | 72.1 | 0.95× | 29.9 | 48.3 | 1.62× | 0.33 | 0.37 | 1.13× |
| `real/faker-ja.js` | 55.5 | 60.6 | 1.09× | 15.5 | 23.9 | 1.54× | 0.20 | 0.21 | 1.08× |
| `real/faker-ru.js` | 91.0 | 102.4 | 1.13× | 33.8 | 29.6 | **0.88×** | 0.21 | 0.22 | 1.06× |
| `real/faker-th.js` | 62.8 | 88.8 | 1.41× | 1.9 | 2.8 | 1.46× | 0.10 | 0.13 | 1.26× |
| `real/iconv-lite-sbcs-data-generated.js` | 21.9 | 40.0 | 1.83× | 5.9 | 3.7 | **0.62×** | 0.05 | 0.07 | 1.33× |
| `real/intl-displaynames-th.js` | 105.3 | 155.9 | 1.48× | 72.9 | 75.9 | 1.04× | 0.31 | 0.39 | 1.23× |
| `real/intl-displaynames-ff-Adlm-BF.js` | 98.1 | 129.1 | 1.32× | 66.5 | 46.2 | **0.69×** | 0.27 | 0.29 | 1.07× |
| `real/intl-displaynames-zh-Hant-HK.js` | 76.1 | 75.8 | 1.00× | 30.5 | 78.5 | 2.57× | 0.24 | 0.29 | 1.21× |
| `real/niconicomments-BaseComment.ts` | 2.1 | 3.5 | 1.63× | 4.3 | 4.3 | 0.99× | 0.07 | 0.07 | 1.04× |
| `real/otak-lsp-extension.ts` | 10.3 | 19.5 | 1.89× | 13.2 | 11.6 | **0.88×** | 0.15 | 0.16 | 1.08× |
| `synth/ascii-small-4kb.js` | 0.1 | 0.1 | 0.92× | 0.0 | 0.0 | — | 0.01 | 0.01 | 1.00× |
| `synth/ascii-large-2mb.js` | 45.2 | 42.6 | 0.94× | 0.0 | 0.0 | — | 4.76 | 4.70 | 0.99× |
| `synth/latin-sparse-small-4kb.js` | 0.3 | 0.4 | 1.75× | 1.1 | 1.1 | 1.04× | 0.01 | 0.01 | 1.08× |
| `synth/latin-sparse-large-2mb.js` | 88.4 | 145.1 | 1.64× | 473.9 | 508.0 | 1.07× | 5.97 | 6.00 | 1.00× |
| `synth/latin-dense-small-4kb.js` | 3.2 | 5.4 | 1.68× | 3.1 | 2.2 | **0.72×** | 0.01 | 0.01 | 1.19× |
| `synth/latin-dense-large-2mb.js` | 2,090.4 | 2,619.5 | 1.25× | 4,255.5 | 1,083.2 | **0.25×** | 7.48 | 4.97 | **0.66×** |
| `synth/cjk-sparse-small-4kb.js` | 0.2 | 0.4 | 2.43× | 1.2 | 1.1 | 0.90× | 0.01 | 0.01 | 1.06× |
| `synth/cjk-sparse-large-2mb.js` | 70.8 | 118.5 | 1.67× | 455.0 | 477.0 | 1.05× | 5.94 | 5.89 | 0.99× |
| `synth/cjk-dense-small-4kb.js` | 2.9 | 4.6 | 1.56× | 2.0 | 1.4 | **0.72×** | 0.01 | 0.01 | 1.22× |
| `synth/cjk-dense-large-2mb.js` | 1,940.4 | 2,193.8 | 1.13× | 2,868.2 | 676.5 | **0.24×** | 5.47 | 3.67 | **0.67×** |
| `synth/emoji-sparse-100kb.js` | 3.2 | 4.7 | 1.48× | 26.3 | 23.9 | 0.91× | 0.27 | 0.27 | 1.00× |
| `synth/emoji-dense-100kb.js` | 71.8 | 116.8 | 1.63× | 110.0 | 53.3 | **0.48×** | 0.24 | 0.23 | 0.97× |
| `synth/clustered-tail-500kb.js` | 27.2 | 44.3 | 1.63× | 37.4 | 36.9 | 0.99× | 0.37 | 0.39 | 1.06× |
| `synth/clustered-head-500kb.js` | 27.1 | 33.2 | 1.22× | 36.4 | 26.1 | **0.72×** | 0.37 | 0.37 | 1.00× |
| `synth/single-char-early-500kb.js` | 8.4 | 8.3 | 0.99× | 158.4 | 145.6 | 0.92× | 1.77 | 1.76 | 1.00× |
<!--[[[end]]]-->

_(Note: On `oxc/checker.ts`, Build + AST Convert accounts for only \~3.1%–3.5% of total E2E time and both stages run at `1.00×`; the `0.88×` E2E ratio reflects 2-vCPU VM variance during parsing rather than a conversion speedup.)_

### Lookup Microbenchmarks (ns / Lookup, Default x86-64)

<!--[[[cog
cog.outl(readme_tables.lookup_microbench_table("x86_64-unknown-linux-gnu"))
]]]-->
| Fixture | Ascending `main`/`EF` (ns) | Asc Ratio | Random Stateless `main`/`EF` (ns) | RandS Ratio | Random Converter `main`/`EF` (ns) | RandC Ratio | Reverse Random `main`/`EF` (ns) | RevR Ratio |
| ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- | ----- |
| `oxc/checker.ts` | 0.7 / 0.7 | 1.00× | 1.2 / 1.3 | 1.11× | 2.1 / 2.7 | 1.28× | 1.3 / 2.7 | 2.10× |
| `oxc/App.tsx` | 0.7 / 0.7 | 1.04× | 1.2 / 1.4 | 1.18× | 2.6 / 3.0 | 1.14× | 1.3 / 2.9 | 2.25× |
| `oxc/RadixUIAdoptionSection.jsx` | 0.7 / 0.7 | 1.00× | 1.2 / 1.4 | 1.14× | 2.2 / 2.7 | 1.24× | 1.3 / 2.0 | 1.54× |
| `oxc/pdf.mjs` | 0.7 / 0.7 | 1.00× | 1.7 / 0.8 | **0.45×** | 0.9 / 0.9 | 1.00× | 2.1 / 2.0 | 0.96× |
| `oxc/antd.js` | 1.0 / 1.8 | 1.73× | 11.2 / 23.6 | 2.10× | 33.1 / 42.7 | 1.29× | 13.0 / 52.0 | 4.00× |
| `oxc/kitchen-sink.tsx` | 0.9 / 1.4 | 1.58× | 8.5 / 31.4 | 3.68× | 31.8 / 40.0 | 1.26× | 10.6 / 71.8 | 6.78× |
| `real/moment-locales.js` | 14.3 / 12.9 | 0.91× | 20.3 / 27.8 | 1.37× | 76.8 / 49.6 | **0.65×** | 23.7 / 121.0 | 5.11× |
| `real/faker-en.js` | 0.8 / 1.1 | 1.32× | 7.6 / 22.9 | 3.03× | 23.9 / 30.6 | 1.28× | 9.1 / 46.1 | 5.09× |
| `real/faker-fr.js` | 2.2 / 4.9 | 2.18× | 12.4 / 36.9 | 2.97× | 40.7 / 42.9 | 1.06× | 14.3 / 90.6 | 6.33× |
| `real/faker-cs_CZ.js` | 11.4 / 26.6 | 2.34× | 17.7 / 36.5 | 2.06× | 69.7 / 44.2 | **0.63×** | 22.7 / 115.0 | 5.08× |
| `real/faker-zh_CN.js` | 6.2 / 14.5 | 2.34× | 16.4 / 27.6 | 1.68× | 59.4 / 45.9 | **0.77×** | 26.3 / 141.3 | 5.37× |
| `real/faker-ja.js` | 3.9 / 15.1 | 3.87× | 16.4 / 29.9 | 1.82× | 57.4 / 44.6 | **0.78×** | 20.7 / 109.6 | 5.28× |
| `real/faker-ru.js` | 7.9 / 26.1 | 3.30× | 21.8 / 28.7 | 1.32× | 81.0 / 40.5 | **0.50×** | 26.1 / 119.8 | 4.60× |
| `real/faker-th.js` | 7.7 / 26.4 | 3.44× | 20.6 / 22.9 | 1.11× | 76.1 / 36.5 | **0.48×** | 25.1 / 100.3 | 4.00× |
| `real/iconv-lite-sbcs-data-generated.js` | 3.7 / 15.6 | 4.20× | 16.4 / 31.3 | 1.90× | 59.6 / 43.0 | **0.72×** | 21.1 / 96.4 | 4.58× |
| `real/intl-displaynames-th.js` | 18.9 / 23.5 | 1.24× | 20.7 / 28.8 | 1.39× | 77.0 / 42.6 | **0.55×** | 25.4 / 123.2 | 4.85× |
| `real/intl-displaynames-ff-Adlm-BF.js` | 16.4 / 19.4 | 1.18× | 20.4 / 25.6 | 1.26× | 74.0 / 37.4 | **0.51×** | 25.0 / 120.9 | 4.84× |
| `real/intl-displaynames-zh-Hant-HK.js` | 6.5 / 17.9 | 2.77× | 16.6 / 30.2 | 1.82× | 61.0 / 42.7 | **0.70×** | 21.4 / 117.8 | 5.49× |
| `real/niconicomments-BaseComment.ts` | 0.9 / 1.6 | 1.73× | 8.5 / 17.9 | 2.11× | 32.0 / 29.8 | 0.93× | 10.6 / 38.9 | 3.66× |
| `real/otak-lsp-extension.ts` | 1.5 / 4.3 | 2.84× | 12.5 / 24.7 | 1.98× | 41.9 / 43.3 | 1.03× | 14.4 / 76.4 | 5.29× |
| `synth/latin-sparse-small-4kb.js` | 0.7 / 0.7 | 1.02× | 3.4 / 18.4 | 5.42× | 6.7 / 21.1 | 3.14× | 4.1 / 30.3 | 7.42× |
| `synth/latin-sparse-large-2mb.js` | 3.4 / 10.3 | 3.00× | 12.7 / 33.8 | 2.67× | 43.0 / 45.1 | 1.05× | 14.9 / 102.5 | 6.88× |
| `synth/latin-dense-small-4kb.js` | 3.3 / 7.5 | 2.29× | 11.2 / 24.3 | 2.16× | 38.4 / 34.3 | 0.90× | 13.0 / 83.9 | 6.45× |
| `synth/latin-dense-large-2mb.js` | 415.3 / 30.1 | **0.07×** | 48.9 / 35.2 | **0.72×** | 467.1 / 48.8 | **0.10×** | 65.4 / 179.3 | 2.74× |
| `synth/cjk-sparse-small-4kb.js` | 0.7 / 0.7 | 1.01× | 2.5 / 13.4 | 5.27× | 5.2 / 20.8 | 4.01× | 3.0 / 30.4 | 10.16× |
| `synth/cjk-sparse-large-2mb.js` | 2.7 / 13.8 | 5.06× | 12.4 / 30.0 | 2.42× | 40.5 / 36.2 | **0.89×** | 14.3 / 104.3 | 7.31× |
| `synth/cjk-dense-small-4kb.js` | 3.2 / 7.6 | 2.39× | 11.2 / 18.0 | 1.60× | 36.1 / 26.8 | **0.74×** | 13.0 / 59.7 | 4.59× |
| `synth/cjk-dense-large-2mb.js` | 330.7 / 24.7 | **0.07×** | 43.9 / 28.9 | **0.66×** | 394.5 / 46.5 | **0.12×** | 59.7 / 142.3 | 2.38× |
| `synth/emoji-sparse-100kb.js` | 0.8 / 1.0 | 1.24× | 6.3 / 32.5 | 5.17× | 24.7 / 37.0 | 1.50× | 7.6 / 69.6 | 9.21× |
| `synth/emoji-dense-100kb.js` | 13.1 / 25.4 | 1.94× | 21.3 / 29.7 | 1.39× | 78.4 / 44.4 | **0.57×** | 26.0 / 127.9 | 4.92× |
| `synth/clustered-tail-500kb.js` | 2.2 / 1.8 | **0.84×** | 13.7 / 2.3 | **0.17×** | 2.7 / 2.9 | 1.05× | 17.1 / 4.0 | **0.24×** |
| `synth/clustered-head-500kb.js` | 2.1 / 1.3 | **0.60×** | 13.7 / 3.1 | **0.23×** | 2.8 / 1.4 | **0.52×** | 17.0 / 3.3 | **0.19×** |
| `synth/single-char-early-500kb.js` | 0.7 / 0.7 | 1.01× | 1.2 / 2.7 | 2.28× | 0.7 / 0.7 | 1.00× | 1.3 / 2.0 | 1.57× |
<!--[[[end]]]-->

## Recommendations Before Merging into `oxc`

1. **Ready to ship**: With `BLOCK_SIZE = 128`, simplified `count_deltas`, the `trailing_zeros` / leading-ASCII / trailing-ASCII lookup fast paths, and pre-merge hardening landed on `dev/elias-fano` (`8ebcf3752b7f`), `NonAsciiIndex` delivers 69%–95% heap savings (100% on pure ASCII), parity on `oxc`'s own fixtures (`0.984×–1.007×` AST Convert), large speedups on multi-MB dense files (`0.24×–0.35×`) and random converter lookups (`0.744×–0.820×`), and `0.835×` ARM64 / `1.239×` x86-64 SSE2 build times, in exchange for a `1.13×–1.17×` ascending AST Convert trade-off (`+1.5%–3.7%` summed E2E) across the 14 locale-heavy real-world fixtures.

2. **Speed up mid-file reverse lookup (`utf8_offset`) only if hot-path usage grows**: Consider reducing `forward_pointers` stride from 256 to 64 if `convert_offset_back` shows up in `oxlint` autofix profiles.

3. **Add non-ASCII fixtures to `oxc`'s `bench_estree`**: Add at least `moment/min/locales.js`, a dense CJK file (such as `faker/zh_CN`), a 4-byte surrogate-pair file (`intl-displaynames/ff-Adlm-BF`), and a non-ASCII-commented TypeScript file (`otak-lsp/extension.ts`) to `tasks/benchmark/benches/parser.rs` so future changes to `utf8_to_utf16` are continuously regression-tested on non-ASCII workloads.

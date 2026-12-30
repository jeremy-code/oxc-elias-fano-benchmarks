# Benchmark suite recipes for oxc-elias-fano-benchmarks.

# List available recipes
default:
    @just --list

# Download oxc and real-world non-ASCII fixtures from jsDelivr (cached in fixtures/)
fetch:
    bash scripts/fetch_fixtures.sh

# Fetch fixtures, verify 100% equivalence, and run memory + latency report (defaults to results/<target-triple>/)
report out="": fetch
    cargo run --release --bin bench-report -- {{ if out != "" { "--output-dir " + out } else { "" } }}

# Regenerate README.md benchmark tables from results/<target-triple>/benchmark_results.json (requires cogapp)
readme:
    cog -r README.md

# Verify README.md benchmark tables are up to date with results/
readme-check:
    cog --check README.md

# Run Criterion microbenchmarks (HTML reports in target/criterion/)
criterion: fetch
    cargo bench

# Run all unit tests for BitVec, EliasFano, and NonAsciiIndex
test:
    cargo test --release

# Remove cached downloaded fixtures
clean-fixtures:
    rm -rf fixtures/oxc fixtures/real

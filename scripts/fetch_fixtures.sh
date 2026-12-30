#!/usr/bin/env bash
set -euo pipefail

# Downloads the 7 oxc benchmark fixtures (TestFiles::complicated()) into fixtures/oxc/
# and the 14 real-world non-ASCII fixtures into fixtures/real/.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
FIXTURES_DIR="${SCRIPT_DIR}/../fixtures"
OXC_DIR="${FIXTURES_DIR}/oxc"
REAL_DIR="${FIXTURES_DIR}/real"
mkdir -p "${OXC_DIR}" "${REAL_DIR}"

OXC_FILES=(
  "checker.ts|https://cdn.jsdelivr.net/gh/microsoft/TypeScript@v5.3.3/src/compiler/checker.ts"
  "App.tsx|https://cdn.jsdelivr.net/gh/excalidraw/excalidraw@f6d85bc80fe328e8f472636eb0d541f7bb891aa0/packages/excalidraw/components/App.tsx"
  "RadixUIAdoptionSection.jsx|https://cdn.jsdelivr.net/gh/oxc-project/benchmark-files@cd3bc3d431452b640f5dfcabbc22a8d8a388f393/RadixUIAdoptionSection.jsx"
  "pdf.mjs|https://cdn.jsdelivr.net/npm/pdfjs-dist@4.0.269/build/pdf.mjs"
  "antd.js|https://cdn.jsdelivr.net/npm/antd@4.16.1/dist/antd.js"
  "binder.ts|https://cdn.jsdelivr.net/gh/microsoft/TypeScript@v5.3.3/src/compiler/binder.ts"
  "kitchen-sink.tsx|https://cdn.jsdelivr.net/gh/oxc-project/benchmark-files@cd3bc3d431452b640f5dfcabbc22a8d8a388f393/kitchen-sink.tsx"
)

REAL_FILES=(
  "moment-locales.js|https://cdn.jsdelivr.net/npm/moment@2.29.1/min/locales.js"
  "faker-en.js|https://cdn.jsdelivr.net/npm/@faker-js/faker@10.6.0/dist/en-Blck6vH3.js"
  "faker-fr.js|https://cdn.jsdelivr.net/npm/@faker-js/faker@10.6.0/dist/fr-Du1jdv9B.js"
  "faker-cs_CZ.js|https://cdn.jsdelivr.net/npm/@faker-js/faker@10.6.0/dist/cs_CZ-BJVvPeqH.js"
  "faker-zh_CN.js|https://cdn.jsdelivr.net/npm/@faker-js/faker@10.6.0/dist/zh_CN-2cuaKeu0.js"
  "faker-ja.js|https://cdn.jsdelivr.net/npm/@faker-js/faker@10.6.0/dist/ja-CSRunEt8.js"
  "faker-ru.js|https://cdn.jsdelivr.net/npm/@faker-js/faker@10.6.0/dist/ru-CAoluEif.js"
  "faker-th.js|https://cdn.jsdelivr.net/npm/@faker-js/faker@10.6.0/dist/th-BrjCzeAz.js"
  "iconv-lite-sbcs-data-generated.js|https://cdn.jsdelivr.net/npm/iconv-lite@0.7.4/encodings/sbcs-data-generated.js"
  "intl-displaynames-th.js|https://cdn.jsdelivr.net/npm/@formatjs/intl-displaynames@8.0.8/locale-data/th.js"
  "intl-displaynames-ff-Adlm-BF.js|https://cdn.jsdelivr.net/npm/@formatjs/intl-displaynames@8.0.8/locale-data/ff-Adlm-BF.js"
  "intl-displaynames-zh-Hant-HK.js|https://cdn.jsdelivr.net/npm/@formatjs/intl-displaynames@8.0.8/locale-data/zh-Hant-HK.js"
  "niconicomments-BaseComment.ts|https://cdn.jsdelivr.net/gh/xpadev-net/niconicomments@v0.5.0/src/comments/BaseComment.ts"
  "otak-lsp-extension.ts|https://cdn.jsdelivr.net/gh/tsuyoshi-otake/otak-lsp@v1.0.37/client/src/extension.ts"
)

fetch_group() {
  local out_dir="$1"
  shift
  for entry in "$@"; do
    IFS='|' read -r name url <<< "${entry}"
    local dest="${out_dir}/${name}"
    if [[ -s "${dest}" ]]; then
      echo "  [cached] ${name}"
    else
      echo "  [fetch]  ${name} <- ${url}"
      curl -sSL --retry 3 -o "${dest}" "${url}"
    fi
  done
}

echo "Fetching oxc fixtures..."
fetch_group "${OXC_DIR}" "${OXC_FILES[@]}"

echo "Fetching real-world non-ASCII fixtures..."
fetch_group "${REAL_DIR}" "${REAL_FILES[@]}"

echo "All 21 remote fixtures ready in ${FIXTURES_DIR}"

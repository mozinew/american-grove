#!/usr/bin/env bash
# Build a public-safe Universal DMG. The remap flags replace the local home and
# checkout paths embedded by dependency panic locations and debug metadata.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ -x "${HOME}/.cargo/bin/cargo" ]]; then
  export PATH="${HOME}/.cargo/bin:${PATH}"
fi

if [[ -n "${RUSTFLAGS:-}" ]]; then
  export RUSTFLAGS="${RUSTFLAGS} --remap-path-prefix=${HOME}=/home/builder --remap-path-prefix=${ROOT}=/workspace"
else
  export RUSTFLAGS="--remap-path-prefix=${HOME}=/home/builder --remap-path-prefix=${ROOT}=/workspace"
fi

printf 'Building public-safe Universal macOS release with remapped paths...\n'
npm run tauri build -- --target universal-apple-darwin --bundles dmg

printf 'Build finished. Validate the artifact with:\n'
printf '  python3 scripts/check_public_hygiene.py --binary target/universal-apple-darwin/release/american-grove\n'

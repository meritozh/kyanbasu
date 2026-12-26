#!/usr/bin/env bash
# Ensures ../acp-universe/packages/acp-panel exists for `nsh package` in CI
# (where only this repository is checked out). Leaves an existing local
# sibling checkout untouched.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
ACP_UNIVERSE_DIR="${ROOT_DIR}/../acp-universe"
ACP_PANEL_MANIFEST="${ACP_UNIVERSE_DIR}/packages/acp-panel/nsh.json"
ACP_UNIVERSE_REPO="https://github.com/meritozh/acp-universe.git"
ACP_UNIVERSE_REV="b409ddadace885fe4ac010e5a8f395e90d9576eb"

if [[ -f "${ACP_PANEL_MANIFEST}" ]]; then
  echo "✓ acp-panel present at ${ACP_UNIVERSE_DIR}/packages/acp-panel"
  exit 0
fi

echo "→ Fetching acp-universe@${ACP_UNIVERSE_REV} into ${ACP_UNIVERSE_DIR}..."
rm -rf "${ACP_UNIVERSE_DIR}"
mkdir -p "${ACP_UNIVERSE_DIR}"
git -C "${ACP_UNIVERSE_DIR}" init -q
git -C "${ACP_UNIVERSE_DIR}" remote add origin "${ACP_UNIVERSE_REPO}"
git -C "${ACP_UNIVERSE_DIR}" fetch --depth 1 origin "${ACP_UNIVERSE_REV}"
git -C "${ACP_UNIVERSE_DIR}" checkout -q FETCH_HEAD

if [[ ! -f "${ACP_PANEL_MANIFEST}" ]]; then
  echo "✗ Missing ${ACP_PANEL_MANIFEST} after fetching acp-universe" >&2
  exit 1
fi
echo "✓ Fetched acp-panel into ${ACP_UNIVERSE_DIR}/packages/acp-panel"

#!/bin/bash
# Runs every check CI runs (ci.yml), so a push can be verified locally in one go: lint, format,
# dependency audits and tests of the Rust core and the TypeScript UI. Every step runs even when
# an earlier one fails; a summary at the end lists what failed, and the exit code is 1 then.
# Needs cargo-audit (`cargo install cargo-audit`).
set -u
cd "$(dirname "$0")/.."

steps=(
  "cargo lint|cargo lint"
  "cargo fmt|cargo fmt --check"
  "cargo audit|cargo audit --deny warnings"
  "npm audit|npm audit"
  "typecheck|npx tsc --noEmit"
  "cargo test|cargo test --locked --workspace"
  "npm test|npm test"
)

if [ -t 1 ]; then
  bold=$'\033[1m' green=$'\033[32m' red=$'\033[31m' reset=$'\033[0m'
else
  bold='' green='' red='' reset=''
fi

failed=()
summary=()
for step in "${steps[@]}"; do
  name=${step%%|*}
  cmd=${step#*|}
  printf '\n%s==> %s%s  (%s)\n' "$bold" "$name" "$reset" "$cmd"
  start=$SECONDS
  if eval "$cmd"; then
    summary+=("${green}✓${reset} $name ($((SECONDS - start))s)")
  else
    summary+=("${red}✗ $name${reset} ($((SECONDS - start))s)")
    failed+=("$name")
  fi
done

printf '\n%sSummary%s\n' "$bold" "$reset"
printf '  %s\n' "${summary[@]}"
if [ ${#failed[@]} -gt 0 ]; then
  printf '\n%s%d of %d checks failed:%s %s\n' "$red" "${#failed[@]}" "${#steps[@]}" "$reset" "${failed[*]}"
  exit 1
fi
printf '\n%sAll %d checks passed.%s\n' "$green" "${#steps[@]}" "$reset"

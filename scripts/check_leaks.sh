#!/usr/bin/env bash
set -euo pipefail

# Pre-push leak check for LUNA repository (Linux/macOS/cloud equivalent of check_leaks.ps1)
REPO_ROOT="$(git rev-parse --show-toplevel)"
cd "$REPO_ROOT"

ISSUES=0

report_issue() {
  echo "  - $1" >&2
  ISSUES=$((ISSUES + 1))
}

while IFS= read -r -d '' file; do
  [[ -f "$file" ]] || continue

  # 1. Forbidden filenames
  if [[ "$file" =~ \.(key|pem|p12|pfx)$ ]] || [[ "$(basename "$file")" =~ ^\.env($|\.) ]] || [[ "$file" =~ (id_rsa|id_ed25519) ]]; then
    report_issue "FORBIDDEN FILE: $file"
    continue
  fi

  # Skip checker scripts and binary files
  if [[ "$file" =~ (check_leaks\.(ps1|sh)|\.(png|ico|jpg|jpeg|webp|woff2?|zip|exe|msi))$ ]]; then
    continue
  fi

  # 2. Content checks
  check_pattern() {
    local label="$1"
    local pattern="$2"
    if grep -nE "$pattern" "$file" >/dev/null 2>&1; then
      while IFS= read -r match; do
        local lineno="${match%%:*}"
        report_issue "[$label] $file:$lineno"
      done < <(grep -nE "$pattern" "$file" || true)
    fi
  }

  check_pattern "Private key header" '-----BEGIN [A-Z ]*PRIVATE KEY-----'
  check_pattern "Minisign secret key" 'untrusted comment:[[:space:]]*minisign (encrypted )?secret key'
  check_pattern "GitHub token" '(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}'
  check_pattern "AWS access key" 'AKIA[0-9A-Z]{16}'
  check_pattern "API/Slack token" 'sk-[A-Za-z0-9]{20,}|xox[baprs]-[A-Za-z0-9-]{10,}'
  check_pattern "Hardcoded Windows user path" '[A-Za-z]:\\Users\\[A-Za-z0-9._-]+\\'
  check_pattern "Hardcoded home path" '(/home/[a-zA-Z0-9._-]+/|/Users/[a-zA-Z0-9._-]+/)'
  check_pattern "Hardcoded local D: workspace path" 'D:\\05_'
done < <(git ls-files -z --cached --others --exclude-standard)

if [[ "$ISSUES" -gt 0 ]]; then
  echo "LEAK CHECK FAILED ($ISSUES issue(s) found)." >&2
  exit 1
fi

echo "LEAK CHECK PASSED: No secrets, keys, or private local paths detected."

#!/usr/bin/env bash
# Added lines since <base> that often, not always, break a rule in CLAUDE.md.
# Prints file:line: text, and says so when code was added without any test. Covers uncommitted changes and new files. Read only.
#   bash .claude/skills/audit/red-flags.sh <base commit or branch>
set -euo pipefail

base=${1:?usage: red-flags.sh <base commit or branch>}
cd "$(git rev-parse --show-toplevel)"
git rev-parse --verify --quiet "$base^{commit}" >/dev/null || { echo "no such commit: $base" >&2; exit 1; }

where=(src desktop tests '*.toml' ':!desktop/ui/vendor')
{
  git diff --no-ext-diff --no-color -U0 "$base" -- "${where[@]}"
  git ls-files -z --others --exclude-standard -- "${where[@]}" |
    while IFS= read -r -d '' file; do
      # Exits with 1 because the files differ.
      git diff --no-ext-diff --no-color -U0 --no-index -- /dev/null "$file" || true
    done
} | awk '
  /^\+\+\+ /  { file = substr($0, 7); test = (file ~ /^tests\/|\/testing\.rs$|^desktop\/e2e\//); next }
  /^@@ /      { split($3, at, /[+,]/); line = at[2] - 1
                in_tests = test || ($0 ~ /@@ mod tests/); next }
  !/^\+/      { next }
              { line++; text = substr($0, 2) }
  text ~ /^mod tests/ { in_tests = 1 }
  text ~ /[^ \t]/ && text !~ /^[ \t]*\/\// && file ~ /\.(rs|js|mjs)$/ { if (in_tests) tests++; else code++ }
  text ~ /innerHTML|outerHTML|insertAdjacentHTML|https?:\/\/|api\.write|--force|--amend|--no-verify|credentials|oauth|keyring|reqwest|ureq|hyper|Paths::from_env/ ||
  text ~ /tracing::.*(token|secret|password|env)/ ||
  (!in_tests && text ~ /\.unwrap\(\)|\.expect\(|Command::new\("|println!|remove_file|remove_dir/) {
    sub(/^[ \t]+/, "", text); print file ":" line ": " substr(text, 1, 160)
  }
  END { if (code && !tests) print "no test: " code " new lines of code and not one in a test" }'

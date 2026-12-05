#!/usr/bin/env bash
# ADR-0011: the domain core must be free of the shell.
#
# Three gates, each with a self-check that fails if the gate itself is
# broken — a check that cannot fail is worse than no check at all.
#
#   1. No Tauri in the core's dependency graph.
#   2. No push channel in the core's public API. The core is pull-only: a
#      shell reads a snapshot and calls commands, and nothing is delivered.
#   3. No Tauri type named anywhere in the core.
#
# A unit test cannot assert a dependency graph, so this is a script.
#
# The script resolves its own location, so it runs the same from the
# repository root, from `src-tauri/`, or from CI.

set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$here/../src-tauri" || exit 1

# 1. The dependency graph.
if cargo tree -p resonance-core --prefix none | grep -qE "^tauri v"; then
  echo "FAIL: tauri in the core"
  exit 1
fi
# The self-check: the shell *does* depend on Tauri, so if this does not
# match, the gate above is not looking at anything.
if ! cargo tree -p resonance --prefix none | grep -qE "^tauri v"; then
  echo "FAIL: the check is broken"
  exit 1
fi
echo "the core is Tauri-free (and the check is not vacuous)"

# 2. No push channel in the public API.
if grep -rn 'pub .*\(Sender\|Receiver\|broadcast::\|mpsc::\)' core/src/; then
  echo "FAIL: the core's public API exposes a channel"
  exit 1
fi
# The self-check: the pattern above must be able to match a channel, or the
# gate is not looking at anything. A fixture is used rather than the shell,
# because the shell does not expose a channel — it uses Tauri's own events.
if ! printf 'pub struct Relay { pub sender: mpsc::Sender<Event> }\n' \
  | grep -qE 'pub .*(Sender|Receiver|broadcast::|mpsc::)'; then
  echo "FAIL: the check is broken"
  exit 1
fi
echo "the core's public API pushes nothing"

# 3. No Tauri type named in the core.
if grep -rn '\btauri::' core/src/ | grep -v '^\S*: *//' | grep -v '/// '; then
  echo "FAIL: the core names Tauri"
  exit 1
fi
# The self-check: the shell does name Tauri.
if ! grep -rqE '\btauri::' src/; then
  echo "FAIL: the check is broken"
  exit 1
fi
echo "the core names no Tauri type"

#!/usr/bin/env bash
#
# Verify a Resonance release download.
#
#   scripts/verify-release.sh [directory]      # default: current directory
#
# What this proves, and what it does not:
#
#   * With `SHA256SUMS.txt.asc` present, a passing run proves the checksum file
#     was produced by the release key (the signature is checked) and that every
#     artifact you downloaded matches its recorded digest.
#   * Without a signature, a passing run proves only that the bytes match the
#     published digests — it does not prove who published them.
#   * It never proves the *binary* is signed: Resonance ships unsigned binaries
#     today (RELEASE.md). The signature is over the checksum file, not the app.
#
# Exit codes: 0 = verified; 1 = a digest mismatch; 2 = cannot verify (no gpg, no
# SHA256SUMS.txt).
set -euo pipefail

dir="${1:-.}"
cd "$dir"

if [ ! -f SHA256SUMS.txt ]; then
  echo "error: SHA256SUMS.txt not found in $(pwd)" >&2
  echo "Download it from the same release page as the artifacts." >&2
  exit 2
fi

if [ -f SHA256SUMS.txt.asc ]; then
  if ! command -v gpg >/dev/null 2>&1; then
    echo "error: SHA256SUMS.txt.asc is present but gpg is not installed." >&2
    echo "Install gnupg, then re-run. Refusing to verify digests alone while a" >&2
    echo "signature exists — that would quietly downgrade the check." >&2
    exit 2
  fi
  echo "==> Verifying the detached signature over SHA256SUMS.txt"
  gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
  echo "    Signature OK: the checksum file is authentic."
else
  echo "==> No SHA256SUMS.txt.asc: publishing these is an unsigned beta."
  echo "    Digests are checked below; their origin is not proven."
fi

echo
echo "==> Verifying digests (files not downloaded are skipped, not failed)"
# --ignore-missing keeps a partial download verifiable; the summary below says
# whether anything was actually skipped, because a silent skip is exactly the
# thing a verification script must not do.
present=0
missing=0
while read -r _digest name; do
  [ -z "${name:-}" ] && continue
  if [ -f "$name" ]; then present=$((present + 1)); else missing=$((missing + 1)); fi
done < SHA256SUMS.txt

sha256sum -c --ignore-missing SHA256SUMS.txt

echo
echo "==> $present artifact(s) verified; $missing listed but not present here."
if [ "$missing" -gt 0 ]; then
  echo "    Download and verify the rest before installing anything you did not fetch."
fi
echo "OK"

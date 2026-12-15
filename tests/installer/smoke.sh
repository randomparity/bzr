#!/bin/sh
# Smoke tests for install.sh. Runs against local file:// fixtures.
# Exits 0 if all sub-tests pass; non-zero on first failure.
set -eu

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
INSTALL_SH="$REPO_ROOT/install.sh"

if [ ! -f "$INSTALL_SH" ]; then
  echo "smoke: $INSTALL_SH not found" >&2
  exit 1
fi

WORKDIR="$(mktemp -d)"
cleanup() { rm -rf "$WORKDIR"; }
trap cleanup EXIT

mkfixtures() {
  # $1 = fixtures dir, $2 = tag, $3 = target, $4 = smoke exit status (optional)
  # $5 = interpreter (optional, omit to exercise the shell's executable-text fallback)
  fix="$1"
  tag="$2"
  target="$3"
  staging="bzr-$tag-$target"
  mkdir -p "$fix/$staging"
  {
    if [ -n "${5:-}" ]; then
      printf '#!%s\n' "$5"
    fi
    cat <<'STUB'
[ "$#" -eq 1 ] && [ "$1" = "--version" ] || exit 82
echo 'stub stdout'
case "${LC_ALL:-$LANG}" in
  ja*) printf 'bzr: libdbus-1.so.3: 見つかりません\n' >&2 ;;
  *) printf 'bzr: libdbus-1.so.3: \033missing\007\r\177\n' >&2 ;;
esac
STUB
    if [ -n "${5:-}" ]; then
      printf '%s\n' "printf 'detail\nmore\nhidden line\n' >&2"
    else
      echo "printf '%2048s' 'hidden tail' >&2"
    fi
    printf 'exit %s\n' "${4:-0}"
  } >"$fix/$staging/bzr"
  chmod 0755 "$fix/$staging/bzr"
  echo "fake LICENSE" >"$fix/$staging/LICENSE"
  echo "fake README" >"$fix/$staging/README.md"
  (cd "$fix" && tar czf "$staging.tar.gz" "$staging" && rm -rf "$staging")
  # Generate SHA256SUMS over the tarball.
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$fix" && sha256sum ./*.tar.gz >SHA256SUMS)
  else
    (cd "$fix" && shasum -a 256 ./*.tar.gz >SHA256SUMS)
  fi
}

detect_native_target() {
  os="$(uname -s)"
  arch="$(uname -m)"
  case "$os/$arch" in
  Linux/x86_64) echo x86_64-unknown-linux-gnu ;;
  Linux/aarch64 | Linux/arm64) echo aarch64-unknown-linux-gnu ;;
  Linux/ppc64le) echo powerpc64le-unknown-linux-gnu ;;
  Linux/s390x) echo s390x-unknown-linux-gnu ;;
  Darwin/arm64) echo aarch64-apple-darwin ;;
  *) echo "" ;;
  esac
}

test_success_path() {
  case_name="$1"
  skip_smoke="$2"
  fixture_status="$3"
  td="$WORKDIR/$case_name"
  fixtures="$td/releases/v0.0.0-test"
  install_dir="$td/test bin"
  target="$(detect_native_target)"
  if [ -z "$target" ]; then
    echo "smoke: skipping $case_name on unsupported host" >&2
    return 0
  fi
  mkfixtures "$fixtures" "v0.0.0-test" "$target" "$fixture_status"

  if ! BZR_BASE_URL="file://$td/releases" \
    BZR_VERSION="v0.0.0-test" \
    BZR_INSTALL_DIR="$install_dir" \
    BZR_SKIP_SMOKE="$skip_smoke" \
    sh "$INSTALL_SH" >"$td/output" 2>&1 ||
    [ ! -x "$install_dir/bzr" ] ||
    ! grep -Fq "installed bzr to $install_dir/bzr" "$td/output" ||
    grep -Fq -e 'stub stdout' -e 'libdbus-1.so.3' "$td/output"; then
    echo "smoke: $case_name failed to install $install_dir/bzr" >&2
    cat "$td/output" >&2
    return 1
  fi
  echo "smoke: $case_name OK"
}

test_smoke_failure() {
  case_name="$1"
  td="$WORKDIR/$case_name"
  fixtures="$td/releases/v0.0.0-test"
  install_dir="$td/test bin"
  target="$(detect_native_target)"
  if [ -z "$target" ]; then
    echo "smoke: skipping $case_name on unsupported host" >&2
    return 0
  fi
  mkfixtures "$fixtures" "v0.0.0-test" "$target" "$2" "$3"
  case "$case_name" in
  head_failure | tr_failure)
    tool="${case_name%_failure}"
    printf '#!/bin/sh\nexit 127\n' >"$td/$tool"
    chmod +x "$td/$tool"
    ;;
  log_failure)
    cat >"$td/mktemp" <<STUB
#!/bin/sh
[ "\$1" = -d ] || exit 1
exec "$(command -v mktemp)" "\$@"
STUB
    chmod +x "$td/mktemp"
    ;;
  esac

  rc=0
  PATH="$td:$PATH" LC_ALL='' LANG=ja_JP.UTF-8 BZR_BASE_URL="file://$td/releases" \
    BZR_VERSION="v0.0.0-test" \
    BZR_INSTALL_DIR="$install_dir" \
    BZR_SKIP_SMOKE='' \
    sh "$INSTALL_SH" >"$td/stdout" 2>"$td/output" || rc=$?

  if [ "$rc" != "7" ] || [ ! -x "$install_dir/bzr" ] ||
    ! grep -Fq "bzr installed at $install_dir/bzr but failed to run." "$td/output" ||
    ! grep -Fq "If this is Linux" "$td/output" ||
    grep -Fq -e "installed bzr to" -e "is not on your PATH" -e 'stub stdout' \
      "$td/output" "$td/stdout"; then
    echo "smoke: expected exit 7 and a failure for $install_dir/bzr, got exit $rc" >&2
    cat "$td/output" >&2
    return 1
  fi
  if [ "$case_name" = smoke_failure ] || [ "$case_name" = text_fallback_failure ]; then
    if ! awk '
    $0 == "install.sh: bzr: libdbus-1.so.3: missing" { diagnostic = NR }
    /If this is Linux/ { hint = NR }
    diagnostic && !hint && (/hidden/ || length > 1024) { overflow = 1 }
    END { exit !(diagnostic && hint > diagnostic && !overflow) }
    ' "$td/output"; then
      echo "smoke: $case_name expected bounded, clean stderr before the hints" >&2
      return 1
    fi
  fi
  echo "smoke: $case_name OK"
}

test_checksum_mismatch() {
  td="$WORKDIR/checksum"
  mkdir -p "$td"
  fixtures="$td/releases/v0.0.0-test"
  install_dir="$td/bin"
  mkdir -p "$fixtures"
  target="$(detect_native_target)"
  if [ -z "$target" ]; then
    echo "smoke: skipping checksum_mismatch on unsupported host" >&2
    return 0
  fi
  mkfixtures "$fixtures" "v0.0.0-test" "$target"
  # Corrupt the archive after sums were generated.
  echo "tampered" >>"$fixtures/bzr-v0.0.0-test-$target.tar.gz"

  set +e
  BZR_BASE_URL="file://$td/releases" \
    BZR_VERSION="v0.0.0-test" \
    BZR_INSTALL_DIR="$install_dir" \
    BZR_SKIP_SMOKE=1 \
    sh "$INSTALL_SH" >/dev/null 2>&1
  rc=$?
  set -e

  if [ "$rc" != "5" ]; then
    echo "smoke: expected exit 5 (checksum mismatch), got $rc" >&2
    return 1
  fi
  if [ -e "$install_dir/bzr" ]; then
    echo "smoke: bzr should NOT be installed when checksum fails" >&2
    return 1
  fi
  echo "smoke: checksum_mismatch OK"
}

test_unsupported_target() {
  td="$WORKDIR/unsupported"
  mkdir -p "$td"
  install_dir="$td/bin"
  mkdir -p "$td/stub"
  # Stub `uname` that reports an unsupported arch.
  cat >"$td/stub/uname" <<'STUB'
#!/bin/sh
case "$1" in
  -s) echo Linux ;;
  -m) echo riscv64 ;;
  *)  echo Linux ;;
esac
STUB
  chmod +x "$td/stub/uname"

  set +e
  PATH="$td/stub:$PATH" \
    BZR_VERSION="v0.0.0-test" \
    BZR_INSTALL_DIR="$install_dir" \
    BZR_SKIP_SMOKE=1 \
    sh "$INSTALL_SH" >/dev/null 2>&1
  rc=$?
  set -e

  if [ "$rc" != "2" ]; then
    echo "smoke: expected exit 2 (unsupported), got $rc" >&2
    return 1
  fi
  echo "smoke: unsupported_target OK"
}

test_missing_dep() {
  td="$WORKDIR/missingdep"
  mkdir -p "$td"
  install_dir="$td/bin"
  # Build a minimal PATH that excludes tar but keeps everything else.
  # We do this by pointing PATH at a curated list of dirs known to contain
  # required tools but never tar (we'll skip if tar is the only path that
  # contains it on this host).
  mkdir -p "$td/sandbox"
  for tool in sh uname mktemp curl wget sha256sum shasum sed grep cp mkdir chmod head rm; do
    src="$(command -v "$tool" 2>/dev/null || true)"
    [ -n "$src" ] && ln -s "$src" "$td/sandbox/$tool"
  done

  set +e
  PATH="$td/sandbox" \
    BZR_VERSION="v0.0.0-test" \
    BZR_INSTALL_DIR="$install_dir" \
    BZR_SKIP_SMOKE=1 \
    sh "$INSTALL_SH" >/dev/null 2>&1
  rc=$?
  set -e

  if [ "$rc" != "3" ]; then
    echo "smoke: expected exit 3 (missing dep), got $rc" >&2
    return 1
  fi
  echo "smoke: missing_dep OK"
}

test_success_path success_path '' 0
test_success_path skip_smoke 1 81
test_smoke_failure smoke_failure 81 /bin/sh
test_smoke_failure text_fallback_failure 81 ''
test_smoke_failure launch_failure 0 "$WORKDIR/missing-interpreter"
test_smoke_failure log_failure 81 /bin/sh
test_smoke_failure tr_failure 81 /bin/sh
test_smoke_failure head_failure 81 /bin/sh
test_checksum_mismatch
test_unsupported_target
test_missing_dep
echo "smoke: all sub-tests passed"

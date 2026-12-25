#!/bin/sh
# Exercise actual macOS ACL inheritance through each published installer.
set -eu
[ "$(uname -s)" = Darwin ] || exit 0
# shellcheck disable=SC1007
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT=$(mktemp -d)
ROOT=$(cd "$ROOT" && pwd -P)
cleanup() {
  rc=$?
  if [ "$rc" -ne 0 ]; then
    for output in "$ROOT/out" "$ROOT/err"; do
      if [ -f "$output" ]; then cat "$output" >&2; fi
    done
  fi
  chmod -RN "$ROOT"
  rm -r "$ROOT"
  exit "$rc"
}
trap cleanup EXIT
PATH="$(dirname "$BZR_BIN"):$PATH"
export PATH
owner=$(id -un)
installers='rust posix'
if command -v pwsh >/dev/null; then installers="$installers powershell"; fi

install() {
  case "$1" in
  rust) "$BZR_BIN" skills install --agent standard --project "$2" ;;
  posix) BZR_SKILL_DEST_ROOT="$2" sh "$HERE/../install.sh" --agent standard ;;
  powershell) BZR_SKILL_DEST_ROOT="$2" pwsh -NoProfile -File "$HERE/../install.ps1" -Agent standard ;;
  esac
}

# Synthetic ACL text isolates read-only, mutation and malformed parsing outcomes.
check_entries() {
  rights=$1
  expected=$2
  header=${3:-!#acl 1}
  cat "$HERE/../../src/skills/macos_staging.js" >"$ROOT/probe.js"
  printf '\nfunction run() { checkEntries(["%s", "group:fixture:20:allow,file_inherit:%s"], "501"); }\n' \
    "$header" "$rights" >>"$ROOT/probe.js"
  if /usr/bin/osascript -l JavaScript "$ROOT/probe.js" >"$ROOT/out" 2>"$ROOT/err"; then
    [ "$expected" = safe ]
  else
    [ "$expected" = warning ]
  fi
}
check_entries "" safe
check_entries read,readattr,readextattr,readsecurity safe
check_entries read,synchronize safe
check_entries write,synchronize warning
for right in write append delete delete_child writeattr writeextattr writesecurity chown; do
  check_entries "$right" warning
done
check_entries unknown_right warning
check_entries allow warning
check_entries deny warning
for flags in no_inherit defer_inherit defer_inherit,no_inherit no_inherit,defer_inherit; do
  check_entries read,synchronize safe "!#acl 1 $flags"
  check_entries write,synchronize warning "!#acl 1 $flags"
done
check_entries read warning '!#acl 2'
check_entries read warning '!#acl 1 unknown_flag'

# libSystem omits the rights separator when serializing valid empty ACEs.
cat "$HERE/../../src/skills/macos_staging.js" >"$ROOT/native-empty.js"
cat >>"$ROOT/native-empty.js" <<'JAVASCRIPT'
function run() {
    ObjC.bindFunction("acl_from_text", ["void *", ["string"]]);
    ObjC.bindFunction("acl_valid", ["int", ["void *"]]);
    ObjC.bindFunction("acl_to_text", ["void *", ["void *", "long *"]]);
    ObjC.bindFunction("acl_free", ["int", ["void *"]]);
    const principal = "group:ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C:everyone:12:";
    for (const kind of ["allow", "deny", "allow,file_inherit", "deny,file_inherit"]) {
        const empty = principal + kind + ":";
        const source = "!#acl 1\n" + principal + "allow:read,synchronize\n" + empty + "\n";
        const acl = $.acl_from_text(source);
        if ($.acl_valid(acl) !== 0) throw new Error("invalid native empty-rights fixture");
        try {
            const length = Ref();
            const text = $.acl_to_text(acl, length);
            try {
                const bytes = $.NSData.dataWithBytesLength(text, length[0]);
                const entries = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(bytes, 4))
                    .trim().split("\n");
                const last = entries[entries.length - 1];
                if (!last.endsWith(kind)) {
                    throw new Error("native fixture did not omit empty-rights separator");
                }
                checkEntries(entries.slice(), "501");
                checkEntries(["!#acl 1", empty], "501");
                checkEntries(["!#acl 1", "user:fixture:other:502:" + kind], "501");
                for (const malformed of [principal + "unknown", "group:fixture:20:" + kind]) {
                    let rejected = false;
                    try { checkEntries(["!#acl 1", malformed], "501"); }
                    catch (error) { rejected = true; }
                    if (!rejected) throw new Error("malformed ACL accepted as empty rights");
                }
                for (const right of ["unknown_right", "write"]) {
                    const later = principal + "allow,file_inherit:" + right;
                    let warning = "";
                    try { checkEntries(entries.concat(later), "501"); }
                    catch (error) { warning = error.message; }
                    const expected = right === "write" ? "an inheritable ACL" : "unrecognized ACL right";
                    if (!warning.startsWith(expected)) throw new Error("later ACL entry was not checked");
                }
            } finally { $.acl_free(text); }
        } finally { $.acl_free(acl); }
    }
}
JAVASCRIPT
/usr/bin/osascript -l JavaScript "$ROOT/native-empty.js"
echo "ok - native empty-rights ACLs preserve later-entry checks"

# Writable disposable images prove successful installation with ownership ignored.
mkdir -p "$ROOT/empty-project/.agents/skills"
hdiutil create -quiet -size 32m -format UDRW -fs HFS+ -volname BzrPolicyTest \
  -srcfolder "$ROOT/empty-project" "$ROOT/policy.dmg"
check_volume() (
  owners=$1
  mountpoint=$(mktemp -d)
  if ! hdiutil attach -quiet -nobrowse -owners "$owners" \
    -mountpoint "$mountpoint" "$ROOT/policy.dmg"; then
    rmdir "$mountpoint"
    exit 1
  fi
  trap 'hdiutil detach -quiet "$mountpoint" && rmdir "$mountpoint"' EXIT
  for installer in $installers; do
    if ! install "$installer" "$mountpoint" >"$ROOT/out" 2>"$ROOT/err"; then
      cat "$ROOT/err" >&2
      exit 1
    fi
    check_install "$mountpoint/.agents/skills" "$owners"
  done
)

check_install() {
  cmp "$HERE/../../content/skills/bzr-reference/SKILL.md" "$1/bzr-reference/SKILL.md"
  grep -Fq 'bzr-reference' "$ROOT/out"
  if [ "$2" = off ]; then
    [ "$(grep -c 'warning: other principals can modify skills installed at' "$ROOT/err")" -eq 1 ]
    [ "$(wc -l <"$ROOT/err" | tr -d ' ')" -eq 1 ]
  else
    [ ! -s "$ROOT/err" ]
  fi
}
check_volume on
check_volume off
echo "ok - macOS volume ownership controls"

# A preview gives the install's warning and leaves the destination untouched.
check_preview() {
  before=$(/bin/ls -ldeT "$1" "$1/.agents" "$1/.agents/skills")
  "$BZR_BIN" skills install --agent standard --project "$1" --dry-run >"$ROOT/out" 2>"$ROOT/err"
  [ "$(/bin/ls -ldeT "$1" "$1/.agents" "$1/.agents/skills")" = "$before" ]
  [ -z "$(ls -A "$1/.agents/skills")" ]
  if [ "$2" = shared ]; then
    [ "$(grep -c 'warning: other principals can modify skills installed at' "$ROOT/err")" -eq 1 ]
    [ "$(wc -l <"$ROOT/err" | tr -d ' ')" -eq 1 ]
  else
    [ ! -s "$ROOT/err" ]
  fi
  echo "ok - rust macOS $2 ACL preview"
}

for installer in $installers; do
  for policy in ordinary owner deny local readonly shared; do
    root="$ROOT/$installer $policy"
    dest="$root/.agents/skills"
    mkdir -p "$dest"
    case "$policy" in
    owner) chmod +a "$owner allow write,file_inherit,directory_inherit" "$dest" ;;
    deny) chmod +a 'everyone deny chown,file_inherit' "$dest" ;;
    local) chmod +a 'everyone allow list' "$dest" ;;
    readonly) chmod +a 'everyone allow read,file_inherit,directory_inherit' "$dest" ;;
    shared) chmod +a 'everyone allow write,file_inherit,directory_inherit' "$dest" ;;
    esac
    if [ "$installer" = rust ]; then check_preview "$root" "$policy"; fi
    install "$installer" "$root" >"$ROOT/out" 2>"$ROOT/err"
    if [ "$policy" = shared ]; then
      check_install "$dest" off
    else
      check_install "$dest" on
    fi
    echo "ok - $installer macOS $policy ACL"
  done
done

# Copies of the standalone entry points exercise their degraded-check paths.
mkdir -p "$ROOT/fault/agent-skills"
ln -s "$HERE/../../content" "$ROOT/fault/content"
for fault in execution parse; do
  case "$fault" in
  execution) replacement='s|/usr/bin/osascript|/nonexistent/bzr-fixture-osascript|g' ;;
  parse) replacement='s|!#acl 1|!#acl fixture|g' ;;
  esac
  for extension in sh ps1; do
    sed "$replacement" "$HERE/../install.$extension" >"$ROOT/fault/agent-skills/install.$extension"
  done
  for installer in $installers; do
    [ "$installer" != rust ] || continue
    root="$ROOT/$installer-$fault"
    dest="$root/.agents/skills"
    mkdir -p "$dest"
    chmod +a 'everyone allow read,file_inherit,directory_inherit' "$dest"
    case "$installer" in
    posix) BZR_SKILL_DEST_ROOT="$root" sh "$ROOT/fault/agent-skills/install.sh" --agent standard \
      >"$ROOT/out" 2>"$ROOT/err" ;;
    powershell) BZR_SKILL_DEST_ROOT="$root" pwsh -NoProfile \
      -File "$ROOT/fault/agent-skills/install.ps1" -Agent standard >"$ROOT/out" 2>"$ROOT/err" ;;
    esac
    check_install "$dest" off
    echo "ok - $installer macOS $fault failure warns"
  done
done

# JXA uses its own stdin stream without consuming the caller's input.
if command -v pwsh >/dev/null; then
  printf 'caller stdin remains available\n' >"$ROOT/caller-input"
  cat >"$ROOT/native-mode.ps1" <<'POWERSHELL'
$PSNativeCommandArgumentPassing = $env:BZR_TEST_NATIVE_MODE
& $env:BZR_TEST_INSTALLER -Agent standard
[IO.File]::WriteAllText($env:BZR_TEST_STDIN_OUT, [Console]::In.ReadToEnd())
POWERSHELL
  for mode in Standard Legacy; do
    root="$ROOT/PowerShell Ω $mode"
    BZR_TEST_NATIVE_MODE="$mode" BZR_TEST_INSTALLER="$HERE/../install.ps1" \
      BZR_TEST_STDIN_OUT="$ROOT/caller-output" BZR_SKILL_DEST_ROOT="$root" \
      pwsh -NoProfile -File "$ROOT/native-mode.ps1" \
      <"$ROOT/caller-input" >"$ROOT/out" 2>"$ROOT/err"
    check_install "$root/.agents/skills" on
    cmp "$ROOT/caller-input" "$ROOT/caller-output"
    echo "ok - PowerShell macOS $mode preserves caller stdin"
  done
fi

# Probe-only paths isolate native argument handling from replacement locks.
if command -v pwsh >/dev/null; then
  mkdir -p "$ROOT/probe \"Ω\"" "$ROOT/probe Ω"
  cat >"$ROOT/quoted-path.ps1" <<'POWERSHELL'
$tokens = $null
$errors = $null
$ast = [Management.Automation.Language.Parser]::ParseFile(
    $env:BZR_TEST_INSTALLER, [ref]$tokens, [ref]$errors)
if ($errors.Count) { throw 'cannot parse the PowerShell installer' }
$functions = $ast.FindAll({ param($node)
    $node -is [Management.Automation.Language.FunctionDefinitionAst] -and
        $node.Name -in 'Get-MacStagingAclProgram', 'Test-MacStagingPermissions'
}, $true)
if ($functions.Count -ne 2) { throw 'missing macOS probe functions' }
foreach ($function in $functions) { . ([scriptblock]::Create($function.Extent.Text)) }
$quoted = [IO.Path]::Combine($env:BZR_TEST_PROBE_ROOT, 'probe "Ω"')
$missing = [IO.Path]::Combine($env:BZR_TEST_PROBE_ROOT, 'missing "Ω"')
foreach ($mode in 'Standard', 'Legacy') {
    $PSNativeCommandArgumentPassing = $mode
    foreach ($saved in $null, 'existing probe value', '') {
        $env:BZR_MAC_STAGING_ROOT = $saved
        $expected = $env:BZR_TEST_PROBE_SHARED -ne '1'
        if ((Test-MacStagingPermissions $quoted) -ne $expected) {
            throw "$mode did not inspect the exact quoted path"
        }
        if ($env:BZR_MAC_STAGING_ROOT -cne $saved) { throw 'probe environment changed' }
        if (Test-MacStagingPermissions $missing) { throw 'missing probe path accepted' }
        if ($env:BZR_MAC_STAGING_ROOT -cne $saved) { throw 'failed probe environment changed' }
    }
}
POWERSHELL
  BZR_TEST_INSTALLER="$HERE/../install.ps1" BZR_TEST_PROBE_ROOT="$ROOT" \
    BZR_TEST_PROBE_SHARED=0 pwsh -NoProfile -File "$ROOT/quoted-path.ps1"
  chmod +a 'everyone allow write,file_inherit,directory_inherit' "$ROOT/probe \"Ω\""
  BZR_TEST_INSTALLER="$HERE/../install.ps1" BZR_TEST_PROBE_ROOT="$ROOT" \
    BZR_TEST_PROBE_SHARED=1 pwsh -NoProfile -File "$ROOT/quoted-path.ps1"
  echo "ok - PowerShell macOS quoted paths and probe environment restoration"
fi

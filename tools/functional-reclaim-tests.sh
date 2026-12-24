#!/usr/bin/env bash
# Exercise the real image and sidecar reclaim code against a fake container runtime.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
workspace=$(mktemp -d)
trap 'rm -r "$workspace"' EXIT
export STATE="$workspace/state"
runtime_bin="$workspace/bin"
mkdir "$runtime_bin"
# Each image ID is a directory holding its tag count, parent and an optional use marker.
cat >"$runtime_bin/podman" <<'STUB'
#!/bin/bash
set -euo pipefail
printf '%s\n' "$*" >>"$STATE/trace"
name=${!#}
case "$1 $2" in
'image inspect')
  id=$name
  [[ ! -f $STATE/tags/${name//\//_} ]] || id=$(<"$STATE/tags/${name//\//_}")
  [[ -d $STATE/images/$id ]] || exit 125
  [[ $3 == --format ]] || exit 0
  case "$4" in
  '{{.Id}}') printf '%s\n' "$id" ;;
  '{{.Parent}}')
    [[ ! -e $STATE/no-parent-field ]] || exit 125
    cat "$STATE/images/$id/parent"
    ;;
  *) exit 90 ;;
  esac
  ;;
'image rm')
  [[ $3 == --no-prune && $# == 4 ]] || exit 91
  if [[ -e $STATE/images/$name/used ]]; then
    echo 'image is in use' >&2
    exit 2
  fi
  rm -r "$STATE/images/$name"
  ;;
# Like Podman, list untagged images that are nobody's parent, and let `image rm`
# above delete a parent without complaint.
'images --all')
  [[ $* == 'images --all --quiet --no-trunc --filter dangling=true' ]] || exit 93
  for image in "$STATE/images/"*; do
    id=${image##*/}
    [[ $(<"$image/tags") == 0 ]] || continue
    grep -Fqx "$id" "$STATE/images/"*/parent || printf 'sha256:%s\n' "$id"
  done
  ;;
'build -t')
  [[ ! -e $STATE/build-fails ]] || exit 9
  # A build without a context gets its Containerfile on standard input.
  [[ $name != - ]] || cat >"$STATE/build-input"
  id=${NEXT_ID:-new}
  mkdir -p "$STATE/images/$id"
  printf '%s\n' "${NEXT_PARENT:-base}" >"$STATE/images/$id/parent"
  printf '1\n' >"$STATE/images/$id/tags"
  printf '%s' "$id" >"$STATE/tags/${3//\//_}"
  ;;
'container inspect')
  [[ -e $STATE/containers/$name ]] || exit 125
  [[ $3 != --format ]] || cat "$STATE/containers/$name"
  ;;
# The ownership check mounts the exchange and creates one file in it.
'run --rm')
  [[ ! -e $STATE/probe-fails ]] || exit 125
  [[ $5 == --volume && $6 == *:/work:Z && ${*: -2:1} == touch && $name == /work/* ]] || exit 94
  probe=${6%:/work:Z}/${name#/work/}
  if [[ -e $STATE/foreign-root ]]; then
    ln -s /etc/passwd "$probe" # Owned by root, so not by this caller.
  elif [[ ! -e $STATE/probe-unshared ]]; then
    : >"$probe"
  fi
  ;;
'run -d')
  printf 'false\n' >"$STATE/containers/$4"
  [[ ! -e $STATE/run-fails ]] || exit 126
  printf 'true\n' >"$STATE/containers/$4"
  ;;
'rm '*) rm "$STATE/containers/$name" ;;
*) exit 92 ;;
esac
STUB
chmod +x "$runtime_bin/podman"

fail() {
  printf 'functional reclaim: %s\n' "$*" >&2
  exit 1
}
new_state() {
  [[ ! -e $STATE ]] || rm -r "$STATE"
  mkdir -p "$STATE/images" "$STATE/tags" "$STATE/containers"
  : >"$STATE/trace"
}
add_image() { # ID PARENT TAG_COUNT
  mkdir "$STATE/images/$1"
  printf '%s\n' "$2" >"$STATE/images/$1/parent"
  printf '%s\n' "$3" >"$STATE/images/$1/tags"
}
make_checkout() {
  local functional="$workspace/$1/tests/functional"
  mkdir -p "$functional/pybz" "$functional/versions/bz50"
  cp "$root/tests/functional/"{setup-bugzilla,container-env,compare-lib,compare-sha256}.sh \
    "$functional/"
  cp "$root/tests/functional/pybz/Containerfile" "$functional/pybz/"
  printf 'FROM scratch\n' >"$functional/versions/bz50/Containerfile"
}
make_checkout one
make_checkout two

# "old" is behind the tag and sits on a build layer. The base was pulled, so it has no parent.
server_image=localhost/bzr-func-bz50:latest
seed_server_image() {
  new_state
  add_image base '' 0
  add_image layer base 0
  add_image old layer 0
  printf 'old' >"$STATE/tags/${server_image//\//_}"
}
build_server() {
  PATH="$runtime_bin:$PATH" BZR_BZ_VERSION=bz50 BZR_FUNC_IMAGE="${1:-}" \
    bash "$workspace/one/tests/functional/setup-bugzilla.sh" build \
    >"$workspace/out" 2>"$workspace/err"
}
expect_images() { # EXPECTED LABEL
  local actual
  actual=$(cd "$STATE/images" && printf '%s ' *)
  [[ $actual == "$1 " ]] || fail "$2: expected images '$1', got '$actual'"
}

seed_server_image
build_server
expect_images 'base new' 'replaced image and its build layer go, the base stays'

seed_server_image
NEXT_ID=old build_server
expect_images 'base layer old' 'unchanged image stays'

new_state
build_server
expect_images 'new' 'first build'

seed_server_image
printf '1\n' >"$STATE/images/old/tags"
build_server
expect_images 'base layer new old' 'image with another tag stays'

seed_server_image
: >"$STATE/images/old/used"
build_server || fail 'a refused removal failed the build'
expect_images 'base layer new old' 'image in use stays'
grep -Fq 'podman image rm old' "$workspace/err" || fail 'refusal omitted the manual command'

seed_server_image
printf '1\n' >"$STATE/images/layer/tags"
build_server
expect_images 'base layer new' 'tagged parent stays'

seed_server_image
NEXT_PARENT=layer build_server
expect_images 'base layer new' 'layer that the new image also uses stays'

seed_server_image
NEXT_PARENT=old build_server
expect_images 'base layer new old' 'replaced image that the new one was built on stays'
[[ ! -s $workspace/err ]] || fail 'keeping shared build cache produced a warning'

seed_server_image
: >"$STATE/no-parent-field"
build_server
expect_images 'base layer new' 'runtime without a parent field'

seed_server_image
: >"$STATE/build-fails"
if build_server; then fail 'a failed build reported success'; fi
expect_images 'base layer old' 'failed build keeps the image'

seed_server_image
mv "$STATE/tags/${server_image//\//_}" "$STATE/tags/example.test_mine:latest"
build_server example.test/mine:latest
expect_images 'base layer new old' 'image outside the harness namespace stays'

in_checkout() { # CHECKOUT COMMANDS
  # shellcheck disable=SC2016 # Expanded by the checkout shell.
  PATH="$runtime_bin:$PATH" BZR_BZ_VERSION=bz50 bash -c '
    set -euo pipefail
    SCRIPT_DIR=$1
    FUNC_CONFIG_DIR=$1
    source "$1/container-env.sh"
    source "$1/compare-lib.sh"
    eval "$2"' _ "$workspace/$1/tests/functional" "$2"
}
new_state
[[ $(in_checkout one pybz_image_name) == "$(in_checkout two pybz_image_name)" ]] ||
  fail 'identical inputs resolved to different images'
in_checkout one 'pybz_image_ensure podman'
cmp "$STATE/build-input" "$root/tests/functional/pybz/Containerfile"
in_checkout two 'pybz_image_ensure podman'
[[ $(grep -c '^build ' "$STATE/trace") == 1 ]] || fail 'identical inputs were built twice'
printf '# changed\n' >>"$workspace/two/tests/functional/pybz/Containerfile"
[[ $(in_checkout one pybz_image_name) != "$(in_checkout two pybz_image_name)" ]] ||
  fail 'different inputs share an image'
in_checkout two 'pybz_image_ensure podman'
[[ $(grep -c '^build ' "$STATE/trace") == 2 ]] || fail 'changed inputs were not built'

sidecar=$(in_checkout one pybz_sidecar_name)
printf 'true\n' >"$STATE/containers/server"
# shellcheck disable=SC2016 # Expanded by the checkout shell.
in_checkout one 'pybz_sidecar_start podman server; [[ $PYBZ_RUNTIME == podman ]]'
[[ $(grep '^run -d ' "$STATE/trace" | grep -o -- '--volume' | wc -l) -eq 1 ]] ||
  fail 'the sidecar mounts something besides its exchange directory'
sidecar_run=$(grep '^run -d ' "$STATE/trace")
[[ $sidecar_run != *--user* ]] || fail 'caller-owned files still changed the sidecar user'
owner_probe="$workspace/one/tests/functional/.sidecar-owner"
[[ ! -e $owner_probe ]] || fail 'the ownership check left its file behind'
# shellcheck disable=SC2016 # Expanded by the checkout shell.
in_checkout one 'if pybz_sidecar_start podman server; then exit 1; fi; [[ -z $PYBZ_RUNTIME ]]' \
  2>"$workspace/err" || fail 'a refused run took ownership of the running sidecar'
grep -Fq 'sidecar is already running' "$workspace/err"
[[ -e $STATE/containers/$sidecar ]] || fail 'a refused run removed the running sidecar'
in_checkout one 'pybz_sidecar_stop podman'
[[ ! -e $STATE/containers/$sidecar ]] || fail 'the sidecar survived its stop'

: >"$STATE/run-fails"
# shellcheck disable=SC2016 # Expanded by the checkout shell.
in_checkout one 'if pybz_sidecar_start podman server; then exit 1; fi
  [[ $PYBZ_RUNTIME == podman ]] && pybz_sidecar_stop podman' ||
  fail 'a failed start left its sidecar unowned'
[[ ! -e $STATE/containers/$sidecar ]] || fail 'a failed start left its sidecar behind'

if [[ $EUID -ne 0 ]]; then
  new_state
  printf 'true\n' >"$STATE/containers/server"
  : >"$STATE/foreign-root"
  in_checkout one 'pybz_sidecar_start podman server'
  sidecar_run=$(grep '^run -d ' "$STATE/trace")
  [[ $sidecar_run == *" --user $(id -u):$(id -g) --env HOME=/tmp "* ]] ||
    fail 'foreign-owned files did not select the calling user'
  [[ ! -L $owner_probe ]] || fail 'the ownership check left a foreign-owned file behind'
fi

for failure in probe-fails probe-unshared; do
  new_state
  printf 'true\n' >"$STATE/containers/server"
  : >"$STATE/$failure"
  # shellcheck disable=SC2016 # Expanded by the checkout shell.
  in_checkout one 'if pybz_sidecar_start podman server; then exit 1; fi; [[ -z $PYBZ_RUNTIME ]]' \
    2>"$workspace/err" || fail "$failure: the start did not fail before it owned a sidecar"
  grep -Fq 'could not create a file in' "$workspace/err" || fail "$failure: no diagnostic"
  [[ ! -e $STATE/containers/$sidecar ]] || fail "$failure: a sidecar was created"
done
printf 'Functional reclaim checks passed.\n'

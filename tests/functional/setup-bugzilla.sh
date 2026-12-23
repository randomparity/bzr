#!/bin/bash
# Container lifecycle management for bzr functional tests.
# Usage: setup-bugzilla.sh {build|start|stop|status|reset|logs}
# Set BZR_BZ_VERSION to select Bugzilla version (bz50, bz52). Default: bz50.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# shellcheck source=tests/functional/container-env.sh
source "$SCRIPT_DIR/container-env.sh"

# ── Container runtime detection ─────────────────────────────────────
if command -v podman &>/dev/null; then
    CONTAINER_RT=podman
elif command -v docker &>/dev/null; then
    CONTAINER_RT=docker
else
    echo "ERROR: Neither podman nor docker found in PATH" >&2
    exit 1
fi

# ── Version-aware defaults ───────────────────────────────────────────
case "$BZ_VERSION" in
bz50)
    DEFAULT_TIMEOUT=90
    ;;
bz52)
    DEFAULT_TIMEOUT=240
    ;;
bz53)
    DEFAULT_TIMEOUT=240
    ;;
rhbz)
    DEFAULT_TIMEOUT=300
    ;;
*)
    echo "ERROR: Unknown BZR_BZ_VERSION=$BZ_VERSION (expected bz50, bz52, bz53, or rhbz)" >&2
    exit 1
    ;;
esac

BZR_FUNC_PORT="${BZR_FUNC_PORT:-}"
CONTAINER_NAME=$(bugzilla_container_name) || {
    echo "ERROR: [$BZ_VERSION] could not derive the Bugzilla container name" >&2
    exit 1
}
IMAGE_NAME="${BZR_FUNC_IMAGE:-localhost/bzr-func-${BZ_VERSION}:latest}"
BZ_PORT=""
HEALTH_TIMEOUT="${BZR_FUNC_TIMEOUT:-$DEFAULT_TIMEOUT}"

# ── Helpers ──────────────────────────────────────────────────────────

log() {
    echo "==> [$BZ_VERSION] $*"
    return 0
}
err() {
    echo "ERROR: [$BZ_VERSION] $*" >&2
    return 0
}

wait_for_ready() {
    local url="http://127.0.0.1:${BZ_PORT}/rest/version"
    log "Waiting for Bugzilla REST API at ${url} (timeout: ${HEALTH_TIMEOUT}s)..."

    for i in $(seq 1 "$HEALTH_TIMEOUT"); do
        if curl -sf "$url" >/dev/null 2>&1; then
            log "Bugzilla ready after ${i}s"
            local body
            body=$(curl -s "$url") || body=""
            printf '%s\n' "$body" | python3 -m json.tool 2>/dev/null || printf '%s\n' "$body"
            # Populated QA-contact read tests require Bugzilla to retain this field.
            $CONTAINER_RT exec -w /var/www/html/bugzilla "$CONTAINER_NAME" \
                perl -I. -MBugzilla -MBugzilla::Config -e \
                'Bugzilla->params->{useqacontact} = 1; Bugzilla::Config::write_params();'
            return 0
        fi
        sleep 1
    done

    err "Bugzilla did not become ready within ${HEALTH_TIMEOUT}s"
    echo "--- Container logs (last 30 lines) ---"
    $CONTAINER_RT logs --tail 30 "$CONTAINER_NAME" 2>&1 || true
    return 1
}

resolve_bz_port() {
    local actual
    if ! actual=$(bugzilla_container_port "$CONTAINER_RT" "$CONTAINER_NAME"); then
        err "could not determine published port for ${CONTAINER_NAME}"
        return 1
    fi
    if [[ -n "$BZR_FUNC_PORT" && "$BZR_FUNC_PORT" != "$actual" ]]; then
        err "${CONTAINER_NAME} is already running on port ${actual}," \
            "which does not match BZR_FUNC_PORT=${BZR_FUNC_PORT};" \
            "stop it first or unset BZR_FUNC_PORT"
        return 2
    fi
    BZ_PORT="$actual"
    return 0
}

container_exists() {
    $CONTAINER_RT container inspect "$CONTAINER_NAME" >/dev/null 2>&1
    return $?
}

image_field() {
    $CONTAINER_RT image inspect --format "$1" "$2" 2>/dev/null
}

# Untagged, and no other image was built on it. Podman's `image rm` does not check
# the second part: it would delete a build-cache layer that other images share.
image_is_dangling() {
    local dangling
    dangling=$($CONTAINER_RT images --all --quiet --no-trunc --filter dangling=true) || return 1
    [[ $dangling == *"$1"* ]]
}

# A rebuild moves IMAGE_NAME off the image it replaces. Remove that image unless
# something still uses it, and never fail the build over it (ADR 0246).
reclaim_replaced_image() {
    local replaced="$1" layer parent
    # BZR_FUNC_IMAGE can name an image that this harness did not build.
    [[ -n $replaced && $IMAGE_NAME == localhost/bzr-func-* ]] || return 0
    [[ $(image_field '{{.Id}}' "$IMAGE_NAME") != "$replaced" ]] || return 0
    image_is_dangling "$replaced" || return 0
    layer=$(image_field '{{.Parent}}' "$replaced") || layer=""
    if ! $CONTAINER_RT image rm --no-prune "$replaced" >/dev/null; then
        echo "WARNING: [$BZ_VERSION] could not remove the replaced image; once nothing" \
            "uses it, run: ${CONTAINER_RT} image rm ${replaced}" >&2
        return 0
    fi
    # Remove the build layers that only it used. The runtime's own pruning would
    # also take an untagged base image, which has no parent and is not ours.
    while [[ -n $layer ]] && image_is_dangling "$layer"; do
        parent=$(image_field '{{.Parent}}' "$layer") || parent=""
        [[ -n $parent ]] || break
        $CONTAINER_RT image rm --no-prune "$layer" >/dev/null 2>&1 || break
        layer=$parent
    done
    return 0
}

# ── Subcommands ──────────────────────────────────────────────────────

cmd_build() {
    local containerfile="${SCRIPT_DIR}/versions/${BZ_VERSION}/Containerfile"
    local context="${SCRIPT_DIR}/versions/${BZ_VERSION}"
    if [[ ! -f "$containerfile" ]]; then
        err "Containerfile not found: $containerfile"
        exit 1
    fi
    local replaced
    replaced=$(image_field '{{.Id}}' "$IMAGE_NAME") || replaced=""
    log "Building image ${IMAGE_NAME}..."
    $CONTAINER_RT build \
        -t "$IMAGE_NAME" \
        -f "$containerfile" \
        "$context"
    log "Image built successfully."
    reclaim_replaced_image "$replaced"
    return 0
}

cmd_start() {
    if container_exists; then
        log "Container ${CONTAINER_NAME} already exists. Use 'reset' to restart."
        if $CONTAINER_RT inspect --format '{{.State.Running}}' "$CONTAINER_NAME" 2>/dev/null |
            grep true >/dev/null; then
            log "Container is already running."
            resolve_bz_port || exit 1
            wait_for_ready
            return 0
        fi
        log "Container exists but is not running. Removing and restarting..."
        $CONTAINER_RT rm -f "$CONTAINER_NAME" >/dev/null 2>&1 || true
    fi

    # Check that the image exists
    if ! $CONTAINER_RT image inspect "$IMAGE_NAME" >/dev/null 2>&1; then
        log "Image not found. Building first..."
        cmd_build
    fi

    log "Starting container ${CONTAINER_NAME}..."
    local port_publish="80"
    [[ -n "$BZR_FUNC_PORT" ]] && port_publish="${BZR_FUNC_PORT}:80"
    $CONTAINER_RT run -d \
        --name "$CONTAINER_NAME" \
        -p "$port_publish" \
        "$IMAGE_NAME"

    resolve_bz_port || exit 1
    log "Container listening on host port ${BZ_PORT}."
    wait_for_ready
}

cmd_stop() {
    log "Stopping and removing container ${CONTAINER_NAME}..."
    $CONTAINER_RT rm -f "$CONTAINER_NAME" 2>/dev/null || true
    local names name
    if ! names=$($CONTAINER_RT ps -a --format '{{.Names}}'); then
        err "Could not confirm ${CONTAINER_NAME} was removed: ${CONTAINER_RT}" \
            "could not list containers. Check the runtime and retry."
        return 1
    fi
    # Scan captured names without temporary input storage or another redirection.
    names+=$'\n'
    while [[ -n $names ]]; do
        name=${names%%$'\n'*}
        names=${names#*$'\n'}
        if [ "$name" = "${CONTAINER_NAME#/}" ]; then
            err "Container ${CONTAINER_NAME} survived removal. A dependent container" \
                "is probably holding it -- most likely a leftover python-bugzilla" \
                "sidecar from a comparison run whose cleanup did not fire. Remove it" \
                "(\`${CONTAINER_RT} rm -f <sidecar>\`) and retry."
            return 1
        fi
    done
    log "Container removed."
    return 0
}

cmd_status() {
    if container_exists; then
        $CONTAINER_RT inspect --format \
            'Name: {{.Name}}  State: {{.State.Status}}  Running: {{.State.Running}}  Pid: {{.State.Pid}}' \
            "$CONTAINER_NAME"
        local port_status=0
        resolve_bz_port || port_status=$?
        case "$port_status" in
        0)
            if curl -sf "http://127.0.0.1:${BZ_PORT}/rest/version" >/dev/null 2>&1; then
                echo "REST API: reachable"
            else
                echo "REST API: not reachable"
            fi
            ;;
        2)
            echo "REST API: unknown — BZR_FUNC_PORT does not match the running container's actual port"
            ;;
        *)
            echo "REST API: not reachable"
            ;;
        esac
    else
        echo "Container ${CONTAINER_NAME} does not exist."
        return 1
    fi
}

cmd_reset() {
    cmd_stop || return 1
    cmd_start
    return 0
}

cmd_logs() {
    if [[ $# -eq 0 ]]; then
        $CONTAINER_RT logs --tail 50 "$CONTAINER_NAME" 2>&1
    else
        $CONTAINER_RT logs "$@" "$CONTAINER_NAME" 2>&1
    fi
    return 0
}

# ── Main ─────────────────────────────────────────────────────────────

case "${1:-}" in
build) cmd_build ;;
start) cmd_start ;;
stop) cmd_stop ;;
status) cmd_status ;;
reset) cmd_reset ;;
logs)
    shift
    cmd_logs "$@"
    ;;
*)
    echo "Usage: $0 {build|start|stop|status|reset|logs}"
    echo "  Set BZR_BZ_VERSION=bz50|bz52|bz53|rhbz (default: bz50)"
    echo "  Host port is runtime-assigned by default; set BZR_FUNC_PORT to pin one"
    exit 1
    ;;
esac

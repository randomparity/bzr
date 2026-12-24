# Comparison sidecar file ownership

Issue: [#1456](https://github.com/randomparity/bzr/issues/1456)

## Problem

`pybz_sidecar_start` starts the python-bugzilla sidecar as container root and mounts the
exchange directory at `/work`. With a Docker daemon that runs as root, container root is host
root. The adapter writes its results with mode 0600, so a normal user cannot read them, and
Python's `__pycache__` directories cannot be deleted. Reproduced at 79c7e416 with Docker 29.9.0
and uid 1000: `container-tests.sh` stops at `auth-login.output.json: Permission denied` and
leaves its temporary directory behind.

## Design

`pybz_sidecar_start` stays the only owner of how the sidecar runs. Callers do not change.

1. Before it creates the sidecar, it runs a short container from the same image with only the
   exchange mounted. That container creates one empty file as container root.
2. If the caller owns the file on the host, the sidecar starts exactly as before.
3. If someone else owns it, the sidecar starts with `--user <uid>:<gid>` of the caller and
   `HOME=/tmp`. Commands that run through `exec` inherit both. `/tmp` is the container's own and
   writable, so the token cache works and goes away with the sidecar.
4. The start removes the file. If the container fails or the file does not appear on the host,
   the start fails with a message before a sidecar exists.

Two commands change `/etc` inside the sidecar and ask for `--user 0`: the Red Hat host alias and
the system `bugzillarc` of the auth comparison. Neither writes to `/work`.

The mounts (ADR 0158), the cleanup rules (ADR 0246) and all file modes stay as they are.

Alternatives not taken:

- **Ask the daemon whether it is rootless.** Docker Desktop maps ownership to the caller without
  reporting itself as rootless, and there a `--user` can produce foreign files. A file in the
  real mount answers the question directly, for one short container per start.
- **Always use `--user`.** With rootless Podman, uid 1000 in the container is a subordinate uid
  on the host, so this would cause the bug there.
- **Return ownership after each command.** Every present and future command would need the extra
  step, and an interrupted run would still leave root-owned files.

No ADR: the choice is local to one function of the test harness, and a comment there records it.

## Failure model

- **Actors and deployments:** a developer or the scheduled CI job who runs the comparison tests
  with rootless Podman, rootless Docker, Docker Desktop, or Docker with a root daemon.
- **Invariants:** the files that sidecar commands write to `/work` belong to the caller; result
  files stay 0600; host configuration stays outside the mount.
- **Accepted:** a runner killed with SIGKILL during the check can leave an empty foreign-owned
  file. The caller owns its directory and can delete it. A start takes one container run longer.
- **Covered elsewhere:** Docker with userns-remap, and Docker in the CI matrix — owner: operator.

Threats: the only boundary is the existing `/work` mount. The sidecar runs trusted test code with
synthetic credentials. The change removes root from it on Docker and grants nothing new.
`--user 0` keeps today's user for two fixed commands. The caller's ids come from `id`.

## Success

1. `container-tests.sh` and `make functional-compare` pass as a non-root user on Docker with a
   root daemon and on rootless Podman, and no file that the run created on the host has another
   owner afterwards.
2. `tools/functional-reclaim-tests.sh` checks both outcomes and both start failures with a fake
   runtime. It is part of `make lint`, so CI runs it. `container-tests.sh` checks ownership with
   the real runtime. Scheduled CI runs that with Podman only; nothing in CI runs it with Docker.
3. The functional test README describes the behavior.

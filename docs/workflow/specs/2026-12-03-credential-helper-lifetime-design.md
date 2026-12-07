# Credential-helper lifetime

## Scope

Issue #1025 extends the existing credential command runner and preserves the direct argv,
stdin, stderr, output limit, deadline, diagnostics and once-per-invocation result cache.
ADR 0135 defines ownership of attached descendants. ADR 0085 still governs trust and
successful wrapper services.

## Design

The running-child guard owns the direct child and its platform containment object before
the helper can execute. Keep the guard armed across await points. On timeout or a dropped
future, terminate attached processes and reap the direct child. Explicitly complete the
guard when collection finishes to retain ordinary success and failure behavior. Report
cleanup errors on return paths. On other collection errors, retain the existing direct-child
kill and reap without killing attached services. Exercise this with oversized output from a
helper that remains alive. Never include credential bytes in diagnostics.

On Unix, establish a fresh process group. Observe child status without reaping until the
guard releases or terminates the group, so the numeric group identity cannot be recycled.
When bzr owns the controlling terminal foreground, hand it to the helper before exec and
restore it after collection, including spawn failures. Block SIGTTOU temporarily around
terminal transfers and restore the previous mask. Leave a terminal owned by another job
alone. Use existing rustix facilities and the locked libc for signal masks and the
read-only SIGCHLD query.

On Windows, start the process suspended, attach it to a private job, then resume its primary
thread. Use a Tool Help snapshot and verify the suspended child owns the opened thread
handle before resuming it. Ambiguous thread discovery fails closed. Failed setup terminates the suspended child. The guard terminates the job on
timeout or cancellation and closes it ordinarily after success. Existing standard handle
inheritance and quoting remain under std::process::Command.

Before launching a Unix helper, query the current SIGCHLD action. Explicit SIG_IGN or
SA_NOCLDWAIT permits automatic reaping, so refuse the launch with a configuration error
and a remedy. Preserve the host's installed action. From this check until lookup cleanup
finishes, embedding callers must keep the disposition stable and reserve reaping of this
child for bzr. A cooperative handler that observes child exit is compatible.

## Failure model

- Actors and deployments include a configured local helper on supported Unix and Windows.
- Invariants include an invocation-owned containment identity, usable foreground prompts,
  bounded credential stdout and independently managed services.
- A descendant outside the owned group or job, abrupt bzr process termination, and kernel
  cleanup failure fall outside future cancellation. Surface reportable OS errors.
- Existing configuration validation, key decoding and transport consume the same inputs.

## Validation

Use benign helper fixtures to exercise timeout with a surviving stdout writer, dropped
future, successful background service, and terminal input. Check the runtime CLI against
real Bugzilla and run the native Windows credential integration suite in CI.

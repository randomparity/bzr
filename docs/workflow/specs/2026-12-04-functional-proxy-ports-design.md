# Functional proxy port allocation

Issue [#1048](https://github.com/randomparity/bzr/issues/1048) replaces the
host proxy offsets in [ADR 0030](../../adr/0030-dynamic-functional-test-container-ports.md)
through [ADR 0137](../../adr/0137-functional-proxy-port-allocation.md).
A colliding listener can prevent the current proxy from binding and answer
the current readiness probe. The container runtime still assigns container
host ports and names remain checkout-scoped.

## Listener startup

The shell requests port zero unless an existing `BZR_FUNC_TLS_PORT` or
`BZR_FUNC_REDHAT_PORT` override supplies a port. Each proxy binds loopback
and flushes one `BZR_PROXY_READY <port>` line on stdout with the actual port
from its listening socket. TLS reports after configuring the socket for
TLS. An invalid requested port, or one already bound on loopback, fails
before publication. On BSD and macOS hosts the proxies' address reuse lets
a loopback bind shadow a wildcard listener on the same port.

Before forking, the caller checks TLS material and pin preparation and
allocates a fresh diagnostic file for each launch. Both proxies write
diagnostics inside the runner's lazily created private host capture
directory, outside the writable sidecar mount. Each launcher sends stdout to
a separate private file. The owning shell reads the readiness record there
and removes the file during startup or cleanup. Overlapping Red Hat fixtures use distinct
private config directories. A preparation failure prevents launch.

The shell publishes the existing URL port variable only after a complete
startup record and a live child. It accepts decimal ports from 1 through
65535, allows preceding diagnostic lines, and uses a 30-second startup
deadline. Failure of a new launch leaves its URL port empty. Startup
rollback uses #1049's bounded cleanup to stop and reap the owned process.
If cleanup cannot confirm exit, its existing guard retains ownership and
prevents a replacement launch. Implementation depends on that lifecycle
being present. Readiness covers the listener. The functional requests prove
forwarding and TLS trust against the disposable Bugzilla container.

Comparison sidecars keep their fixed ports, positional startup arguments,
readiness and teardown. Their evidence readers ignore the startup line.

## Host API-key comparison

The host comparison saves the actual Red Hat listener URL in a bzr profile.
It keeps that proxy alive for both warmup and measurement. Restarting it
would discard the listener behind the saved URL. Taking a log line count
immediately after the warmup command can include a timed-out request later,
since the proxy writes its auth evidence after the upstream response.

Only this host comparison opts into `--drain-auth` on its loopback proxy.
After each of its two whoami commands has exited, the shell requests
`GET /_bzr_drain`. The listener counts accepted connections before worker
dispatch and decrements after worker teardown, including errors and
abandoned clients. A failed dispatch rolls back its count. The accept-loop
thread can acknowledge the drain when the control connection is the only
counted connection and the listening socket has no queued connection.
Checking both on that thread closes the gap between accept and registration.
By the time the shell sends the control, any earlier request that sent bytes
was queued or accepted. A timed-out client can still have a live worker.
[Python socketserver](https://docs.python.org/3/library/socketserver.html)
and [Linux accept](https://man7.org/linux/man-pages/man2/accept.2.html)
describe the accept loop and queued-socket readiness.

Each control has a fresh waiter and a 30-second monotonic deadline.
The listener admits one pending waiter and rejects overlapping controls.
Under the counter lock, it commits the terminal result and detaches that
waiter before the response becomes visible. Expiration takes precedence
over quiescence first observed after the deadline. The control sends HTTP
204 on success and closes its connection on either outcome. Its connection
count is released in worker teardown even if the client disconnects.
A subsequent control can register after the previous result is committed
while the previous connection is still closing. The shell requires HTTP
204 within its separately bounded request.

After the warmup drain, the comparison records the current log line count.
After the measured invocation and its drain, it judges auth evidence after
that count. It checks the entire retained log for the fixture key and
rejects an unterminated final record. Rejection diagnostics report the
failed check. The
comparison stops its own host proxy before
returning on every outcome, including setup, warmup, measurement, and drain
failure. The opt-in route is private to this comparison fixture. Sidecars
and other host phases use their existing request handling. Phase state and
process ownership remain with #1049, comparison helper extraction with
#1050, and executable selection with #1142.

## Verification

Replace the arithmetic assertion with overlapping same-backend launches.
Clear explicit overrides only within the regression, use private config
directories and retain the TLS tool gate. Exercise both listeners, stop one
owner while its peer still responds, then verify both owners exited.
Permanent fixtures check explicit success, malformed overrides, readiness
on the wrong stream and a child that exits without reporting. In a
disposable network namespace they verify, for both proxies, port release
after startup rollback, an immediate explicit-port retry and rejection of
an occupied explicit port. Startup preparation failures, stale readiness,
a reporting child that has exited and a live child that never reports are
exact-head one-off checks. A permanent case for the last two would race
the post-report liveness window or spend the full startup deadline. The TLS comparison double
stays alive after reporting and its owning trap stops it before file cleanup.

The Red Hat proxy's `--self-test` independently exercises the active-worker
and queued-connection drain checks, a second control while the first
worker finishes teardown, an abandoned control that reaches its deadline,
overlap rejection, and a fresh control that succeeds on the same listener.
Contributors run it by hand; no gate runs it. Cleanup after each host
comparison failure has no permanent fixture, because the comparison
fixture replaces the whole control. Run the sidecar fixtures and the
default real Bugzilla functional suite at the exact head. Check
compatibility against the parked phase-state and comparison-sidecar
commits.

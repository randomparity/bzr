# 0148: Credential helpers follow the invoking shell's job control

## Status

Accepted

## Context

#1025 (PR #1127) runs a command-backed credential helper in its own Unix process group and
hands it the terminal foreground so it can prompt. Ctrl-Z at that prompt therefore stops only
the helper's group. bzr keeps polling until the 30-second deadline, the shell never sees a
stopped job, and `fg` cannot resume the lookup. #1132 asks for a defined contract for
suspension, resumption and the deadline that keeps the terminal with the invoking shell.

## Decision

When bzr held the terminal foreground at helper launch and observes the helper's process
group leader stop, it coordinates job control:

1. If the helper group owns the foreground, bzr returns it to bzr's own process group.
2. bzr sends its own process group the stop signal the helper received when that was SIGTTIN
   or SIGTTOU, and SIGTSTP for any other stop. The shell then reports the whole command as a
   stopped job and takes the terminal back.
3. When bzr continues and its group owns the foreground (`fg`), it hands the foreground back to
   the helper group; it then sends the helper group SIGCONT. A command continued in the
   background (`bg`) leaves the terminal with the shell, so a helper group leader that reads the
   terminal stops again with SIGTTIN and the job stops again.
4. The time bzr spends stopped by its own step-2 signal is excluded from the 30-second deadline.
   Any other stop of bzr's job, and time the helper is stopped while bzr runs (including a stop
   the kernel discards for an orphaned job), still counts.
5. A failure while coordinating terminates the helper group and reports a config error.

Lookups where bzr did not own the foreground at launch keep #1025's behavior: a stopped helper
stays stopped until the deadline terminates its group. Windows is unchanged.

## Consequences

- Ctrl-Z at the helper prompt, then `fg` or `bg`, behave as for a foreground command whose
  prompt is read by the helper group leader; normal prompting, timeout cleanup and descendant
  termination from #1025 are unchanged.
- The step-2 stop must take effect before `kill` returns, which Linux guarantees only when the
  signalling thread is the thread-group leader. bzr calls it from the main thread: `src/main.rs`
  runs a current-thread runtime and `make check-no-spawn` forbids thread fan-out.
- A helper stop caused by another sender, such as `kill -STOP`, also suspends bzr's job.
- Polling the group leader starts at 1 ms, doubles to 10 ms while idle and resets on output.
  A stop of only a descendant is not observed.
- Wall-clock duration of a lookup is unbounded while the user keeps the job suspended.

## Considered & rejected

- **Document the limitation (keep #1025's text).** verified: on `5112c465`, functional phase
  `credential-command-terminal` mode `suspend` types the suspend character at the prompt and
  passes only when bzr exits 3 with "timed out" after 30 s; the shell never regains a stopped
  job, which fails #1132's expected terminal ownership. The new PTY unit test fails the same way
  with coordination disabled (macOS arm64): "job did not stop".
- **Run the helper in bzr's own process group.** judgment: fit — reverses #1025's group
  containment that timeout and cancellation cleanup rely on to reach descendants.
- **Keep the deadline on wall-clock time.** judgment: fit — a user who suspends for longer than
  30 s would resume into an immediate timeout, making `fg` useless for its common case.
- **Install a SIGTSTP/SIGCONT handler instead of polling.** judgment: complexity — the stop is
  delivered to the helper group, not to bzr, so a handler in bzr never runs; the existing 10 ms
  poll already observes the helper.

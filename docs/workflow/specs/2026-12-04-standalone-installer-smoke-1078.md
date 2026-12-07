# Standalone installer smoke failure

The standalone binary installers run the installed executable with `--version` after copying it
into the destination. Both can report success when that command fails. Issue #1078 and its parent
#1021 require the installers to fail and identify the unusable installation.

## Exit behavior

`install.sh` and `install.ps1` exit with status 7 when enabled post-install verification fails.
The error names the installed executable, which stays in place for inspection or replacement.
Success messages and PATH instructions or prompts run only after a successful or skipped smoke
check. Download, checksum, and extraction failures keep their existing behavior.
This supersedes the 2026-05-04 installer design's statement that a failed smoke check is still a
successful install (exit 0), and adds status 7 to its exit-code tables.

The POSIX installer uses the exit status of its existing shell invocation, including the shell's
fallback for executable text. It does not inspect the file format or check version output, and it
retains its Linux remediation. PowerShell checks the native exit status immediately after invocation:
Windows PowerShell can return a nonzero native exit code without raising a terminating error.
The same error handler covers launch exceptions and nonzero exit codes, so it can report the path
before exiting. The existing temporary download cleanup runs on either failure.

## Failure model

- The executable starts and exits nonzero. Both installers report the path and exit 7 without
  proceeding to their PATH handling.
- The command fails to launch. POSIX handles the nonzero status returned by the shell. PowerShell
  catches the launch exception and reports the same path and installer status.
- The executable exits zero, or testing has disabled verification. Both installers follow their
  existing successful completion and PATH handling.

## Verification

Extend the existing standalone smoke suites, which exercise download, checksum, extraction, and
installation from local fixtures. Run the POSIX suite under `sh` and the Windows suite under
PowerShell 7, matching CI. Use Windows PowerShell 5.1 to compile the fixture and invoke the
installer with `-File`, which exposes the exact process exit code. The runnable fixtures require
`--version` and can exit nonzero without writing to stderr. A malformed Windows executable
exercises the launch failure separately. Assert exit status, the reported path, binary retention,
and the absence of completion and PATH output on failure. Run the POSIX native-exit failure both
with an interpreter line and without one, so the shell's executable-text fallback is covered. On
Windows, an enabled successful check must also produce the completion message and the PATH notice.
Verify the existing success and early-failure cases as well. Run repository lint and functional
tests before opening the PR.

Skill installers are owned by #1044. Release publishing is owned by #1079.

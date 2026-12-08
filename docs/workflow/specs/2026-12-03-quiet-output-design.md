# Quiet command and editor output

## Contract

On Unix and Windows, a quiet command discards ordinary stdout. Errors and
progress still use stderr. Format and color selection observe the original
stdout terminal. A missing table-width override used to probe the redirected
null device, yielding no width in quiet mode. Help, version and argument parsing
finish before suppression. Existing library callers choose their own writers.

A quiet editor inherits stdin and stderr and receives a null stdout. Its exit
status, edited file and command errors follow the existing paths. A quiet
`bug view --web` still resolves the configured URLs and skips opening a browser.
Credential commands and platform installer probes already capture their output.

## Design

The binary selects an opt-in quiet constructor on `Writers`. It accepts a
borrowed standard-library sink, stderr and the resolved table width. Existing
constructors continue to express ordinary output. Internal consumers read the
writer's quiet policy where they launch a child or choose a browser. The comment
body fallback borrows a closure so it can pass the policy to the editor.
The ordinary editor path explicitly inherits stdout.

Targets outside Unix and Windows retain tracing-only quiet behavior. The release
matrix currently targets Linux, macOS and Windows. No dependency or toolchain
change is required.

## Verification

Exercise terminal stdin with pipe and terminal stdout for bug creation and
comment composition. Assert the editor's stdout, stderr and terminal state,
command stdout, and dispatch error format and status. Exercise browser decisions
using an injected opener. Keep existing functional tests for quiet REST command
output, errors and tracing, and run the real Bugzilla container.

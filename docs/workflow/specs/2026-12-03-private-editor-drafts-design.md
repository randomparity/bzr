# Private editor drafts

Issue #1063 covers the draft shared by interactive bug creation and comment addition. The
caller supplies the template and a filename prefix. The editor receives one pathname and the
caller receives the UTF-8 contents saved there.

## Lifecycle

Create the draft with the existing tempfile builder, retaining the recognizable prefix and
the .txt extension. On Unix the creation mode permits access only by the owner. Write the
template while the named temporary file owns cleanup. Convert the file into a TempPath
before launching the editor so the writer is closed and the path remains guarded. After a
successful editor exit, read the path again. This also reads the new contents when the
editor replaces the file on save.

## Failure and privacy

Exhausted name collisions retain the configuration error category. Other creation failures
retain the I/O category. Creation, writing, editor execution and reading keep
operation-specific diagnostics. An editor that exits unsuccessfully still produces an input
validation error. After editing, explicitly close the guard on success and error. A cleanup
failure is logged at debug level and preserves the editing result. Abnormal process
termination and files generated independently by the user's editor are outside this
lifecycle. Draft contents stay out of diagnostics.

## Verification

Exercise template contents, simultaneous drafts, cleanup, creation errors, editor errors and
replacement saves. Have a test editor check mode 0600 on its untouched draft under a known
child-process umask of 022. Exercise the interactive comment command on a pseudo-terminal
against the functional server.

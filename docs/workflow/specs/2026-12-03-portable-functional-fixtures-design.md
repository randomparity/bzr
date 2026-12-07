# Portable temporary files for concurrent functional runs

Issue [#1149](https://github.com/randomparity/bzr/issues/1149) records a collision
between Bugzilla versions on macOS. Its mktemp implementation treats the SQL
suffix after XXXXXX as literal text. The first process can create that filename
and a second process can fail before it reaches its Bugzilla assertion.

## Allocation and lifetime

Use a template ending in XXXXXX for the six SQL files and the fake editor
allocated by phases 02, 07, 08 and 08e. Keep the existing directory and fixture
prefix for each allocation. The SQL runner reads by path and the editor uses a
shebang plus an executable mode. Neither consumer requires a filename extension.
The phase continues to clean up the exact path it allocated.

## Verification

The focused shell regression reads the seven templates from the phase assignments,
checks that each assignment occurs once with terminal XXXXXX, relocates their
basenames into a private directory, and runs the system mktemp twice with both
files live. Distinct content must survive in both. Removing the first file must
leave the second readable. Reject an editor phase containing a NUL byte before
extracting its heredoc, then execute the real phase editor by path on a
nonempty file and verify it still exists and is empty.
Run this check with native tools on macOS and Linux. Run the macOS matrix for
bz50, bz52 and bz53 using the system mktemp and version-specific container images,
with shared image, container and port overrides unset. Record each arm’s result.

Phase-state reporting and changes to the cleanup lifecycle belong to #1049.

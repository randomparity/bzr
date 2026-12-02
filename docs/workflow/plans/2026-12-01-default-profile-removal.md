# Check the default at profile removal

One task covers the command, locked transaction and its two test entry points.
Estimate 35–80 changed implementation and test lines. The persisted invariant and
the coordinated Rust and CLI proof put #979 in the M band at 8dffb7c8.

## Transaction and verification

The private interface stays `remove_locked(name: &str, path: Option<&std::path::Path>)
-> Result<Option<KeyringRef>>`. Its caller in `src/commands/config/remove.rs`
continues to delete the returned reference after a successful commit. Keep the
advisory missing-name diagnostic. Move the default check into the locked closure,
ahead of `config.servers.remove(name)`, testing the matching default, membership
and more than one server. Reuse the computed default match when clearing the pointer.

- Mode: focused-test. Add a locked-refusal case in
  `src/commands/config/remove_tests.rs` with two disposable profiles. A default
  removal must return the config error with its existing remedy and preserve original
  file bytes. The old transaction returns success. Run
  `make test-one T=remove_locked_refuses_current_default` for red and green proof.
- Extend the dangling-default test to include two other profiles and check they survive.
  Retain existing cases for missing files, missing names, successful cleanup and
  sole-profile removal. Exercise the public refusal with a mock keyring entry and
  confirm the same inert value is retrievable. Run `make test-one T=remove_server`
  and `make test-one T=conditional_config_remove`.
- Extend the existing exit-3 case in `tests/functional/phases/01-config.sh`. Set up
  the sandbox default without credentials and use `config show` after refusal to
  check the default and both profile names. Run `make functional-test` on Docker.
- Require `make lint` and `make test` to pass. Fixtures clean up their tempdirs and
  mock keyring entry. Reverting the change only requires reverting code and tests.

During review, inspect `handle` to verify the advisory decision checks only for a
missing profile. The default refusal must occur only inside the transaction. In the
existing ghost CLI case check the missing profile name and message alongside exit 3.

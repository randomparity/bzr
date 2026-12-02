# Protect the default profile during removal

The removal command reads the config to report a missing name. The store later takes
a lock and reloads the file. Another local invocation can change which profile is
the default between these reads. Issue #979 requires the decision about removing a
default to use the same snapshot that supplies the profile and its keyring reference.

## Removal rules

Keep the command's initial missing-name error. Inside `remove_locked`, before removing a
profile, return the existing config error and its `set-default` remedy when the name
is the current default, the profile exists, and another profile exists. The closure
returns an error before a write or a keyring reference can be delivered to its caller.
Remove the advisory default check so a former default is eligible on the locked read.

Removing the sole default clears its pointer. If the profile disappeared after the
advisory read, clear a matching dangling pointer, even when other profiles exist.
Otherwise skip the write. Continue deleting a removed profile's keyring entry only
after the update succeeds, using the coordinates read under the lock.

## Failure model

- Local CLI users and automation can update one config through cooperating bzr processes.
- A refused removal preserves both profile records, the default pointer, the bytes on
  disk, and the referenced credential.
- An initial missing name keeps its existing diagnostic. A postcommit keyring failure
  can leave an orphan, as under the existing cleanup order.
- Shared keyring lifetime belongs to #977, the failure fixture to #982 and detection
  to #972. Config maintainers own the store's locks, serialization and other policies.

## Threat model

Inputs come from the local profile name and the config snapshot. The store supplies
the existing lock. The guard runs before the closure changes that snapshot and the
command reports the existing diagnostic without reading a credential. The keyring
boundary continues to receive a reference after commit. The change adds or widens
no trust boundary. Tests use a disposable config and in-memory keyring.

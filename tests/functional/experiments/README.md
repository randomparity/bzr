# Reproduce the field reversal survey

These are isolated measurements for [ADR 0288](../../../docs/adr/0288-undo-field-evidence.md).
The normal phase runner does not execute them. Use a trusted local machine and network,
the [functional prerequisites](../README.md), and Python 3.13 with its standard library.
The existing setup helper publishes its usual temporary port. Use only disposable,
stock functional images built from this checkout, with the synthetic admin and mail disabled.
The probe invokes curl inside the container, ignoring configured bzr servers and keys.

Build missing images with the existing functional-build recipe. Select a **full image ID**
from the runtime the harness selects, checking the Apache mod_perl configuration as in
the functional README. The observed local image IDs were

| Fixture | REST version | ID |
| --- | --- | --- |
| bz50 | 5.0.6 | `fddd014590305da794a021d6fbd5f5748d24922600691797c7e7b55263aea083` |
| bz52 | 5.2 | `2b2e28b34c873a3e9074cf59dcd4222bbccfd5cfdb59350dcd885a7b211b061c` |
| bz53 | 5.3.3+ | `767bc1ed9737a282ed3bdac6d90e6878a64728f19d4ed3f440db475bb3ae73ae` |

From this directory, repeat the following for each fixture with the corresponding
local image ID. A rebuild may have a different ID.

```bash
set -euo pipefail
version=bz50
image=fddd014590305da794a021d6fbd5f5748d24922600691797c7e7b55263aea083
fresh=$(mktemp -d)
python3.13 undo.py "$version" "$image" > "$fresh/$version.jsonl"
diff -u "$version.jsonl" "$fresh/$version.jsonl"
python3.13 -m unittest test_undo
```

Startup and removal use setup-bugzilla.sh with a unique name printed on stderr.
If interrupted, inspect that name and image before using the same name and version
with the helper's stop command. Treat failed runs as incomplete. Review differences
before replacing evidence. The unit tests check the tracked samples offline.

The first line lists the measured server version and field catalogue after provisioning.
Each subsequent line covers a fresh bug. In undo.py, cases() supplies the forward,
reverse and optional initial writes. prepare() supplies generated IDs. Each record shows

- `values` and `peer` with triples of original, edited and final JSON values for
  fields that differed at either step. The snapshot function lists the comparison set. Comments
  retain privacy and tags only. An omitted tag list is recorded as `null`, an
  observed empty list as `[]`. Flags omit timestamps.
- `receipts` with the two PUT change maps as removed/added pairs. The probe checks
  each receipt timestamp against the corresponding read. `history` and `peer_history`
  contain new field/removed/added triples from the two history reads relative to the
  preceding snapshot. Writes to the same field are spaced to avoid same-second merging.
- `later` with two booleans for linked cases. Each source clock must exceed both
  pre-write clocks. `peer_later` compares the linked clock to its own prior value.
  These comparisons preserve ordering without recording wall times.

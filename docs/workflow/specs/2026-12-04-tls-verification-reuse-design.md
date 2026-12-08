# Reuse TLS verification preparation within a Bugzilla client

## Problem

The ordinary and strict HTTP clients for one resolved Bugzilla target are built from the same TLS profile. Each custom-CA build reads and parses the PEM file and loads native roots. Each pinned build creates its own verifier from the same decoded fingerprint and optional issuer. A warmed secure profile also builds a separate no-redirect client for its cached HEAD probe. Issue [#1091](https://github.com/randomparity/bzr/issues/1091) asks to measure this setup and reuse compatible work.

## Scope

Keep preparation and HTTP construction in `src/tls/`. Stop custom-CA and pin preparation at rustls's verified `WantsClientCert` builder stage. In `BugzillaClient::new`, build the ordinary and strict HTTP clients together. For either custom profile, complete separate rustls configs from that one prepared builder via `with_no_client_auth`. Rustls 0.23.46 allocates a fresh resumption store, certificate compression cache and client-auth resolver each time. Separate reqwest builds retain distinct pools, timeout settings and existing redirect policies. REST and XML-RPC keep their existing adapters for each role.

Each paired construction takes one snapshot of the configured custom CA file and native roots. The cached probe and later constructions each use fresh preparation. A file edit during synchronous pair construction applies to the next preparation. Default and insecure profiles continue through the locked reqwest 0.12.28 backend, including its root-loading errors, ALPN settings and certificate verification behavior.

The cached HEAD probe, TLS failure classification, prompt/rotation timing, persistence, and shared HTTP transport are owned by #1092 and #1052. Existing decisions on endpoint-bound trust updates (ADR 0087) and strict adjacency (ADR 0024) still apply. No new public API, dependencies, toolchain floor, flags or settings.

## Alternatives

- Keep both custom preparations. This preserves repeated file reads inside one construction and leaves #1091's duplicate work.
- Share the HEAD probe client with strict operations. The two paths currently share redirect policy and timeout. Reusing the client could also share authenticated connections and TLS resumptions across roles. Keeping separate clients preserves the current handshake boundary and scope of #1092.
- Replace reqwest's default TLS setup with prepared native roots. Reqwest 0.12.28 owns native root error handling and TLS backend settings for the default and insecure profiles. That expands this change beyond reuse of bzr-owned preparation.

## Success

| Warmed profile | HTTP clients | Native root loads before → after | Custom verification preparation before → after |
| --- | ---: | ---: | ---: |
| Default trust | 3 | 3 → 3 | 0 → 0 |
| Custom CA | 3 | 3 → 2 | 3 → 2 |
| Pinned leaf | 3 | 0 → 0 | 3 → 2 |
| Explicitly insecure | 2 | 2 → 2 | 0 → 0 |

Counts follow the warmed connection branches and the locked reqwest and bzr builder sources. Measure paired construction time before and after by profile on one host with the same synthetic inputs. Timing excludes network and reports observed work only.

## Failure model

- Actors and deployments. CLI operators with named or inline profiles and Rust library callers using the supported toolchain and targets.
- Assets and invariants. Only the selected trust mechanism and its existing error behavior apply to construction. A malformed CA or pin fails eagerly. Ordinary same-origin redirects and strict no-redirect behavior retain their existing policies. Each client's connection and TLS session state belongs to that client.
- Accepted failure classes. Filesystem or trust-store changes during the paired construction can take effect at the next construction. The probe, distinct target resolutions and later calls to `BugzillaClient::new` each prepare independently. Timing variation across operating systems and root stores affects measured latency.
- Covered elsewhere. Prompt, rotation, and changed-endpoint handling are #1092. Request retry, replay and transport sharing are #1052.

## Threat model

- Boundaries. Existing local profile values and file contents enter the TLS builder. The network supplies certificates and redirects to the request clients. The existing construction boundary now shares its prepared certificate verifier across its two client builders. It exposes no new input.
- Actors. Operators choose trust settings and local CA paths. Remote peers and intermediaries are untrusted. Trust comes from the selected verification mode, never from concurrent construction for another target.
- Controls. Preserve the selection order and original verifier constructors. Finalize both TLS configs separately. Existing hostname checks, PEM validation, pin and issuer checks, reqwest default verification and redirect enforcement continue in their owning layers.
- Covered elsewhere. Trust grant and rotation prompts remain governed by #1092 and ADR 0087.

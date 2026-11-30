# Conformance Tests (`tests/conformance/`)

## Responsibility

Pinned ECMAScript Test262 conformance test manifests, harness configuration, and unsupported/expected-failure tracking for the supported strict-mode JavaScript subset. Tracks passed, failed, skipped, unsupported, and harness-error counts separately without inflating compliance percentages.

## Naming Conventions

- Pinned Test262 revision metadata and explicit feature inclusion/exclusion lists (e.g. `test262-pin.txt`, `supported-features.txt`).

## Current Status

- **Deferred until synchronous language & runtime milestones land (Weeks 15–16):** Conformance execution requires a working JS compiler, runtime, and Test262 runner harness. Do not add fake or mocked conformance tests or report placeholder pass percentages.

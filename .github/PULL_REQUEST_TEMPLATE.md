## What this changes

## Why

<!-- The issue, finding or specification section this answers. -->

## Gate result

<!-- Run on the tip of this branch. Give the exit status of each. If you could not run one, say which and why. -->

- `make verify`:
- `make push-check`:
- `make conformance-done` (if code or conformance tests changed):
- `make model` / `make model-phase1` (if anything under `model/` changed):

## Tests

<!-- The test that failed before this change and passes after it. For a documentation change, write "none". -->

## Checklist

- [ ] No protected file is edited or deleted (`protected.sha256`): the specification, the threat model, expected model results, vector files, existing tests.
- [ ] No size, label, parameter or vector was typed from memory; sources are cited with URL and SHA-256.
- [ ] No new wording claims the project is secure, audited, verified or proven.
- [ ] New dependencies, if any, are MIT, Apache-2.0 or BSD-3-Clause and have a line in the owning crate's README.
- [ ] I can explain every change here.

## AI assistance

<!-- Which parts were produced with an AI tool, which tool, and what you checked yourself. Write "none" if none. -->

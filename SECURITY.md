# Security policy

## What this is

Cairn is unaudited research code. No human cryptographer has reviewed the specification, the model or the code, and nothing here has run on a radio. Do not use it to protect anything. The current state is the status table in [README.md](README.md#status).

There are no releases and no supported versions. Reports are read against the tip of `main` and the open pull requests.

## How to report

Report privately through GitHub's security advisory feature: open the repository's **Security** tab and choose **Report a vulnerability**. The report is visible only to you and the maintainer.

If that button is not shown, open an ordinary issue that says only that you have a security report, with no details, and the maintainer will arrange a private channel.

Please include what you looked at (file, section or commit), what goes wrong, and how to reproduce it if you can. A failing test, a ProVerif trace or a worked sequence of frames is ideal. A paragraph is enough.

## What counts

All of these are in scope:

- A flaw in the wire specification ([docs/spec/cairn-wire-v0.3.md](docs/spec/cairn-wire-v0.3.md)): a property it states that does not hold, a rule that permits key, nonce or tag reuse, an ambiguity two implementations would resolve differently.
- A flaw in the symbolic model ([model/](model/README.md)): a query that does not say what its description says, an abstraction that hides an attack, a claimed result the files do not give.
- A gap between the threat model ([stages/00_design/output/threat_model.md](stages/00_design/output/threat_model.md)) and the specification.
- A defect in the code under `crates/`, `conformance/` or `vendor/`: a wrong derivation, an accept that should be a reject, a panic on hostile input, key material that outlives its erasure rule.
- A problem in the build and supply chain: a dependency, the continuous integration workflow, the protected-file check.

Many defects in the unmerged Phase 1 code are already known. The five review verdicts under [stages/03_verify/output/](stages/03_verify/output/) list them. A report that repeats one is still welcome, and a pointer to the verdict is a complete answer to it.

The threat model states limits that are not vulnerabilities in this sense: no side-channel resistance is claimed, traffic analysis of who transmits and when is not prevented, whole-image flash rollback is not detected, and a full copy of a device's state has the consequences listed under "Residual risks". An argument that one of those limits is worse than stated is in scope.

If a finding is about the design and does not put anyone at risk, you may prefer to file it in public as a specification finding. Nobody is relying on this code, so public discussion of a design flaw is usually the more useful route. Use the private route when in doubt.

## What to expect

This is a one-person project with AI assistance. There is no security team and no on-call rota. The maintainer reads reports personally and will acknowledge yours and say what he intends to do. No response time is promised, because none could be guaranteed.

There is no bug bounty and no payment for reports.

If you want credit, say how you want to be named.

Please allow time for a fix before publishing details of a code defect. If you hear nothing for a period you consider reasonable, publishing is your decision.

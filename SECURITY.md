# Security

TableBill handles restaurants' sales records and payments, so security reports are taken seriously.

## Reporting a problem

**Please do not open a public issue.** Use GitHub's *Report a vulnerability* (Security tab → Advisories) on this repository. Include the steps to reproduce it and the TableBill version.

We aim to reply within 3 working days and to release a fix for serious problems within 30 days. We are happy to credit you.

## Supported versions

Only the latest release receives security fixes. The app checks nothing online by itself, so please update regularly from the Releases page.

## What TableBill protects

See *Security model* in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). In short: data encrypted at rest, per-person PINs with lockout, bills that can't be changed after printing, an append-only activity log, a server that is local-only by default, and scoped, revocable extension keys.

## Out of scope

- Someone who already knows the owner's PIN or recovery key.
- Malware or administrator-level access on the restaurant's computer.
- Extensions: they are separate software, and each one's security is its author's responsibility.

# Security

TableBill handles restaurants' sales records and payments, so security reports are taken seriously.

## Reporting a problem

**Please do not open a public issue.** Use GitHub's *Report a vulnerability* (Security tab → Advisories) on this repository. Include the steps to reproduce it and the TableBill version.

We aim to reply within 3 working days and to release a fix for serious problems within 30 days. We are happy to credit you.

## Supported versions

Only the latest release receives security fixes. The app checks nothing online by itself, so please update regularly from the Releases page.

## What TableBill protects

See *Security model* in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). In short:

- data encrypted at rest;
- per-person PINs with lockout;
- bills that can't be changed after printing, and an append-only activity log;
- a server that is local-only by default, and never reachable from the internet;
- waiter phones and kitchen tablets connect over **HTTPS only**, using a per-restaurant certificate that can vouch only for private Wi-Fi addresses;
- every phone is **approved by the owner** before it can see anything;
- a Kitchen sign-in that can reach only the kitchen screen;
- scoped, revocable extension keys.

`tools/security-check.sh` attacks a running TableBill the way someone on the same Wi-Fi might, and reports PASS/FAIL for each check.

## On the Wi-Fi: what to expect

- Someone on the same Wi-Fi **cannot read or change** orders or bills in transit, and cannot use TableBill without an approved phone and a PIN.
- They **can** see that a phone is talking to the counter, and could try to disrupt the Wi-Fi itself; no app can prevent that. Use a separate Guest Wi-Fi for customers.
- Thermal printers on the network receive bills unencrypted. They don't support encryption, so keep them on the staff Wi-Fi or a cable.
- TallyPrime's port 9000 is unencrypted; keep Tally on the same computer, or on the staff network.

## Out of scope

- Someone who already knows the owner's PIN or recovery key.
- Malware or administrator-level access on the restaurant's computer.
- Extensions: they are separate software, and each one's security is its author's responsibility.

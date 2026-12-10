# Code signing policy

TableBill's Windows installers are being set up for free code signing through
the [SignPath Foundation](https://signpath.org) open-source programme. Once the
project is approved, Windows downloads will carry this line:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

Until then, Windows downloads are not signed: Windows shows "Windows protected
your PC" the first time; choose **More info → Run anyway**.

macOS and Linux downloads are not covered by this programme. The Mac app is
ad-hoc signed; Linux packages need no signing.

## What is signed

Only files built from this repository's source by its GitHub Actions release
workflow (`.github/workflows/release.yml`), on GitHub's own machines:

- `TableBill_<version>_x64-setup.exe` and `TableBill_<version>_arm64-setup.exe`
- `TableBill_<version>_x64_en-US.msi` and `TableBill_<version>_arm64_en-US.msi`

Third-party libraries built into TableBill are open-source components listed in
`Cargo.lock` and `ui/package-lock.json`; they are not separately signed by this
project.

## Team roles

| Role | Who |
|---|---|
| Committers and reviewers | [@neel28sarkar](https://github.com/neel28sarkar) |
| Approvers (approve each signing request) | [@neel28sarkar](https://github.com/neel28sarkar) |

Every team member uses multi-factor authentication for GitHub and SignPath.
Outside contributions come in as pull requests and are reviewed before they
are merged; nothing is signed from a pull request.

## Privacy

This program will not transfer any information to other networked systems
unless specifically requested by the user or the person installing or
operating it.

In practice: TableBill works fully offline on the restaurant's own computer.
It only connects to other devices when the owner switches on something that
needs it — waiter phones and the kitchen screen on the restaurant's own Wi-Fi,
sending bills by email with the owner's own mail settings, or extensions and
webhooks the owner adds. It has no accounts, no tracking and no telemetry.

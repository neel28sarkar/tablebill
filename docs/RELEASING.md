# Making a release (maintainers)

1. Update the version in `Cargo.toml` (`[workspace.package] version`), `apps/desktop/src-tauri/tauri.conf.json`, `ui/package.json` and `apps/desktop/package.json`.
2. Add the changes to `CHANGELOG.md`.
3. Commit, then tag and push: `git tag v0.2.0 && git push origin v0.2.0`.
4. The **Release** workflow builds installers for Windows (x64, ARM64), macOS (one universal app) and Linux (x64, ARM64), plus `tablebill-server` binaries, and attaches them to a **draft** release.
5. Check the draft, install it on at least one machine per OS, then publish it.

## Signing (removes "unknown publisher" warnings)

- **Windows:** SignPath Foundation signs open-source projects for free. Apply at signpath.org. They require automated builds from this public repository (which we have) and MFA for maintainers. Once accepted, add their GitHub Action to `release.yml` and publish a code-signing policy page.
- **macOS:** needs an Apple Developer account (about US$99/year). Add the `APPLE_*` secrets listed at the top of `release.yml`; tauri-action signs and notarises automatically. Without it, users right-click → Open the first time.
- **Linux:** no signing needed.

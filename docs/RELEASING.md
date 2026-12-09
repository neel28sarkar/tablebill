# Making a release (maintainers)

1. Update the version in `Cargo.toml` (`[workspace.package] version`), `apps/desktop/src-tauri/tauri.conf.json`, `ui/package.json` and `apps/desktop/package.json`.
2. Add the changes to `CHANGELOG.md`.
3. Commit and push, then start the release either way:
   - **On GitHub (no command line):** Actions → **Release** → **Run workflow** → type the version, e.g. `v0.2.0` → **Run workflow**. The tag is made from the newest commit on `main`.
   - **Or** tag and push: `git tag v0.2.0 && git push origin v0.2.0`.
4. The **Release** workflow (about 30–40 minutes) builds everything on GitHub's machines — nobody builds on their own computer:
   installers for Windows, macOS (one universal app) and Linux; ready-to-run web-app folders; the guide PDFs; and `SHA256SUMS.txt`.
   Every build is native (no emulation) and every one is required — Windows x64 and ARM64, Mac universal, Linux x64 and ARM64.
5. The release is **published automatically only when every main download was built**. If something fails, it stays a draft; fix it and run the workflow again from the Actions tab (*Run workflow* → tag).
6. The download page (`site/`, published by the *Download page* workflow) always offers the latest release.

## Signing (removes "unknown publisher" warnings)

- **Windows:** SignPath Foundation signs open-source projects for free. Apply at signpath.org. They require automated builds from this public repository (which we have) and MFA for maintainers. Once accepted, add their GitHub Action to `release.yml` and publish a code-signing policy page.
- **macOS:** needs an Apple Developer account (about US$99/year). Add the `APPLE_*` secrets listed at the top of `release.yml`; tauri-action signs and notarises automatically. Without it, users open it once and then choose **Open Anyway** under System Settings → Privacy & Security. The app is ad-hoc signed (`signingIdentity: "-"`) so Apple Silicon Macs don't call it "damaged".
- **Linux:** no signing needed.

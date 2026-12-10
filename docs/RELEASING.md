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

- **Windows (free, through SignPath Foundation):** the release workflow already has a **Sign the Windows installers** job. It stays off until these settings exist, so releases keep working unsigned meanwhile. Policy page: [`CODE-SIGNING.md`](CODE-SIGNING.md).
  1. Turn on **two-factor authentication** on GitHub (Settings → Password and authentication). SignPath requires it.
  2. Apply at **https://signpath.org** → *Apply*. Project: `https://github.com/neel28sarkar/tablebill`, licence Apache-2.0, build system GitHub Actions, files to sign: the Windows `.exe` and `.msi` installers. Mention the policy page `docs/CODE-SIGNING.md`.
  3. When approved, in SignPath: install their GitHub App on the `tablebill` repository, create the project (slug `tablebill`) with a signing policy (slug `release-signing`), and add this **artifact configuration**:
     ```xml
     <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
       <zip-file>
         <pe-file path="*.exe" max-matches="unbounded"><authenticode-sign/></pe-file>
         <msi-file path="*.msi" max-matches="unbounded"><authenticode-sign/></msi-file>
       </zip-file>
     </artifact-configuration>
     ```
     Then create an **API token** for a user with *submitter* rights.
  4. In GitHub → the repository → **Settings → Secrets and variables → Actions**:
     - Secret `SIGNPATH_API_TOKEN` = the API token.
     - Variables `SIGNPATH_ORGANIZATION_ID` = your SignPath organization ID, `SIGNPATH_PROJECT_SLUG` = `tablebill`, `SIGNPATH_POLICY_SLUG` = `release-signing`.
  5. Run the next release. The installers are sent to SignPath, you approve the request in SignPath (if the policy asks for approval), and the signed files replace the unsigned ones before the release is published.
  6. Change the first paragraph of `CODE-SIGNING.md` to say signing is active, and add the SignPath line to the README and the download page.

  The publisher Windows shows will be **SignPath Foundation**. Windows SmartScreen may still warn for the first few hundred downloads of a new release until its reputation builds up.
- **macOS:** needs an Apple Developer account (about US$99/year). Add the `APPLE_*` secrets listed at the top of `release.yml`; tauri-action signs and notarises automatically. Without it, users open it once and then choose **Open Anyway** under System Settings → Privacy & Security. The app is ad-hoc signed (`signingIdentity: "-"`) so Apple Silicon Macs don't call it "damaged".
- **Linux:** no signing needed.

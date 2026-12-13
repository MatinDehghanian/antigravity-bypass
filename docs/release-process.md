# Release process

## Release steps

1. In `main` closed `antigravity-bypass-russia-dev`, the `Cargo.toml`/`Cargo.lock` version and
   `docs/releases/vX.Y.Z.md` notes are ready: this file becomes a release page on GitHub.
2. Checks below are done locally: dev GitHub Actions is disabled.
3. The public `main` is updated to `main` from dev by simple promotion (fast-forward), without separate
   commits in the public repository.
4. The public repository tags `vX.Y.Z`. Workflow `Release Build` collects all platforms, checks files and
   creates a draft release.
5. The draft is checked and published manually.

## Checks

```text
rustfmt --edition 2021 --check src/main.rs build.rs
cargo test --locked --bin antigravity-bypass-russia
cargo test --locked --test cli
python tests/verify_cli_profiles.py
python tests/verify_wrappers.py
python tests/verify_macos_bundle.py
python tests/verify_macos_source_bundle.py
```

The official CLI checks only change the temporary copies. Old scripts that configure the OS do not run
through the common `cargo test -- --ignored`. For the finished executable, `tests/verify_release.py` is
additionally executed: version, help, status and save local diagnostics without turning on the bypass.

Workflow `Regression checks` runs tests on Windows, Apple Silicon and Intel, including checking the
program itself (`tests/cli.rs`). It can be run manually for a selected branch without a release assembly.
DNS tests use managed time to check response order and latency regardless of the runner load. File check
on a Mac repeats a short-term conflict; constant busyness and verification errors block the record.

The success of checks on Windows and `cargo check` for macOS does not replace native run on Mac. If GitHub
rejected a task before the first step due to the payment limit, it is not considered the result of tests.

### Compatibility with Google Versions

`python tests/verify_upstream_artifacts.py` checks the official Linux x64 archives of App, IDE and CLI
from the `current` and `previous` groups in `tests/upstream-versions.json`. On Linux x64, `agy --version`
also runs. Verification is performed in CI for PR and release assembly. CLI profile checks and rollbacks
use the previous set and historical fixtures.

Workflow `Monitor Google Antigravity versions` daily at 06:23 UTC checks the current group against
official downloads and manifests. It can be run manually on GitHub or locally through `python tests/verify_upstream_versions.py`. When changing build, first check the new archive, then update its
version and checksum in `current`, saving the previous verified build in `previous`.

## Checking without GitHub Actions

In the private `antigravity-bypass-russia-dev` GitHub Actions are disabled in the repository settings
(minutes for closed repositories are paid). Workflow files are not changed, so in the public repository CI
works as before. Before publishing, checks are performed locally: Windows natively, Linux in WSL 2 in
steps from [Linux validation](linux-compatibility.md#reproducing-the-checks), macOS through `cargo check --target aarch64-apple-darwin` and if possible natively on Mac. You can turn Actions in dev again in Settings
Actions → General.

## Test build without publishing

Workflow `Release Build`, run manually on the test branch of the private `antigravity-bypass-russia-dev`,
assembles Windows x64, macOS ARM64 and macOS Intel. While Actions in dev are disabled, they must be
temporarily turned on for such assembly. Builds pass native tests and version verification. The `Package
release candidate` task collects a single `.sh`, checks nested engines and checksums.

The `release-candidate` artifact contains only:

- `antigravity-bypass-windows.exe`
- `antigravity-bypass-macos.sh` with Intel and Apple Silicon engines
- `antigravity-bypass-linux-x64`, `antigravity-bypass-linux-arm64` and `antigravity-bypass-linux-x64.deb`
- `install.sh`
- `SHA256SUMS.txt`

GitHub Release publishes all files except `SHA256SUMS.txt`: it stays in the internal artifact to check the
build. `unlock_and_restore.ps1` with 3.0.0 is not published: it only runs `.exe` lying nearby and is
needed to run from the repository.

Manually running branch assembly skips `Create GitHub Release`. The creation of a draft release is
provided only for the `v*` tag; even this step is performed only after a separate release decision.
Sources, diagnostics and utility files are not included in the user artifact.

## Practical pre-release check

On Windows and Mac: turn on, restart Antigravity, real model request, reconfigure and fully roll back. On
Mac, check Intel and Apple Silicon, CLI input, closing the application and rights to change the signed
application. Changing the network must update its own routes, keeping third-party rules.

Issue #22 is not considered closed by TLS checks: you need a repeated request from the author after the
update and a fresh diagnosis if you make an error. The availability of the model and subscription is
determined by Google; the release does not promise to change the tariff restrictions.

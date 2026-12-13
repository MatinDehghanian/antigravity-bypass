# Verification of Linux and current versions

In version 2.5.0, changes to PR #29 are combined with proprietary fixes for CLI detection, authorization, and DNS.

## Confirmed October 30, 2026

- Debian 12 x86_64 in WSL 2: Native build, modular tests and socket tests.
- Configure a real system solver, Gemini, and AI Studio subdomains; common domains, IPv6 responses, and TCP DNS retain the original DNS servers.
- The recheck identified and eliminated the loss of normal DNS when route-only systemd-resolved domains were added: the original default route is saved through `~.`, and the rollback returns the original domain list. The full cycle with an empty source list of domains and a standard stub resolution of 127.0.0.53 is verified.
- Local IPv6 DNS (`fe80::…`) stores the interface scope. Name and index are determined through the kernel API in the current network space, with no assumptions about mounting `/sys`.
- Start without systemd, re-configure, restore the original `resolv.conf` and hosts, re-roll.
- Third-party DNS changes block rollback; initial settings and running relays are saved.
- The real systemd-resolved 252 and a separate D-Bus inside the namespace: DNS and interface domains are applied and restored. The systemd unit registration error does not hide or start an unregistered backup process; the generated unit passes `systemd-analyze verify`.
- CLI 1.4.11 Linux: The `lsof` error blocks the recording; patch, native `--version` launch, reuse, and restore the original SHA-256 pass.
- Linux ARM64: build with `vendored-openssl`, run `--version`, 29 patcher tests and 5 socket tests under QEMU AArch64. This is a test in emulation, not on a physical ARM64 device.
- The official CLI 1.4.11 Windows x64, Linux x64, macOS ARM64 and macOS x64 are checked against SHA-512 from manifests and undergo detection, patch and rollback checks.
- App 2.28.1 Windows and Linux: the same ASAR SHA-256 `cec1039f841be1976dfeef6a9fdb6e71c6981e6857c222430105e3b6979612af`. Inside ASAR, only `package.json` is changed relative to 2.28.0; executable JS modules are the same.

Network scripts use local DNS/HTTPS fixtures in an isolated network space. They check for setup and rollback, but they don't measure Google's availability from the work network. App validation refers to the application archives; interactive login and query models with a Google account were not performed. Linux ARM64 physical device was not used.

## Further verified October 31, 2026

- Release-assemblies of Windows x64, Linux x64 and Linux ARM64; Debian package with dependencies and exact match of the nested engine.
- CLI 1.4.12 Linux: native launch after the patch, reuse and exact rollback. With GVFS/portal warnings, the patch is only allowed for extraneous resources; real file holders and lsof errors continue to block the record.
- App 2.28.2 Windows/Linux: the same ASAR, compared to 2.28.1 changed only `package.json`. Official CLI 1.4.11/1.4.12 of all four platforms pass patch and rollback checks.
- macOS Apple Silicon and Intel: native release builds, modular and socket tests, CLI checks and launches in GitHub Actions. Interactive GUI and authorization model queries were not verified.

Details and link to pipeline: [2.5.0](releases/v2.5.0-validation.md).

## Retrieved 24 November 2026

- Ubuntu 22.04.5 (glibc 2.35 as in CI) in WSL 2 on Windows 11, a 2.6.0 branch: 245 modular and 5 socket tests, official rollback CLI profiles, installer, wrappers, build, customize and roll back in isolated spaces (`verify_linux_runtime.py`) and release validation.
- Build Windows, macOS and Linux without warning of unused code.
- `tests/*.py` scripts require Python 3.11+: `verify_cli_profiles.py` uses `hashlib.file_digest`, `verify_release.py` uses `tomllib`. Ubuntu 22.04 is the default Python 3.10, so Python 3.12 from `ppa:deadsnakes/ppa` was used.

## Reproducing the checks

```sh
cargo test --locked --bin antigravity-bypass-russia --test cli
cargo build --locked
sudo python3 tests/verify_linux_runtime.py target/debug/antigravity-bypass-russia
python3.12 tests/verify_cli_profiles.py --target x86_64-unknown-linux-gnu
python3.12 tests/verify_release.py target/debug/antigravity-bypass-russia
```

On Windows, the same steps are performed in WSL 2: `wsl --install -d Ubuntu-22.04`, then `build-essential pkg-config libssl-dev iproute2 procps psmisc lsof`, Rust via rustup, and Python 3.11+. Clone the
repository into a Linux file system (`~/…`) rather than `/mnt/c`: build there is faster, and `git`
requires no directory owner exceptions.

The latter command requires `unshare`, `mount`, `iproute2`, `lsof`, and OpenSSL. It creates separate PID, mount, and network spaces: hosts, DNS, system commands, and service are tested without changing the WSL work network.

The `--cli-fixture /path/to/agy` option further validates the current fixed version of the present CLI (now 1.4.12). For the old CLI, use `--cli-version 1.4.11`. The `--resolved-binary` and `--dbus-daemon` options allow you to use the unpacked official systemd-resolved and D-Bus packages inside the insulation. Their libraries are set to `LD_LIBRARY_PATH` if necessary; packets do not need to be installed in the working system.

To check the App:

```sh
python3 tests/verify_app_artifacts.py /path/to/resources/app.asar --previous /path/to/2.28.0/resources/app.asar
```

## Conditions of work

Ready-made Linux builds target glibc 2.35+ and OpenSSL 3. Systemd-resolved and a regular `/etc/resolv.conf` file are supported. A third-party managed symbolic link without available systemd-resolved is saved unchanged; this configuration requires separate configuration.

Linux uses 127.0.0.55 to keep systemd-resolved 127.0.0.53/54. Before switching the DNS, the relay readiness is checked. When rolled back, the original DNS is restored until the process stops. Without systemd, automatic start-up after restarting is not configured.

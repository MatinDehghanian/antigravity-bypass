# Technical details

See the [README](../README.md) for installation and everyday use.

## How it works

The tool runs locally. Its SmartDNS relay handles requests for Google AI services, and a local patch removes Antigravity’s country check. Latency depends on the DNS provider, selected relay, and model response time.

The tool does not store passwords, intercept TLS certificates, read your code, or collect telemetry. See [network providers](network-providers.md) for DNS configuration and model log monitoring.

## Supported clients

- Antigravity IDE
- Antigravity App (`language_server`) on x64 and ARM64
- Antigravity extensions for Visual Studio Code, Cursor, Windsurf, VS Code Insiders, and VSCodium
- Antigravity CLI (`agy`)

## VPN on Windows

Option **[1] Enable bypass** follows Windows routes as the VPN connects and disconnects. It can start Antigravity via a fallback CONNECT proxy if the VPN blocks local DNS.

If a VPN blocks the tool’s local DNS, Gemini and AI Studio use the VPN. The background service restores their bypass automatically when the VPN disconnects and returns them to the VPN when it reconnects. You may need to retry a request that was in progress when the network changed. See [automatic Windows connection](network-providers.md#automatic-windows-connection).

## Daily fallback server

If `cloudcode-pa.googleapis.com` is unavailable from your network, setup can switch Antigravity App, IDE, and CLI to the daily fallback on Windows and macOS. Restart Antigravity and open a new terminal for the CLI after the switch.

On macOS, the daily address is set via `CLOUD_CODE_URL` and persists across reboots. See [network providers](network-providers.md).

## Route discovery errors

The tool checks each Antigravity domain twice. The second check runs three seconds later with a fresh DNS response. The error indicates which stage failed.

| Error | What to check |
|---|---|
| DNS returned no addresses | Check your internet connection or add another DNS provider to `network.json`. |
| No TCP connection | Check your firewall, antivirus, and VPN kill switch. |
| TLS connection dropped | Your provider may be filtering by hostname. Retry later, try another network, or use a VPN with traffic obfuscation. |
| Certificate verification failed | Check your antivirus HTTPS inspection settings. |
| Server returned HTTP 5xx | The relay may be overloaded. Retry in a few minutes. |

See [issue #32](https://github.com/vezlin1/antigravity-bypass-russia/issues/32).

## Google messages after setup

For license error `#3501`, ask your account administrator to check your access. For quota errors, check the selected model’s request limit.

## Diagnostics

Run `report` or select **[7] Save diagnostics** to save a local JSON report with DNS results by domain, TLS and HTTP checks, and recent recognized errors. The report excludes passwords, tokens, and chat messages.

## What rollback restores

Option **[6] Disable bypass** restores the original Antigravity core and interface files from backups, resets the system DNS cache and V8 session cache, and restores the previous `CLOUD_CODE_URL` and `jetski.cloudCodeUrl` settings.

It removes the tool’s NRPT entries on Windows, `/etc/resolver/` entries on macOS, and `/etc/hosts` entries and systemd service on Linux. On macOS, it also removes the `com.antigravity.bypass.daily-endpoint` LaunchAgent and the marked block from `~/.zshenv` or `~/.bash_profile`. Rollback preserves values you changed after setup and other shell profile lines.

## Linux

Prebuilt releases require glibc 2.35+ and OpenSSL 3, as found in Ubuntu 22.04+ and Debian 12+. You also need `iproute2`, `procps`, `psmisc`, `lsof`, and either `sudo` or PolicyKit.

On systems with systemd-resolved, the tool preserves the original DNS servers and interface domains. Without systemd-resolved, it supports a regular `/etc/resolv.conf` file. If another service manages the file through a symlink, the tool preserves that service’s settings and reports that DNS needs separate configuration. Gemini and AI Studio use the local DNS relay. Other domains use the original DNS servers. Rollback restores the saved settings. Without systemd, the background process runs until the next reboot.

Close Antigravity before patching. The tool stops before writing if the `lsof` check fails.

### When lsof cannot inspect a FUSE mount

On Linux, `lsof` running through `sudo` can warn about a user FUSE mount, such as `rclone` or `sshfs`, mounted without `allow_root`.

```
lsof: WARNING: can't stat() fuse.rclone file system /mnt/yandex
      Output information may be incomplete.
```

The tool ignores `can't stat() fuse.*` warnings when all Antigravity targets are outside the affected mount and off FUSE file systems. Permission errors, warnings for ordinary file systems, and processes holding target files still block writes.

If a target is on a FUSE volume or `lsof` reports another inaccessible mount, temporarily unmount it or hide it in a separate mount namespace while patching.

```sh
AG_BIN="$(command -v ag-bypass || command -v antigravity-bypass-russia)"
sudo unshare -m --propagation private sh -c '
  umount -l /mnt/yandex
  exec "$1" patch-files
' _ "$AG_BIN"
```

See [Linux validation](linux-compatibility.md).

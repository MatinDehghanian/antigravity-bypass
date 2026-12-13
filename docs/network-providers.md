# DNS providers and model log monitoring

Configuring the connection creates `network.json` in the following location.

- Windows — `%LOCALAPPDATA%\AntigravityBypass\network\network.json`
- macOS — `~/Library/Application Support/AntigravityBypass/network/network.json`

The service reads settings for the user who enabled the bypass. After changing providers, configure the
connection again to update system DNS rules, physical routes, and pinned IPs. The relay reloads the provider
list when processing requests and discards cached answers from the previous configuration.

For Agent domains, a fast ordinary Google response is held as a fallback for up to 300 ms while other
addresses from the same DoH provider respond. A suitable alternative address enters route selection and
must pass TLS and HTTP checks before it is pinned. Fallback system rules include every configured UDP
address for active providers. When a DNS substitution is confirmed, servers that answered come first,
followed by other addresses from those providers. Duplicate IP addresses appear once.

The following example uses reserved demonstration addresses. Replace them with your provider details.

```json
{
  "doh": [
    {
      "name": "my-doh",
      "url": "https://resolver.example/dns-query",
      "bootstrap": ["192.0.2.10"]
    }
  ],
  "extra_udp": [
    {"name": "my-udp", "addresses": ["192.0.2.20"]}
  ],
  "disabled_providers": [],
  "provider_order": ["my-doh", "my-udp"],
  "watch_region_errors": true
}
```

The default DoH providers are Pereval (`pereval.top`) and MagicDNS (`magicdns.ru`). You can add UDP
servers to `extra_udp`.

| Provider | DoH endpoint | Bootstrap addresses |
| --- | --- | --- |
| `pereval.top` | `https://free.pereval.top/dns-query` | `153.80.200.170` |
| `magicdns.ru` | `https://dns.magicdns.ru/dns-query` | `217.144.190.216` (Germany, primary), `109.120.187.249` (Finland, fallback) |

If your ISP blocks the default MagicDNS endpoint over TCP, you can configure
`https://dns.magicdns.ru:8443/dns-query` or `https://api.magicinfo.art/dns-query` using the same two
bootstrap addresses. Supported paths also include `/rpc`, `/sync`, and `/gateway`.

```json
{"name":"magicdns.ru","url":"https://api.magicinfo.art/dns-query","bootstrap":["217.144.190.216","109.120.187.249"]}
```

The previous default DoH pool (`dns-ai.ru` alone or with `eu.geohide.ru`) migrates automatically to
`pereval.top` and `magicdns.ru` if `extra_udp`, `disabled_providers`, and `provider_order` are empty.
Customized pools, bootstrap addresses, order, and disabled providers are preserved. You can add the
current defaults to the `doh` array manually.

```json
[
  {"name":"pereval.top","url":"https://free.pereval.top/dns-query","bootstrap":["153.80.200.170"]},
  {"name":"magicdns.ru","url":"https://dns.magicdns.ru/dns-query","bootstrap":["217.144.190.216","109.120.187.249"]}
]
```

The `doh` field replaces the default DoH list. For UDP-only operation, set `doh` to an empty array
and add servers to `extra_udp`. The `disabled_providers` field disables named providers. At least one
provider must remain enabled. Provider names are unique and case sensitive.

DoH providers are queried in the order they appear in `doh` and take priority over `extra_udp`. The
default order is `pereval.top` followed by `magicdns.ru`. Put preferred providers in `provider_order`
to move them ahead of the others. For example, `"provider_order": ["magicdns.ru"]` puts MagicDNS first.
For a given domain, a substituted answer takes priority over an ordinary Google response regardless
of provider order.

The old built-in provider names `xbox-dns.ru`, `comss.one`, `geohide.ru`, `dns-ai.ru`, and
`eu.geohide.ru` are removed from `provider_order` and `disabled_providers` unless a provider
with the same name is explicitly configured in `doh` or `extra_udp`. If an old configuration
has `"doh": []` and relied on built-in UDP servers, add addresses to `extra_udp` or remove the
`doh` field to enable both default DoH providers. Setup removes the early development marker so
v2.5.0 can read the file. Configured servers are preserved. If GeoHide EU over DoH is configured
manually, route selection for Agent also tests GeoHide's fallback European TLS addresses.

DoH uses HTTPS with certificate and hostname verification and connects without the system HTTP
proxy. Bootstrap addresses provide connection IPs while retaining the server name for TLS. They
are distinct from UDP nameservers. After 750 ms without a bootstrap response, or when all bootstrap
attempts fail, the service tries the system resolver once. All attempts share a deadline and retain
certificate and hostname verification.

The local DNS service handles DoH. If the relay is unavailable, Windows uses configured UDP DNS or
verified `hosts` entries for Agent. macOS requires explicit UDP fallback DNS settings. When updating
active rules, a startup failure or missing suitable A record for the control queries stops setup
and preserves the previous DNS rules, routes, and relay settings. Agent and Gemini/AI Studio checks
are evaluated separately. Linux DNS setup requires a running service. In legacy Windows mode,
IPv4 bootstrap and additional UDP addresses use pinned physical routes. Without bootstrap addresses,
the DoH hostname is resolved through system DNS.

### Automatic Windows connection

On Windows, **[1] Enable bypass**, **[3] Configure connection only**, `unlock`, and `dns` use system
routes for DNS providers and services. When migrating from the previous configuration, the tool
removes its pinned routes and tests connectivity. It restores those routes if the preparatory
check fails.

New connections use the Windows route after a VPN connects or disconnects. The background service
clears its DoH response and connection caches and looks for replacements for unreachable pinned
Antigravity addresses. It preserves current entries and retries if it cannot verify a replacement.
Retry any request that was in progress when the network changed.

A TUN VPN such as sing-box with strict routing can block requests to the local DNS service. If that
happens, option [1] configures DNS without the local service. Antigravity uses verified `hosts`
entries, while Gemini and AI Studio use the VPN. The service stores rule inputs in `dns-rules.json`.
After a network change it tests its own address for Antigravity DNS queries. If the result changes
and a second check two seconds later confirms it, the service takes the same lock as option [1],
rewrites the rules with or without the local relay, and clears the DNS cache. Gemini and AI Studio
resume using the bypass when the VPN disconnects and switch back to the VPN when it reconnects.
Option [6] stops the service and removes the rules and `dns-rules.json`.

Option [1] starts Antigravity App or IDE with a local CONNECT proxy in the current Windows user
session. Once CONNECT is enabled, relaunch with `antigravity-bypass-windows.exe --connect-launch app`
without elevation. If DNS for Gemini and AI Studio cannot be verified with the VPN active, the
tool explains how web traffic will be handled. If the local service is reachable but DNS fails
verification, disconnect the VPN and repeat setup. The tool opens Antigravity without starting a
separate browser. Option [1] or [6] removes the Chrome profile left by earlier versions.

With UAC disabled, option [1] starts CONNECT in the profile's usual Explorer session. An administrator
profile uses an administrator token in that session. If launch fails, the applied DNS settings
and `hosts` entries continue to work.

When local DNS is available, CONNECT uses system name resolution and Windows routes. Otherwise it
rechecks saved AI domain addresses through the current VPN tunnel and, if necessary, requests DoH
at the bootstrap addresses inside the VPN. It checks the TLS hostname and address reachability
before forwarding traffic. Retry once the VPN route is restored. The VPN kill switch still applies.
Option **[6] Disable bypass** turns off this fallback for new requests. CONNECT applies to sessions
launched with the proxy. See [issue #41](https://github.com/vezlin1/antigravity-bypass-russia/issues/41).

### Windows validation on November 17, 2026

On the same network, results varied by interface. Over the normal route, both old and new GeoHide UDP
addresses returned Google IPs that matched the reference resolver responses. Through the physical
interface selected by the tool, neither new UDP address returned a usable answer before the deadline.

| DoH through a physical interface | Cloud Code | Daily Cloud Code | AI Code | Generative Language |
| --- | --- | --- | --- | --- |
| DNS-AI | Substitution | Substitution | The usual answer | Substitution |
| GeoHide EU | The usual answer | Substitution | Substitution | Substitution |

On the test PC, all four selected nodes passed hostname and certificate checks and returned HTTP
404 for `HEAD /`. The relay control port 15353 answered, while local UDP traffic to port 53 failed
to reach even a separate test socket. In this case Agent uses pinned `hosts` entries. Check browser
services separately. To verify account access and generation, send a request from the app.

Selection of pinned IPs requires a full TLS handshake, certificate verification using the system
trust store, hostname verification, and an HTTP HEAD request. HTTP 401, 403, and 404 establish a
working TLS connection but do not establish model access. HTTP 5xx, a TLS alert, an invalid
certificate, or a timeout disqualifies an address. Existing IPs undergo the same checks. If route
selection fails completely, the tool preserves the previous `hosts` file and route rankings.
Two timeouts are insufficient to distinguish a stale IP from a transient outage or show that
system DNS provides a working route, so the tool keeps pinned entries.

Daily and other required Agent domains need verified routes. When only
`cloudcode-pa.googleapis.com` is unavailable, setup can skip it and switch supported clients to daily.
This applies to App, IDE, and CLI on Windows and macOS, and to IDE on Linux. On Linux, the primary
address remains mandatory if App or CLI is installed. Restart Antigravity and open a new terminal
for CLI when prompted. The tool preserves custom endpoints and displays a separate warning.

On macOS, the tool sets `CLOUD_CODE_URL` for App in the user session with `launchctl setenv` and
sets it again at login through `~/Library/LaunchAgents/com.antigravity.bypass.daily-endpoint.plist`.
For CLI, it adds a marked block in `~/.zshenv` and in `~/.bash_profile` if present. The lines are
`# >>> antigravity-bypass-russia: CLOUD_CODE_URL >>>` and
`# <<< antigravity-bypass-russia: CLOUD_CODE_URL <<<`. The tool preserves a value already defined
by a shell profile. Rollback removes the marked block and LaunchAgent and restores the previous
session value if it has not changed since setup. If daily is unavailable, setup stops before
writing `hosts`, route rankings, or DNS rules. It also removes temporary Windows test routes.

Domains that fail validation are checked again after three seconds with a fresh DNS response.
If both checks fail, the error shows the furthest stage reached and the action to take.

| Stage | Likely cause |
| --- | --- |
| DNS returned no addresses | No internet connection or unavailable DNS provider |
| No TCP connection | Firewall, antivirus, or VPN kill switch |
| TLS connection dropped | ISP hostname filtering |
| Certificate verification failed | Antivirus inspecting HTTPS traffic |
| Server returned HTTP 5xx | Temporary relay overload |

A full bypass or DNS setup switches the application endpoint to daily only after the network
configuration succeeds. Failed route validation or DNS setup leaves the previous endpoint in
place. The `patch-files` command only changes application files.

The `report` command includes `checks.dns_capabilities` with the results for every active
provider and Antigravity or AI Studio domain tested. Provider numbers match
`checks.configuration.active_providers`. DNS result codes are `substituted`, `PASSTHROUGH`,
`sibling`, `unknown`, `no_addresses`, and `timeout_or_error`. Comparing results against a reference
resolver helps assess routing. The report excludes custom provider names and URLs.

## Model log monitoring

The `status` and `report` commands, interactive menu, and connection check read recent log events.
Monitoring is passive and sends no model requests or route changes. By default, the tool checks
the `logs` directories for Antigravity, Antigravity IDE, and Google Antigravity under AppData/Roaming
or Library/Application Support. Add absolute paths, including CLI log directories, to
`log_roots` for other locations. Set `watch_region_errors: false` to disable log monitoring.

The tool reads `.log` files and rotated logs with `language_server`, `language-server`, or
`antigravity` in the name. It recognizes ISO dates and standard Go timestamps. The 15-minute window
includes `StreamGenerateContent` with a `ResponseID`, region refusals, verification requirements,
and request errors. A start event confirms that a response began. Old, unrecognized, and untimed
lines do not count as success, and the most recent error stays in the summary even if a later
response starts.

File count, size, and time limits bound log reading. The report marks an incomplete scan as
`partial`. It includes event categories and timestamps and excludes raw log lines, ResponseID,
request text, tokens, and paths. `model_access` indicates that the tool did not independently verify
model access, and `checks.model_observation` contains the findings from logs.

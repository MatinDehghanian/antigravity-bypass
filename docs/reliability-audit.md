# Bypass reliability audit

Date: 2026-09-14 Base: `37ac22c` after PR integration #3. Source report:
https://github.com/vezlin1/antigravity-bypass-russia/issues/4.

This is a historical audit of version 2.2.0. In the preparation of 2.4.0, the observation of logs is
passive: there is no background switching of IP and automatic deletion of hosts. System DNS lookup in
diagnostics is limited to a waiting period for the result, without waiting for the completion of the
suspended workflow. Current behavior is described in [network-providers.md](network-providers.md); the
release order is in [release-process.md](release-process.md).

## What's been tested

Tracked the ways to run CLI and menus, search for installations and binary profiles, check open files,
backup and rollback, endpoint, DNS/DoH settings, hosts, NRPT and macOS resolver, interface definition,
service installation, background ranking, log surveillance and diagnostics. Existing tests and
build/packaging scenarios are tested.

TLS/HTTP validation confirms the server's reachability, not the availability of the model for the account.
`HEAD /` without authorization can normally return 401/403/404. This result cannot be turned into a
promise of successful generation. It is also not a reason to automatically exclude all routes with HTTP
4xx.

## Corrected scenarios

| Script | Previously | After the change |
|---|---|---|
| Regional refusal at the address in hosts | No recent DNS query, IP not excluded | Takes into account the actual installed own hosts-block |
| Explicitly specified remote IP in the log | A DNS request was required in two minutes | A sufficiently well-known route for the specified host |
| Long connection or service restart | Lost communication with active IP | Addresses are saved and checked with hosts. |
| Late Error of Old Connection | Risk of blaming new route for simplified switching | The history of the change of address and protection from a series of repetitions are preserved |
| All alternatives are temporarily unavailable | Confirmed failure of IP remained fixed | Regionally excluded pins are removed; just temporarily inaccessible pins are retained |
| Unsuccessful re-choice | Error revision was considered to have been handled to success | Untreated failure remains the reason for the next attempt |
| Interface/gateway change | Used saved interface, old /32 conflicted | Interface rechecks; only accurately recorded own routes move |
| Reconfiguring without available candidates | First, the working configuration was removed. | The operating configuration is not removed before searching for a replacement |
| Setting up at the same time as background ranking | Hosts and route records may overlap | General blocking excludes simultaneous recording; DNS requests continue to be serviced |
| The service has not started, direct backup DNS is enabled. | The menu was a complete success. | Shows partial setup without automatic switching |
| Diagnosis after regional refusal | Green Accessibility and Common Success Code | Model failure is displayed in the client's logs in the "Model" line. From 3.0.0, the route table is deleted: no one wrote to it, and paragraph [5] showed outdated failures. |
| Slowly incoming HTTP response | Diagnosis could be extended with each byte | Total TCP/TLS/HTTP verification period |
| DNS did not find a suitable answer. | The client waited for a time-out | SERVFAIL is coming back. |
| Several DNS queries on macOS | One slow request delayed the rest. | Four working threads, like on Windows |
| User-modified resolver | The reset could have overwritten it. | Reconciliation with the journal and refusal to rewrite |
| Incorrect address in the last solver rule | The previous rules were signed up. | All addresses are checked prior to recording |

## Automatic checks

The main command: `cargo test --locked --bin antigravity-bypass-russia`. It runs isolated tests, doesn't
involve bypassing on the test machine. Old integration scenarios that can change the OS don't run with
`--ignored` to test this problem.

The new regressions check the path “new log string → installed IP → regional exception → alternative
choice”, migration of the state of the old version, table size limitation, ambiguous / unknown addresses,
change of pins and networks, protection of other people’s routes and file changes.

Launchers checks: `python tests/verify_wrappers.py` and `python tests/verify_macos_bundle.py`. They use
temporary files and test executable. Workflow `Regression checks` runs checks on Windows x64, macOS ARM64
and macOS Intel for PR and `main` / `fix/**` branches. The success of these checks is not a generation
test in a Google account.

First run of the branch: [GitHub Actions,
4800238](https://github.com/vezlin1/antigravity-bypass-russia/actions/runs/34853376101) - successfully on
all three platforms. The result for the current commit must be verified in workflow, including rerun after
adding the lock.

## What else is required to confirm Issue #4?

1. Precise version of Antigravity, Rover and macOS; Local Work or Remote SSH.
2. Accurate error with several adjacent rows, time and log path, tokens, query text and account data are
   not needed for this.
3. Save the report with **7.Preserve diagnosis** or the `report [catalogue]` command. It contains event
   times, rankings and assigned addresses, network checks, versions/architectures, and patch status. The
   report shows whether supported language server logs are found. Source logs, full configuration, and
   user paths are not required: the report exports only the permitted technical fields.
4. On Mac: request Gemini before/after routing; then Claude/GPT, restart Antigravity and computer, change
   Wi-Fi, reconfigure and roll back.
5. Before release: validation on real versions of `agy` and language server, including post-signature
   launch. Synthetic Mach-O does not replace it.

## Limitations and remaining risks

- There is no confirmation that the IP provider is indeed blocked by Google.There is no real account/Mac
  of the author to reproduce his error.
- Without the host in the error bar, you can't safely determine the culprit's route, and this failure logs
  in and triggers a re-search, but it doesn't result in the arbitrary exclusion of all models' addresses.
- Supported filenames and error phrases are limited in `log_monitor.rs`. New log formats require
  real-world example and separate regression.
- The error is linked to a host/IP pair, not a specific model or account. Regional account and internal
  Google backend restrictions are not eliminated by a proven DNS replacement.
- An open connection can continue to use the old IP after the DNS/hosts update.The program does not break
  user sessions: it may be necessary to restart the application to verify the result.
- If there are no suitable external proxies, the local code does not create a new output in the supported
  region; you need an accessible provider or other output.
- Changing multiple OS settings is not a single atomic transaction; early search failure and verifiable
  user changes are protected; failure to write mid-use requires diagnosis/retry.
- General locking coordinates the processes of the new version. Update from the old installed service,
  which does not yet know this lock, should be separately checked in the update scenario before release.
- Network DNS relays do not transfer local settings to the Remote SSH host. Switching between native/daily
  endpoint on an already running application is also not guaranteed by one IP replacement.
- System DNS lookup in diagnostics depends on OS timeouts; TCP/TLS/HTTP restriction does not turn it into
  a controlled asynchronous operation.

Release Readiness Criterion: Green platform checks plus a real run on a Mac. Issue should be closed after
confirmation by the author, not after one successful TLS test.

The `2.2.0` version adds local diagnostics to sort out these failures. The setting lock is explicitly
released at the end of the operation: on Unix, closing a file is not enough if running the process in
parallel temporarily saved a copy of the descriptor. Regression holds the copy and checks that the next
operation can immediately get blocked. `verify_release.py` check additionally starts saving the report to
the present executable collected on each platform. Network errors are acceptable for saving the report;
the success of this check confirms the work of the export, not the generation of the model.

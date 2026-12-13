# Antigravity CLI login check on ARM64

Correction for [issue #12](https://github.com/vezlin1/antigravity-bypass-russia/issues/12). Verification
date: 2026-10-01.

## Cause and change

The `agy-arm64-v1` profile changed the `authclient.(*PersonalAuthValidator).Validate` check, but left a
separate check in `backend.(*ServerBackend).handleAuthResult.func1`. The latter forms `Eligibility check failed` when entering the CLI. Both checks are present in the official macOS ARM64 binary CLI 1.2.10 and
1.2.14.

The `agy-arm64-v2` profile requires exactly one original or already changed signature for each validation
in the executable sections. In the login verification, it replaces only `LDRB W2,[X0,#8]` with `MOV W2,#1`. The error and zero pointer checks, the transition addresses and the result object itself remain
the same. IDE profiles, server language are unchanged. A separate patch for processing mixed x64 patches
is described in [Safe rollback after update](update-rollback-safety.md).

Before writing, the alignment of instructions, the matching of the addresses of the two transitions to
successful processing, the separate address of the error processing, and the section boundaries for all
transitions of this signature are checked. The missing, ambiguous, or altered signature results in a
failure without writing the file and without creating a backup. This limits the supported versions of the
machine code; the new release of the CLI cannot be considered compatible only with the version number.

## CLI 1.5.30 and Antigravity 2.40 profile `agy-arm64-v4`

In CLI 1.5.30 and `language_server` from Antigravity App 2.40.0, the compiler redistributed the
verification registers to `PersonalAuthValidator.Validate`: the flag moved from `W3`/`[X0,#8]` to
`W4`/`[X3,#8]`, so the `agy-arm64-v1`/`core-arm64-v1` byte signature stopped finding it (“core 0, login
1”).

If the byte signature is not found in any executable section, the verification is searched for by the
links of the four instructions, not by the register numbers: `LDRB Wt,[Xb,#8]`, `TBZ Wt,#0` (Going beyond
the result recording, but no further than 0x400 bytes) `LDP Xa,Xc,[SP,#imm]`, `STP Xa,Xc,[Xb,#0x60]` The
first two instructions are replaced by `MOV Wt,#1; STRB Wt,[Xb,#8]` You need exactly one match in the
entire file. `agy-arm64-v3` This CLI gets a profile. `agy-arm64-v4` and `language_server` uses
`core-arm64-v2` The old patch. `agy-arm64-v1` These assemblies were not used, so migration from it is not
necessary.

## Update and rollback

An old ARM64 patch is defined as a partial one. If you have a log, the update saves the original backup
and checks the hash of the current file. A lost or mismatched log during the update does not turn a
partially patched file into a new original copy. A damaged backup and extraneous changes result in a
failure to write. After an interrupted replacement, the state is restored using the hash of the previous
file.

Without a log, only `.bak` / `.original` is accepted, from which the previous profile reproduces the
current file by byte. If there is no such copy, you need to reinstall the original CLI. A file signed by a
third-party program without the corresponding log may not pass this comparison; you can not guess its
original state. The rollback restores the exact original bytes.

## Regression

Conventional tests check both signatures, idempotence, old partial patch, absence and duplication of
checks, change of transitions and alignment, migration, interrupted recording, new upstream file and
failure if the backup or journal is corrupted or the file has been edited.

```text
cargo test --locked --all-targets
python tests/verify_cli_profiles.py
```

The second command downloads fixed official macOS binaries, checks for SHA-256, and runs only special
fixture tests.

| CLI | Architecture | What's being tested |
|---|---|---|
| 1.2.10 | ARM64 | Both sites, v1 migration, repeat patch, exact rollback |
| 1.2.14 | ARM64 | Both sites, v1 migration, repeat patch, exact rollback |
| 1.2.14 | x64 | One site, v1 migration, repatch, four modified bytes, and exact rollback |

Fixture tests use temporary copies and do not run Antigravity CLI. On macOS, both architectures also
undergo a normal `codesign` re-signing. The command is added to CI for Windows, macOS ARM64 and macOS
Intel. You can transfer `--fixture-dir` for the local cache being checked and `--target` for Cargo.

Local validation was done on Windows. Sign in with a real account, model responses and `codesign`
execution on macOS were not checked here. Before release, you need a successful macOS CI and login check
on the affected Mac.

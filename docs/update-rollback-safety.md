# Pushback after app update

The rollback removes the crawl from the installed version of Antigravity.Returning to a previous release
of the application requires its full installer: a copy of one old executable file does not restore a
consistent set of resources.

## Versions and original copies

* The re-application and migration of the patch profile retain the original pure backup of this version.
  The old and mixed x64 v1/v2 patch are validated along with all the original portions. The partial copy
  does not become original.
* When the update replaced the file with a clean supported version, the rollback returns `AlreadyStock`.
  The previous log is archived, the backups are saved.
* A new patch of the clean updated version creates its own original copy. A rollback returns that version,
  keeping the app updated.
* An unknown version, a mismatched log, and a corrupted backup result in no replacement, and without an
  exact original copy, you need to reinstall that version.

## Recording and Competitive Update

All journal apply/restore and legacy restores use guarded replacement. A large copy and backup are
prepared before the target file is moved. The current file is then captured, its contents are verified,
and the prepared replacement is published only if the target name is free. The update that appeared under
this name is not overwritten even in a conflict at the time of publication.

On Windows handle, you can prevent competing recording/deletion of a captured file.
`ReplaceIfExists=false`; the publication uses `persist_noclobber` See?
[FILE_RENAME_INFO](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_rename_info).

On macOS, the processes that hold an already captured file are checked through `lsof`. Verification error
and another process that opens the file cancel the record. The contents of the saved file are re-checked
after publication. Unix `flock` is an advisory lock and does not in itself exclude other people's entries
through the old descriptor; see [flock](https://man7.org/linux/man-pages/man2/flock.2.html).

During the replacement, the target name is briefly absent; the operation requires a closed application.
The captured file and the token are stored in the hidden adjacent directory `.name.ag-transaction-*`.
After an interrupt, the recovery uses the stored inode only when the target name is missing and the
verified token is verified. The file that appears is saved. Completed and canceled transactions do not
resurrect the old files after their subsequent deletion by the user.

Net completed transactions are cleared on Windows. On macOS, cleaning also requires unmodified content, no
open handles, and no additional hard links. Ambiguous and conflicting copies are saved for recovery; they
can be the size of the full executable. On other Unix, such copies are saved conservatively. This is not a
guarantee of coordination with an arbitrary program that transmits open descriptors or changes additional
hard links.

CLI recording operations are serialized by the existing single-instance lock: global mutex on Windows and
held `flock` on Unix. Status and diagnostics remain read operations. Recovery of unfinished transactions
is performed separately before finding targets for application and rollback, including a temporarily
missing CLI.

## IDE settings and user access

If `settings.json` has not changed after setting up, the exact rollback of all bytes is saved. When user
edits, only `jetski.cloudCodeUrl` is returned; new preferences, comments, BOM and other keys are saved. If
the endpoint itself is modified by the user, it is saved, including a recoil. The old local endpoint
blocks the shutdown of the desired gateway.

`CLOUD_CODE_URL` for App and CLI is restored in the same way: on Windows, from a copy of the registry
value with its type, on macOS, from the `macos-daily-endpoint.json` journal. On macOS, the rollback
deletes only LaunchAgent `com.antigravity.bypass.daily-endpoint` with the same content and the tagged
block in `~/.zshenv` and `~/.bash_profile`; the profile file created by the utility and left empty is
deleted. The session value is returned only if it is still in it.

New JSONC logs retain verified snapshots of the settings used. For older logs, ownership of the key is
confirmed by replaying the previous change and comparing SHA-256. Ambiguous JSONC and corrupted copies
block the record.

New macOS settings directories get the profile owner and `0700` rights, new parent owner files, and `0600`
prior to publication. New backup and transaction directories also inherit the parent owner. Existing
rights are retained. If the missing settings.json is to be created in another owner's existing directory,
the operation refuses to create an unavailable file.

## Checks

Regressions cover an update to rollback, an update during preparation and publication, deletion of a new
user file, an aborted write, a restart, a mixed x64 patch, multiple version original copies, JSONC custom
edits, and official Go CLI detection.

```text
cargo test --locked --all-targets
python tests/verify_cli_profiles.py
```

The official CLI 1.2.10 ARM64, 1.2.14 ARM64, and 1.2.14 x64 are verified using SHA-256. Temporary copies
check for detection, patch, migration, reuse and exact rollback. MacOS also checks for full-time codesign.
This check is mandatory in release build prior to packaging; job release depends on successful
Windows/macOS ARM64/macOS Intel builds.

Windows is locally available. Build for two macOS architectures is verified without execution; native
macOS rights, open files, and codesign require CI. Login with a real account and model responses with this
set are not verified.

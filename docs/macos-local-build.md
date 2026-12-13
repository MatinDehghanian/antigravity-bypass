# Build and run from source on macOS

The source bundle includes `unlock_and_restore.sh` and a snapshot of the source at the time the bundle was built. It includes the CLI sign-in and post-update rollback fixes. The first run builds the executable on your Mac. Apple Silicon and Intel are supported.

The prebuilt release script bundles native executables for both architectures and runs without Rust or Xcode. Use the instructions below for a source bundle or local build.

## Install the build tools

Open Terminal and install the Xcode command line tools.

```bash
xcode-select --install
```

Wait for the installation to finish. If you already have the tools, proceed to Rust. [Apple installation guide](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools/)

Install Rust with rustup.

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Choose the default installation, then open a new Terminal window or run these commands.

```bash
source "$HOME/.cargo/env"
cargo --version
```

Cargo downloads the dependencies pinned in `Cargo.lock` on the first run, which requires an internet connection. [Rust installation guide](https://doc.rust-lang.org/book/ch01-01-installation.html)

## Run the tool

Copy `unlock_and_restore.sh` to your Mac. If you saved it in Downloads, run these commands.

```bash
cd "$HOME/Downloads"
bash ./unlock_and_restore.sh
```

Run the script as your regular user. It prompts for your administrator password before operations that require elevated privileges. Terminal hides the password as you type.

The first run builds the executable and opens the menu. Later runs reuse a verified executable from `~/Library/Caches/antigravity-bypass-russia/source-builds/`. Finish updating Antigravity and close the IDE, CLI, and language server before changing files.

Select **[1] Enable bypass** or run the following command.

```bash
bash ./unlock_and_restore.sh unlock
```

Use the following command to undo the changes.

```bash
bash ./unlock_and_restore.sh rollback
```

Rollback preserves the installed application version. If the backup is corrupted or the version signature is unknown, the tool preserves the file and reports why rollback stopped.

## Verify the setup

```bash
bash ./unlock_and_restore.sh status
bash ./unlock_and_restore.sh diagnostics
bash ./unlock_and_restore.sh report "$HOME/Desktop"
```

The last command saves the JSON diagnostic report to your Desktop. To confirm model access, sign in through the CLI and send a request from the IDE after enabling the bypass.

If Cargo is missing from your PATH, run `source "$HOME/.cargo/env"` again. If Rust is outdated, run `rustup update stable` and retry. For a build failure, save the Terminal error output. The wrapper only applies the patch after a successful build.

The source bundle and script were checked locally on Windows. The new macOS permission and `codesign` checks still require native verification.

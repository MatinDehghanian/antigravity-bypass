<div align="center">

<img src="assets/icon.png" width="115" height="115" alt="Antigravity Logo" />

# Antigravity Bypass Russia

### ⚡ Google Antigravity and Gemini in Russia without a VPN

**One-click setup for Windows, macOS, and Linux**

[![Platforms](https://img.shields.io/badge/Platforms-Windows_•_macOS_•_Linux-0078D4.svg?style=flat-square&logo=linux&logoColor=white)](README.md)
[![Network](https://img.shields.io/badge/Network-No_VPN_required-2ea44f.svg?style=flat-square&logo=shield&logoColor=white)](README.md)
[![Size](https://img.shields.io/badge/Size-2.7_MB_(Rust)-8A2BE2.svg?style=flat-square&logo=rust&logoColor=white)](https://github.com/vezlin1/antigravity-bypass-russia/releases)
[![License](https://img.shields.io/badge/License-MIT-informational.svg?style=flat-square)](LICENSE)

<p align="center">
  <a href="#overview">Overview</a> •
  <a href="#account-errors">Account errors</a> •
  <a href="#quick-start">Quick start</a> •
  <a href="#menu-options">Menu</a> •
  <a href="#troubleshooting">Troubleshooting</a> •
  <a href="#faq">FAQ</a> •
  <a href="#advanced">Advanced</a>
</p>

</div>

---

<a id="overview"></a>

## 💡 Overview

This tool addresses **“User is ineligible”** and **“Location not supported”** errors in
**Google Antigravity**, **Gemini**, **Antigravity IDE**, and the extensions for
**VS Code, Cursor, and Windsurf**.

It is free and open source. You can enable or undo the changes with a single menu option, and a VPN is optional.

<br/>

<div align="center">
  <img src="assets/preview.png" width="720" alt="Antigravity Bypass Russia interface" />
</div>

---

<a id="account-errors"></a>

## ⚠️ Google account errors

These messages come from Google account checks. Check the relevant account setting or quota before opening an issue.

| Client error | Cause | What to do |
|---|---|---|
| **`#3501`**, `You do not have a valid license`, `SUBSCRIPTION_REQUIRED` | Your Google account lacks an active license or access to the product. | Check your subscription and account permissions, or sign in with another Google account. |
| **`Verification Required`**, `Verify your account`, or `not eligible for Gemini Code Assist` | Google requires account verification or has restricted access for this account. | Verify your Google account or use a different account. |
| **`Quota exceeded`**, `Rate limit exceeded` | You have reached the request limit for the selected model. | Wait for the quota to reset or select another model. |

> [!NOTE]
> Use [**gemini.google.com**](https://gemini.google.com) in your browser. The standalone Gemini Desktop app (`Gemini.exe`) is outside the scope of this tool. If the site fails to load, try turning off Secure DNS (DoH) in your browser settings.

---

<a id="quick-start"></a>

## 🚀 Quick start

### 🪟 Windows 10 / 11

1. Download [**`antigravity-bypass-windows.exe`**](https://github.com/vezlin1/antigravity-bypass-russia/releases/latest).
2. Double-click the executable and approve the administrator prompt.
3. Press **`1`** (**Enable bypass**), then **Enter**.
4. When setup finishes, Antigravity opens. Sign in to your Google account.

The tool finds Antigravity automatically. For a custom installation folder, select **[4] Antigravity paths** and enter its location.

> [!TIP]
> If SmartScreen shows “Windows protected your PC,” select **More info** and then **Run anyway**. The source code is available in this repository for review.

### 🍏 macOS (Apple Silicon and Intel)

1. Open **Terminal** and run the following command.

   ```bash
   curl -fsSL https://github.com/vezlin1/antigravity-bypass-russia/releases/latest/download/antigravity-bypass-macos.sh -o antigravity-bypass-macos.sh && chmod +x antigravity-bypass-macos.sh && ./antigravity-bypass-macos.sh
   ```

2. Press **`1`** (**Enable bypass**), then **Enter**. Enter your administrator password if prompted.
3. Restart Antigravity if it was open.

<details>
<summary>Download the script manually</summary>

Download [**`antigravity-bypass-macos.sh`**](https://github.com/vezlin1/antigravity-bypass-russia/releases/latest) and run it in Terminal.

```bash
chmod +x antigravity-bypass-macos.sh && ./antigravity-bypass-macos.sh
```

</details>

### 🐧 Linux

The prebuilt releases support Ubuntu 22.04+, Debian 12+, and comparable distributions on x86_64 and ARM64.

1. Run the following command in a terminal.

   ```bash
   curl -fsSL https://raw.githubusercontent.com/vezlin1/antigravity-bypass-russia/main/scripts/install.sh | bash
   ```

2. Start the tool with `ag-bypass`.
3. Press **`1`** (**Enable bypass**), then **Enter**.

<details>
<summary>.deb package or standalone executable</summary>

**.deb package (Ubuntu, Debian, Linux Mint)**

Download [**`antigravity-bypass-linux-x64.deb`**](https://github.com/vezlin1/antigravity-bypass-russia/releases/latest) and install it.

```bash
sudo dpkg -i antigravity-bypass-linux-x64.deb
```

**Standalone executable**

```bash
# x86_64 PCs
curl -fsSL https://github.com/vezlin1/antigravity-bypass-russia/releases/latest/download/antigravity-bypass-linux-x64 -o antigravity-bypass-russia && chmod +x antigravity-bypass-russia && ./antigravity-bypass-russia

# ARM64 (Raspberry Pi, Asahi Linux, ARM servers)
curl -fsSL https://github.com/vezlin1/antigravity-bypass-russia/releases/latest/download/antigravity-bypass-linux-arm64 -o antigravity-bypass-russia && chmod +x antigravity-bypass-russia && ./antigravity-bypass-russia
```

</details>

<details>
<summary>Linux system requirements</summary>

Prebuilt releases require glibc 2.35+, OpenSSL 3, `iproute2`, `procps`, `psmisc`,
`lsof`, and either `sudo` or PolicyKit. Close Antigravity before changing its files.

See [Linux details](docs/details.md#linux) for how the tool handles systemd-resolved and `/etc/resolv.conf`.

</details>

---

<a id="menu-options"></a>

## 📋 Menu options

| Option | What it does |
|:---:|---|
| **1** | **Enable bypass.** Configures the client and the connection. Start here. |
| **2** | Configures Antigravity files, for example after an Antigravity update. |
| **3** | Configures the connection, for example after changing networks or providers. |
| **4** | Sets the Antigravity installation path if automatic detection fails. |
| **5** | Checks connectivity to Google services. |
| **6** | **Disable bypass.** Restores the original files and network settings. |
| **7** | Saves a diagnostic report to attach to an issue. |
| **0** | Exits the tool. |

---

<a id="troubleshooting"></a>

## 🆘 Troubleshooting

1. Install the [latest release](https://github.com/vezlin1/antigravity-bypass-russia/releases/latest) and check the [Google account errors](#account-errors) section for `#3501`, `Verification Required`, or quota errors.
2. Select **[5] Check connection**. It checks Antigravity, Gemini, and AI Studio connectivity, the local DNS relay, the VPN, and the model error log.
3. Close Antigravity and select **[1] Enable bypass** again.
4. If the problem persists, select **[7] Save diagnostics**, then attach the report when you [open an issue](https://github.com/vezlin1/antigravity-bypass-russia/issues/new/choose). The report excludes passwords, tokens, and chat messages.

Error messages describe what happened and what you can do. For technical causes, see the [detailed documentation](docs/details.md).

---

<a id="faq"></a>

## ❓ FAQ

<details>
<summary><b>Do I need a VPN?</b></summary>
<p>
The tool works over home and mobile networks without a VPN. Availability depends on your provider and Google account permissions.
</p>
</details>

<details>
<summary><b>What does the tool do with my account and system data?</b></summary>
<p>
The project is open source and available for independent review. The tool leaves tokens and TLS certificates in place and keeps personal data local.
</p>
</details>

<details>
<summary><b>Will this slow down my connection or online games?</b></summary>
<p>
The tool only changes routing for Google AI services. Antigravity performance depends on service load and the selected model.
</p>
</details>

<details>
<summary><b>What if Antigravity shows a region error after an update?</b></summary>
<p>
Run the tool and select <b>[1] Enable bypass</b> again.
</p>
</details>

<details>
<summary><b>What if sign-in keeps loading?</b></summary>
<p>
Close Antigravity and select <b>[1] Enable bypass</b> again to clear the stale session cache. If sign-in still hangs, select <b>[5] Check connection</b>.
</p>
</details>

<details>
<summary><b>Can I use Gemini and AI Studio with a VPN enabled?</b></summary>
<p>
Their web traffic uses the VPN while it is active. On Windows, the tool automatically routes their traffic again when you disconnect the VPN. The VPN does not affect Antigravity itself.
</p>
</details>

<details>
<summary><b>How do I undo the changes?</b></summary>
<p>
Select <b>[6] Disable bypass</b> to restore the original Antigravity files and previous network settings. Rollback preserves your manual settings. See <a href="docs/details.md#what-rollback-restores">what rollback restores</a>.
</p>
</details>

---

<a id="advanced"></a>

## 🛠️ Advanced

<details>
<summary><b>How it works</b></summary>

Only DNS requests for Google AI services use the local DNS relay. A local patch disables Antigravity’s country check. Both changes run on your computer.

See [technical details](docs/details.md) for supported clients, VPN behavior, the daily fallback server, routing errors, rollback, and Linux behavior. See [network providers](docs/network-providers.md) for DNS providers and `network.json`.

</details>

<details>
<summary><b>Windows PowerShell setup without a prebuilt executable</b></summary>

1. Download and extract the [project archive](https://github.com/vezlin1/antigravity-bypass-russia/archive/refs/heads/main.zip).
2. Open **PowerShell as administrator**, switch to the project folder, and run these commands.

   ```powershell
   Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass
   .\scripts\unlock_and_restore.ps1
   ```

3. Select **`1`** in the menu.

</details>

<details>
<summary><b>Run from source on macOS and Linux</b></summary>

Install **Rust** and `cargo`. On Linux, install the dependencies for your distribution.

```bash
# Ubuntu / Debian
sudo apt install build-essential pkg-config libssl-dev lsof iproute2 procps psmisc

# Fedora
sudo dnf install gcc pkgconf-pkg-config openssl-devel lsof iproute procps-ng psmisc

# Arch Linux
sudo pacman -S base-devel openssl lsof iproute2 procps-ng psmisc
```

Clone the repository and run the wrapper.

```bash
git clone https://github.com/vezlin1/antigravity-bypass-russia.git
cd antigravity-bypass-russia
chmod +x scripts/unlock_and_restore.sh
./scripts/unlock_and_restore.sh
```

Run the wrapper as your regular user. It builds the tool and prompts for administrator privileges when needed.

On Arch Linux and Manjaro, you can install the package with `makepkg -si` using the [PKGBUILD](packages/arch/PKGBUILD).

</details>

<details>
<summary><b>Build from source</b></summary>

```bash
git clone https://github.com/vezlin1/antigravity-bypass-russia.git
cd antigravity-bypass-russia
cargo build --release
```

The executable is in `target/release/`.

</details>

<details>
<summary><b>Command-line usage</b></summary>

Run `antigravity-bypass-russia --help` for the full list of commands. Use `unlock` to enable the bypass, `rollback` to disable it, `status` to view its state, `diagnostics` to check connectivity, and `report` to save a diagnostic file.

</details>

---

## 🙏 Acknowledgments

This project draws on the work and ideas of [confeden/Antigravity](https://github.com/confeden/Antigravity).

---

## ⚖️ License and disclaimer

- This project is distributed under the [MIT License](LICENSE).
- All trademarks, names, and logos, including Google, Antigravity, Gemini, VS Code, Cursor, and Windsurf, belong to their respective owners.
- The project is for research and education in developer tool interoperability.

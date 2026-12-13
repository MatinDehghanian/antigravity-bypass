//! Deterministic Auto-Doctor diagnostic engine and opt-in safe repair actions.
//!
//! Pipeline: `collect -> analyze(&serde_json::Value) -> DoctorReport -> render / repair / save`.
//!
//! Safety guarantees:
//! - `analyze()` operates purely on `diagnostics::collect()` JSON (`serde_json::Value`), so
//!   live runs and offline JSON fixtures run through the exact same code path.
//! - Every mutating `FixAction` is strictly opt-in, shows the exact resource/file/setting
//!   being modified, and writes a durable backup or uses existing rollback journals BEFORE
//!   making any change.
//! - Foreign processes on port 53 (`GuideForeignPort53`) are NEVER killed automatically —
//!   Auto-Doctor only inspects and prints exact guided stop commands for the user.

use crate::{
    core::install_paths,
    diagnostics,
    net::{self, config, provider, resolvers},
    system,
    ui::style::{self, mark, paint, Tone},
    update_check,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    net::IpAddr,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    BypassBroken,
    UserEnvironment,
    UpstreamClient,
    GoogleAccount,
}

impl Zone {
    pub fn label_ru(self) -> &'static str {
        match self {
            Self::BypassBroken => "Failure to bypass (repair required)",
            Self::UserEnvironment => "User environment/system",
            Self::UpstreamClient => "New or damaged version of Antigravity",
            Self::GoogleAccount => "Restriction of Google account (not a crawl bug)",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::BypassBroken => "bypass_broken",
            Self::UserEnvironment => "user_environment",
            Self::UpstreamClient => "upstream_client",
            Self::GoogleAccount => "google_account",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Critical,
    Warning,
    Info,
}

impl Severity {
    pub fn tone(self) -> Tone {
        match self {
            Self::Critical => Tone::Error,
            Self::Warning => Tone::Warn,
            Self::Info => Tone::Accent,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Critical => "Critical.",
            Self::Warning => "Attention",
            Self::Info => "INFO",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FixAction {
    /// #88: Remove self-binary entries (`antigravity-bypass*`, `ag_dns*`) from `manual-installations.json`.
    PruneSelfBinary,
    /// #105: Repair `root`-owned or unwritable user config/log directory (`AntigravityBypass/network`).
    RepairLogDirPermissions,
    /// #76 / #91 / #70: Refresh service binary, registration (Task XML / plist / systemd), and DNS/NRPT.
    RefreshServiceRegistration,
    /// #99: Remove managed `hosts` block containing direct Google IPv4 addresses (after full backup).
    CleanGoogleIpsFromHosts,
    /// #70 / #91: Clean dead local loopback proxies (WinINET / env registry / IDE `settings.json`) with backup.
    CleanDeadLocalProxies,
    /// #81: Back up and temporarily disable dead local foreign NRPT rules (auto-restored on `[6]` rollback).
    DisableDeadForeignNrpt {
        count: usize,
        dead_servers: Vec<String>,
    },
    /// #7: Rotate active pinned relays to the next healthy candidate in `proxy_rank.conf`.
    RotateActiveRelay,
    /// #92 / #98: Guided instruction ONLY — NEVER kills foreign processes automatically.
    GuideForeignPort53 {
        owners: Vec<String>,
        foreign_127_65_71_1: bool,
    },
}

impl FixAction {
    /// Returns `true` for actions that perform a safe, backup-backed local mutation.
    /// `GuideForeignPort53` is strictly read-only guidance and always returns `false`.
    pub fn is_mutating(&self) -> bool {
        !matches!(self, Self::GuideForeignPort53 { .. })
    }

    pub fn requires_admin(&self) -> bool {
        #[cfg(unix)]
        if matches!(self, Self::RepairLogDirPermissions) {
            return true;
        }
        matches!(
            self,
            Self::RefreshServiceRegistration
                | Self::CleanGoogleIpsFromHosts
                | Self::DisableDeadForeignNrpt { .. }
                | Self::RotateActiveRelay
        )
    }

    /// Explicit Russian preview of the exact file/resource/setting that will be touched.
    pub fn preview_ru(&self) -> String {
        let admin_note = if self.requires_admin() && !system::privilege::is_admin() {
            " [/sudoAdministrator Rights Needed]"
        } else {
            ""
        };
        match self {
            Self::PruneSelfBinary => {
                let path = config::directory().join("manual-installations.json");
                format!(
                    "Clear erroneous links to the utility itself in {} (a backup is created before the change)",
                    system::env::display_path(&path)
                )
            }
            Self::RepairLogDirPermissions => {
                let dir = config::directory();
                format!(
                    "Restore the owner and permissions of the log directory {}{admin_note}",
                    system::env::display_path(&dir)
                )
            }
            Self::RefreshServiceRegistration => {
                let exe = system::service::installed_exe();
                format!(
                    "Update the background service binary and registration ({}) and recreate the/NRPT DNS rules (with service backup){admin_note}",
                    system::env::display_path(&exe)
                )
            }
            Self::CleanGoogleIpsFromHosts => {
                let path = net::hosts::hosts_path();
                format!(
                    "Delete the ANTIGRAVITY-BYPASS-RUSSIA block with Google's direct IP from {} (with full hosts backup){admin_note}",
                    system::env::display_path(&path)
                )
            }
            Self::CleanDeadLocalProxies => {
                "Disable or remove unresponsive local proxies (WinINET / variables / settings.json) with dead-proxy-backup-*.json backup".into()
            }
            Self::DisableDeadForeignNrpt {
                count,
                dead_servers,
            } => {
                let servers = if dead_servers.is_empty() {
                    "DNS-responsive".to_owned()
                } else {
                    dead_servers.join(", ")
                };
                format!(
                    "Temporarily disable non-working third-party NRPT rules ({count} pcs., DNS: {servers}) while maintaining a full backup in foreign-nrpt-backup.json (automatically recover upon [6]rollback){admin_note}"
                )
            }
            Self::RotateActiveRelay => {
                format!(
                    "Switch Antigravity’s active fixed relays to the following working candidates from proxy_rank.conf and update hosts{admin_note}"
                )
            }
            Self::GuideForeignPort53 {
                owners,
                foreign_127_65_71_1,
            } => {
                let who = if owners.is_empty() {
                    if *foreign_127_65_71_1 {
                        "third-party bypass (answer 127.65.71.0/24)".to_owned()
                    } else {
                        "third-party DNS process".to_owned()
                    }
                } else {
                    owners.join(", ")
                };
                format!(
                    "Instruction only (the process does not end automatically): show the path and stop command for {who}"
                )
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub zone: Zone,
    pub severity: Severity,
    pub title_ru: String,
    pub explanation_ru: String,
    pub action_hint_ru: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<FixAction>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub bypass_version: String,
    pub os: String,
    pub architecture: String,
    pub healthy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_zone: Option<Zone>,
    pub model_state: String,
    pub findings: Vec<Finding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
    pub update_available: bool,
}

impl DoctorReport {
    /// Crisp 4-line copy-paste summary header ready for GitHub Issue Form.
    /// Contains zero paths, usernames, tokens, or raw logs.
    pub fn issue_summary_header(&self) -> [String; 4] {
        let update_suffix = match (&self.latest_version, self.update_available) {
            (Some(latest), true) => format!(" [available v{latest}]"),
            _ => String::new(),
        };
        let line1 = format!(
            "Utility version: v{} ({}/{}){update_suffix}",
            self.bypass_version, self.os, self.architecture
        );
        let line2 = format!(
            "Zone of diagnosis: {}",
            self.primary_zone.map_or_else(
                || "OK (no problems detected)".to_owned(),
                |zone| format!("{} [{}]", zone.label_ru(), zone.code())
            )
        );
        let codes = if self.findings.is_empty() {
            "none".to_owned()
        } else {
            self.findings
                .iter()
                .map(|f| f.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let line3 = format!("Codes Doctor: {codes}");
        let line4 = format!("Model (log): {}", self.model_state);
        [line1, line2, line3, line4]
    }

    pub fn mutating_fixes(&self) -> Vec<FixAction> {
        let mut out = Vec::new();
        for finding in &self.findings {
            if let Some(fix) = &finding.fix {
                if fix.is_mutating() && !out.contains(fix) {
                    out.push(fix.clone());
                }
            }
        }
        out
    }

    pub fn guided_fixes(&self) -> Vec<FixAction> {
        let mut out = Vec::new();
        for finding in &self.findings {
            if let Some(fix) = &finding.fix {
                if !fix.is_mutating() && !out.contains(fix) {
                    out.push(fix.clone());
                }
            }
        }
        out
    }

    pub fn has_mutating_fixes(&self) -> bool {
        self.findings
            .iter()
            .any(|f| f.fix.as_ref().is_some_and(FixAction::is_mutating))
    }

    pub fn is_account_only(&self) -> bool {
        !self.findings.is_empty() && self.findings.iter().all(|f| f.zone == Zone::GoogleAccount)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixOutcome {
    pub action: FixAction,
    pub applied: bool,
    pub summary_ru: String,
    pub details: Vec<String>,
    pub backup_path: Option<PathBuf>,
}

/// Runs `diagnostics::collect()` and deterministically analyzes the resulting JSON snapshot.
pub fn collect_and_analyze() -> (Value, DoctorReport) {
    let raw = diagnostics::collect();
    let report = analyze(&raw);
    (raw, report)
}

/// Saves a collected diagnostic JSON report using `diagnostics::save_with_report`.
pub fn save_report(directory: Option<&Path>, raw: &Value) -> Result<PathBuf, String> {
    diagnostics::save_with_report(directory, raw)
}

fn is_self_binary_file_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.starts_with("antigravity-bypass")
        || matches!(
            lower.as_str(),
            "ag-bypass" | "ag-bypass.exe" | "ag_dns" | "ag_dns.exe"
        )
}

fn is_known_ru_relay(ip: &str) -> bool {
    ip.parse::<IpAddr>()
        .is_ok_and(provider::is_known_ru_relay_ip)
}

fn extract_conn_ips(conn: &Value) -> Vec<IpAddr> {
    let mut ips = Vec::new();
    if let Some(connected) = conn["connected"].as_str() {
        if let Ok(sock) = connected.parse::<std::net::SocketAddr>() {
            ips.push(sock.ip());
        } else if let Ok(ip) = connected.parse::<IpAddr>() {
            ips.push(ip);
        }
    }
    if let Some(resolved) = conn["resolved"].as_array() {
        for item in resolved {
            if let Some(ip) = item.as_str().and_then(|s| s.parse::<IpAddr>().ok()) {
                if !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
        }
    }
    ips
}

fn extract_effective_dns_rules(system_network: &Value) -> Vec<&Value> {
    if let Some(arr) = system_network["effective_dns"].as_array() {
        return arr.iter().collect();
    }
    if let Some(arr) = system_network["dns"]["effective_dns"].as_array() {
        return arr.iter().collect();
    }
    Vec::new()
}

fn is_our_relay_dns_ip(ip: IpAddr, os: &str) -> bool {
    let IpAddr::V4(v4) = ip else {
        return false;
    };
    let text = v4.to_string();
    if !net::relay::is_relay_listen_ip(&text) {
        return false;
    }
    // `127.0.0.1` is only our listen address on macOS; on Windows/Linux our
    // relay uses `127.0.0.53..=127.0.0.59`, so `127.0.0.1` in NRPT belongs to
    // a foreign local DNS/proxy (#138).
    os.eq_ignore_ascii_case("macos") || v4 != std::net::Ipv4Addr::LOCALHOST
}

fn is_google_namespace(ns: &str) -> bool {
    let trimmed = ns.trim().trim_start_matches('.').to_ascii_lowercase();
    trimmed == "googleapis.com"
        || trimmed.ends_with(".googleapis.com")
        || trimmed == "google.com"
        || trimmed.ends_with(".google.com")
        || trimmed.contains("cloudcode")
        || trimmed.contains("gemini")
        || trimmed.contains("aistudio")
}

fn push_unique(findings: &mut Vec<Finding>, finding: Finding) {
    if !findings.iter().any(|existing| existing.id == finding.id) {
        findings.push(finding);
    }
}

/// Deterministic analysis engine operating purely on a `diagnostics::collect()` JSON document.
pub fn analyze(report: &Value) -> DoctorReport {
    let bypass_version = report["bypass_version"]
        .as_str()
        .unwrap_or(env!("CARGO_PKG_VERSION"))
        .to_owned();
    let os = report["os"]
        .as_str()
        .unwrap_or(std::env::consts::OS)
        .to_owned();
    let architecture = report["architecture"]
        .as_str()
        .unwrap_or(std::env::consts::ARCH)
        .to_owned();

    let checks = &report["checks"];
    let service = &checks["service"];
    let model_obs = &checks["model_observation"];
    let proxy_env = &checks["proxy_environment"];
    let installations = &checks["installations"];
    let dns_caps = &checks["dns_capabilities"];
    let system_network = &checks["system_network"];
    let last_attempt = &report["last_attempt"];

    let model_state = model_obs["state"].as_str().unwrap_or("unknown").to_owned();
    let last_failure_state = model_obs["last_failure"]["state"].as_str();

    let owned_hosts: Vec<(String, String)> = report["hosts"]["owned_entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let host = entry["host"].as_str()?.to_owned();
            let ip = entry["ip"].as_str()?.to_owned();
            Some((host, ip))
        })
        .collect();

    let service_status = service["status"].as_str().unwrap_or("unknown");
    let effective_dns_rules = extract_effective_dns_rules(system_network);
    let has_our_effective_dns = effective_dns_rules.iter().any(|rule| {
        rule["servers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|s| s.parse::<IpAddr>().ok())
            .any(|ip| is_our_relay_dns_ip(ip, &os))
    });
    let bypass_active = !owned_hosts.is_empty()
        || has_our_effective_dns
        || !matches!(service_status, "not_installed" | "unknown");

    let mut findings: Vec<Finding> = Vec::new();

    // 1. #88 — Self-binary saved in manual installation paths
    let mut self_binary_names: BTreeSet<String> = BTreeSet::new();
    if checks["manual_paths"]["self_binary_saved"].as_bool() == Some(true) {
        self_binary_names.insert("antigravity-bypass".into());
    }
    if let Some(list) = installations["installations"].as_array() {
        for inst in list {
            if let Some(targets) = inst["targets"].as_array() {
                for target in targets {
                    if let Some(name) = target["file_name"].as_str() {
                        if is_self_binary_file_name(name) {
                            self_binary_names.insert(name.to_owned());
                        }
                    }
                }
            }
        }
    }
    if !self_binary_names.is_empty() {
        let names = self_binary_names
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        push_unique(&mut findings, Finding {
            id: "self_binary_in_manual_paths".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Critical,
            title_ru: format!("In [4] , the utility file itself ({names}) is specified."),
            explanation_ru: "A manual Antigravity installation path points to the tool itself. This can cause the tool to try closing or patching its own executable.".into(),
            action_hint_ru: "Remove the erroneous path from manual-installations.json (auto-fix available) and, if necessary, specify the Antigravity installation folder in [4].".into(),
            fix: Some(FixAction::PruneSelfBinary),
        });
    }

    // 2. #105 — Config/log directory owned by root or unwritable
    let dir_perm_status = checks["config_dir_permissions"]["status"]
        .as_str()
        .unwrap_or("ok");
    let unix_perm_denied = (os == "macos" || os == "linux")
        && last_attempt["status"].as_str() == Some("permission_denied");
    if dir_perm_status == "root_owned" || dir_perm_status == "unwritable" || unix_perm_denied {
        push_unique(&mut findings, Finding {
            id: "config_dir_root_owned".into(),
            zone: Zone::BypassBroken,
            severity: Severity::Warning,
            title_ru: "The settings or log directory is inaccessible or owned by root".into(),
            explanation_ru: "The AntigravityBypass/network directory became unavailable to the average user (usually after running via sudo).".into(),
            action_hint_ru: "Run the safe recovery of the directory owner via Auto-Doctor (--fix) or [1].".into(),
            fix: Some(FixAction::RepairLogDirPermissions),
        });
    }

    // 3. #99 — Direct Google IP pinned inside our managed hosts block
    let google_hosts: Vec<String> = owned_hosts
        .iter()
        .filter_map(|(host, ip)| {
            let parsed = ip.parse::<IpAddr>().ok()?;
            resolvers::looks_google(&parsed).then(|| format!("{host} -> {ip}"))
        })
        .collect();
    if !google_hosts.is_empty() {
        push_unique(&mut findings, Finding {
            id: "hosts_direct_google_ip".into(),
            zone: Zone::BypassBroken,
            severity: Severity::Critical,
            title_ru: format!(
                "The hosts file contains direct Google IP ({})",
                google_hosts.join(", ")
            ),
            explanation_ru: "Hosts entries redirect Antigravity directly to Google’s servers, bypassing the proxy – Google rejects requests by region.".into(),
            action_hint_ru: "Clean the hosts block through Auto-Doctor (with backup) and re-execute the [1] option in the current version of the utility.".into(),
            fix: Some(FixAction::CleanGoogleIpsFromHosts),
        });
    }

    // 4. #92 / #98 / #138 — Port 53 conflict with foreign DNS / foreign ag_dns.exe (127.65.71.0/24)
    let foreign_dns_flag = service["foreign_dns_on_port_53"].as_bool() == Some(true);
    let foreign_127_65_71_1 = service["foreign_127_65_71_1_detected"].as_bool() == Some(true)
        || checks["relay_dns_port"]["answers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|s| s.parse::<IpAddr>().ok())
            .any(net::is_foreign_ag_dns_ip);
    let foreign_ag_dns = service["foreign_ag_dns_detected"].as_bool() == Some(true);
    let last_attempt_port53 =
        last_attempt["first_error"]["reason"].as_str() == Some("port_53_busy");
    if service_status == "port_53_conflict"
        || foreign_dns_flag
        || foreign_127_65_71_1
        || foreign_ag_dns
        || last_attempt_port53
    {
        let owners: Vec<String> = service["port_53_owners"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(ToOwned::to_owned)
            .collect();
        let owner_text = if owners.is_empty() {
            if foreign_127_65_71_1 {
                "third-party bypass (answer 127.65.71.0/24)".to_owned()
            } else {
                "unknown".to_owned()
            }
        } else {
            owners.join(", ")
        };
        let extra = if foreign_127_65_71_1 || foreign_ag_dns {
            " An alien instance of ag_dns.exe / other bypass (127.65.71.0/24) has been detected."
        } else {
            ""
        };
        push_unique(&mut findings, Finding {
            id: "port_53_conflict".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Critical,
            title_ru: format!("UDP port 53 conflict: port occupied ({owner_text})"),
            explanation_ru: format!(
                "The local DNS relay cannot service requests because UDP port 53 is occupied by a third-party program.{extra}"
            ),
            action_hint_ru: "Stop a conflicting process or service manually (Auto-Doctor will show the full path and exact command without completing someone else’s processes without your involvement), then execute [1].".into(),
            fix: Some(FixAction::GuideForeignPort53 {
                owners,
                foreign_127_65_71_1,
            }),
        });
    }

    // 5. #76 — Running service binary mismatch
    let installed_matches = service["installed_matches_current"].as_bool();
    if service_status == "running_binary_mismatch"
        || (installed_matches == Some(false) && service["registered"].as_bool() == Some(true))
    {
        push_unique(&mut findings, Finding {
            id: "service_binary_mismatch".into(),
            zone: Zone::BypassBroken,
            severity: Severity::Critical,
            title_ru: "Background DNS-service works from an outdated version of the utility".into(),
            explanation_ru: "Installed binary ag_dns or its service registration does not match the current version of the utility — the old DNS rules may not work.".into(),
            action_hint_ru: "Update the binary, service registration, and DNS rules via Auto-Doctor (--fix) or [1].".into(),
            fix: Some(FixAction::RefreshServiceRegistration),
        });
    }

    // 6. #70 / #76 / #91 — Service degraded, stopped while configured, or WFP-blocked on port 53
    let service_unhealthy_status = matches!(
        service_status,
        "degraded_ports"
            | "registered_not_running"
            | "running_not_responding"
            | "unregistered_responding"
    );
    let hosts_without_service = service_status == "not_installed" && !owned_hosts.is_empty();
    let health_ok = service["health_port_responding"].as_bool() == Some(true);
    let dns_ok = service["dns_port_responding"].as_bool() == Some(true);
    let wfp_blocked = health_ok
        && !dns_ok
        && !foreign_dns_flag
        && !foreign_127_65_71_1
        && service_status != "running_binary_mismatch";
    if (service_unhealthy_status || hosts_without_service || wfp_blocked)
        && service_status != "port_53_conflict"
    {
        let (title, explanation) = if wfp_blocked {
            (
                "Background service is running, but UDP port 53 is not responding (/WFPfirewall may be blocked)".to_owned(),
                "The service readiness port 15353 responds, but the local DNS port 53 is blocked by a firewall, antivirus, or VPN (WFP).".to_owned(),
            )
        } else {
            (
                format!("Background DNS service is faulty (status: {service_status})"),
                "Local DNS relays are not running or responding to work ports when configured bypass.".to_owned(),
            )
        };
        push_unique(&mut findings, Finding {
            id: "service_not_healthy".into(),
            zone: Zone::BypassBroken,
            severity: Severity::Critical,
            title_ru: title,
            explanation_ru: explanation,
            action_hint_ru: "Reinstall or restart the service with Auto-Doctor (--fix) or option [1]. If the firewall or VPN blocks port 53, add an exception for ag_dns.".into(),
            fix: Some(FixAction::RefreshServiceRegistration),
        });
    }

    // 7. #70 / #91 — Dead local loopback proxy (127.0.0.1:53129 / 127.0.0.1:8585 / WinINET / IDE settings.json)
    let mut dead_proxy_ports: BTreeSet<String> = BTreeSet::new();
    if let Some(arr) = proxy_env["dead_local_proxies"].as_array() {
        for item in arr {
            let key = item["key"].as_str().unwrap_or("proxy");
            if let Some(port) = item["loopback_port"].as_u64() {
                dead_proxy_ports.insert(format!("{key} (127.0.0.1:{port})"));
            }
        }
    }
    if let Some(arr) = proxy_env["env_proxies"].as_array() {
        for item in arr {
            if item["loopback"].as_bool() == Some(true)
                && item["tcp_reachable"].as_bool() == Some(false)
            {
                let var = item["var"].as_str().unwrap_or("PROXY");
                if let Some(port) = item["loopback_port"].as_u64() {
                    dead_proxy_ports.insert(format!("{var} (127.0.0.1:{port})"));
                }
            }
        }
    }
    if let Some(arr) = proxy_env["system_proxy"]["targets"].as_array() {
        for item in arr {
            if item["loopback"].as_bool() == Some(true)
                && item["tcp_reachable"].as_bool() == Some(false)
            {
                if let Some(port) = item["loopback_port"].as_u64() {
                    dead_proxy_ports.insert(format!("System proxy (127.0.0.1:{port})"));
                }
            }
        }
    }
    if proxy_env["cloud_code_url"]["kind"].as_str() == Some("loopback")
        && proxy_env["cloud_code_url"]["tcp_reachable"].as_bool() == Some(false)
    {
        if let Some(port) = proxy_env["cloud_code_url"]["loopback_port"].as_u64() {
            dead_proxy_ports.insert(format!("CLOUD_CODE_URL (127.0.0.1:{port})"));
        }
    }
    let dead_proxy_detected = proxy_env["dead_local_proxy_detected"].as_bool() == Some(true)
        || !dead_proxy_ports.is_empty()
        || model_state == "dead_local_proxy"
        || last_failure_state == Some("dead_local_proxy");
    if dead_proxy_detected {
        let detail = if dead_proxy_ports.is_empty() {
            "local address 127.0.0.1".to_owned()
        } else {
            dead_proxy_ports
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        push_unique(&mut findings, Finding {
            id: "dead_local_proxy".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Critical,
            title_ru: format!("Detected local proxy: {detail}"),
            explanation_ru: "A residual proxy from a VPN or other patcher (e.g. 127.0.0.1:53129 or 127.0.0.1:858585) rejects Antigravity connections.".into(),
            action_hint_ru: "Clear the broken proxy settings via Auto-Doctor (--fix, with backup saved) and restart Antigravity.".into(),
            fix: Some(FixAction::CleanDeadLocalProxies),
        });
    }

    // 8. #81 — Foreign NRPT / split-DNS rules overriding Google domains with external DNS
    let dead_nrpt_count = checks["dead_foreign_nrpt"]["count"].as_u64().unwrap_or(0) as usize;
    let mut dead_nrpt_servers: BTreeSet<String> = BTreeSet::new();
    if let Some(arr) = checks["dead_foreign_nrpt"]["rules"].as_array() {
        for rule in arr {
            if let Some(servers) = rule["dead_servers"].as_array() {
                for server in servers {
                    if let Some(ip) = server.as_str() {
                        dead_nrpt_servers.insert(ip.to_owned());
                    }
                }
            }
        }
    }
    let dead_nrpt_fix = (dead_nrpt_count > 0).then(|| FixAction::DisableDeadForeignNrpt {
        count: dead_nrpt_count,
        dead_servers: dead_nrpt_servers.iter().take(4).cloned().collect(),
    });

    let mut foreign_dns_servers: BTreeSet<String> = BTreeSet::new();
    for rule in &effective_dns_rules {
        let Some(ns) = rule["namespace"].as_str() else {
            continue;
        };
        if ns == "." || !is_google_namespace(ns) {
            continue;
        }
        let servers: Vec<IpAddr> = rule["servers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|s| s.parse::<IpAddr>().ok())
            .collect();
        if servers.is_empty() {
            continue;
        }
        let has_our_relay = servers.iter().any(|ip| is_our_relay_dns_ip(*ip, &os));
        let has_foreign_loopback = servers
            .iter()
            .any(|ip| ip.is_loopback() && !is_our_relay_dns_ip(*ip, &os));
        let has_external_v6 = servers
            .iter()
            .any(|ip| matches!(ip, IpAddr::V6(v6) if !v6.is_loopback()));
        if !has_our_relay || has_foreign_loopback || has_external_v6 {
            for ip in servers.iter().filter(|ip| !is_our_relay_dns_ip(**ip, &os)) {
                foreign_dns_servers.insert(ip.to_string());
            }
        }
    }
    if !foreign_dns_servers.is_empty() || dead_nrpt_count > 0 {
        let mut combined_servers = foreign_dns_servers;
        combined_servers.extend(dead_nrpt_servers);
        let list = if combined_servers.is_empty() {
            "unresponsive DNS servers".to_owned()
        } else {
            combined_servers
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let hint = if dead_nrpt_fix.is_some() {
            "Disable non-working third-party NRPT rules via Auto-Doctor (--fix, save backup for [6]automatic rollback) and repeat [1]."
        } else {
            "Check and remove the outdated NRPT/Third-Party SmartDNS (PowerShell: Get-DnsClientNrptRule) rules, then repeat the [1]clause."
        };
        push_unique(&mut findings, Finding {
            id: "foreign_nrpt_or_dns_override".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Critical,
            title_ru: format!("Google domains are blocked by third-party DNS rules/NRPT ({list})"),
            explanation_ru: "Third-party NRPT/split-DNS rules for Google domains are active in the system, redirecting queries past our local relay.".into(),
            action_hint_ru: hint.into(),
            fix: dead_nrpt_fix,
        });
    }

    // Helper: daily mode status for #105 false-red suppression
    let daily_conn = &checks[format!("connection:{}", provider::DAILY_CLOUD_CODE)];
    let daily_healthy = daily_conn["status"].as_str() == Some("transport_available")
        && daily_conn["looks_like_google"].as_bool() != Some(true);
    let daily_configured = proxy_env["cloud_code_url"]["kind"].as_str() == Some("daily")
        || (owned_hosts
            .iter()
            .any(|(h, _)| h.eq_ignore_ascii_case(provider::DAILY_CLOUD_CODE))
            && !owned_hosts
                .iter()
                .any(|(h, _)| h.eq_ignore_ascii_case(provider::PRIMARY_CLOUD_CODE)));

    // 9. #97 / #99 — Connection probes (direct Google leak, Fake-IP, IPv6, failure)
    let mut leaked_agent_hosts: Vec<String> = Vec::new();
    let mut leaked_web_hosts: Vec<String> = Vec::new();
    let mut fake_ip_hosts: Vec<String> = Vec::new();
    let mut ipv6_hosts: Vec<String> = Vec::new();
    let mut failed_agent_hosts: Vec<String> = Vec::new();
    let mut tls_failed_hosts: Vec<String> = Vec::new();
    let mut ru_relay_hits: BTreeSet<String> = BTreeSet::new();

    for (_, ip) in &owned_hosts {
        if is_known_ru_relay(ip) {
            ru_relay_hits.insert(ip.clone());
        }
    }

    for &host in provider::NRPT_AGENT
        .iter()
        .chain(&["gemini.google.com", "aistudio.google.com"])
    {
        let key = format!("connection:{host}");
        let conn = &checks[&key];
        if !conn.is_object() {
            continue;
        }
        let is_agent = provider::NRPT_AGENT.contains(&host);
        let status = conn["status"].as_str().unwrap_or("");
        let ips = extract_conn_ips(conn);
        for ip in &ips {
            let ip_str = ip.to_string();
            if is_known_ru_relay(&ip_str) {
                ru_relay_hits.insert(ip_str);
            }
        }
        if conn["looks_like_google"].as_bool() == Some(true) {
            let ip_text = ips.first().map(|ip| format!(" ({ip})")).unwrap_or_default();
            if is_agent {
                leaked_agent_hosts.push(format!("{host}{ip_text}"));
            } else {
                leaked_web_hosts.push(format!("{host}{ip_text}"));
            }
        }
        if ips.iter().copied().any(net::egress::is_fake_ip) {
            fake_ip_hosts.push(host.to_owned());
        }
        if conn["used_ipv6"].as_bool() == Some(true) {
            ipv6_hosts.push(host.to_owned());
        }
        if status == "failed" {
            if conn["error_stage"].as_str() == Some("tls_or_certificate") {
                tls_failed_hosts.push(host.to_owned());
            }
            if is_agent {
                let primary_expected_skip =
                    host == provider::PRIMARY_CLOUD_CODE && daily_healthy && daily_configured;
                if !primary_expected_skip {
                    failed_agent_hosts.push(host.to_owned());
                }
            }
        }
    }

    if bypass_active && !leaked_agent_hosts.is_empty() {
        let fix = if !google_hosts.is_empty() {
            Some(FixAction::CleanGoogleIpsFromHosts)
        } else {
            None
        };
        push_unique(&mut findings, Finding {
            id: "direct_google_connection_leak".into(),
            zone: Zone::BypassBroken,
            severity: Severity::Critical,
            title_ru: format!(
                "Traffic Leaked Directly to Google: {}",
                leaked_agent_hosts.join(", ")
            ),
            explanation_ru: "Antigravity domains are allowed into direct Google IP addresses, bypassing the relay - the Google API will return the regional refusal.".into(),
            action_hint_ru: "Check system DNS, disable DoH/VPN, clear Google’s direct IP from hosts, and re-execute [1].".into(),
            fix,
        });
    }

    if bypass_active && !leaked_web_hosts.is_empty() && leaked_agent_hosts.is_empty() {
        push_unique(&mut findings, Finding {
            id: "web_direct_google_leak".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Warning,
            title_ru: format!(
                "Web services go directly to Google: {}",
                leaked_web_hosts.join(", ")
            ),
            explanation_ru: "For gemini.google.com / aistudio.google.com , the system DNS returned Google’s direct IP (often due to Secure DNS in the browser or VPN).".into(),
            action_hint_ru: "Turn off Safe DNS (DoH) in your browser and, if necessary, repeat [1]. Antigravity App/IDE is not affected.".into(),
            fix: None,
        });
    }

    // 10. #97 — DNS capability checks (PASSTHROUGH or all providers unreachable)
    if let Some(providers) = dns_caps["providers"].as_array() {
        let mut passthrough_hosts: BTreeSet<String> = BTreeSet::new();
        let mut any_substituted = false;
        let mut total_agent_probes = 0usize;
        let mut failed_agent_probes = 0usize;
        for &host in provider::NRPT_AGENT {
            let mut host_sub = false;
            let mut host_pass = false;
            for row in providers
                .iter()
                .filter(|r| r["host"].as_str() == Some(host))
            {
                total_agent_probes += 1;
                match row["status"].as_str().unwrap_or("") {
                    "substituted" => {
                        host_sub = true;
                        any_substituted = true;
                    }
                    "PASSTHROUGH" => host_pass = true,
                    "timeout_or_error" | "no_addresses" => failed_agent_probes += 1,
                    _ => {}
                }
            }
            if !host_sub && host_pass {
                passthrough_hosts.insert(host.to_owned());
            }
        }
        if total_agent_probes > 0 && failed_agent_probes == total_agent_probes && !any_substituted {
            push_unique(&mut findings, Finding {
                id: "dns_providers_unreachable".into(),
                zone: Zone::UserEnvironment,
                severity: Severity::Critical,
                title_ru: "All DNS bypass providers (DoHs) are not available".into(),
                explanation_ru: "None of the configured DoH providers responded from the current network (it is possible to block the provider, router or firewall).".into(),
                action_hint_ru: "Try another network (such as handouts from your phone), check out network.json , or temporarily turn on a VPN.".into(),
                fix: None,
            });
        } else if !passthrough_hosts.is_empty() {
            let list = passthrough_hosts
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let sev = if !leaked_agent_hosts.is_empty() || !failed_agent_hosts.is_empty() {
                Severity::Critical
            } else {
                Severity::Warning
            };
            push_unique(&mut findings, Finding {
                id: "dns_provider_passthrough".into(),
                zone: Zone::BypassBroken,
                severity: sev,
                title_ru: format!("DNS provider returns PASSTHROUGH (Google's direct IP) to {list}"),
                explanation_ru: "Smart DNS did not replace the domain and gave a direct address to Google - a possible leak of the region.".into(),
                action_hint_ru: "Repeat [1] or change your DNS provider to network.json.".into(),
                fix: None,
            });
        }
    }

    // 11. #83 / #49 / #77 / #102 — Geo-blocked / RU relay IP or HTTP 400 FAILED_PRECONDITION
    let recent_region_refusal = report["recent_recovery"]["events"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|ev| ev["kind"].as_str() == Some("region_refusal"));
    let has_actual_refusal = model_state == "region_blocked"
        || last_failure_state == Some("region_blocked")
        || recent_region_refusal;
    if has_actual_refusal || !ru_relay_hits.is_empty() {
        let ips = ru_relay_hits.iter().cloned().collect::<Vec<_>>().join(", ");
        let rotate_fix =
            (bypass_active && service_status == "running").then_some(FixAction::RotateActiveRelay);
        let (severity, title_ru, explanation_ru) = if has_actual_refusal {
            let relay_note = if ips.is_empty() {
                String::new()
            } else {
                format!(" Selected Russia-based or region-blocked relay ({ips}).")
            };
            (
                Severity::Critical,
                "Google API regional failure (HTTP 400 FAILED_PRECONDITION)".to_owned(),
                format!("Google rejects request for exit node geolocation.{relay_note}"),
            )
        } else {
            (
                Severity::Warning,
                format!("The selected route uses an unreliable or Russia-based relay ({ips})."),
                format!(
                    "The output node ({ips}) is selected, where Google often returns HTTP 400 FAILED_PRECONDITION (the actual failure in the last logs has not yet been recorded)."
                ),
            )
        };
        let action_hint_ru = if rotate_fix.is_some() {
            "Try switching the active relay (Auto-Doctor --fix) or disabling the VPN and repeating [1]."
        } else {
            "Update the service or repeat the [1] option to change the relay (if you have a VPN, temporarily turn it off)."
        };
        push_unique(
            &mut findings,
            Finding {
                id: "geo_blocked_relay_or_region_refusal".into(),
                zone: Zone::BypassBroken,
                severity,
                title_ru,
                explanation_ru,
                action_hint_ru: action_hint_ru.into(),
                fix: rotate_fix,
            },
        );
    }

    // 12. #69 / #75 / #96 / #21 — TUN VPN Fake-IP, IPv6 leak, zapret TLS conflict
    let egress_fake_ip = checks["egress"]["fake_ip_active"].as_bool() == Some(true);
    if !fake_ip_hosts.is_empty() || egress_fake_ip {
        let target_text = if fake_ip_hosts.is_empty() {
            "VPN interface or route".to_owned()
        } else {
            fake_ip_hosts.join(", ")
        };
        push_unique(&mut findings, Finding {
            id: "tun_vpn_fake_ip".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Warning,
            title_ru: format!(
                "TUN VPN intercepted (Fake-IP 198.18.x.x /240.x.x.x): {target_text}"
            ),
            explanation_ru: "An active TUN VPN interface (Clash/Mihomo/Sing-box/Throne/Amnezia) replaces DNS with a Fake-IP range (198.18.0.0/15 or 240.0.0.0/4).".into(),
            action_hint_ru: "If the VPN is foreign, use only the file patch mode ( [2]); otherwise temporarily disable the TUN VPN and repeat the [1]option.".into(),
            fix: None,
        });
    }
    if bypass_active && !ipv6_hosts.is_empty() {
        push_unique(&mut findings, Finding {
            id: "ipv6_route_leak".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Warning,
            title_ru: format!(
                "Used IPv6 for Google domains: {}",
                ipv6_hosts.join(", ")
            ),
            explanation_ru: "IPv6 records (AAAA) can bypass hosts’ IPv4 rules and merge the provider’s real region.".into(),
            action_hint_ru: "Check that the background bypass service is active ( [1]), and disable IPv6 on the network adapter if necessary.".into(),
            fix: None,
        });
    }
    let zapret_active = checks["zapret"]["winws_running"].as_bool() == Some(true)
        || checks["zapret"]["zapret_service_active"].as_bool() == Some(true);
    if zapret_active && !tls_failed_hosts.is_empty() {
        push_unique(&mut findings, Finding {
            id: "zapret_tls_conflict".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Warning,
            title_ru: "zapret (winws.exe) conflict when installing a TLS connection".into(),
            explanation_ru: format!(
                "zapret or WinDivert is running, and TLS connections dropped for {}.",
                tls_failed_hosts.join(", ")
            ),
            action_hint_ru: "Add Google AI and IP relay domains to the zapret exception list or temporarily stop winws.exe.".into(),
            fix: None,
        });
    }

    // 13. #80 / #84 / #93 / #98 / #100 — Upstream client patch state & duplicate CLI
    let mut unsupported_files: Vec<String> = Vec::new();
    let mut corrupt_files: Vec<String> = Vec::new();
    let mut partial_files: Vec<String> = Vec::new();
    let mut stock_components: BTreeSet<String> = BTreeSet::new();

    if let Some(list) = installations["installations"].as_array() {
        for inst in list {
            if let Some(targets) = inst["targets"].as_array() {
                for target in targets {
                    let file_name = target["file_name"].as_str().unwrap_or("");
                    if !file_name.is_empty() && is_self_binary_file_name(file_name) {
                        continue;
                    }
                    let component = target["component"].as_str().unwrap_or("Component");
                    let state = target["patch_state"].as_str().unwrap_or("");
                    let reason = target["reason"].as_str().unwrap_or("");
                    let label = if file_name.is_empty() {
                        component.to_owned()
                    } else if reason.is_empty() {
                        format!("{file_name} ({component})")
                    } else {
                        format!("{file_name} ({component}, {reason})")
                    };
                    match state {
                        "Unknown" => {
                            if reason == "invalid_section" {
                                corrupt_files.push(label);
                            } else {
                                unsupported_files.push(label);
                            }
                        }
                        "PartiallyPatched" => partial_files.push(label),
                        "Stock" => {
                            stock_components.insert(component.to_owned());
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    if !corrupt_files.is_empty() {
        push_unique(&mut findings, Finding {
            id: "corrupt_client_binary".into(),
            zone: Zone::UpstreamClient,
            severity: Severity::Critical,
            title_ru: format!(
                "Previous Previous post: Antigravity: {}",
                corrupt_files.join(", ")
            ),
            explanation_ru: "Sections of the executable file are corrupted or truncated (invalid_section) - the patcher safely refused to change it.".into(),
            action_hint_ru: "Reinstall Antigravity from the official website and repeat [1].".into(),
            fix: None,
        });
    }
    if !unsupported_files.is_empty() {
        push_unique(&mut findings, Finding {
            id: "unsupported_client_version".into(),
            zone: Zone::UpstreamClient,
            severity: Severity::Critical,
            title_ru: format!(
                "Unsupported version of the Antigravity component: {}",
                unsupported_files.join(", ")
            ),
            explanation_ru: "Google has updated the Antigravity/extension code, and the current patcher profile did not recognize the file signature.".into(),
            action_hint_ru: "Download the latest version of the utility on GitHub Releases; if the problem persists on the latest version, attach the [7] report to the New Client Version template.".into(),
            fix: None,
        });
    }
    if !partial_files.is_empty() {
        push_unique(&mut findings, Finding {
            id: "partial_patch_state".into(),
            zone: Zone::UpstreamClient,
            severity: Severity::Critical,
            title_ru: format!(
                "Partially Patched File: {}",
                partial_files.join(", ")
            ),
            explanation_ru: "The file is in an intermediate state after an unfinished patch or third-party modifier.".into(),
            action_hint_ru: "Do rollback ( [6]); if there is no backup, reinstall the appropriate Antigravity component and repeat [1].".into(),
            fix: None,
        });
    }
    if bypass_active && !stock_components.is_empty() {
        let comps = stock_components
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let mac_hint = if os == "macos" {
            " On macOS, ShipIt auto-update could return the file to its original state."
        } else {
            ""
        };
        push_unique(
            &mut findings,
            Finding {
                id: "client_not_patched".into(),
                zone: Zone::UserEnvironment,
                severity: Severity::Warning,
                title_ru: format!("Antigravity files need setup: {comps}"),
                explanation_ru: format!(
                    "Network bypass enabled, but client files are in Stock state.{mac_hint}"
                ),
                action_hint_ru: "Close Antigravity and run [1] or [2].".into(),
                fix: None,
            },
        );
    }
    if installations["duplicate_cli_count"].as_u64().unwrap_or(0) > 1 {
        push_unique(&mut findings, Finding {
            id: "duplicate_cli_in_path".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Warning,
            title_ru: "Multiple copies of Antigravity CLI (agy) found in PATH".into(),
            explanation_ru: "The terminal can run an outdated or unpatched copy of agy ahead of the current one.".into(),
            action_hint_ru: "Check for `where agy` (Windows) or `which -a agy` (macOS/Linux) and delete the extra copy.".into(),
            fix: None,
        });
    }

    // 14. #78 / #101 / #66 / #67 / #79 / #90 — Google account restrictions (NOT a bypass bug!)
    match model_state.as_str() {
        "license_required" => {
            push_unique(&mut findings, Finding {
                id: "account_license_3501".into(),
                zone: Zone::GoogleAccount,
                severity: Severity::Info,
                title_ru: "Google Account License Error (#3501/ SUBSCRIPTION_REQUIRED)".into(),
                explanation_ru: "This is a license restriction on the Google account side, not a patcher or network bypass error.".into(),
                action_hint_ru: "Check your subscription or sign in to another Google account. GitHub Issue is not required.".into(),
                fix: None,
            });
        }
        "verification_required" => {
            push_unique(&mut findings, Finding {
                id: "account_verification_required".into(),
                zone: Zone::GoogleAccount,
                severity: Severity::Info,
                title_ru: "Verification of your Google Account (Verification Required)".into(),
                explanation_ru: "Google has asked for an account security check – it has nothing to do with network bypass.".into(),
                action_hint_ru: "Go through Google account verification or use another account. You don't need to create GitHub Issue.".into(),
                fix: None,
            });
        }
        "account_ineligible" => {
            push_unique(&mut findings, Finding {
                id: "account_ineligible".into(),
                zone: Zone::GoogleAccount,
                severity: Severity::Info,
                title_ru: "Google account is not eligible for Gemini Code Assist (not eligible)".into(),
                explanation_ru: "Google rejected the server-side account itself – this is an account restriction, not a patcher bug.".into(),
                action_hint_ru: "Try a different Google account (not tied to a limited region).".into(),
                fix: None,
            });
        }
        "rate_limited" => {
            push_unique(&mut findings, Finding {
                id: "account_rate_limited".into(),
                zone: Zone::GoogleAccount,
                severity: Severity::Info,
                title_ru: "Reached the limit of requests (quota) of the Google account".into(),
                explanation_ru: "Exhausted the model query quota for your current Google account is not a bypass error.".into(),
                action_hint_ru: "Wait for the limit reset or choose a different model.".into(),
                fix: None,
            });
        }
        _ => {}
    }

    // 15. #49 / #99 — Outdated bypass binary version
    let mut latest_version = checks["update_status"]["latest_version"]
        .as_str()
        .map(ToOwned::to_owned);
    let mut update_available = checks["update_status"]["update_available"].as_bool() == Some(true);
    if !update_available
        && update_check::is_newer_version(&bypass_version, env!("CARGO_PKG_VERSION"))
    {
        latest_version = Some(env!("CARGO_PKG_VERSION").to_owned());
        update_available = true;
    }
    if update_available {
        let latest = latest_version
            .as_deref()
            .unwrap_or(env!("CARGO_PKG_VERSION"));
        push_unique(&mut findings, Finding {
            id: "outdated_bypass_version".into(),
            zone: Zone::UserEnvironment,
            severity: Severity::Warning,
            title_ru: format!(
                "Uses an outdated version of the utility v{bypass_version} (available v{latest})"
            ),
            explanation_ru: "Many failures of previous versions (hosts leaks, patcher incompatibility, Linux systemd) have already been fixed in the new release.".into(),
            action_hint_ru: format!(
                "Download v{latest} to {} and repeat [1] before submitting the report.",
                update_check::RELEASES_PAGE_URL
            ),
            fix: None,
        });
    }

    // 16. Fallback context from `last_attempt.first_error.reason`
    if matches!(last_attempt["outcome"].as_str(), Some("failed" | "stopped")) {
        if let Some(reason) = last_attempt["first_error"]["reason"].as_str() {
            let has_critical = findings.iter().any(|f| f.severity == Severity::Critical);
            match reason {
                "relay_no_agent_answer" if !has_critical => {
                    push_unique(&mut findings, Finding {
                        id: "last_attempt_relay_no_agent_answer".into(),
                        zone: Zone::BypassBroken,
                        severity: Severity::Critical,
                        title_ru: "The last setup ended with a relay_no_agent_answererror.".into(),
                        explanation_ru: "The local DNS relay started, but failed to return an A-response for Antigravity domains (often caused by the failure of the network.json boot under systemd or inaccessible DoH providers).".into(),
                        action_hint_ru: "Update the utility to the latest version, check network.json and repeat [1].".into(),
                        fix: Some(FixAction::RefreshServiceRegistration),
                    });
                }
                "relay_not_ready" if !has_critical => {
                    push_unique(&mut findings, Finding {
                        id: "last_attempt_relay_not_ready".into(),
                        zone: Zone::BypassBroken,
                        severity: Severity::Critical,
                        title_ru: "The last setup ended with a service launch timeout (relay_not_ready).".into(),
                        explanation_ru: "The background DNS service did not confirm readiness at the health port for the allotted time.".into(),
                        action_hint_ru: "Check the service and firewall permissions and repeat [1].".into(),
                        fix: Some(FixAction::RefreshServiceRegistration),
                    });
                }
                "app_management_blocked" => {
                    push_unique(&mut findings, Finding {
                        id: "macos_app_management_blocked".into(),
                        zone: Zone::UserEnvironment,
                        severity: Severity::Critical,
                        title_ru: "macOS has blocked Antigravity.app (App Management)".into(),
                        explanation_ru: "The protection of macOS ”Application Management” prevented the terminal from modifying files inside the signed .app.".into(),
                        action_hint_ru: "Open System Settings → Privacy & Security → Application Management, allow your terminal, restart it ( ⌘Q) and repeat [1].".into(),
                        fix: None,
                    });
                }
                "doh_unreachable" if !has_critical => {
                    push_unique(
                        &mut findings,
                        Finding {
                            id: "last_attempt_doh_unreachable".into(),
                            zone: Zone::UserEnvironment,
                            severity: Severity::Critical,
                            title_ru: "The latest setup failed to contact the DoH provider".into(),
                            explanation_ru:
                                "DNS bypass providers did not respond during the setup.".into(),
                            action_hint_ru: "Check Internet access/other network and repeat [1]."
                                .into(),
                            fix: None,
                        },
                    );
                }
                "hosts_access_denied" => {
                    push_unique(&mut findings, Finding {
                        id: "hosts_access_denied".into(),
                        zone: Zone::UserEnvironment,
                        severity: Severity::Critical,
                        title_ru: "No access to the hosts system file".into(),
                        explanation_ru: "The antivirus, read-only attribute, or security policy blocked the change to the hosts file.".into(),
                        action_hint_ru: "Add the hosts file to the antivirus exceptions/remove the write protection and repeat the [1]clause.".into(),
                        fix: None,
                    });
                }
                _ => {}
            }
        }
    }

    // 17. Catch-all when Agent endpoints failed while bypass is active and no specific critical cause fired
    if bypass_active
        && !failed_agent_hosts.is_empty()
        && !findings.iter().any(|f| f.severity == Severity::Critical)
    {
        let fix = if service_status == "running" {
            FixAction::RotateActiveRelay
        } else {
            FixAction::RefreshServiceRegistration
        };
        push_unique(&mut findings, Finding {
            id: "agent_connection_failed".into(),
            zone: Zone::BypassBroken,
            severity: Severity::Critical,
            title_ru: format!(
                "Antigravity servers unreachable: {}",
                failed_agent_hosts.join(", ")
            ),
            explanation_ru: "Transport check to the Antigravity servers ended with an error when the workaround was turned on.".into(),
            action_hint_ru: "Switch the active relay via Auto-Doctor (--fix) or repeat [1] to reselect the route.".into(),
            fix: Some(fix),
        });
    }

    // If bypass is completely turned off and no issues exist, inform clearly.
    if !bypass_active && findings.is_empty() {
        push_unique(
            &mut findings,
            Finding {
                id: "bypass_not_enabled".into(),
                zone: Zone::UserEnvironment,
                severity: Severity::Info,
                title_ru: "The bypass is now off.".into(),
                explanation_ru:
                    "Background service is not installed and system bypass rules are not active."
                        .into(),
                action_hint_ru:
                    "Select the [1] ”Enable bypass” (or the `unlock`command) to enable the bypass."
                        .into(),
                fix: None,
            },
        );
    }

    findings.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.zone.cmp(&b.zone))
            .then_with(|| a.id.cmp(&b.id))
    });

    let primary_zone = findings.first().map(|f| f.zone);
    let healthy = !findings
        .iter()
        .any(|f| matches!(f.severity, Severity::Critical | Severity::Warning));

    DoctorReport {
        bypass_version,
        os,
        architecture,
        healthy,
        primary_zone,
        model_state,
        findings,
        latest_version,
        update_available,
    }
}

/// Prints the full human-readable Russian Auto-Doctor report.
pub fn render_report(report: &DoctorReport) {
    let verdict_tone = if report.healthy {
        if report.is_account_only() {
            Tone::Warn
        } else {
            Tone::Ok
        }
    } else if report
        .findings
        .iter()
        .any(|f| f.severity == Severity::Critical)
    {
        Tone::Error
    } else {
        Tone::Warn
    };

    let verdict_text = match report.primary_zone {
        None => "No circumvention problems found.".to_owned(),
        Some(Zone::GoogleAccount) if report.healthy => {
            format!("Bypass serviceable - {}", Zone::GoogleAccount.label_ru())
        }
        Some(zone) if report.healthy => zone.label_ru().to_owned(),
        Some(zone) => format!("Verdict: {}", zone.label_ru()),
    };

    println!("\n{}", style::rule());
    println!(
        "  {}",
        style::bold(&style::status(verdict_tone, &verdict_text))
    );
    println!("{}", style::rule());

    if report.findings.is_empty() {
        println!(
            "  {} Basic Service, Hosts, Proxies and Files Checks Completed",
            mark(Tone::Ok)
        );
        return;
    }

    for (idx, finding) in report.findings.iter().enumerate() {
        let tone = finding.severity.tone();
        println!(
            "\n  {}. {} [{}] {}",
            idx + 1,
            mark(tone),
            paint(tone, finding.severity.label_ru()),
            style::bold(&finding.title_ru)
        );
        println!(
            "     {} {} {}",
            paint(Tone::Muted, "Zone:"),
            finding.zone.label_ru(),
            paint(Tone::Muted, &format!("({})", finding.id))
        );
        println!("     {}", finding.explanation_ru);
        println!(
            "     {} {}",
            paint(Tone::Accent, "What to do:"),
            finding.action_hint_ru
        );
        if let Some(fix) = &finding.fix {
            let tag = if fix.is_mutating() {
                "Safe auto repairs are available:"
            } else {
                "Instruction:"
            };
            println!("     {} {}", paint(Tone::Ok, tag), fix.preview_ru());
        }
    }
}

fn user_friendly_finding_title(finding: &Finding) -> String {
    match finding.id.as_str() {
        "tun_vpn_fake_ip" => {
            if let Some(target) = finding.title_ru.split_once(": ").map(|(_, tail)| tail) {
                if target == "VPN interface or route" {
                    "VPN is active in TUN mode – it intercepts DNS".to_owned()
                } else {
                    format!("Active VPN in TUN mode – intercepts DNS ({target})")
                }
            } else {
                "VPN is active in TUN mode – it intercepts DNS".to_owned()
            }
        }
        "service_not_healthy" if finding.title_ru.contains("(status): ") => {
            "Background bypass service not responding".to_owned()
        }
        "service_not_healthy" if finding.title_ru.contains("WFP") => {
            "Background service running, but local DNS blocked by firewall or VPN".to_owned()
        }
        _ => finding.title_ru.clone(),
    }
}

fn user_friendly_finding_hint(finding: &Finding) -> &str {
    match finding.id.as_str() {
        "tun_vpn_fake_ip" => {
            "If the VPN is foreign, a file patch is enough ( [2]). Otherwise, temporarily disable the VPN and repeat the [1]option."
        }
        _ => &finding.action_hint_ru,
    }
}

fn format_compact_lines(report: &DoctorReport, show_codes: bool) -> Vec<String> {
    let mut lines = Vec::new();
    let heading = if show_codes {
        "Auto-Doctor Results"
    } else if report.findings.is_empty() {
        "Results of verification"
    } else {
        "Recommendations"
    };
    lines.push(format!("  {}", style::bold(&paint(Tone::Accent, heading))));
    if report.findings.is_empty() {
        let healthy_line = if show_codes {
            "No critical circumvention problems have been identified."
        } else {
            "No problem found."
        };
        lines.push(format!("  {} {healthy_line}", mark(Tone::Ok)));
        return lines;
    }
    for finding in report.findings.iter().take(4) {
        let tone = finding.severity.tone();
        if show_codes {
            lines.push(format!(
                "  {} {} {}",
                mark(tone),
                finding.title_ru,
                paint(Tone::Muted, &format!("[{}]", finding.id))
            ));
            lines.push(format!(
                "    {} {}",
                paint(Tone::Accent, "Recommendation:"),
                finding.action_hint_ru
            ));
        } else {
            lines.push(format!(
                "  {} {}",
                mark(tone),
                user_friendly_finding_title(finding)
            ));
            lines.push(format!(
                "    {} {}",
                paint(Tone::Accent, "Recommendation:"),
                user_friendly_finding_hint(finding)
            ));
        }
    }
    if report.findings.len() > 4 {
        let more = report.findings.len() - 4;
        let suffix = if show_codes {
            format!("... and more {more} remarks (more details: `doctor`command).")
        } else {
            format!("... and more {more} comments (for more details: [7] or `doctor`command).")
        };
        lines.push(format!("  {}", paint(Tone::Muted, &suffix)));
    }
    lines
}

/// Prints a concise Auto-Doctor summary with machine `[id]` codes for `[7]` / `report`.
pub fn render_compact(report: &DoctorReport) {
    render_compact_with_codes(report, true);
}

/// Prints a plain-Russian summary without machine `[id]` codes for interactive `[5]`.
pub fn render_compact_user(report: &DoctorReport) {
    render_compact_with_codes(report, false);
}

/// Prints a concise Auto-Doctor summary, optionally including `[finding.id]` codes.
pub fn render_compact_with_codes(report: &DoctorReport, show_codes: bool) {
    println!();
    for line in format_compact_lines(report, show_codes) {
        println!("{line}");
    }
}

/// Prints the 4-line copy-pasteable summary header for GitHub Issue Form.
pub fn print_issue_summary_header(report: &DoctorReport) {
    println!(
        "\n  {}",
        style::bold(&paint(
            Tone::Accent,
            "Brief summary for insertion in GitHub Issue Form:"
        ))
    );
    for line in report.issue_summary_header() {
        println!("    {line}");
    }
}

fn prune_self_binaries_at(
    settings_path: &Path,
    backup_dir: &Path,
) -> Result<(usize, Option<PathBuf>), String> {
    let original = match fs::read(settings_path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok((0, None)),
        Err(err) => return Err(format!("Reading {}: {err}", settings_path.display())),
    };
    let paths: Vec<PathBuf> = serde_json::from_slice(&original)
        .map_err(|e| format!("Analysis of manual-installations.json: {e}"))?;
    let before = paths.len();
    let kept: Vec<PathBuf> = paths
        .into_iter()
        .filter(|path| !install_paths::is_self_binary(path))
        .collect();
    let removed = before.saturating_sub(kept.len());
    if removed == 0 {
        return Ok((0, None));
    }
    fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
    let ts = net::route_health::now_ms();
    let backup_path = backup_dir.join(format!("manual-installations-backup-{ts}.json"));
    system::fs_utils::robust_write_file(&backup_path, &original)?;
    let _ = config::inherit_directory_owner(&backup_path);

    let updated = serde_json::to_vec_pretty(&kept).map_err(|e| e.to_string())?;
    system::fs_utils::guarded_write_file(settings_path, Some(&original), Some(&updated))?;
    let _ = config::inherit_directory_owner(settings_path);
    Ok((removed, Some(backup_path)))
}

fn clean_google_ips_from_hosts_at(
    hosts_path: &Path,
    backup_dir: &Path,
    remove_fn: impl FnOnce() -> Result<(), String>,
) -> Result<(bool, Option<PathBuf>), String> {
    let original = match fs::read(hosts_path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok((false, None)),
        Err(err) => return Err(format!("Reading {}: {err}", hosts_path.display())),
    };
    fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
    let ts = net::route_health::now_ms();
    let backup_path = backup_dir.join(format!("hosts-doctor-backup-{ts}.bak"));
    system::fs_utils::robust_write_file(&backup_path, &original)?;
    let _ = config::inherit_directory_owner(&backup_path);
    remove_fn()?;
    Ok((true, Some(backup_path)))
}

fn format_port53_guidance(owners: &[String], foreign_127_65_71_1: bool) -> Vec<String> {
    let listen_ip = net::relay::listen_ipv4();
    let mut live_owners =
        system::process::udp_port_owners_detailed(listen_ip, net::relay::LISTEN_PORT)
            .into_iter()
            .filter(|owner| !owner.is_our_service)
            .collect::<Vec<_>>();
    for extra in system::process::foreign_ag_dns_processes() {
        if !live_owners.iter().any(|owner| owner.pid == extra.pid) {
            live_owners.push(extra);
        }
    }

    let mut lines = Vec::new();
    if live_owners.is_empty() {
        if !owners.is_empty() {
            lines.push(format!("Owners of port 53: {}", owners.join(", ")));
        }
        if foreign_127_65_71_1 {
            lines.push(
                "A response from 127.65.71.0/24 is a third-party DNS bypass on port 53.".into(),
            );
        }
        #[cfg(windows)]
        lines.push(
            "PowerShell (Administrator): Get-NetUDPEndpoint -LocalPort 53 | Select-Object LocalAddress,OwningProcess".into(),
        );
        #[cfg(not(windows))]
        lines.push("Test team: sudo lsof -nP -iUDP:53".into());
        return lines;
    }

    for owner in &live_owners {
        lines.push(format!("Process: {}", owner.ui_label()));
        if owner
            .windows_services
            .iter()
            .any(|s| s.eq_ignore_ascii_case("SharedAccess"))
        {
            lines.push("PowerShell Administrator: Stop-Service SharedAccess".into());
        } else {
            #[cfg(windows)]
            lines.push(format!(
                "PowerShell Administrator: Stop-Process -Id {} -Force",
                owner.pid
            ));
            #[cfg(not(windows))]
            lines.push(format!("Manual stop command: sudo kills {}", owner.pid));
        }
    }
    lines.push(
        "Auto-Doctor does not automatically terminate third-party processes. After stopping, run [1].".into(),
    );
    lines
}

/// Applies ONE explicitly chosen `FixAction`.
/// Every mutating fix backs up / journals before modifying; `GuideForeignPort53` never kills processes.
pub fn apply_fix(action: &FixAction) -> Result<FixOutcome, String> {
    match action {
        FixAction::PruneSelfBinary => {
            let dir = config::directory();
            let settings = dir.join("manual-installations.json");
            let (removed, backup_path) = prune_self_binaries_at(&settings, &dir)?;
            let summary = if removed > 0 {
                format!("Removed erroneous links to the utility itself: {removed}")
            } else {
                "There are no erroneous links to the utility itself in manual-installations.json ."
                    .into()
            };
            Ok(FixOutcome {
                action: action.clone(),
                applied: removed > 0,
                summary_ru: summary,
                details: vec![format!("File: {}", system::env::display_path(&settings))],
                backup_path,
            })
        }
        FixAction::RepairLogDirPermissions => {
            #[cfg(unix)]
            if !system::privilege::is_admin() {
                return Err(
                    "To restore the owner of the root directory of journals, administrator rights are required (start with sudo)."
                        .into(),
                );
            }
            config::ensure_directory()?;
            let dir = config::directory();
            let mut repaired_files = 0usize;
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() && config::inherit_directory_owner(&path).is_ok() {
                        repaired_files += 1;
                    }
                }
            }
            Ok(FixOutcome {
                action: action.clone(),
                applied: true,
                summary_ru: format!(
                    "Verified or restored permissions for {} (files processed: {repaired_files})",
                    system::env::display_path(&dir)
                ),
                details: Vec::new(),
                backup_path: None,
            })
        }
        FixAction::RefreshServiceRegistration => {
            if !system::privilege::is_admin() {
                return Err(
                    "Updating the background service and DNS rules requires administrator (or sudo) rights.".into(),
                );
            }
            let setup = net::apply_dns_rules(&mut |event| {
                let msg = match event {
                    net::SetupProgress::Stage(stage) => format!("phase {stage:?}"),
                    net::SetupProgress::Working(m) | net::SetupProgress::Detail(m) => m.to_owned(),
                };
                net::relay::log_event(&format!("Auto-Doctor service refresh: {msg}"));
            })?;
            Ok(FixOutcome {
                action: action.clone(),
                applied: true,
                summary_ru: "Background DNS Service and System Rules Successfully Updated".into(),
                details: vec![setup.message],
                backup_path: None,
            })
        }
        FixAction::CleanGoogleIpsFromHosts => {
            if !system::privilege::is_admin() {
                return Err(
                    "To clean the hosts system file, administrator rights (or sudo) are required."
                        .into(),
                );
            }
            let owned = net::hosts::owned_entries()?;
            let has_google = owned
                .iter()
                .any(|(_, ip)| resolvers::looks_google(&IpAddr::V4(*ip)));
            if !has_google {
                return Ok(FixOutcome {
                    action: action.clone(),
                    applied: false,
                    summary_ru:
                        "Google’s direct IP in the hosts managed block is no longer available."
                            .into(),
                    details: Vec::new(),
                    backup_path: None,
                });
            }
            config::ensure_directory()?;
            let hosts_path = net::hosts::hosts_path();
            let (changed, backup_path) = clean_google_ips_from_hosts_at(
                &hosts_path,
                &config::directory(),
                net::hosts::remove_entries,
            )?;
            Ok(FixOutcome {
                action: action.clone(),
                applied: changed,
                summary_ru: "Managed hosts block with direct Google IP cleared; run [1] to record fresh EU addresses".into(),
                details: vec![format!("File: {}", system::env::display_path(&hosts_path))],
                backup_path,
            })
        }
        FixAction::CleanDeadLocalProxies => {
            let dead = net::compatibility::detect_dead_local_proxies();
            if dead.is_empty() {
                return Ok(FixOutcome {
                    action: action.clone(),
                    applied: false,
                    summary_ru: "Non-functioning local proxies have not yet been found.".into(),
                    details: Vec::new(),
                    backup_path: None,
                });
            }
            let result = net::compatibility::cleanup_dead_local_proxies(&dead)?;
            let mut details = result.cleaned.clone();
            details.extend(result.skipped.clone());
            let summary = if result.cleaned.is_empty() {
                "Permanent settings are unchanged (the proxy is set only in the current shell – see details)".into()
            } else {
                format!("Cleared broken proxy settings: {}", result.cleaned.len())
            };
            Ok(FixOutcome {
                action: action.clone(),
                applied: !result.cleaned.is_empty(),
                summary_ru: summary,
                details,
                backup_path: result.backup_path,
            })
        }
        FixAction::DisableDeadForeignNrpt { .. } => {
            if !system::privilege::is_admin() {
                return Err(
                    "To temporarily disable non-working third-party NRPT rules, administrator rights are required.".into(),
                );
            }
            let disabled = net::nrpt::backup_and_disable_dead_foreign_nrpt()?;
            let backup_path =
                net::nrpt::has_foreign_nrpt_backup().then(net::nrpt::foreign_nrpt_backup_path);
            let details: Vec<String> = disabled
                .iter()
                .map(|r| {
                    let label = if r.display_name.trim().is_empty() {
                        r.id.as_str()
                    } else {
                        r.display_name.as_str()
                    };
                    format!(
                        "{label}: {} -> {}",
                        r.namespaces.join(", "),
                        r.nameservers.join(", ")
                    )
                })
                .collect();
            let summary = if disabled.is_empty() {
                "Non-working third-party NRPT rules no longer found".into()
            } else {
                format!(
                    "Temporarily disabled non-working third-party NRPT rules: {} (restored when [6]rollback)",
                    disabled.len()
                )
            };
            Ok(FixOutcome {
                action: action.clone(),
                applied: !disabled.is_empty(),
                summary_ru: summary,
                details,
                backup_path,
            })
        }
        FixAction::RotateActiveRelay => {
            if !system::privilege::is_admin() {
                return Err(
                    "To switch active relays and update hosts, administrator (or sudo) rights are required.".into(),
                );
            }
            let report = net::relay::rotate_active_relay()?;
            let mut details: Vec<String> = report
                .rotated
                .iter()
                .map(|r| format!("{}: {} -> {}", r.host, r.previous, r.current))
                .collect();
            for (host, ip) in &report.unchanged {
                details.push(format!("{host}: unchanged ({ip})"));
            }
            let summary = if report.rotated.is_empty() {
                "No other working relay candidates found; follow [1] for full reselection".into()
            } else {
                format!(
                    "Switched active relays for {} domains Antigravity",
                    report.rotated.len()
                )
            };
            Ok(FixOutcome {
                action: action.clone(),
                applied: !report.rotated.is_empty(),
                summary_ru: summary,
                details,
                backup_path: None,
            })
        }
        FixAction::GuideForeignPort53 {
            owners,
            foreign_127_65_71_1,
        } => {
            let details = format_port53_guidance(owners, *foreign_127_65_71_1);
            Ok(FixOutcome {
                action: action.clone(),
                applied: false,
                summary_ru: "Manual instructions for releasing UDP port 53 have been prepared (processes unchanged)".into(),
                details,
                backup_path: None,
            })
        }
    }
}

/// Executes all safe fixes from `report` (only when explicitly requested via `--fix` or user confirmation).
/// Guided actions (`GuideForeignPort53`) only print guidance and never kill processes.
pub fn run_explicit_fixes(report: &DoctorReport) -> bool {
    let mut actions = report.mutating_fixes();
    actions.extend(report.guided_fixes());
    if actions.is_empty() {
        println!("  {} Autocorrects are not required.", mark(Tone::Ok));
        return true;
    }

    let mut all_ok = true;
    for action in &actions {
        println!("\n  {} {}", mark(Tone::Accent), action.preview_ru());
        match apply_fix(action) {
            Ok(outcome) => {
                let tone = if outcome.applied {
                    Tone::Ok
                } else {
                    Tone::Warn
                };
                println!("    {} {}", mark(tone), outcome.summary_ru);
                for line in &outcome.details {
                    println!("      {} {line}", style::BULLET);
                }
                if let Some(backup) = &outcome.backup_path {
                    println!(
                        "      {} Backup: {}",
                        paint(Tone::Muted, "Backup:"),
                        system::env::display_path(backup)
                    );
                }
            }
            Err(error) => {
                eprintln!("    {} Failed to Execute: {error}", mark(Tone::Error));
                all_ok = false;
            }
        }
    }
    all_ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Helper producing a clean, healthy v3.1.0 baseline `diagnostics.json` fixture.
    fn healthy_baseline() -> Value {
        json!({
            "schema_version": 1,
            "bypass_version": env!("CARGO_PKG_VERSION"),
            "os": "windows",
            "architecture": "x86_64",
            "started_ms": 1765000000000u64,
            "finished_ms": 1765000003200u64,
            "model_access": "not_tested; verify with a real request in Antigravity",
            "hosts": {
                "status": "ok",
                "owned_entries": [
                    {"host": "cloudcode-pa.googleapis.com", "ip": "45.131.64.204"},
                    {"host": "daily-cloudcode-pa.googleapis.com", "ip": "45.131.64.204"},
                    {"host": "aicode.googleapis.com", "ip": "45.131.64.204"},
                    {"host": "cloudaicompanion.googleapis.com", "ip": "45.131.64.204"}
                ]
            },
            "last_attempt": {"status": "not_found"},
            "recent_recovery": {"status": "ok", "events": []},
            "checks": {
                "installations": {
                    "status": "ok",
                    "duplicate_cli_count": 1,
                    "installations": [{
                        "installation": 1,
                        "discovery_source": "standard",
                        "versions": ["2.37.0"],
                        "targets": [
                            {"component": "LanguageServer", "patch_state": "Patched"},
                            {"component": "IdeMainJs", "patch_state": "Patched"}
                        ]
                    }]
                },
                "service": {
                    "status": "running",
                    "query_status": "ok",
                    "registered": true,
                    "process_detected": true,
                    "installed_matches_current": true,
                    "dns_port_responding": true,
                    "health_port_responding": true,
                    "relay_listen_ip": "127.0.0.53"
                },
                "model_observation": {
                    "state": "stream_started",
                    "observed_at": 1765000000,
                    "last_failure": null,
                    "files_checked": 2,
                    "partial": false,
                    "completion_confirmed": false
                },
                "proxy_environment": {
                    "status": "ok",
                    "env_proxies": [],
                    "cloud_code_url": null,
                    "system_proxy": {"enabled": false},
                    "dead_local_proxy_detected": false,
                    "dead_local_proxies": []
                },
                "dns_capabilities": {
                    "status": "ok",
                    "providers": [
                        {"provider": 1, "transport": "doh", "host": "cloudcode-pa.googleapis.com", "status": "substituted", "addresses": ["45.131.64.204"]},
                        {"provider": 1, "transport": "doh", "host": "daily-cloudcode-pa.googleapis.com", "status": "substituted", "addresses": ["45.131.64.204"]}
                    ]
                },
                "system_network": {
                    "status": "ok",
                    "effective_dns": [
                        {"namespace": "cloudcode-pa.googleapis.com", "servers": ["127.0.0.53"]},
                        {"namespace": "gemini.google.com", "servers": ["127.0.0.53"]}
                    ]
                },
                "zapret": {"winws_running": false, "windivert_service_active": false, "zapret_service_active": false},
                "config_dir_permissions": {"status": "ok"},
                "manual_paths": {"status": "ok", "count": 0, "self_binary_saved": false},
                "update_status": {"status": "not_checked"},
                "connection:cloudcode-pa.googleapis.com": {"host": "cloudcode-pa.googleapis.com", "resolved": ["45.131.64.204"], "connected": "45.131.64.204:443", "used_ipv6": false, "looks_like_google": false, "http_status": 404, "status": "transport_available", "error_stage": null},
                "connection:daily-cloudcode-pa.googleapis.com": {"host": "daily-cloudcode-pa.googleapis.com", "resolved": ["45.131.64.204"], "connected": "45.131.64.204:443", "used_ipv6": false, "looks_like_google": false, "http_status": 404, "status": "transport_available", "error_stage": null},
                "connection:aicode.googleapis.com": {"host": "aicode.googleapis.com", "resolved": ["45.131.64.204"], "connected": "45.131.64.204:443", "used_ipv6": false, "looks_like_google": false, "http_status": 404, "status": "transport_available", "error_stage": null},
                "connection:cloudaicompanion.googleapis.com": {"host": "cloudaicompanion.googleapis.com", "resolved": ["45.131.64.204"], "connected": "45.131.64.204:443", "used_ipv6": false, "looks_like_google": false, "http_status": 404, "status": "transport_available", "error_stage": null},
                "connection:gemini.google.com": {"host": "gemini.google.com", "resolved": ["45.131.64.204"], "connected": "45.131.64.204:443", "used_ipv6": false, "looks_like_google": false, "http_status": 200, "status": "transport_available", "error_stage": null},
                "connection:aistudio.google.com": {"host": "aistudio.google.com", "resolved": ["45.131.64.204"], "connected": "45.131.64.204:443", "used_ipv6": false, "looks_like_google": false, "http_status": 200, "status": "transport_available", "error_stage": null}
            }
        })
    }

    #[test]
    fn fixture_00_healthy_bypass_reports_no_issues() {
        let raw = healthy_baseline();
        let report = analyze(&raw);
        assert!(report.healthy, "{report:?}");
        assert!(report.findings.is_empty(), "{report:?}");
        assert_eq!(report.primary_zone, None);
        let header = report.issue_summary_header();
        assert_eq!(header.len(), 4);
        assert!(header[1].contains("OK"));
        assert!(header[2].contains("none"));
    }

    #[test]
    fn fixture_01_issue_70_dead_local_proxy_53129_and_degraded_service() {
        let mut raw = healthy_baseline();
        raw["checks"]["service"]["status"] = json!("degraded_ports");
        raw["checks"]["service"]["dns_port_responding"] = json!(false);
        raw["checks"]["proxy_environment"] = json!({
            "status": "ok",
            "env_proxies": [{"var": "HTTPS_PROXY", "loopback": true, "loopback_port": 53129, "tcp_reachable": false}],
            "cloud_code_url": null,
            "system_proxy": {"enabled": false},
            "dead_local_proxy_detected": true,
            "dead_local_proxies": [{"source": "windows_user_env", "key": "HTTPS_PROXY", "loopback_port": 53129}]
        });
        raw["checks"]["model_observation"]["state"] = json!("dead_local_proxy");

        let report = analyze(&raw);
        assert!(!report.healthy);
        let proxy = report
            .findings
            .iter()
            .find(|f| f.id == "dead_local_proxy")
            .unwrap();
        assert_eq!(proxy.zone, Zone::UserEnvironment);
        assert_eq!(proxy.severity, Severity::Critical);
        assert_eq!(proxy.fix, Some(FixAction::CleanDeadLocalProxies));

        let svc = report
            .findings
            .iter()
            .find(|f| f.id == "service_not_healthy")
            .unwrap();
        assert_eq!(svc.zone, Zone::BypassBroken);
        assert_eq!(svc.fix, Some(FixAction::RefreshServiceRegistration));
    }

    #[test]
    fn fixture_02_issue_76_running_binary_mismatch() {
        let mut raw = healthy_baseline();
        raw["checks"]["service"]["status"] = json!("running_binary_mismatch");
        raw["checks"]["service"]["installed_matches_current"] = json!(false);
        raw["checks"]["service"]["dns_port_responding"] = json!(false);
        raw["checks"]["service"]["health_port_responding"] = json!(true);

        let report = analyze(&raw);
        assert!(!report.healthy);
        assert_eq!(report.primary_zone, Some(Zone::BypassBroken));
        let f = report
            .findings
            .iter()
            .find(|f| f.id == "service_binary_mismatch")
            .unwrap();
        assert_eq!(f.zone, Zone::BypassBroken);
        assert_eq!(f.severity, Severity::Critical);
        assert_eq!(f.fix, Some(FixAction::RefreshServiceRegistration));
    }

    #[test]
    fn fixture_03_issue_78_account_license_3501_not_a_bypass_bug() {
        let mut raw = healthy_baseline();
        raw["checks"]["model_observation"]["state"] = json!("license_required");

        let report = analyze(&raw);
        assert!(report.healthy);
        assert!(report.is_account_only());
        assert_eq!(report.primary_zone, Some(Zone::GoogleAccount));
        assert_eq!(report.findings.len(), 1);
        assert_eq!(report.findings[0].id, "account_license_3501");
        assert_eq!(report.findings[0].severity, Severity::Info);
        assert_eq!(report.findings[0].fix, None);
    }

    #[test]
    fn fixture_04_issue_80_unsupported_extension_js() {
        let mut raw = healthy_baseline();
        raw["checks"]["installations"]["installations"][0]["targets"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "component": "IdeMainJs",
                "patch_state": "Unknown",
                "file_name": "extension.js",
                "reason": "no_pattern_match",
                "has_reset_tier_anchor": false,
                "has_google_internal_anchor": false
            }));

        let report = analyze(&raw);
        assert!(!report.healthy);
        assert_eq!(report.primary_zone, Some(Zone::UpstreamClient));
        let f = report
            .findings
            .iter()
            .find(|f| f.id == "unsupported_client_version")
            .unwrap();
        assert_eq!(f.zone, Zone::UpstreamClient);
        assert!(f.title_ru.contains("extension.js"));
        assert_eq!(f.fix, None);
    }

    #[test]
    fn fixture_05_issue_81_foreign_nrpt_dns_override() {
        let mut raw = healthy_baseline();
        raw["checks"]["system_network"]["effective_dns"] = json!([
            {"namespace": ".googleapis.com", "servers": ["111.88.96.50", "111.88.96.51", "2a00:ab00::1"]},
            {"namespace": "gemini.google.com", "servers": ["111.88.96.50"]}
        ]);
        raw["checks"]["connection:gemini.google.com"]["status"] = json!("failed");
        raw["checks"]["connection:gemini.google.com"]["error_stage"] = json!("dns");

        let report = analyze(&raw);
        assert!(!report.healthy);
        assert_eq!(report.primary_zone, Some(Zone::UserEnvironment));
        let f = report
            .findings
            .iter()
            .find(|f| f.id == "foreign_nrpt_or_dns_override")
            .unwrap();
        assert_eq!(f.zone, Zone::UserEnvironment);
        assert!(f.title_ru.contains("111.88.96.50"));
    }

    #[test]
    fn fixture_06_issue_83_ru_relay_region_blocked_http_400() {
        let mut raw = healthy_baseline();
        raw["hosts"]["owned_entries"] = json!([
            {"host": "cloudcode-pa.googleapis.com", "ip": "31.31.207.68"},
            {"host": "daily-cloudcode-pa.googleapis.com", "ip": "31.31.207.68"},
            {"host": "aicode.googleapis.com", "ip": "31.31.207.68"},
            {"host": "cloudaicompanion.googleapis.com", "ip": "31.31.207.68"}
        ]);
        raw["checks"]["connection:daily-cloudcode-pa.googleapis.com"]["resolved"] =
            json!(["31.31.207.68"]);
        raw["checks"]["connection:daily-cloudcode-pa.googleapis.com"]["connected"] =
            json!("31.31.207.68:443");
        raw["checks"]["model_observation"]["state"] = json!("region_blocked");

        let report = analyze(&raw);
        assert!(!report.healthy);
        assert_eq!(report.primary_zone, Some(Zone::BypassBroken));
        let f = report
            .findings
            .iter()
            .find(|f| f.id == "geo_blocked_relay_or_region_refusal")
            .unwrap();
        assert_eq!(f.zone, Zone::BypassBroken);
        assert!(f.explanation_ru.contains("31.31.207.68"));

        // Verify newly added cf.dns-ai.ru RU relay (152.228.98.30) is also detected
        // and that GEOHIDE_PROXY_V4 has zero overlap with KNOWN_RU_RELAY_IPS.
        let mut raw_sprinthost = healthy_baseline();
        raw_sprinthost["hosts"]["owned_entries"] = json!([
            {"host": "daily-cloudcode-pa.googleapis.com", "ip": "152.228.98.30"}
        ]);
        let report_sprinthost = analyze(&raw_sprinthost);
        let f2 = report_sprinthost
            .findings
            .iter()
            .find(|f| f.id == "geo_blocked_relay_or_region_refusal")
            .unwrap();
        assert!(f2.explanation_ru.contains("152.228.98.30"));
        for seed in provider::GEOHIDE_PROXY_V4 {
            assert!(
                !provider::KNOWN_RU_RELAY_IPS.contains(seed),
                "GEOHIDE_PROXY_V4 must not contain KNOWN_RU_RELAY_IPS entry {seed}"
            );
        }
    }

    #[test]
    fn fixture_07_issue_88_self_binary_in_manual_paths() {
        let mut raw = healthy_baseline();
        raw["checks"]["manual_paths"] =
            json!({"status": "ok", "count": 1, "self_binary_saved": true});
        raw["checks"]["installations"]["installations"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "installation": 2,
                "discovery_source": "manual",
                "versions": [],
                "targets": [{
                    "component": "LanguageServer",
                    "patch_state": "Unknown",
                    "file_name": "antigravity-bypass-windows.exe",
                    "reason": "profile_mismatch"
                }]
            }));
        raw["last_attempt"] = json!({
            "status": "ok",
            "operation": "unlock",
            "outcome": "stopped",
            "first_error": {"step": "close_app", "reason": "application_open"}
        });

        let report = analyze(&raw);
        assert!(!report.healthy);
        let f = report
            .findings
            .iter()
            .find(|f| f.id == "self_binary_in_manual_paths")
            .unwrap();
        assert_eq!(f.zone, Zone::UserEnvironment);
        assert_eq!(f.severity, Severity::Critical);
        assert_eq!(f.fix, Some(FixAction::PruneSelfBinary));
        // Must NOT misclassify our own exe as an UpstreamClient unsupported version!
        assert!(!report
            .findings
            .iter()
            .any(|f| f.id == "unsupported_client_version"));
    }

    #[test]
    fn fixture_08_issue_91_dead_ide_endpoint_8585_and_stopped_service() {
        let mut raw = healthy_baseline();
        raw["checks"]["service"]["status"] = json!("registered_not_running");
        raw["checks"]["service"]["process_detected"] = json!(false);
        raw["checks"]["service"]["dns_port_responding"] = json!(false);
        raw["checks"]["service"]["health_port_responding"] = json!(false);
        raw["checks"]["proxy_environment"]["dead_local_proxy_detected"] = json!(true);
        raw["checks"]["proxy_environment"]["dead_local_proxies"] = json!([{
            "source": "ide_settings_json",
            "key": "jetski.cloudCodeUrl",
            "loopback_port": 8585,
            "product": "Antigravity"
        }]);
        raw["checks"]["model_observation"]["state"] = json!("dead_local_proxy");

        let report = analyze(&raw);
        assert!(!report.healthy);
        let proxy = report
            .findings
            .iter()
            .find(|f| f.id == "dead_local_proxy")
            .unwrap();
        assert_eq!(proxy.zone, Zone::UserEnvironment);
        assert!(proxy.title_ru.contains("8585"));
        assert_eq!(proxy.fix, Some(FixAction::CleanDeadLocalProxies));

        let svc = report
            .findings
            .iter()
            .find(|f| f.id == "service_not_healthy")
            .unwrap();
        assert_eq!(svc.zone, Zone::BypassBroken);
        assert_eq!(svc.fix, Some(FixAction::RefreshServiceRegistration));
    }

    #[test]
    fn fixture_09_issue_92_foreign_ag_dns_port_53_conflict_is_guided_only() {
        let mut raw = healthy_baseline();
        raw["checks"]["service"]["status"] = json!("port_53_conflict");
        raw["checks"]["service"]["process_detected"] = json!(false);
        raw["checks"]["service"]["dns_port_responding"] = json!(false);
        raw["checks"]["service"]["health_port_responding"] = json!(false);
        raw["checks"]["service"]["foreign_dns_on_port_53"] = json!(true);
        raw["checks"]["service"]["foreign_127_65_71_1_detected"] = json!(true);
        raw["checks"]["service"]["foreign_ag_dns_detected"] = json!(true);
        raw["checks"]["service"]["port_53_owners"] =
            json!(["ag_dns.exe [foreign:user_profile] (PID 4242)"]);

        let report = analyze(&raw);
        assert!(!report.healthy);
        assert_eq!(report.primary_zone, Some(Zone::UserEnvironment));
        let f = report
            .findings
            .iter()
            .find(|f| f.id == "port_53_conflict")
            .unwrap();
        assert_eq!(f.zone, Zone::UserEnvironment);
        assert_eq!(f.severity, Severity::Critical);
        let fix = f.fix.as_ref().unwrap();
        assert!(
            !fix.is_mutating(),
            "port 53 conflict must NEVER blindly kill foreign processes"
        );
        assert!(matches!(
            fix,
            FixAction::GuideForeignPort53 {
                foreign_127_65_71_1: true,
                ..
            }
        ));
    }

    #[test]
    fn fixture_10_issue_97_passthrough_direct_google_leak() {
        let mut raw = healthy_baseline();
        raw["os"] = json!("macos");
        raw["hosts"]["owned_entries"] = json!([
            {"host": "daily-cloudcode-pa.googleapis.com", "ip": "45.131.64.204"},
            {"host": "aicode.googleapis.com", "ip": "45.131.64.204"},
            {"host": "cloudaicompanion.googleapis.com", "ip": "45.131.64.204"}
        ]);
        raw["checks"]["dns_capabilities"]["providers"] = json!([
            {"provider": 1, "transport": "doh", "host": "cloudcode-pa.googleapis.com", "status": "PASSTHROUGH", "addresses": ["172.217.115.4"]},
            {"provider": 1, "transport": "doh", "host": "daily-cloudcode-pa.googleapis.com", "status": "substituted", "addresses": ["45.131.64.204"]}
        ]);
        raw["checks"]["connection:cloudcode-pa.googleapis.com"] = json!({
            "host": "cloudcode-pa.googleapis.com",
            "resolved": ["172.217.115.4"],
            "connected": "172.217.115.4:443",
            "used_ipv6": false,
            "looks_like_google": true,
            "http_status": 404,
            "status": "transport_available",
            "error_stage": null
        });

        let report = analyze(&raw);
        assert!(!report.healthy);
        assert_eq!(report.primary_zone, Some(Zone::BypassBroken));
        assert!(report
            .findings
            .iter()
            .any(|f| f.id == "direct_google_connection_leak" && f.zone == Zone::BypassBroken));
        assert!(report
            .findings
            .iter()
            .any(|f| f.id == "dns_provider_passthrough" && f.zone == Zone::BypassBroken));
    }

    #[test]
    fn fixture_11_issue_99_outdated_v301_and_google_ip_in_hosts() {
        let mut raw = healthy_baseline();
        raw["bypass_version"] = json!("3.0.1");
        raw["hosts"]["owned_entries"] = json!([
            {"host": "cloudcode-pa.googleapis.com", "ip": "172.217.116.4"},
            {"host": "daily-cloudcode-pa.googleapis.com", "ip": "45.131.64.204"},
            {"host": "aicode.googleapis.com", "ip": "45.131.64.204"},
            {"host": "cloudaicompanion.googleapis.com", "ip": "45.131.64.204"}
        ]);
        raw["checks"]["connection:cloudcode-pa.googleapis.com"]["resolved"] =
            json!(["172.217.116.4"]);
        raw["checks"]["connection:cloudcode-pa.googleapis.com"]["connected"] =
            json!("172.217.116.4:443");
        raw["checks"]["connection:cloudcode-pa.googleapis.com"]["looks_like_google"] = json!(true);

        let report = analyze(&raw);
        assert!(!report.healthy);
        assert!(report.update_available);
        assert_eq!(report.primary_zone, Some(Zone::BypassBroken));
        let hosts_fix = report
            .findings
            .iter()
            .find(|f| f.id == "hosts_direct_google_ip")
            .unwrap();
        assert_eq!(hosts_fix.zone, Zone::BypassBroken);
        assert_eq!(hosts_fix.fix, Some(FixAction::CleanGoogleIpsFromHosts));
        assert!(report
            .findings
            .iter()
            .any(|f| f.id == "outdated_bypass_version" && f.zone == Zone::UserEnvironment));
    }

    #[test]
    fn fixture_12_issue_101_account_verification_required() {
        let mut raw = healthy_baseline();
        raw["os"] = json!("macos");
        raw["architecture"] = json!("aarch64");
        raw["checks"]["model_observation"]["state"] = json!("verification_required");

        let report = analyze(&raw);
        assert!(report.healthy);
        assert!(report.is_account_only());
        assert_eq!(report.primary_zone, Some(Zone::GoogleAccount));
        assert_eq!(report.findings.len(), 1);
        assert_eq!(report.findings[0].id, "account_verification_required");
        assert_eq!(report.findings[0].fix, None);
    }

    #[test]
    fn fixture_13_issue_105_macos_root_owned_dir_and_healthy_daily_skip() {
        let mut raw = healthy_baseline();
        raw["os"] = json!("macos");
        raw["architecture"] = json!("aarch64");
        raw["hosts"]["owned_entries"] = json!([
            {"host": "daily-cloudcode-pa.googleapis.com", "ip": "45.131.64.204"},
            {"host": "aicode.googleapis.com", "ip": "45.131.64.204"},
            {"host": "cloudaicompanion.googleapis.com", "ip": "45.131.64.204"}
        ]);
        raw["checks"]["config_dir_permissions"] = json!({"status": "root_owned"});
        raw["checks"]["connection:cloudcode-pa.googleapis.com"] = json!({
            "host": "cloudcode-pa.googleapis.com",
            "resolved": [],
            "connected": null,
            "used_ipv6": false,
            "looks_like_google": false,
            "http_status": null,
            "status": "failed",
            "error_stage": "tls_or_certificate"
        });

        let report = analyze(&raw);
        assert!(!report.healthy);
        let perm = report
            .findings
            .iter()
            .find(|f| f.id == "config_dir_root_owned")
            .unwrap();
        assert_eq!(perm.zone, Zone::BypassBroken);
        assert_eq!(perm.fix, Some(FixAction::RepairLogDirPermissions));
        assert_eq!(
            FixAction::RepairLogDirPermissions.requires_admin(),
            cfg!(unix)
        );
        // Primary cloudcode-pa failure when daily is active & healthy must NOT produce false error.
        assert!(!report
            .findings
            .iter()
            .any(|f| f.id == "agent_connection_failed"));
    }

    #[test]
    fn safe_fixes_write_backups_before_mutating_files() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("manual-installations.json");
        let self_bin = dir.path().join("antigravity-bypass-windows.exe");
        let real_ide = dir.path().join("Antigravity IDE");
        let original = serde_json::to_vec_pretty(&vec![&self_bin, &real_ide]).unwrap();
        fs::write(&settings, &original).unwrap();

        let (removed, backup) = prune_self_binaries_at(&settings, dir.path()).unwrap();
        assert_eq!(removed, 1);
        let backup = backup.unwrap();
        assert_eq!(fs::read(&backup).unwrap(), original);
        let remaining: Vec<PathBuf> =
            serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
        assert_eq!(remaining, vec![real_ide]);

        let hosts_file = dir.path().join("hosts");
        let hosts_content = b"# BEGIN ANTIGRAVITY-BYPASS-RUSSIA\n172.217.116.4 cloudcode-pa.googleapis.com\n# END ANTIGRAVITY-BYPASS-RUSSIA\n127.0.0.1 localhost\n";
        fs::write(&hosts_file, hosts_content).unwrap();
        let (changed, hosts_backup) =
            clean_google_ips_from_hosts_at(&hosts_file, dir.path(), || {
                fs::write(&hosts_file, b"127.0.0.1 localhost\n").map_err(|e| e.to_string())
            })
            .unwrap();
        assert!(changed);
        assert_eq!(fs::read(hosts_backup.unwrap()).unwrap(), hosts_content);
        assert_eq!(fs::read(&hosts_file).unwrap(), b"127.0.0.1 localhost\n");
    }

    #[test]
    fn fixture_14_dead_foreign_nrpt_and_egress_fake_ip_wire_wave2_signals() {
        let mut raw = healthy_baseline();
        raw["checks"]["dead_foreign_nrpt"] = json!({
            "status": "ok",
            "count": 1,
            "backup_present": false,
            "rules": [{
                "dead_servers": ["111.88.96.50"],
                "overlapping_namespaces": [".googleapis.com"],
                "is_dead": true
            }]
        });
        raw["checks"]["egress"] = json!({
            "status": "ok",
            "vpn_active": true,
            "fake_ip_active": true
        });

        let report = analyze(&raw);
        assert!(!report.healthy);
        let nrpt = report
            .findings
            .iter()
            .find(|f| f.id == "foreign_nrpt_or_dns_override")
            .unwrap();
        assert_eq!(nrpt.zone, Zone::UserEnvironment);
        assert!(matches!(
            &nrpt.fix,
            Some(FixAction::DisableDeadForeignNrpt { count: 1, dead_servers })
            if dead_servers == &vec!["111.88.96.50".to_owned()]
        ));
        let fake_ip_finding = report
            .findings
            .iter()
            .find(|f| f.id == "tun_vpn_fake_ip" && f.zone == Zone::UserEnvironment)
            .unwrap();
        assert!(fake_ip_finding.title_ru.contains("240.x.x.x"));
        assert!(fake_ip_finding.explanation_ru.contains("240.0.0.0/4"));

        // Verify 240.1.1.1 resolved connection also triggers tun_vpn_fake_ip.
        let mut raw_240 = healthy_baseline();
        raw_240["checks"]["connection:daily-cloudcode-pa.googleapis.com"]["resolved"] =
            json!(["240.1.1.1"]);
        raw_240["checks"]["connection:daily-cloudcode-pa.googleapis.com"]["connected"] =
            json!("240.1.1.1:443");
        let report_240 = analyze(&raw_240);
        assert!(report_240.findings.iter().any(|f| f.id == "tun_vpn_fake_ip"
            && f.title_ru.contains("daily-cloudcode-pa.googleapis.com")));
    }

    #[test]
    fn fixture_15_agent_transport_failure_on_running_service_offers_relay_rotation() {
        let mut raw = healthy_baseline();
        raw["checks"]["connection:daily-cloudcode-pa.googleapis.com"]["status"] = json!("failed");
        raw["checks"]["connection:daily-cloudcode-pa.googleapis.com"]["error_stage"] =
            json!("tls_or_certificate");

        let report = analyze(&raw);
        assert!(!report.healthy);
        let f = report
            .findings
            .iter()
            .find(|f| f.id == "agent_connection_failed")
            .unwrap();
        assert_eq!(f.zone, Zone::BypassBroken);
        assert_eq!(f.fix, Some(FixAction::RotateActiveRelay));
    }

    #[test]
    fn fixture_16_issue_138_foreign_loopback_dns_flagged_and_our_pool_accepted() {
        // Every IP in our Windows relay loopback pool (127.0.0.53..=127.0.0.59) is accepted as ours.
        for our_ip in net::relay::LOOPBACK_POOL_RANGE {
            let mut raw = healthy_baseline();
            raw["checks"]["service"]["relay_listen_ip"] = json!(our_ip);
            raw["checks"]["system_network"]["effective_dns"] = json!([
                {"namespace": "cloudcode-pa.googleapis.com", "servers": [our_ip]},
                {"namespace": "gemini.google.com", "servers": [our_ip]}
            ]);
            let report = analyze(&raw);
            assert!(
                report.healthy,
                "expected our relay IP {our_ip} to be healthy, got: {:?}",
                report.findings
            );
            assert!(!report
                .findings
                .iter()
                .any(|f| f.id == "foreign_nrpt_or_dns_override"));
        }

        // Foreign loopback DNS (127.65.71.1, .2, .3 and Windows 127.0.0.1) in NRPT must be flagged
        // as foreign_nrpt_or_dns_override rather than misclassified as our own relay.
        for foreign_ip in ["127.65.71.1", "127.65.71.2", "127.65.71.3", "127.0.0.1"] {
            let mut raw = healthy_baseline();
            raw["checks"]["system_network"]["effective_dns"] = json!([
                {"namespace": ".googleapis.com", "servers": [foreign_ip]},
                {"namespace": "gemini.google.com", "servers": [foreign_ip]}
            ]);
            let report = analyze(&raw);
            assert!(
                !report.healthy,
                "expected foreign loopback {foreign_ip} to fail"
            );
            let f = report
                .findings
                .iter()
                .find(|f| f.id == "foreign_nrpt_or_dns_override")
                .unwrap_or_else(|| panic!("missing foreign_nrpt_or_dns_override for {foreign_ip}"));
            assert_eq!(f.zone, Zone::UserEnvironment);
            assert!(
                f.title_ru.contains(foreign_ip),
                "expected {foreign_ip} in title: {}",
                f.title_ru
            );
        }

        // A rule mixing our relay with a foreign loopback IP must still flag the foreign IP.
        let mut mixed = healthy_baseline();
        mixed["checks"]["system_network"]["effective_dns"] = json!([
            {"namespace": ".googleapis.com", "servers": ["127.0.0.53", "127.65.71.2"]}
        ]);
        let mixed_report = analyze(&mixed);
        let f = mixed_report
            .findings
            .iter()
            .find(|f| f.id == "foreign_nrpt_or_dns_override")
            .unwrap();
        assert!(f.title_ru.contains("127.65.71.2"), "{}", f.title_ru);
        assert!(!f.title_ru.contains("127.0.0.53"), "{}", f.title_ru);

        // macOS legitimately listens on 127.0.0.1, but 127.65.71.2 is still foreign there.
        let mut mac_ok = healthy_baseline();
        mac_ok["os"] = json!("macos");
        mac_ok["checks"]["service"]["relay_listen_ip"] = json!("127.0.0.1");
        mac_ok["checks"]["system_network"]["effective_dns"] = json!([
            {"namespace": "cloudcode-pa.googleapis.com", "servers": ["127.0.0.1"]}
        ]);
        let mac_ok_report = analyze(&mac_ok);
        assert!(
            mac_ok_report.healthy,
            "macOS 127.0.0.1 should remain healthy: {:?}",
            mac_ok_report.findings
        );

        let mut mac_foreign = mac_ok;
        mac_foreign["checks"]["system_network"]["effective_dns"] = json!([
            {"namespace": "cloudcode-pa.googleapis.com", "servers": ["127.65.71.2"]}
        ]);
        let mac_foreign_report = analyze(&mac_foreign);
        assert!(mac_foreign_report
            .findings
            .iter()
            .any(|f| f.id == "foreign_nrpt_or_dns_override" && f.title_ru.contains("127.65.71.2")));

        // relay_dns_port answers in 127.65.71.0/24 (not just .1) trigger port_53_conflict.
        for foreign_answer in ["127.65.71.1", "127.65.71.2", "127.65.71.3"] {
            let mut raw = healthy_baseline();
            raw["checks"]["relay_dns_port"] = json!({
                "status": "responding",
                "answers": [foreign_answer]
            });
            let report = analyze(&raw);
            let f = report
                .findings
                .iter()
                .find(|f| f.id == "port_53_conflict")
                .unwrap_or_else(|| panic!("missing port_53_conflict for answer {foreign_answer}"));
            assert!(matches!(
                f.fix,
                Some(FixAction::GuideForeignPort53 {
                    foreign_127_65_71_1: true,
                    ..
                })
            ));
        }

        // Foreign loopback NRPT alone must NOT make doctor treat our bypass as active
        // (e.g. when service is not_installed and hosts has no owned entries).
        let mut only_foreign = healthy_baseline();
        only_foreign["hosts"]["owned_entries"] = json!([]);
        only_foreign["checks"]["service"]["status"] = json!("not_installed");
        only_foreign["checks"]["system_network"]["effective_dns"] = json!([
            {"namespace": "cloudcode-pa.googleapis.com", "servers": ["127.65.71.2"]}
        ]);
        only_foreign["checks"]["connection:cloudcode-pa.googleapis.com"]["looks_like_google"] =
            json!(true);
        let only_foreign_report = analyze(&only_foreign);
        assert!(
            !only_foreign_report
                .findings
                .iter()
                .any(|f| f.id == "direct_google_connection_leak"),
            "foreign loopback DNS must not mark bypass_active=true"
        );
        assert!(only_foreign_report
            .findings
            .iter()
            .any(|f| f.id == "foreign_nrpt_or_dns_override" && f.title_ru.contains("127.65.71.2")));
    }

    #[test]
    fn compact_renderer_hides_codes_and_cidr_in_user_mode_but_preserves_them_in_report_mode() {
        let healthy = analyze(&healthy_baseline());
        let user_healthy = format_compact_lines(&healthy, false).join("\n");
        let report_healthy = format_compact_lines(&healthy, true).join("\n");
        assert!(
            user_healthy.contains("Results of verification"),
            "{user_healthy}"
        );
        assert!(user_healthy.contains("No problem found."), "{user_healthy}");
        assert!(!user_healthy.contains("AUTO-DOCTOR"), "{user_healthy}");
        assert!(
            report_healthy.contains("Auto-Doctor Results"),
            "{report_healthy}"
        );
        assert!(
            report_healthy.contains("No critical circumvention problems have been identified."),
            "{report_healthy}"
        );

        let mut raw = healthy_baseline();
        raw["checks"]["egress"] = json!({
            "status": "ok",
            "vpn_active": true,
            "fake_ip_active": true
        });
        let report = analyze(&raw);
        let user_out = format_compact_lines(&report, false).join("\n");
        let report_out = format_compact_lines(&report, true).join("\n");

        assert!(user_out.contains("Recommendations"), "{user_out}");
        assert!(!user_out.contains("[tun_vpn_fake_ip]"), "{user_out}");
        assert!(!user_out.contains("198.18.x.x"), "{user_out}");
        assert!(!user_out.contains("240.x.x.x"), "{user_out}");
        assert!(user_out.contains("VPN is active in TUN mode"), "{user_out}");

        assert!(report_out.contains("Auto-Doctor Results"), "{report_out}");
        assert!(report_out.contains("[tun_vpn_fake_ip]"), "{report_out}");
        assert!(report_out.contains("240.x.x.x"), "{report_out}");
    }
}

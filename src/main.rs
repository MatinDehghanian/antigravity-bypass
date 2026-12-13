mod core;
mod diagnostics;
mod doctor;
mod model_status;
mod net;
mod system;
mod ui;
mod update_check;

fn print_help() {
    println!(
        "ANTIGRAVITY-BYPASS-RUSSIA (v{})\n\
        Usage: antigravity-bypass-russia [COMMAND] [OPTIONS]\n\n\
        Commands:\n\
          unlock        Enable bypass (application files and DNS)\n\
          patch-files   Patch supported files [optional path]\n\
          dns           Configure SmartDNS / NRPT\n\
          tune          Tune the TCP stack (Window Auto-Tuning, 512 KB)\n\
          diagnostics   Check DNS, TLS certificates, and HTTP without signing in\n\
          doctor        Diagnose problems and apply safe fixes [--json | --fix]\n\
          report        Save diagnostics as JSON [optional directory]\n\
          rollback      Disable bypass and restore saved settings\n\
          status        Show current system status and exit\n\n\
        Options:\n\
          -h, --help    Show this help\n\
          -V, --version Show version\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    #[cfg(any(windows, unix))]
    if let Err(error) = system::user_context::initialize() {
        eprintln!("Unable to identify user profile: {error}");
        std::process::exit(1);
    }
    let args: Vec<String> = system::env::args().collect();
    let command = args.get(1).map(String::as_str).unwrap_or("");
    #[cfg(windows)]
    if command == system::windows_connect_launch::FLAG {
        let parameters = system::user_context::args_os().skip(2).collect::<Vec<_>>();
        if let Err(error) = system::windows_connect_launch::run(&parameters) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "linux")]
    if command == "--linux-dns-apply" {
        if args.len() != 2 {
            std::process::exit(2);
        }
        if unsafe { libc::geteuid() } != 0 {
            std::process::exit(1);
        }
        if let Err(error) = net::apply_linux_dns_on_service_start() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if command == "--endpoint-session" {
        if let Err(error) = core::endpoint_session::restore() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if command == system::FORWARDER_FLAG {
        net::detach_console();
        if let Err(e) = net::run_dns_relay() {
            net::log_fatal(&e);
            std::process::exit(1);
        }
        return;
    }
    ui::init_terminal();
    if matches!(command, "-h" | "--help" | "help") {
        print_help();
        return;
    }
    if matches!(command, "-V" | "--version" | "version") {
        println!("antigravity-bypass-russia v{}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if command.is_empty() && args.len() > 1 {
        eprintln!("Unexpected arguments. See --help.");
        std::process::exit(2);
    }
    if !matches!(
        command,
        "" | "status"
            | "diagnostics"
            | "doctor"
            | "report"
            | "unlock"
            | "patch-files"
            | "dns"
            | "rollback"
            | "restore"
            | "tune"
            | "--tune"
    ) {
        eprintln!("Unknown command: {command}");
        std::process::exit(2);
    }
    if args.len()
        > if matches!(
            command,
            "patch-files" | "rollback" | "restore" | "report" | "doctor"
        ) {
            3
        } else {
            2
        }
    {
        eprintln!("Unexpected arguments. See --help.");
        std::process::exit(2);
    }
    if command == "status" {
        ui::dashboard::print_dashboard();
        return;
    }
    if command == "doctor" {
        let option = args.get(2).map(String::as_str);
        let (json_output, apply_fixes) = match option {
            None => (false, false),
            Some("--json") => (true, false),
            Some("--fix") => (false, true),
            Some(other) => {
                eprintln!("Unknown option for doctor: {other}. Use --json or --fix");
                std::process::exit(2);
            }
        };
        let ok = ui::menu::handle_doctor(json_output, apply_fixes);
        std::process::exit(if ok { 0 } else { 1 });
    }
    if command == "diagnostics" {
        let ok = ui::menu::handle_diagnostics();
        std::process::exit(if ok { 0 } else { 1 });
    }
    if command == "report" {
        let directory = args.get(2).map(std::path::Path::new);
        let ok = ui::menu::handle_save_diagnostics(directory);
        std::process::exit(if ok { 0 } else { 1 });
    }
    system::ensure_admin();
    if !system::check_single_instance() {
        eprintln!("Another roundabout operation is already under way.");
        std::process::exit(1);
    }
    let ok = match command {
        "unlock" => ui::menu::handle_unlock_all(),
        "patch-files" => ui::menu::handle_patch_files_only(),
        "dns" => ui::menu::handle_dns_only(),
        "rollback" | "restore" => ui::menu::handle_rollback(),
        "tune" | "--tune" => match net::socket::tune_os_network_stack() {
            Ok(logs) => {
                for log in logs {
                    println!("{log}");
                }
                println!("{}", net::socket::get_os_network_status());
                true
            }
            Err(e) => {
                eprintln!("{e}");
                false
            }
        },
        _ => {
            ui::run_app();
            true
        }
    };
    std::process::exit(if ok { 0 } else { 1 });
}

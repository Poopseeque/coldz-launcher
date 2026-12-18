// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // 0.4.0: the copy started as administrator writes the sign-in block into the hosts file (src/hosts.rs); 0.5.7: with
    // --coldz-watch it stays until the launcher closes and takes the block out itself. Before Tauri: the
    // single-instance plugin would otherwise hand the arguments to the running launcher and quit.
    let args: Vec<String> = std::env::args().collect();
    // 0.9.9 (src/helper.rs): what the scheduled task runs (elevated, no prompt). First and only by the first word: the
    // task's action is `--coldz-task $(Arg0)` and any program of the user may choose `$(Arg0)`; a `--coldz-hosts` or
    // `--coldz-net` inside it must never be looked at (task_main refuses anything but six strict words)
    if args.get(1).map(String::as_str) == Some("--coldz-task") {
        std::process::exit(coldz_launcher_lib::task_main(&args[2..]));
    }
    if let Some(i) = args.iter().position(|a| a == "--coldz-hosts") {
        std::process::exit(coldz_launcher_lib::hosts_main(&args[i + 1..]));
    }
    // 0.9.9: the elevated copy that takes the permission back; the uninstaller's hook that asks for it
    if args.len() == 2 && args[1] == "--coldz-uninstall" {
        std::process::exit(coldz_launcher_lib::uninstall_main());
    }
    if args.len() == 2 && args[1] == "--coldz-helper-remove" {
        std::process::exit(coldz_launcher_lib::helper_remove_main());
    }
    // 0.6.0: the copy started as administrator runs winws for «Помощь со связью» (src/zapret.rs) until the launcher closes
    if let Some(i) = args.iter().position(|a| a == "--coldz-net") {
        std::process::exit(coldz_launcher_lib::net_main(&args[i + 1..]));
    }
    coldz_launcher_lib::run()
}

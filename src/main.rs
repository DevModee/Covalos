#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agent_bridge;
mod agent_gate;
mod agent_provider;
mod agents_runtime;
mod assistant;
mod brand;
mod cloud;
mod editor;
mod library;
mod luma;
mod paths;
mod process;
mod remote_bridge;
mod runtime_install;
mod updater;
mod vde_control;
mod workspace;

use eframe::egui;

fn main() -> eframe::Result {
    if std::env::args().nth(1).as_deref() == Some("--antigravity-auth-url") {
        agent_provider::report_antigravity_browser_url();
    }
    if std::env::args().nth(1).as_deref() == Some("--agent-hook") {
        if let Err(error) = agent_bridge::hook_entry() {
            eprintln!("{} hook: {error}", brand::NAME);
        }
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--agent-gate") {
        // PreToolUse approval gate for agent sessions started by COVALOS.
        let args: Vec<String> = std::env::args().skip(2).collect();
        if let Err(error) = agent_gate::hook_entry(&args) {
            eprintln!("{} gate: {error}", brand::NAME);
        }
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--library") {
        // Structured Library Studio tools for agents; prints JSON and exits.
        let args: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(library::tool_main(&args));
    }
    if std::env::args().nth(1).as_deref() == Some("ctl") {
        let args: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(vde_control::ctl_main(&args));
    }
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        std::process::exit(vde_control::mcp_main());
    }
    #[cfg(windows)]
    register_windows_editor();
    let mut automation = false;
    let mut root = None;
    for arg in std::env::args_os().skip(1) {
        if arg == "--automation" {
            automation = true;
        } else if root.is_none() {
            root = Some(std::path::PathBuf::from(arg));
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(brand::TITLE)
            .with_icon(brand::window_icon())
            .with_inner_size([1390.0, 860.0])
            .with_decorations(false)
            .with_min_inner_size([800.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        editor::TITLE,
        options,
        Box::new(move |cc| {
            let mut app = editor::Editor::from_preferences(&cc.egui_ctx, root);
            if automation {
                app.enable_vde_automation(&cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(windows)]
fn register_windows_editor() {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows_sys::w;

    // The installer checks this process-lifetime handle, including before the
    // editor has a window. The shell ID matches the installed shortcuts.
    unsafe {
        CreateMutexW(std::ptr::null(), 0, w!("Local\\Covalos.IDE.Running"));
        SetCurrentProcessExplicitAppUserModelID(w!("Covalos.IDE"));
    }
}

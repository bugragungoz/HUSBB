#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! HUSBB - Hantek DSO2D15 USB Bridge.
//!
//! The command-line options (mainly for automation and testing) are in [`USAGE`].
//!
//! Graphics: on Windows Direct3D 12, then Vulkan; Metal on macOS; Vulkan, then OpenGL elsewhere.
//! OpenGL is never probed on Windows: on some laptops with AMD graphics, merely loading the AMD
//! OpenGL driver (atio6axx.dll) crashes the process. `WGPU_BACKEND=vulkan|dx12|metal|gl` forces one.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu::Backends;
use husbb::single::{self, Instance, Start};
use husbb::update;

mod ui;

/// What `HUSBB --help` prints.
const USAGE: &str = "\
Usage: HUSBB [options] [file]

  <file>                       open a session (.husbb), a setup (.ron), a figure (.husbbfig, .husbbpage) or
                               data (CSV, TXT, an LTspice export), as \"Open with\" does
  --demo                       simulated scope, nothing sent over USB
  --resource <VISA name>       use this scope instead of the first one found
  --view time|split|fft|xy|graphs|bode|figure|editor
                               start in this view (split: time + FFT, editor: the wave editor)
  --dock scope|analysis|measure|generator|record
                               start with this side panel tab
  --bottom measurements|trend|decode
                               start with this tab under the screen
  --cursors track|voltage      start with cursors shown
  --set key=value              start with a setting, for example
                                 theme=bugra|bugra-light|lab|hantek|graphite|midnight|paper
                                 harmonics=on, orders=10|25|50, f0=<Hz>
                                 harmlevel=percent|rms|db|watts
                                 setup=<file.ron>, session=<file.husbb>
                                 remote=on|<port>   (scripts over TCP, see docs/REMOTE.md)
                                 mathf=<formula>, mathunit=<unit>
                                 gate=record|screen|cursors, cycles=on
                                 limit=<row>:<low>:<high>
                                 name1=<name>, name2=<name>, namem=<name>
                                 link=off, bode=run
                                 open=help|settings|commands
  --screenshot <file.png>      save the window after --after seconds (default 8) and quit
  --help, --version            this text, the version

Environment: HUSBB_VISA=<path> selects the VISA library; WGPU_BACKEND=vulkan|dx12|metal|gl
selects the graphics; HUSBB_PERF=1 logs the frame times every 5 seconds.";

/// The text for `--help` or `--version`, when one of them is given.
fn info_text() -> Option<String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let title = format!("HUSBB {} - Hantek DSO2D15 USB Bridge", env!("CARGO_PKG_VERSION"));
    if args.iter().any(|a| matches!(a.as_str(), "--help" | "-h" | "/?")) {
        Some(format!("{title}\n\n{USAGE}"))
    } else if args.iter().any(|a| matches!(a.as_str(), "--version" | "-V")) {
        Some(title)
    } else {
        None
    }
}

/// Prints `text` for the person who typed the command. A windows app has no console of its own:
/// it borrows the one it was started from, or shows the text in a dialog.
fn print_info(text: &str) {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: a plain Win32 call without pointers
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
            let _ = rfd::MessageDialog::new().set_title("HUSBB").set_description(text).show();
            return;
        }
    }
    println!("{text}");
}

/// Graphics backends tried in turn when `WGPU_BACKEND` names none.
fn default_backends() -> Vec<Backends> {
    if cfg!(windows) {
        vec![Backends::DX12, Backends::VULKAN]
    } else if cfg!(target_os = "macos") {
        vec![Backends::METAL]
    } else {
        vec![Backends::VULKAN, Backends::GL]
    }
}

fn backend_name(b: Backends) -> &'static str {
    if b == Backends::DX12 {
        "Direct3D 12"
    } else if b == Backends::VULKAN {
        "Vulkan"
    } else if b == Backends::METAL {
        "Metal"
    } else if b == Backends::GL {
        "OpenGL"
    } else {
        "the chosen graphics"
    }
}

/// Where logs and crash reports go (next to the saved settings).
fn data_dir() -> Option<PathBuf> {
    let dir = eframe::storage_dir(ui::APP_NAME)?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn init_logging() {
    let mut b = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    // a windows app has no console: log to a file (the automation runs keep stderr)
    if cfg!(not(debug_assertions))
        && std::env::args().all(|a| a != "--screenshot")
        && let Some(file) = data_dir().and_then(|d| std::fs::File::create(d.join("husbb.log")).ok())
    {
        b.target(env_logger::Target::Pipe(Box::new(file)));
    }
    b.init();
}

/// Shows an error the user can read, since there is no console.
fn report_error(title: &str, text: &str) {
    log::error!("{title}: {text}");
    let mut msg = text.to_string();
    if let Some(d) = data_dir() {
        msg += &format!("\n\nDetails were saved in {}", d.display());
    }
    let _ = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(title).set_description(msg).show();
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let text = format!("{info}\n\n{}", std::backtrace::Backtrace::force_capture());
        if let Some(d) = data_dir()
            && let Ok(mut f) = std::fs::File::create(d.join("crash.txt"))
        {
            let _ = writeln!(f, "HUSBB {} crashed at {}\n{text}", env!("CARGO_PKG_VERSION"), chrono::Local::now());
        }
        report_error("HUSBB stopped", &format!("Something went wrong and HUSBB has to close.\n\n{info}"));
    }));
}

fn native_options(backends: Backends) -> eframe::NativeOptions {
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title(ui::window_title())
        .with_app_id(ui::APP_NAME)
        .with_inner_size([1440.0, 880.0])
        // (a 15" laptop at 150 % has 1280 x 720 of these, less the taskbar)
        .with_min_inner_size([960.0, 600.0]);
    // the toolbar is the title bar and the window fills the screen (both can be switched off in
    // Settings, which are read once the window is there); pictures for the manual have neither
    if !takes_picture() {
        viewport = viewport.with_decorations(!ui::OWN_FRAME).with_maximized(true);
    }
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends;
    eframe::NativeOptions { viewport, wgpu_options: WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..Default::default() }, ..Default::default() }
}

fn run(backends: Backends, instance: Option<Arc<Instance>>) -> eframe::Result {
    let opts = ui::options_from_args();
    eframe::run_native(ui::APP_NAME, native_options(backends), Box::new(move |cc| Ok(Box::new(ui::HusbbApp::new(cc, opts, instance)))))
}

/// Automation: a picture of the window is saved, then HUSBB quits.
fn takes_picture() -> bool {
    std::env::args().any(|a| a == "--screenshot")
}

/// HUSBB runs once: two copies would fight over the scope's USB connection, the settings and the
/// log. A second start brings the window that is there to the front, with the files it was given.
/// `Err`: there is nothing left to do for this one.
fn only_copy() -> Result<Option<Arc<Instance>>, ()> {
    // that runs beside the window
    if takes_picture() {
        return Ok(None);
    }
    let Some(dir) = data_dir() else { return Ok(None) };
    // the version before this one, which started it, is about to end
    if std::env::args().any(|a| a == update::AFTER) {
        single::wait_until_none(&dir, "husbb", Duration::from_secs(20));
    }
    match single::start(&dir, "husbb", &ui::options_from_args().open, Duration::from_secs(10)) {
        Ok(Start::First(i)) => Ok(Some(Arc::new(i))),
        Ok(Start::HandedOver) => {
            println!("HUSBB is already running: its window was brought to the front.");
            Err(())
        }
        Ok(Start::NoAnswer) => {
            let _ = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Info)
                .set_title("HUSBB is already running")
                .set_description("HUSBB is already running but does not answer. Look for an open file dialog of it, or end it and start it again.")
                .show();
            Err(())
        }
        // no locks in this folder: better two copies than none
        Err(e) => {
            eprintln!("cannot tell whether HUSBB runs already: {e}");
            Ok(None)
        }
    }
}

/// `HUSBB --apply-update <msi> <exe>`: a copy of the program finishes an update, see [`update`].
/// `None` when this start is not that.
fn finish_update() -> Option<()> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let [_, msi, exe] = args.as_slice() else { return None };
    if args[0] != update::APPLY {
        return None;
    }
    if let Some(dir) = data_dir() {
        single::wait_until_none(&dir, "husbb", Duration::from_secs(60));
    }
    if let Err(e) = update::apply(std::path::Path::new(msi), std::path::Path::new(exe)) {
        let _ = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title("HUSBB").set_description(e).show();
    }
    Some(())
}

fn main() {
    ui::STARTED.get_or_init(std::time::Instant::now);
    if finish_update().is_some() {
        return;
    }
    if let Some(text) = info_text() {
        print_info(&text);
        return;
    }
    // (before the log: a second start must not empty the first one's)
    let Ok(instance) = only_copy() else { return };
    init_logging();
    install_panic_hook();
    // an explicit WGPU_BACKEND wins
    let tries: Vec<Backends> = match Backends::from_env() {
        Some(b) => vec![b],
        None => default_backends(),
    };
    let names: Vec<&str> = tries.iter().map(|b| backend_name(*b)).collect();
    let mut last = None;
    for b in tries {
        log::info!("starting with graphics backends {b:?}");
        match run(b, instance.clone()) {
            Ok(()) => return,
            Err(e) => {
                log::warn!("graphics backends {b:?} failed: {e}");
                last = Some(e);
            }
        }
    }
    if let Some(e) = last {
        report_error(
            "HUSBB could not start",
            &format!("No usable graphics ({}) was found.\n\n{e}\n\nUpdating the graphics driver usually fixes this.", names.join(" or ")),
        );
    }
}

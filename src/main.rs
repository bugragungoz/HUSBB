#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! HUSBB - Hantek DSO2D15 USB Bridge.
//!
//! Options (for automation and testing):
//!   --demo                       simulated scope, nothing sent over USB
//!   --resource <VISA name>       use this scope instead of the first one found
//!   --view time|split|fft|xy|graphs|editor   start in this view
//!   --dock scope|analysis|measure|generator|record
//!   --bottom measurements|trend|decode
//!   --cursors track|voltage      start with cursors shown
//!   --set key=value              e.g. math=sub, persist=on, mode=avg, window=flattop
//!   --screenshot <file.png>      save the window after --after seconds (default 8), then quit
//!                                (settings are not saved in this mode)
//!
//! Graphics: Direct3D 12, then Vulkan. OpenGL is never probed: on some laptops with AMD
//! graphics, merely loading the AMD OpenGL driver (atio6axx.dll) crashes the process.
//! `WGPU_BACKEND=vulkan|dx12` forces one.

use std::io::Write as _;
use std::path::PathBuf;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu::Backends;

mod ui;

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
        .with_title(format!("{} - Hantek {} USB Bridge", ui::APP_NAME, ui::MODEL))
        .with_app_id(ui::APP_NAME)
        .with_inner_size([1440.0, 880.0])
        .with_min_inner_size([1180.0, 760.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends;
    eframe::NativeOptions {
        viewport,
        wgpu_options: WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..Default::default() },
        ..Default::default()
    }
}

fn run(backends: Backends) -> eframe::Result {
    let opts = ui::options_from_args();
    eframe::run_native(ui::APP_NAME, native_options(backends), Box::new(move |cc| Ok(Box::new(ui::HusbbApp::new(cc, opts)))))
}

fn main() {
    init_logging();
    install_panic_hook();
    // an explicit WGPU_BACKEND wins; otherwise Direct3D 12 with Vulkan as the fallback
    let tries: Vec<Backends> = match Backends::from_env() {
        Some(b) => vec![b],
        None => vec![Backends::DX12, Backends::VULKAN],
    };
    let mut last = None;
    for b in tries {
        log::info!("starting with graphics backends {b:?}");
        match run(b) {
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
            &format!("No usable graphics (Direct3D 12 or Vulkan) was found.\n\n{e}\n\nUpdating the graphics driver usually fixes this."),
        );
    }
}

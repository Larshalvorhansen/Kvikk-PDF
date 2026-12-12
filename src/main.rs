mod app;
mod backend;
mod ipc;
mod layout;
#[cfg(target_os = "macos")]
mod macos;
mod model;
mod platform;
mod synctex;

#[cfg(not(target_os = "macos"))]
use app::KvikkApp;
use eframe::egui;
use std::path::PathBuf;

fn native_options() -> eframe::NativeOptions {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo.png"))
        .expect("assets/logo.png must be a valid PNG");

    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("kvikk pdf")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([720.0, 480.0])
            .with_icon(icon),
        ..Default::default()
    }
}

/// `kvikk --synctex-forward LINE:COL:FILE.tex FILE.pdf` hands a forward search
/// to the running Kvikk (starting one if needed) and exits. Otherwise this
/// starts listening for such requests and returns the PDF to open, if any.
fn startup() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match ipc::parse_forward_args(&args) {
        Ok(Some(request)) => match ipc::send_or_launch(&request) {
            Ok(()) => std::process::exit(0),
            Err(err) => {
                eprintln!("kvikk: {err}");
                std::process::exit(1);
            }
        },
        Ok(None) => {
            ipc::start_server();
            std::env::args_os().nth(1).map(PathBuf::from)
        }
        Err(err) => {
            eprintln!("kvikk: {err}");
            std::process::exit(2);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() -> eframe::Result {
    let startup_path = startup();
    eframe::run_native(
        "kvikk pdf",
        native_options(),
        Box::new(move |cc| Ok(Box::new(KvikkApp::new(cc, startup_path)))),
    )
}

#[cfg(target_os = "macos")]
fn main() -> eframe::Result {
    let startup_path = startup();
    macos::run(startup_path, native_options())
}

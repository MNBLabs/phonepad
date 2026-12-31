//! PhonePad Windows companion.
//!
//! The window is a *reader* of `pp-core`'s shared state. It never sits in the
//! input path — if this UI froze completely, the controller would keep working.

// No console window behind the GUI in release builds. Debug keeps it so that
// panics and logs are visible while developing.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod brand;
mod editor;
mod elevate;
mod files;
mod firewall;
mod home;
mod netprofile;
mod pad;
mod sponsor;
mod startup;
mod testrun;
mod xinput;

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{self, RichText};
use pp_core::layout::Layout;
use pp_core::server::{Core, MAX_PLAYERS};
use pp_core::store;

use brand::{BAD, GOOD, INK, INK2 as DIM, WARN};
use startup::Startup;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> eframe::Result {
    // The elevated copy started by "Trust this network" does that one thing
    // and exits, before any window or socket exists.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(elevate::TRUST_NETWORK) {
        std::process::exit(trust_network(args.get(2).map(String::as_str)));
    }

    let title = format!("PhonePad Companion {VERSION}");
    let Some(_only) = startup::only_one(&title) else {
        return Ok(());
    };
    startup::follow_the_file();
    let minimised = args.iter().any(|a| a == startup::MINIMISED);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            // Wide enough for the layout editor: a phone on its side with a
            // column either side of it.
            .with_inner_size([1040.0, 760.0])
            .with_min_inner_size([940.0, 600.0])
            .with_title(&title)
            .with_icon(Arc::new(brand::icon())),
        ..Default::default()
    };

    eframe::run_native(
        "PhonePad Companion",
        options,
        Box::new(|cc| {
            brand::install(&cc.egui_ctx);
            // Started by Windows, so nobody asked to see it. A command rather
            // than a builder setting: eframe has no such setting.
            if minimised {
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            Ok(Box::new(App::new()))
        }),
    )
}

/// Runs elevated. Marks one network private and makes sure PhonePad's
/// private-network rule exists, because on a PC where PhonePad was only ever
/// allowed on public networks, making the network private would otherwise
/// trade one block for another. Exit codes: 0 done, 2 bad argument, 3 the
/// category could not be changed, 4 the rule could not be added.
fn trust_network(arg: Option<&str>) -> i32 {
    let Some(id) = arg.and_then(netprofile::parse_guid) else {
        return 2;
    };
    if netprofile::mark_trusted(id).is_err() {
        return 3;
    }
    let (config, _) = store::load_from(&store::config_path());
    match firewall::add_rule_elevated(config.discovery_port, config.input_port) {
        Ok(()) => 0,
        Err(_) => 4,
    }
}

/// What a "Trust this network" click is doing, read by the window each frame.
#[derive(Clone)]
enum TrustJob {
    Running(String),
    Done(String),
    Failed(String),
}

/// Where in the window somebody is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Layouts,
    Test,
}

/// The app's Standard layout, for drawing a controller before any phone has
/// described its own. Exported from the app; a test there would notice if the
/// format moved on without it.
fn standard_layout() -> Layout {
    Layout::from_file(include_str!("../assets/standard.phonepad"))
        .expect("the bundled layout is valid")
}

struct App {
    core: Option<Core>,
    tab: Tab,
    /// Whose phone Layouts and Test are about.
    player: usize,
    editor: editor::Editor,
    test: testrun::TestRun,
    startup: Startup,
    startup_error: Option<String>,
    show_rejects: bool,
    /// Set once the close button has been redirected to a minimise, so the
    /// reason can be shown rather than the window just refusing to close.
    minimised_note: bool,
    /// Refreshed by a background thread every few seconds; see netprofile.rs.
    networks: Arc<Mutex<netprofile::Report>>,
    /// Ask that thread for a fresh report now, e.g. right after a change.
    refresh_networks: Sender<()>,
    trust: Arc<Mutex<Option<TrustJob>>>,
    sponsor: sponsor::Strip,
}

impl App {
    fn new() -> Self {
        let core = Core::start();
        let (discovery, input) = core
            .shared
            .config
            .lock()
            .map(|c| (c.discovery_port, c.input_port))
            .unwrap_or((pp_protocol::DISCOVERY_PORT, pp_protocol::INPUT_PORT));

        let networks = Arc::new(Mutex::new(netprofile::Report::default()));
        let (refresh_networks, wake) = mpsc::channel::<()>();
        {
            let networks = Arc::clone(&networks);
            let exe = std::env::current_exe().unwrap_or_default();
            // A network can be joined or reclassified at any moment, so this
            // keeps looking; it is a reader on its own thread, like the window.
            let _ = std::thread::Builder::new()
                .name("pp-networks".into())
                .spawn(move || loop {
                    let report = netprofile::report(&exe, &[discovery, input]);
                    if let Ok(mut n) = networks.lock() {
                        *n = report;
                    }
                    match wake.recv_timeout(Duration::from_secs(4)) {
                        Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                });
        }

        Self {
            core: Some(core),
            tab: Tab::Home,
            player: 0,
            editor: editor::Editor::new(),
            test: testrun::TestRun::default(),
            startup: startup::state(),
            startup_error: None,
            show_rejects: false,
            minimised_note: false,
            networks,
            refresh_networks,
            trust: Arc::new(Mutex::new(None)),
            sponsor: sponsor::Strip::start(format!("PhonePad-Companion/{VERSION}")),
        }
    }

    fn core(&self) -> &Core {
        self.core.as_ref().expect("core is present until shutdown")
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 10 Hz is plenty for reading numbers and keeps the UI near-idle. The
        // other tabs show things moving.
        let shared = self.core().shared.clone();
        let stats = shared.stats.snapshot();
        let moving = stats.connected && self.tab != Tab::Home;
        ctx.request_repaint_after(Duration::from_millis(if moving { 16 } else { 100 }));
        let status = shared.status_snapshot();

        // Follow the phone that is there. With both, stay with the one chosen.
        if !shared.player(self.player).connected {
            if let Some(i) = (0..MAX_PLAYERS).find(|i| shared.player(*i).connected) {
                self.player = i;
            }
        }

        let header = egui::Frame::new()
            .fill(brand::PAPER)
            .inner_margin(egui::Margin::symmetric(20, 0));
        egui::TopBottomPanel::top("header")
            .frame(header)
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                    brand::mark(ui.painter(), rect.min, 22.0, INK);
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("PhonePad")
                            .family(brand::display())
                            .size(22.0)
                            .color(INK),
                    );
                    ui.add_space(14.0);
                    for (text, tab) in [
                        ("Home", Tab::Home),
                        ("Layouts", Tab::Layouts),
                        ("Test", Tab::Test),
                    ] {
                        if brand::tab(ui, text, self.tab == tab).clicked() {
                            self.tab = tab;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let here: Vec<usize> = (0..MAX_PLAYERS)
                            .filter(|i| shared.player(*i).connected)
                            .collect();
                        if self.tab != Tab::Home && here.len() > 1 {
                            for i in here.into_iter().rev() {
                                let on = self.player == i;
                                let text = format!("Player {}", i + 1);
                                if brand::tab(ui, &text, on).clicked() {
                                    self.player = i;
                                }
                            }
                        }
                    });
                });
                ui.add_space(10.0);
            });

        // Closing the window unplugs the virtual pad. With a phone connected
        // that is almost never what the X button was meant to do — it is a
        // controller disappearing mid-game. Minimise instead, and leave an
        // explicit way to actually quit.
        if ctx.input(|i| i.viewport().close_requested()) && stats.connected {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            self.minimised_note = true;
        }

        // The sponsor strip has its own panel, added before the central one,
        // so the layout reserves its height and the content above scrolls
        // instead of ever running underneath it.
        self.sponsor_strip(ctx);

        if self.tab == Tab::Layouts {
            let player = self.player;
            let core = self.core.as_ref().expect("core is present until shutdown");
            self.editor.show(ctx, core, player);
            return;
        }

        let body = egui::Frame::new()
            .fill(brand::PAPER)
            .inner_margin(egui::Margin::symmetric(20, 12));
        egui::CentralPanel::default().frame(body).show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(self.tab == Tab::Home)
                .show(ui, |ui| {
                    if self.tab == Tab::Test {
                        let player = self.player;
                        let core = self.core.as_ref().expect("core is present until shutdown");
                        if let Some(tab) = self.test.show(ui, core, player) {
                            self.tab = tab;
                        }
                    } else {
                        self.home(ui, &shared, &status, &stats);
                    }
                });
        });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Explicit shutdown so the virtual pad is unplugged and released rather
        // than left to process teardown.
        if let Some(core) = self.core.take() {
            core.shutdown();
        }
    }
}

impl App {
    fn home(
        &mut self,
        ui: &mut egui::Ui,
        shared: &pp_core::Shared,
        status: &pp_core::Status,
        stats: &pp_core::StatsSnapshot,
    ) {
        self.headline(ui, status, stats);
        ui.add_space(20.0);
        self.pairing_section(ui, shared);
        ui.add_space(20.0);
        if self.blocked_section(ui, shared) {
            ui.add_space(20.0);
        }
        self.connection_section(ui, shared);
        ui.add_space(20.0);
        self.devices_section(ui, shared);
        ui.add_space(20.0);
        self.virtual_controller_section(ui, status);
        ui.add_space(20.0);
        self.startup_section(ui);
        ui.add_space(20.0);

        if self.minimised_note {
            ui.label(
                RichText::new(
                    "PhonePad stays running while a phone is connected, so closing this window \
                     only hides it. Use Disconnect, then close, to stop it.",
                )
                .color(DIM)
                .small(),
            );
            ui.add_space(12.0);
        }

        // Diagnostics, network and the log are read when something is wrong.
        // Everything above is acted on.
        brand::hairline(ui);
        ui.add_space(8.0);
        let advanced = RichText::new("Advanced")
            .family(brand::display())
            .size(16.0)
            .color(INK);
        egui::CollapsingHeader::new(advanced)
            .default_open(false)
            .show(ui, |ui| {
                ui.add_space(8.0);
                self.diagnostics_section(ui, stats);
                ui.add_space(20.0);
                self.network_section(ui, status, shared);
                ui.add_space(20.0);
                self.log_section(ui, shared);
            });
    }

    /// A sentence, not a status token. Someone who has just installed this
    /// needs to know whether it is working and what to do if not; "STALLED"
    /// answers neither.
    fn headline(
        &self,
        ui: &mut egui::Ui,
        status: &pp_core::Status,
        stats: &pp_core::StatsSnapshot,
    ) {
        let playing = (0..MAX_PLAYERS)
            .filter(|i| self.core().shared.player(*i).connected)
            .count();
        let (headline, detail, colour) = if !status.backend_ready {
            (
                "No controller driver",
                "Install ViGEmBus, then restart PhonePad. See Virtual controller below.",
                BAD,
            )
        } else if stats.neutralised && playing < 2 {
            (
                "Controls released",
                "The phone stopped sending. Everything is held at neutral until it comes back.",
                WARN,
            )
        } else if playing > 1 {
            (
                "Two players connected",
                "Each phone is its own controller. You can leave this window minimised.",
                GOOD,
            )
        } else if stats.connected {
            (
                "Connected",
                "Windows is receiving your controller. You can leave this window minimised.",
                GOOD,
            )
        } else {
            (
                "Waiting for your phone",
                "Open PhonePad on your phone and tap this PC. Both need to be on the same Wi-Fi, \
                 or this PC on the phone's hotspot or USB tethering.",
                DIM,
            )
        };
        ui.horizontal(|ui| {
            // Painted rather than a bullet character: egui's bundled font has
            // no U+25CF and renders it as a missing-glyph box.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 5.0, colour);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(headline)
                        .family(brand::display())
                        .color(colour)
                        .size(19.0),
                );
                ui.label(RichText::new(detail).color(DIM));
            });
        });
    }
}

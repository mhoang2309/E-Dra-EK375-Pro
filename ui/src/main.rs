//! EK375 Pro desktop UI: pixel-faithful reimplementation of the E-Dra driver app.
//! Device I/O runs in one background service (live.rs): live 0xF5 mirror on screen 04, time sync
//! and system settings. Writes are dry-run (logged, not sent) while `live::DRY_RUN_DEFAULT` is on.
//! Layout is absolute, in the original 1200x720 design pixels.
//!
//! Usage:
//!   ek375-ui                                   run the app (device service on)
//!   ek375-ui --no-device                       run without the device service
//!   ek375-ui --tray                            start hidden in the tray (Windows sign-in entry)
//!   ek375-ui --screenshot ... --live           screenshot with the live mirror (service off otherwise)
//!   EK375_DRY_RUN=0|1                          override the dry-run default
//!   ek375-ui --lang 1033                       start in another language (LCID)
//!   ek375-ui --screenshot <screen> <out.png>   render one screen headlessly to a
//!                                              1200x720 PNG and exit (see ui/tools/diff.py)
//! `<screen>` is `splash`, `splash-offline` (start screen without a keyboard), `music-colors`
//! (colour editor of screen 08) or one of 02_customkey, 03_macro, 04_light, 05_lcd,
//! 06_customlightmode, 07_customlight, 08_music, 09_settings (a bare name or
//! number prefix such as `customkey` / `02` also works).
// Release builds are a GUI app: no console window opens when it is started from
// Explorer. When started from a terminal we re-attach to it (see main) so
// `--screenshot` and `--live` messages still print.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)] // shared API (assets, widgets, theme) is consumed by screens built later
mod assets;
mod res;
mod autostart;
mod chrome;
mod gditext;
#[cfg(test)]
mod layout_tests;
mod live;
mod prefs;
mod screens;
mod strings;
mod theme;
mod tray;
mod widgets;

use chrome::{Nav, WIN_H, WIN_W};
use eframe::egui::{self, vec2, Color32, Frame};
use screens::{Screen, Shared};
use std::path::PathBuf;

/// What a `--screenshot` run renders.
#[derive(Clone, Copy)]
enum View {
    Splash,
    /// Start screen as shown without a keyboard (black-and-white render).
    SplashOffline,
    Screen(Screen),
}

struct Shot {
    view: View,
    out: PathBuf,
    frame: u32,
    requested: bool,
}

struct App {
    shared: Shared,
    started: bool,
    screen: Screen,
    shot: Option<Shot>,
    /// Device link (only with `--live`).
    live: Option<std::sync::Arc<live::Live>>,
    /// Tray / menu-bar icon (normal runs only): closing the window hides it there.
    _tray: Option<tray::Tray>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, shot: Option<Shot>, live_hz: Option<u32>, no_device: bool, start_hidden: bool) -> Self {
        theme::install(&cc.egui_ctx);
        let (started, screen) = match shot.as_ref().map(|s| s.view) {
            Some(View::Screen(sc)) => (true, sc),
            _ => (false, Screen::CustomKey),
        };
        // The device service is always on in normal runs; screenshot runs only start it when
        // asked (`--live`), so plain `--screenshot` output never depends on a keyboard.
        let run_service = !no_device && (shot.is_none() || live_hz.is_some());
        let live = run_service.then(|| live::Live::spawn(cc.egui_ctx.clone(), live_hz.unwrap_or(10)));
        let tray = if shot.is_none() {
            let (open, exit) = tray::labels();
            tray::install(cc, &strings::app_title(), open, exit)
        } else {
            None
        };
        if start_hidden {
            tray::start_hidden(&cc.egui_ctx);
        }
        Self { shared: Shared::new(&cc.egui_ctx, shot.is_some()), started, screen, shot, live, _tray: tray }
    }

    /// Small connection dot + last command result at the bottom-left. Hidden in screenshot mode.
    fn live_indicator(&self, ctx: &egui::Context) {
        if self.shot.is_some() {
            return;
        }
        let Some(st) = live::status() else { return };
        let on = st.connected;
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("live_ind")));
        let col = if on { Color32::from_rgb(0x3c, 0xd0, 0x5a) } else { Color32::from_gray(0x80) };
        p.circle_filled(egui::pos2(10.0, WIN_H - 10.0), 3.0, col);
        let mut text = String::from(if on { "Keyboard connected" } else { "No keyboard" });
        if st.dry_run {
            text.push_str("  [dry-run]");
        }
        let mut text_col = Color32::from_gray(0xa0);
        if let Some(last) = &st.last {
            // Show a result for a few seconds, then fall back to the plain connection text.
            if last.at.elapsed() < std::time::Duration::from_secs(6) {
                match &last.result {
                    Ok(note) => text.push_str(&format!("  |  {}: {note}", last.cmd)),
                    Err(e) => {
                        text.push_str(&format!("  |  {} failed: {e}", last.cmd));
                        text_col = Color32::from_rgb(0xe0, 0x70, 0x60);
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        p.text(egui::pos2(18.0, WIN_H - 10.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(10.0), text_col);
    }

    /// Screenshot driver: force 1 point = 1 pixel at exactly 1200x720, wait a few
    /// frames for textures, capture, write the PNG, quit.
    fn drive_shot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else { return };
        ctx.request_repaint();
        if shot.frame == 0 {
            let native = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0);
            ctx.set_zoom_factor(1.0 / native);
        } else if shot.frame == 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(WIN_W, WIN_H)));
        }
        shot.frame += 1;
        let size_ok = ctx.pixels_per_point() == 1.0 && ctx.screen_rect().size() == vec2(WIN_W, WIN_H);
        // With --live, wait for the first colours (or give up after ~10 s).
        // Also let ~30 reads accumulate so the run log shows a steady reads/s figure.
        let waiting_live = self.live.as_ref().map_or(false, |l| {
            (widgets::key_colors::KeyboardWidget::key_colors().is_none()
                || l.reads.load(std::sync::atomic::Ordering::Relaxed) < 30)
                && shot.frame < 900
        });
        if !shot.requested && shot.frame > 6 && !waiting_live && (size_ok || shot.frame > 60) {
            shot.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            let [w, h] = img.size;
            let mut rgb = Vec::with_capacity(w * h * 3);
            for p in &img.pixels {
                rgb.extend_from_slice(&[p.r(), p.g(), p.b()]);
            }
            let res = image::save_buffer(&shot.out, &rgb, w as u32, h as u32, image::ColorType::Rgb8);
            match res {
                Ok(()) => println!("screenshot {}x{} -> {}", w, h, shot.out.display()),
                Err(e) => eprintln!("cannot write {}: {e}", shot.out.display()),
            }
            if (w, h) != (WIN_W as usize, WIN_H as usize) {
                eprintln!("warning: expected {}x{}", WIN_W, WIN_H);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drive_shot(ctx);
        if self.shot.is_none() {
            tray::on_frame(ctx);
        }
        // Ctrl+L cycles the UI language.
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::L)) {
            let langs = strings::LANGUAGES;
            let cur = langs.iter().position(|&(id, _)| id == strings::language()).unwrap_or(0);
            strings::set_language(langs[(cur + 1) % langs.len()].0);
            prefs::set_language(strings::language());
        }
        // Like the original, the editing screens need the keyboard: without it the app stays on
        // the start screen (pulling the cable returns there). Without the device service
        // (`--no-device`, screenshots) the screens stay reachable.
        let offline_shot = matches!(self.shot.as_ref().map(|s| s.view), Some(View::SplashOffline));
        let connected = !offline_shot && (self.live.is_none() || live::status().map_or(true, |s| s.connected));
        if !connected {
            self.started = false;
        }
        let mut nav = None;
        egui::CentralPanel::default().frame(Frame::none().fill(Color32::BLACK)).show(ctx, |ui| {
            if self.started {
                nav = chrome::main_view(ui, &self.shared, self.screen);
                screens::show(self.screen, ui, &mut self.shared);
            } else if screens::splash::show(ui, &mut self.shared, connected) {
                self.started = true;
                self.screen = Screen::CustomKey;
            }
        });
        match nav {
            Some(Nav::Home) => self.started = false,
            Some(Nav::Go(s)) => self.screen = s,
            None => {}
        }
        if let Some(live) = &self.live {
            live.active.store(self.started && self.screen == Screen::LightEffect && !tray::hidden(), std::sync::atomic::Ordering::Relaxed);
            self.live_indicator(ctx);
        }
    }
}

fn parse_view(name: &str) -> Option<View> {
    let n = name.to_ascii_lowercase();
    if n == "music-colors" {
        screens::music::COLOR_DEMO.store(true, std::sync::atomic::Ordering::Relaxed);
        return Some(View::Screen(Screen::Music));
    }
    if n == "splash-offline" {
        return Some(View::SplashOffline);
    }
    if n == "splash" || n.starts_with("00") {
        return Some(View::Splash);
    }
    Screen::ALL
        .iter()
        .find(|s| {
            let r = s.ref_name();
            r == n || r.starts_with(&n) || r.split('_').nth(1) == Some(n.as_str())
        })
        .map(|&s| View::Screen(s))
}

/// Attach to the parent terminal's console, if any, so println!/eprintln! from a
/// windows-subsystem build reach it. Does nothing when started from Explorer.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Window and taskbar icon: the largest frame of `assets/app.ico` (the icon the exe carries).
fn app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(include_bytes!("../assets/app.ico"), image::ImageFormat::Ico).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData { rgba: img.into_raw(), width, height })
}

/// One copy at a time: a named mutex, so two copies cannot both drive the keyboard.
#[cfg(windows)]
mod single_instance {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    type Handle = *mut c_void;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_RESTORE: i32 = 9;
    const MB_OK_ICONINFORMATION: u32 = 0x40;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> Handle;
        fn GetLastError() -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
        fn ShowWindow(hwnd: Handle, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: Handle) -> i32;
        fn MessageBoxW(hwnd: Handle, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    /// `true` when this is the first copy. Otherwise the running window is brought to the
    /// front (or, if it cannot be found, a message is shown) and the caller should exit.
    /// The mutex handle is intentionally not closed: the OS releases it when the process ends.
    pub fn claim(title: &str) -> bool {
        let name = wide("Local\\EK375KeyboardManager.SingleInstance");
        unsafe {
            CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return true;
            }
            let title_w = wide(title);
            let hwnd = FindWindowW(std::ptr::null(), title_w.as_ptr());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            } else {
                let text = wide("EK375 Keyboard Manager dang chay.\n\nEK375 Keyboard Manager is already running.");
                let caption = wide("EK375");
                MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK_ICONINFORMATION);
            }
            false
        }
    }
}

fn main() -> eframe::Result<()> {
    #[cfg(windows)]
    attach_parent_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut shot = None;
    let mut live_hz: Option<u32> = None;
    let mut no_device = false;
    let mut lang_arg = false;
    let mut start_hidden = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--lang" if i + 1 < args.len() => {
                strings::set_language(args[i + 1].parse().unwrap_or(strings::VIETNAMESE));
                lang_arg = true;
                i += 1;
            }
            "--screenshot" if i + 2 < args.len() => {
                let Some(view) = parse_view(&args[i + 1]) else {
                    eprintln!("unknown screen {:?}", args[i + 1]);
                    std::process::exit(2);
                };
                shot = Some(Shot { view, out: PathBuf::from(&args[i + 2]), frame: 0, requested: false });
                i += 2;
            }
            "--live" => live_hz = Some(live_hz.unwrap_or(10)),
            "--no-device" => no_device = true,
            a if a == autostart::TRAY_ARG => start_hidden = true,
            "--live-hz" if i + 1 < args.len() => {
                live_hz = Some(args[i + 1].parse().unwrap_or(10));
                i += 1;
            }
            other => {
                eprintln!("unknown argument {other:?}\nusage: ek375-ui [--lang LCID] [--no-device] [--tray] [--live-hz N] [--screenshot <screen> <out.png>]");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    // The saved language (screen 09), unless given on the command line; screenshots stay in the
    // reference language.
    if !lang_arg && shot.is_none() {
        if let Some(l) = prefs::language() {
            strings::set_language(l);
        }
    }
    // The single-instance name must not depend on the language.
    #[cfg(windows)]
    if shot.is_none() && !single_instance::claim("Phần mềm quản lý bàn phím") {
        return Ok(());
    }
    // Started at sign-in (or by hand with --tray): no window, only the tray icon.
    let start_hidden = start_hidden && shot.is_none();
    // Release builds only, so a dev run from target\debug does not take over the entry.
    if shot.is_none() && !cfg!(debug_assertions) {
        autostart::refresh();
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([WIN_W, WIN_H])
        .with_decorations(false)
        .with_title(strings::app_title());
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    if shot.is_none() {
        viewport = viewport.with_resizable(false).with_visible(!start_hidden);
    } else {
        viewport = viewport.with_position([20.0, 20.0]);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("EK375 Pro", options, Box::new(move |cc| Ok(Box::new(App::new(cc, shot, live_hz, no_device, start_hidden)))))
}

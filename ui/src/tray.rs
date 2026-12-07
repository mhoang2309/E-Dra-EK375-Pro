//! Background mode: notification-area icon (Windows) / menu-bar icon (macOS).
//!
//! Like the original, closing the window does not quit: the window is hidden and the app keeps
//! running behind its tray icon (device service, music lighting, custom-light effects). A click
//! on the icon (or "Open" in its menu) shows the window again; "Exit" in the menu quits.
//!
//! A hidden window gets no repaints, so the window is shown again with a native call instead of
//! an egui viewport command, and quitting from the menu first shows the window so the close
//! goes through the normal egui path.
//!
//! On macOS closing the window (X), the app menu's "Quit" (Cmd+Q) and the Dock menu's "Quit"
//! only close the app in the Dock: the window is hidden and the Dock icon removed, while the app
//! keeps running behind its menu-bar icon. Only "Exit" in the menu-bar icon's menu quits.
//! Opening the window again (menu-bar icon, or launching the app) brings the Dock icon back.
use eframe::egui::{Context, ViewportCommand};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static HIDDEN: AtomicBool = AtomicBool::new(false);
static QUIT: AtomicBool = AtomicBool::new(false);
/// When the window was last hidden.
static HIDDEN_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// The window is hidden in the tray.
pub fn hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

/// Background work started by a screen keeps running while the window is hidden if that screen
/// was on show when the window was hidden: its last frame (seen) is at most stale older than
/// the hide. (A hidden window gets no frames, so the screens cannot keep it alive themselves.)
pub fn kept_alive(seen: Instant, stale: Duration) -> bool {
    hidden() && HIDDEN_AT.lock().unwrap_or_else(|e| e.into_inner()).map_or(false, |t| t.saturating_duration_since(seen) < stale)
}

/// "Exit" was picked in the tray menu: the next close request must not be cancelled.
pub fn quitting() -> bool {
    QUIT.load(Ordering::Relaxed)
}

/// Hide the window into the tray (only when a tray icon exists; otherwise close for real).
pub fn hide(ctx: &Context) {
    if !native::available() {
        QUIT.store(true, Ordering::Relaxed);
        ctx.send_viewport_cmd(ViewportCommand::Close);
        return;
    }
    *HIDDEN_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    HIDDEN.store(true, Ordering::Relaxed);
    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    native::set_in_dock(false);
}

/// Start-up with `--tray` (Windows sign-in): stay hidden behind the tray icon. Without a tray
/// icon the window is shown, so the app is never left running with nothing to open it.
pub fn start_hidden(ctx: &Context) {
    if native::available() {
        *HIDDEN_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        HIDDEN.store(true, Ordering::Relaxed);
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        native::set_in_dock(false);
    } else {
        native::show_window();
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    }
}

/// Show the window again and bring it to the front.
pub fn show(ctx: &Context) {
    HIDDEN.store(false, Ordering::Relaxed);
    native::set_in_dock(true);
    native::show_window();
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}

fn quit(ctx: &Context) {
    QUIT.store(true, Ordering::Relaxed);
    show(ctx);
    ctx.send_viewport_cmd(ViewportCommand::Close);
}

/// Called once per frame: a close request (title-bar button, Alt+F4, Cmd+W) hides the window
/// instead of quitting, unless "Exit" was picked.
pub fn on_frame(ctx: &Context) {
    if ctx.input(|i| i.viewport().close_requested()) && !quitting() && native::available() {
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        hide(ctx);
    }
    if quitting() {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    // Shown again some other way (second launch of the exe, Dock). The frames right after the
    // hide request still see the window, so only a frame well after it counts.
    let settled = HIDDEN_AT.lock().unwrap_or_else(|e| e.into_inner()).map_or(true, |t| t.elapsed() > Duration::from_millis(500));
    if hidden() && settled && native::window_visible() == Some(true) {
        HIDDEN.store(false, Ordering::Relaxed);
        native::set_in_dock(true);
    }
}

/// Owns the tray icon; dropping it removes the icon.
pub struct Tray {
    #[cfg(any(windows, target_os = "macos"))]
    _icon: tray_icon::TrayIcon,
}

/// Create the tray icon. `None` on platforms without one (the close button then quits).
pub fn install(cc: &eframe::CreationContext<'_>, title: &str, open_label: &str, exit_label: &str) -> Option<Tray> {
    native::remember_window(cc);
    #[cfg(any(windows, target_os = "macos"))]
    {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem};
        use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        let img = image::load_from_memory_with_format(include_bytes!("../assets/app.ico"), image::ImageFormat::Ico).ok()?;
        let img = img.resize(32, 32, image::imageops::FilterType::Lanczos3).to_rgba8();
        let (w, h) = img.dimensions();
        let icon = tray_icon::Icon::from_rgba(img.into_raw(), w, h).ok()?;

        let menu = Menu::new();
        let open = MenuItem::new(open_label, true, None);
        let exit = MenuItem::new(exit_label, true, None);
        menu.append_items(&[&open, &exit]).ok()?;
        let (open_id, exit_id) = (open.id().clone(), exit.id().clone());

        let tray = TrayIconBuilder::new()
            .with_tooltip(title)
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .build()
            .map_err(|e| eprintln!("[tray] cannot create the tray icon: {e}"))
            .ok()?;

        let ctx = cc.egui_ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| match e {
            TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
            | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => show(&ctx),
            _ => {}
        }));
        let ctx = cc.egui_ctx.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            if e.id == open_id {
                show(&ctx);
            } else if e.id == exit_id {
                quit(&ctx);
            }
        }));
        native::set_available();
        #[cfg(target_os = "macos")]
        native::install_reopen(cc.egui_ctx.clone());
        Some(Tray { _icon: tray })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (title, open_label, exit_label);
        None
    }
}

/// Labels of the tray menu in the active UI language.
pub fn labels() -> (&'static str, &'static str) {
    if crate::strings::language() == crate::strings::VIETNAMESE {
        ("Mở EK375", "Thoát")
    } else {
        ("Open EK375", "Exit")
    }
}

#[cfg(windows)]
mod native {
    /// The taskbar entry follows the window on Windows; nothing to do.
    pub fn set_in_dock(_: bool) {}
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

    static HWND: AtomicIsize = AtomicIsize::new(0);
    static AVAILABLE: AtomicBool = AtomicBool::new(false);

    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    }

    pub fn remember_window(cc: &eframe::CreationContext<'_>) {
        if let Ok(h) = cc.window_handle() {
            if let RawWindowHandle::Win32(w) = h.as_raw() {
                HWND.store(w.hwnd.get(), Ordering::Relaxed);
            }
        }
    }

    pub fn set_available() {
        AVAILABLE.store(HWND.load(Ordering::Relaxed) != 0, Ordering::Relaxed);
    }

    pub fn available() -> bool {
        AVAILABLE.load(Ordering::Relaxed)
    }

    pub fn window_visible() -> Option<bool> {
        let hwnd = HWND.load(Ordering::Relaxed) as *mut c_void;
        (!hwnd.is_null()).then(|| unsafe { IsWindowVisible(hwnd) != 0 })
    }

    pub fn show_window() {
        let hwnd = HWND.load(Ordering::Relaxed) as *mut c_void;
        if hwnd.is_null() {
            return;
        }
        unsafe {
            ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
    use objc2::{class, msg_send, sel};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

    static VIEW: AtomicPtr<AnyObject> = AtomicPtr::new(std::ptr::null_mut());
    static AVAILABLE: AtomicBool = AtomicBool::new(false);

    pub fn remember_window(cc: &eframe::CreationContext<'_>) {
        if let Ok(h) = cc.window_handle() {
            if let RawWindowHandle::AppKit(v) = h.as_raw() {
                VIEW.store(v.ns_view.as_ptr().cast(), Ordering::Relaxed);
            }
        }
    }

    pub fn set_available() {
        AVAILABLE.store(!VIEW.load(Ordering::Relaxed).is_null(), Ordering::Relaxed);
    }

    pub fn available() -> bool {
        AVAILABLE.load(Ordering::Relaxed)
    }

    fn window() -> Option<*mut AnyObject> {
        let view = VIEW.load(Ordering::Relaxed);
        if view.is_null() {
            return None;
        }
        // The tray callbacks and the UI both run on the main thread, the only one AppKit allows.
        let win: *mut AnyObject = unsafe { msg_send![&*view, window] };
        (!win.is_null()).then_some(win)
    }

    pub fn window_visible() -> Option<bool> {
        let win = window()?;
        let visible: bool = unsafe { msg_send![&*win, isVisible] };
        Some(visible)
    }

    static CTX: std::sync::OnceLock<eframe::egui::Context> = std::sync::OnceLock::new();

    /// `applicationShouldHandleReopen:hasVisibleWindows:` — click on the Dock icon: show the window.
    extern "C" fn should_reopen(_this: *mut AnyObject, _sel: Sel, _app: *mut AnyObject, _visible: Bool) -> Bool {
        if let Some(ctx) = CTX.get() {
            super::show(ctx);
        }
        Bool::YES
    }

    /// `applicationShouldTerminate:` — Dock "Quit", app-menu Quit, Cmd+Q: close the app in the
    /// Dock only (hide the window, drop the Dock icon), unless "Exit" was picked in the menu-bar
    /// icon's menu.
    extern "C" fn should_terminate(_this: *mut AnyObject, _sel: Sel, _app: *mut AnyObject) -> usize {
        const NS_TERMINATE_CANCEL: usize = 0;
        const NS_TERMINATE_NOW: usize = 1;
        if super::quitting() || !available() {
            return NS_TERMINATE_NOW;
        }
        if let Some(ctx) = CTX.get() {
            super::hide(ctx);
            ctx.request_repaint();
        }
        NS_TERMINATE_CANCEL
    }

    /// Show (regular app) or remove (accessory: menu-bar icon only) the Dock icon.
    pub fn set_in_dock(on: bool) {
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if !app.is_null() {
                // NSApplicationActivationPolicyRegular = 0, Accessory = 1.
                let policy: isize = if on { 0 } else { 1 };
                let _: bool = msg_send![&*app, setActivationPolicy: policy];
            }
        }
    }

    /// Install the reopen and terminate handlers on the app delegate (winit's) at run time.
    pub fn install_reopen(ctx: eframe::egui::Context) {
        let _ = CTX.set(ctx);
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if app.is_null() {
                return;
            }
            let delegate: *mut AnyObject = msg_send![&*app, delegate];
            if delegate.is_null() {
                eprintln!("[tray] no app delegate; the Dock icon will not reopen the window");
                return;
            }
            let cls = objc2::ffi::object_getClass(delegate) as *mut AnyClass;
            let reopen: unsafe extern "C-unwind" fn() = std::mem::transmute(should_reopen as extern "C" fn(*mut AnyObject, Sel, *mut AnyObject, Bool) -> Bool);
            objc2::ffi::class_replaceMethod(cls, sel!(applicationShouldHandleReopen:hasVisibleWindows:), reopen, c"B@:@B".as_ptr());
            let term: unsafe extern "C-unwind" fn() = std::mem::transmute(should_terminate as extern "C" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize);
            objc2::ffi::class_replaceMethod(cls, sel!(applicationShouldTerminate:), term, c"Q@:@".as_ptr());
        }
    }

    pub fn show_window() {
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if !app.is_null() {
                let _: () = msg_send![&*app, activateIgnoringOtherApps: true];
            }
            if let Some(win) = window() {
                let _: () = msg_send![&*win, deminiaturize: std::ptr::null_mut::<AnyObject>()];
                let _: () = msg_send![&*win, makeKeyAndOrderFront: std::ptr::null_mut::<AnyObject>()];
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod native {
    pub fn remember_window(_: &eframe::CreationContext<'_>) {}
    pub fn set_available() {}
    pub fn available() -> bool {
        false
    }
    pub fn window_visible() -> Option<bool> {
        None
    }
    pub fn show_window() {}
    pub fn set_in_dock(_: bool) {}
}

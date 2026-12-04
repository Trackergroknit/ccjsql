// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod paper;
mod server;
mod updater;

use tao::{
    dpi::{LogicalSize, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{CursorIcon, Icon, ResizeDirection, Window, WindowBuilder},
};
use wry::{http::Request, WebContext, WebViewBuilder};

const ICON_64_RGBA: &[u8] = include_bytes!("../assets/icon_64.rgba");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitZone {
    Client,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl HitZone {
    fn apply_cursor(self, window: &Window) {
        window.set_cursor_icon(match self {
            Self::Left => CursorIcon::WResize,
            Self::Right => CursorIcon::EResize,
            Self::Top => CursorIcon::NResize,
            Self::Bottom => CursorIcon::SResize,
            Self::TopLeft => CursorIcon::NwResize,
            Self::TopRight => CursorIcon::NeResize,
            Self::BottomLeft => CursorIcon::SwResize,
            Self::BottomRight => CursorIcon::SeResize,
            Self::Client => CursorIcon::Default,
        });
    }

    fn begin_resize(self, window: &Window) {
        let dir = match self {
            Self::Left => Some(ResizeDirection::West),
            Self::Right => Some(ResizeDirection::East),
            Self::Top => Some(ResizeDirection::North),
            Self::Bottom => Some(ResizeDirection::South),
            Self::TopLeft => Some(ResizeDirection::NorthWest),
            Self::TopRight => Some(ResizeDirection::NorthEast),
            Self::BottomLeft => Some(ResizeDirection::SouthWest),
            Self::BottomRight => Some(ResizeDirection::SouthEast),
            Self::Client => None,
        };
        if let Some(d) = dir {
            let _ = window.drag_resize_window(d);
        }
    }
}

fn hit_test_border(window_size: PhysicalSize<u32>, css_x: i32, css_y: i32, scale: f64) -> HitZone {
    const RESIZE_INSET_LOGICAL: f64 = 5.0;
    let px = ((css_x as f64) * scale).round() as i32;
    let py = ((css_y as f64) * scale).round() as i32;
    let inset = (RESIZE_INSET_LOGICAL * scale).round() as i32;
    let w = window_size.width as i32;
    let h = window_size.height as i32;

    let left = px < inset;
    let right = px >= (w - inset);
    let top = py < inset;
    let bottom = py >= (h - inset);

    match (left, right, top, bottom) {
        (true, _, true, _) => HitZone::TopLeft,
        (_, true, true, _) => HitZone::TopRight,
        (true, _, _, true) => HitZone::BottomLeft,
        (_, true, _, true) => HitZone::BottomRight,
        (true, _, _, _) => HitZone::Left,
        (_, true, _, _) => HitZone::Right,
        (_, _, true, _) => HitZone::Top,
        (_, _, _, true) => HitZone::Bottom,
        _ => HitZone::Client,
    }
}

enum ShellEvent {
    Minimize,
    ToggleMaximize,
    DragWindow,
    CloseWindow,
    BorderMouseDown(i32, i32),
    BorderMouseMove(i32, i32),
}

fn load_window_icon() -> Option<Icon> {
    if ICON_64_RGBA.len() == 64 * 64 * 4 {
        Icon::from_rgba(ICON_64_RGBA.to_vec(), 64, 64).ok()
    } else {
        None
    }
}

fn main() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to initialize tokio runtime");

    let addr = rt
        .block_on(server::start_loopback_server())
        .expect("failed to start Candel loopback engine");
    let boot_path = std::env::var("CANDEL_BOOT_PATH")
        .ok()
        .filter(|s| s.starts_with('/'))
        .unwrap_or_else(|| "/".to_string());
    let app_url = format!("http://{addr}{boot_path}");

    let event_loop = EventLoopBuilder::<ShellEvent>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Candel")
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1500.0, 920.0))
        .with_min_inner_size(LogicalSize::new(1040.0, 660.0))
        .with_window_icon(load_window_icon())
        .build(&event_loop)
        .expect("failed to create Candel native window");

    let webview_profile_dir = server::app_data_dir().join("webview_profile");
    let _ = std::fs::create_dir_all(&webview_profile_dir);
    let mut web_context = WebContext::new(Some(webview_profile_dir));

    let proxy = event_loop.create_proxy();
    let ipc_handler = move |req: Request<String>| {
        let raw = req.body().trim();
        let mut parts = raw.split([':', ',']);
        match parts.next().unwrap_or_default() {
            "minimize" => {
                let _ = proxy.send_event(ShellEvent::Minimize);
            }
            "maximize" => {
                let _ = proxy.send_event(ShellEvent::ToggleMaximize);
            }
            "drag_window" => {
                let _ = proxy.send_event(ShellEvent::DragWindow);
            }
            "close" => {
                let _ = proxy.send_event(ShellEvent::CloseWindow);
            }
            "mousedown" => {
                if let (Some(Ok(x)), Some(Ok(y))) = (
                    parts.next().map(str::parse::<i32>),
                    parts.next().map(str::parse::<i32>),
                ) {
                    let _ = proxy.send_event(ShellEvent::BorderMouseDown(x, y));
                }
            }
            "mousemove" => {
                if let (Some(Ok(x)), Some(Ok(y))) = (
                    parts.next().map(str::parse::<i32>),
                    parts.next().map(str::parse::<i32>),
                ) {
                    let _ = proxy.send_event(ShellEvent::BorderMouseMove(x, y));
                }
            }
            _ => {}
        }
    };

    let builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_url(&app_url)
        .with_background_color((0, 0, 0, 255))
        .with_ipc_handler(ipc_handler)
        .with_accept_first_mouse(true)
        .with_devtools(cfg!(debug_assertions));

    #[cfg(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    ))]
    let webview = builder
        .build(&window)
        .expect("failed to initialize native OS webview");

    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    )))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .expect("GTK window default_vbox unavailable");
        builder
            .build_gtk(vbox)
            .expect("failed to initialize WebKit2GTK webview")
    };

    let mut webview_slot = Some(webview);
    let mut last_maximized = window.is_maximized();

    // Keep tokio runtime alive for the full application lifetime
    let _rt_guard = rt;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(ShellEvent::CloseWindow) => {
                let _ = webview_slot.take();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                let is_max = window.is_maximized();
                if is_max != last_maximized {
                    last_maximized = is_max;
                    if let Some(wv) = &webview_slot {
                        let script = format!(
                            "window.__candelOnWindowState && window.__candelOnWindowState({{\"maximized\":{is_max}}});"
                        );
                        let _ = wv.evaluate_script(&script);
                    }
                }
            }
            Event::UserEvent(ev) => match ev {
                ShellEvent::Minimize => {
                    window.set_minimized(true);
                }
                ShellEvent::ToggleMaximize => {
                    let target = !window.is_maximized();
                    window.set_maximized(target);
                    last_maximized = target;
                    if let Some(wv) = &webview_slot {
                        let script = format!(
                            "window.__candelOnWindowState && window.__candelOnWindowState({{\"maximized\":{target}}});"
                        );
                        let _ = wv.evaluate_script(&script);
                    }
                }
                ShellEvent::DragWindow => {
                    if !window.is_maximized() {
                        let _ = window.drag_window();
                    }
                }
                ShellEvent::BorderMouseDown(x, y) => {
                    if !window.is_maximized() {
                        let zone =
                            hit_test_border(window.inner_size(), x, y, window.scale_factor());
                        if zone != HitZone::Client {
                            zone.begin_resize(&window);
                        }
                    }
                }
                ShellEvent::BorderMouseMove(x, y) => {
                    if !window.is_maximized() {
                        hit_test_border(window.inner_size(), x, y, window.scale_factor())
                            .apply_cursor(&window);
                    } else {
                        window.set_cursor_icon(CursorIcon::Default);
                    }
                }
                ShellEvent::CloseWindow => {}
            },
            _ => {}
        }
    });
}

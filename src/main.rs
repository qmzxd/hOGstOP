#![windows_subsystem = "windows"]

mod config;
mod monitor;
mod ui;
mod win_proc;

use std::fs;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use egui::{FontData, FontDefinitions, FontFamily, ViewportCommand};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};

use crate::config::AppConfig;
use crate::monitor::{start_monitor_thread, SharedState};
use crate::ui::HogStopApp;

fn make_tray_icon() -> Icon {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let i = (y * size + x) * 4;
            let edge = x < 4 || x >= size - 4 || y < 4 || y >= size - 4;
            if edge {
                rgba[i..i + 4].copy_from_slice(&[0, 0, 0, 255]);
            } else {
                rgba[i..i + 4].copy_from_slice(&[34, 204, 78, 255]);
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).expect("tray icon")
}

fn load_custom_font(ctx: &egui::Context) {
    let path = AppConfig::exe_dir().join("font.ttf");
    if let Ok(bytes) = fs::read(path) {
        let mut fonts = FontDefinitions::default();
        fonts
            .font_data
            .insert("custom".to_owned(), FontData::from_owned(bytes));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "custom".to_owned());
        ctx.set_fonts(fonts);
    }
}

fn main() -> eframe::Result<()> {
    let start_in_tray = std::env::args().any(|a| a == "--tray");
    let state = Arc::new(Mutex::new(SharedState::new(AppConfig::load())));

    let menu = Menu::new();
    let item_open = MenuItem::new("Open", true, None);
    let item_pause = MenuItem::new("Pause / Resume", true, None);
    let item_quit = MenuItem::new("Quit", true, None);
    let _ = menu.append_items(&[&item_open, &item_pause, &item_quit]);

    let id_open = item_open.id().clone();
    let id_pause = item_pause.id().clone();
    let id_quit = item_quit.id().clone();

    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("hOGsTOP")
        .with_icon(make_tray_icon())
        .build()
        .expect("tray init");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("hOGsTOP")
            .with_inner_size([640.0, 380.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_visible(!start_in_tray),
        ..Default::default()
    };

    let app_state = Arc::clone(&state);

    eframe::run_native(
        "hOGsTOP",
        options,
        Box::new(move |cc| {
            load_custom_font(&cc.egui_ctx);
            start_monitor_thread(Arc::clone(&app_state), cc.egui_ctx.clone());

            let ctx = cc.egui_ctx.clone();
            let tray_state = Arc::clone(&app_state);
            thread::spawn(move || loop {
                if let Ok(ev) = MenuEvent::receiver().try_recv() {
                    if ev.id == id_open {
                        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                        ctx.request_repaint();
                    } else if ev.id == id_pause {
                        let mut s = tray_state.lock().unwrap();
                        s.paused = !s.paused;
                        drop(s);
                        ctx.request_repaint();
                    } else if ev.id == id_quit {
                        std::process::exit(0);
                    }
                }

                if let Ok(TrayIconEvent::DoubleClick { .. }) = TrayIconEvent::receiver().try_recv()
                {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                    ctx.request_repaint();
                }

                thread::sleep(Duration::from_millis(80));
            });

            Ok(Box::new(HogStopApp::new(app_state)))
        }),
    )
}
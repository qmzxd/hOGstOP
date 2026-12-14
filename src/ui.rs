use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::epaint::Vertex;
use egui::{
    Align, Color32, ColorImage, Context, FontId, Frame, Layout, Mesh, Pos2, Rect, RichText,
    Rounding, Sense, Shape, Stroke, TextureHandle, TextureOptions, Vec2, ViewportCommand,
};

use crate::monitor::{MonitorStatus, SharedState};
use crate::win_proc;

const BG_BLACK: Color32 = Color32::from_rgb(0, 0, 0);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(26, 26, 26);
const GREEN: Color32 = Color32::from_rgb(34, 204, 78);
const GREEN_DIM: Color32 = Color32::from_rgb(22, 128, 50);
const WHITE: Color32 = Color32::from_rgb(235, 235, 235);
const MUTED: Color32 = Color32::from_rgb(95, 95, 95);
const GOLD: Color32 = Color32::from_rgb(212, 160, 23);

const SKULL_ART: &[&str] = &[
    "...............................",
    "...##.....................##...",
    "...###...................###...",
    ".######.....#######.....######.",
    ".##.####..###########..####.##.",
    ".....###.#############.###.....",
    "......#.###############.#......",
    ".......#################.......",
    ".......###....###....###.......",
    ".......##.....###.....##.......",
    ".......###....###....###.......",
    ".......####..#####..####.......",
    "........######.#.######........",
    ".........#####.#.#####.........",
    "..........###########..........",
    "........#..#.#.#.#.#..#........",
    ".......###.#.#.#.#.#.###.......",
    "......###.............###......",
    ".....###...............###.....",
    ".##.####...............####.##.",
    ".######.................######.",
    "...###...................###...",
    "...##.....................##...",
    "...............................",
];

pub struct HogStopApp {
    pub state: Arc<Mutex<SharedState>>,
    targets_open: bool,
    whitelist_open: bool,
    autostart: bool,
    skull_tex: Option<TextureHandle>,
}

impl HogStopApp {
    pub fn new(state: Arc<Mutex<SharedState>>) -> Self {
        Self {
            state,
            targets_open: false,
            whitelist_open: false,
            autostart: win_proc::is_autostart_enabled(),
            skull_tex: None,
        }
    }

    fn apply_theme(ctx: &Context) {
        let mut v = egui::Visuals::dark();
        v.panel_fill = BG_BLACK;
        v.window_fill = BG_BLACK;
        v.widgets.inactive.bg_fill = BG_BLACK;
        v.widgets.hovered.bg_fill = Color32::from_rgb(12, 24, 15);
        v.widgets.active.bg_fill = Color32::from_rgb(18, 40, 24);
        ctx.set_visuals(v);
    }

    fn skull_texture(&mut self, ctx: &Context) -> &TextureHandle {
        self.skull_tex.get_or_insert_with(|| {
            let h = SKULL_ART.len();
            let w = SKULL_ART[0].len();
            let mut img = ColorImage::new([w, h], Color32::TRANSPARENT);
            for (y, row) in SKULL_ART.iter().enumerate() {
                for (x, ch) in row.bytes().enumerate() {
                    if ch == b'#' {
                        img.pixels[y * w + x] = GREEN;
                    }
                }
            }
            ctx.load_texture("skull", img, TextureOptions::NEAREST)
        })
    }

    fn draw_toggle(ui: &mut egui::Ui, label: &str, active: &mut bool) -> bool {
        let mut toggled = false;
        ui.horizontal(|ui| {
            let (rect, sq) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::click());
            let painter = ui.painter();

            let col = if *active || sq.hovered() { GREEN } else { WHITE };
            painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(1.5_f32, col));
            if *active {
                painter.rect_filled(rect.shrink(3.5), Rounding::ZERO, GREEN);
            }

            ui.add_space(6.0);
            let txt = ui.add(
                egui::Label::new(
                    RichText::new(label)
                        .font(FontId::monospace(18.0))
                        .color(if *active { WHITE } else { GREEN }),
                )
                .sense(Sense::click()),
            );

            if sq.clicked() || txt.clicked() {
                *active = !*active;
                toggled = true;
            }
        });
        toggled
    }

    fn short_name(entry: &str) -> String {
        Path::new(entry)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| entry.to_string())
    }

    fn paint_skull(painter: &egui::Painter, tex: &TextureHandle, center: Pos2, angle: f32) {
        let scale = 4.6_f32;
        let hw = (SKULL_ART[0].len() as f32 * scale) * 0.5;
        let hh = (SKULL_ART.len() as f32 * scale) * 0.5;

        let (s, c) = angle.sin_cos();
        let rot = |x: f32, y: f32| Pos2::new(center.x + x * c - y * s, center.y + x * s + y * c);

        let mut mesh = Mesh::with_texture(tex.id());
        mesh.vertices.push(Vertex { pos: rot(-hw, -hh), uv: Pos2::new(0.0, 0.0), color: Color32::WHITE });
        mesh.vertices.push(Vertex { pos: rot(hw, -hh), uv: Pos2::new(1.0, 0.0), color: Color32::WHITE });
        mesh.vertices.push(Vertex { pos: rot(hw, hh), uv: Pos2::new(1.0, 1.0), color: Color32::WHITE });
        mesh.vertices.push(Vertex { pos: rot(-hw, hh), uv: Pos2::new(0.0, 1.0), color: Color32::WHITE });
        mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        painter.add(Shape::mesh(mesh));
    }
}

impl eframe::App for HogStopApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        Self::apply_theme(ctx);
        ctx.request_repaint_after(Duration::from_millis(33));

        egui::TopBottomPanel::top("top_bar")
            .frame(
                Frame::none()
                    .fill(BG_BLACK)
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| {
                let drag = ui.interact(
                    ui.max_rect(),
                    ui.id().with("drag_top"),
                    Sense::click_and_drag(),
                );
                if drag.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }

                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("—").size(12.0).color(MUTED)).frame(false))
                        .on_hover_text("hide to tray")
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                    }
                    if ui
                        .add(egui::Button::new(RichText::new("×").size(14.0).color(MUTED)).frame(false))
                        .on_hover_text("quit")
                        .clicked()
                    {
                        std::process::exit(0);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Thank you for using it.")
                                .font(FontId::monospace(13.0))
                                .color(GREEN),
                        );
                    });
                });
            });

        egui::TopBottomPanel::bottom("bottom_bar")
            .frame(
                Frame::none()
                    .fill(BG_BLACK)
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                let (free_ram, status, active_game) = {
                    let s = self.state.lock().unwrap();
                    (s.free_ram_bytes, s.status, s.active_game.clone())
                };

                ui.horizontal(|ui| {
                    let (st_text, st_col) = match status {
                        MonitorStatus::Idle => ("idle", MUTED),
                        MonitorStatus::Watching => ("watching", GREEN_DIM),
                        MonitorStatus::Active => ("active", GOLD),
                        MonitorStatus::Paused => ("paused", MUTED),
                    };
                    let left = match active_game {
                        Some(g) => format!("{} [{}]", st_text, g),
                        None => st_text.to_string(),
                    };
                    ui.label(RichText::new(left).font(FontId::monospace(11.0)).color(st_col));

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let gb = free_ram as f64 / (1024.0 * 1024.0 * 1024.0);
                        ui.label(
                            RichText::new(format!("there is free RAM available now: {:.1} GB", gb))
                                .font(FontId::monospace(14.0))
                                .color(GREEN),
                        );
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(BG_BLACK)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(34.0, 20.0)),
            )
            .show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                let center = Pos2::new(full.right() - 115.0, full.center().y - 4.0);
                let angle = (ctx.input(|i| i.time) * 1.1) as f32;

                let tex = self.skull_texture(ctx).clone();
                Self::paint_skull(ui.painter(), &tex, center, angle);

                let left = Rect::from_min_max(
                    full.min,
                    Pos2::new(full.left() + 305.0, full.bottom()),
                );

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left), |ui| {
                    Self::draw_toggle(ui, "targets", &mut self.targets_open);

                    if self.targets_open {
                        ui.add_space(4.0);
                        ui.indent("targets_box", |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("> click for choosing")
                                                .font(FontId::monospace(13.0))
                                                .color(WHITE),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                        let p = folder.to_string_lossy().into_owned();
                                        let mut s = self.state.lock().unwrap();
                                        if !s.config.targets.iter().any(|t| t.eq_ignore_ascii_case(&p)) {
                                            s.config.targets.push(p);
                                            s.config.save();
                                        }
                                    }
                                }

                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("[+ .exe]")
                                                .font(FontId::monospace(11.0))
                                                .color(GREEN_DIM),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    if let Some(file) = rfd::FileDialog::new()
                                        .add_filter("exe", &["exe"])
                                        .pick_file()
                                    {
                                        let p = file.to_string_lossy().into_owned();
                                        let mut s = self.state.lock().unwrap();
                                        if !s.config.targets.iter().any(|t| t.eq_ignore_ascii_case(&p)) {
                                            s.config.targets.push(p);
                                            s.config.save();
                                        }
                                    }
                                }
                            });

                            let targets = self.state.lock().unwrap().config.targets.clone();
                            let mut rm = None;
                            egui::ScrollArea::vertical()
                                .id_salt("targets_list")
                                .max_height(56.0)
                                .show(ui, |ui| {
                                    for (i, entry) in targets.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(Self::short_name(entry))
                                                    .font(FontId::monospace(12.0))
                                                    .color(GREEN),
                                            )
                                            .on_hover_text(entry);
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("×").size(12.0).color(MUTED),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                rm = Some(i);
                                            }
                                        });
                                    }
                                });

                            if let Some(idx) = rm {
                                let mut s = self.state.lock().unwrap();
                                s.config.targets.remove(idx);
                                s.config.save();
                            }
                        });
                    }

                    ui.add_space(14.0);

                    Self::draw_toggle(ui, "whitelist", &mut self.whitelist_open);

                    if self.whitelist_open {
                        ui.add_space(4.0);
                        ui.indent("whitelist_box", |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("> click for choosing")
                                                .font(FontId::monospace(13.0))
                                                .color(WHITE),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                        let p = folder.to_string_lossy().into_owned();
                                        let mut s = self.state.lock().unwrap();
                                        if !s.config.whitelist.iter().any(|w| w.eq_ignore_ascii_case(&p)) {
                                            s.config.whitelist.push(p);
                                            s.config.save();
                                        }
                                    }
                                }

                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("[+ .exe]")
                                                .font(FontId::monospace(11.0))
                                                .color(GREEN_DIM),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    if let Some(file) = rfd::FileDialog::new()
                                        .add_filter("exe", &["exe"])
                                        .pick_file()
                                    {
                                        let p = file.to_string_lossy().into_owned();
                                        let mut s = self.state.lock().unwrap();
                                        if !s.config.whitelist.iter().any(|w| w.eq_ignore_ascii_case(&p)) {
                                            s.config.whitelist.push(p);
                                            s.config.save();
                                        }
                                    }
                                }
                            });

                            let whitelist = self.state.lock().unwrap().config.whitelist.clone();
                            let mut rm = None;
                            egui::ScrollArea::vertical()
                                .id_salt("whitelist_list")
                                .max_height(56.0)
                                .show(ui, |ui| {
                                    for (i, entry) in whitelist.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(Self::short_name(entry))
                                                    .font(FontId::monospace(12.0))
                                                    .color(GREEN),
                                            )
                                            .on_hover_text(entry);
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("×").size(12.0).color(MUTED),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                rm = Some(i);
                                            }
                                        });
                                    }
                                });

                            if let Some(idx) = rm {
                                let mut s = self.state.lock().unwrap();
                                s.config.whitelist.remove(idx);
                                s.config.save();
                            }
                        });
                    }

                    ui.add_space(14.0);

                    if Self::draw_toggle(ui, "start with pc (tray)", &mut self.autostart) {
                        if !win_proc::set_autostart(self.autostart) {
                            self.autostart = win_proc::is_autostart_enabled();
                        }
                    }
                });
            });
    }
}
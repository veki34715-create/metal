mod horizon;
use super::*;
use anyhow::Context;
use eframe::egui::{self, *};
use egui_file_dialog::FileDialog;
use media::Clip;
use std::collections::HashMap;

const LIME: Color32 = Color32::from_rgb(194, 248, 91);
const INK: Color32 = Color32::from_rgb(13, 16, 22);
const PANEL: Color32 = Color32::from_rgb(23, 28, 37);
const LINE: Color32 = Color32::from_rgb(40, 47, 60);
const DIM: Color32 = Color32::from_rgb(159, 168, 181);
const LIGHT: Color32 = Color32::from_rgb(242, 245, 248);
const RED: Color32 = Color32::from_rgb(255, 111, 113);
const PAGES: [&str; 4] = ["Library", "Capture", "Editor", "Sharing"];

pub fn launch() -> Result<()> {
    let Some(_ui_lock) = exclusive("window.lock")? else {
        fs::write("focus", "")?;
        return Ok(());
    };
    let mut child = None;
    if let Some(lock) = exclusive("instance.lock")? {
        drop(lock);
        child = Some(
            Command::new(env::current_exe()?)
                .arg("background")
                .env("METAL_HOME", env::current_dir()?)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    let state = loop {
        if let Ok(v) = ipc::call(json!({"cmd":"state"})) {
            break v;
        }
        if let Some(c) = &mut child
            && c.try_wait()?.is_some()
        {
            bail!("Recorder failed to start. Check metal-error.log.")
        }
        ensure!(
            Instant::now() < deadline,
            "Cannot reach Metal Replay. Quit any earlier version and try again."
        );
        thread::sleep(Duration::from_millis(60));
    };
    let icon = image::load_from_memory(include_bytes!("../metal.ico"))?.into_rgba8();
    let (width, height) = icon.dimensions();
    let icon = IconData {
        width,
        height,
        rgba: icon.into_raw(),
    };
    let viewport = ViewportBuilder::default()
        .with_inner_size([1120., 738.])
        .with_min_inner_size([880., 590.])
        .with_app_id("metal-replay")
        .with_icon(icon.clone());
    let opts = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let created = child.is_some();
    let result = eframe::run_native(
        "Metal Replay",
        opts,
        Box::new(move |cc| Ok(Box::new(Desktop::new(&cc.egui_ctx, state, icon)?))),
    );
    if result.is_err() && created {
        let _ = ipc::call(json!({"cmd":"quit"}));
    }
    result.map_err(|e| anyhow::anyhow!("Cannot open Metal Replay: {e}"))
}

fn primary(ui: &mut Ui, label: &str) -> bool {
    ui.add(
        Button::new(RichText::new(label).color(INK))
            .fill(LIME)
            .min_size(vec2(0., 35.)),
    )
    .clicked()
}
fn box_frame() -> Frame {
    Frame::new()
        .fill(PANEL)
        .inner_margin(18)
        .corner_radius(12)
        .stroke(Stroke::new(1_f32, LINE))
}
fn title(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(18.).color(LIGHT));
}
fn hint(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).size(13.).color(DIM));
}
fn clock(t: u64) -> String {
    format!("{:02}:{:02}", t / 60, t % 60)
}
fn field(ui: &mut Ui, label: &str, value: &mut String, secret: bool) {
    ui.label(label);
    ui.add(
        TextEdit::singleline(value)
            .password(secret)
            .desired_width(f32::INFINITY),
    );
}
fn choice(ui: &mut Ui, name: &str, v: &mut String, options: &[&str]) {
    ComboBox::from_id_salt(name)
        .selected_text(v.as_str())
        .show_ui(ui, |ui| {
            for &s in options {
                ui.selectable_value(v, s.into(), s);
            }
        });
}
fn number<N: egui::emath::Numeric>(ui: &mut Ui, name: &str, v: &mut N, min: N, max: N) {
    ui.label(name);
    ui.add(DragValue::new(v).range(min..=max).speed(0.1));
}

struct Desktop {
    state: Value,
    config: Settings,
    page: usize,
    last: Instant,
    message: String,
    library: Vec<Clip>,
    textures: HashMap<String, TextureHandle>,
    logo: TextureHandle,
    search: String,
    filter: usize,
    selection: Option<Clip>,
    dialog: FileDialog,
    pick: String,
    confirm: Option<(String, Value)>,
    public: bool,
    permanent: bool,
    project: Project,
}
impl Desktop {
    fn new(ctx: &egui::Context, state: Value, icon: IconData) -> Result<Self> {
        let mut style = Style::default();
        style.visuals = Visuals::dark();
        style.visuals.panel_fill = INK;
        style.visuals.window_fill = PANEL;
        style.visuals.override_text_color = Some(Color32::from_rgb(217, 222, 230));
        style.visuals.extreme_bg_color = INK;
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, LINE);
        for w in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
        ] {
            w.corner_radius = 8.into();
            w.bg_stroke = Stroke::NONE;
        }
        style.visuals.widgets.inactive.bg_fill = LINE;
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(58, 68, 83);
        style.visuals.widgets.active.bg_fill = Color32::from_rgb(49, 65, 53);
        style.visuals.widgets.active.weak_bg_fill = LINE;
        style.visuals.widgets.inactive.weak_bg_fill = LINE;
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(65, 70, 78);
        style.visuals.selection.bg_fill = Color32::from_rgb(65, 88, 36);
        style.visuals.selection.stroke = Stroke::new(1.5_f32, LIME);
        style.visuals.hyperlink_color = LIME;
        style.spacing.item_spacing = vec2(10., 10.);
        style.spacing.button_padding = vec2(13., 8.);
        style.spacing.interact_size.y = 30.;
        for t in [TextStyle::Button, TextStyle::Body] {
            style.text_styles.insert(t, FontId::proportional(14.));
        }
        ctx.set_style(style);
        let logo = ctx.load_texture(
            "Metal",
            ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            ),
            Default::default(),
        );
        let config = serde_json::from_value(state["settings"].clone())?;
        Ok(Self {
            config,
            state,
            page: 0,
            last: Instant::now(),
            message: String::new(),
            library: media::list()?,
            textures: Default::default(),
            logo,
            search: String::new(),
            filter: 0,
            selection: None,
            dialog: FileDialog::new(),
            pick: String::new(),
            confirm: None,
            public: false,
            permanent: false,
            project: Default::default(),
        })
    }
    fn act(&mut self, cmd: Value) {
        self.message.clear();
        match ipc::call(cmd) {
            Ok(_) => self.last = Instant::now() - Duration::from_secs(2),
            Err(e) => self.message = e.to_string(),
        }
    }
    fn refresh(&mut self) {
        if let Ok(items) = media::list() {
            self.library = items;
        }
    }
    fn recording(&self) -> bool {
        self.state["recording"] == true
    }
    fn poll(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(Duration::from_millis(450));
        if self.last.elapsed() < Duration::from_millis(420) {
            return;
        }
        self.last = Instant::now();
        if fs::remove_file("focus").is_ok() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        match ipc::call(json!({"cmd":"state"})) {
            Ok(s) => {
                if s["jobs"] != self.state["jobs"] || s["message"] != self.state["message"] {
                    self.refresh();
                }
                self.state = s;
            }
            Err(e) => {
                if matches!(exclusive("instance.lock"), Ok(Some(_))) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                } else {
                    self.message = format!("Recorder unavailable: {e}");
                }
            }
        }
    }
    fn sidebar(&mut self, ctx: &egui::Context) {
        SidePanel::left("navigation")
            .exact_width(195.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(18, 22, 29))
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.add_space(9.);
                ui.horizontal(|ui| {
                    ui.image((self.logo.id(), vec2(39., 39.)));
                    ui.label(RichText::new("Metal").size(23.));
                });
                ui.add_space(29.);
                hint(ui, "WORKSPACE");
                for (i, page) in PAGES.iter().enumerate() {
                    let active = i == self.page;
                    let (r, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
                    let p = ui.painter();
                    let col = if active { LIME } else { DIM };
                    if active || resp.hovered() {
                        p.rect_filled(
                            r,
                            8.,
                            if active {
                                Color32::from_rgb(38, 51, 40)
                            } else {
                                LINE
                            },
                        );
                    }
                    let c = pos2(r.left() + 22., r.center().y);
                    let pen = Stroke::new(1.7_f32, col);
                    match i {
                        0 => {
                            for x in [-5., 5.] {
                                for y in [-5., 5.] {
                                    p.rect_stroke(
                                        Rect::from_center_size(c + vec2(x, y), Vec2::splat(7.)),
                                        1.,
                                        pen,
                                        StrokeKind::Inside,
                                    );
                                }
                            }
                        }
                        1 => {
                            p.circle_stroke(c, 9., pen);
                            p.circle_filled(c, 4., col);
                        }
                        2 => {
                            for (y, x) in [(-6., -3.), (0., 5.), (6., 0.)] {
                                p.line_segment([c + vec2(-9., y), c + vec2(9., y)], pen);
                                p.circle_filled(c + vec2(x, y), 2.6, col);
                            }
                        }
                        _ => {
                            for y in [-7., 7.] {
                                p.circle_stroke(c + vec2(6., y), 3., pen);
                                p.line_segment([c + vec2(-4., 0.), c + vec2(4., y * 0.8)], pen);
                                p.circle_stroke(c - vec2(7., 0.), 3., pen);
                            }
                        }
                    }
                    p.text(
                        c + vec2(22., 0.),
                        Align2::LEFT_CENTER,
                        *page,
                        FontId::proportional(15.),
                        col,
                    );
                    if resp.clicked() {
                        self.page = i;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    hint(ui, format!("Metal Replay   {}", env!("CARGO_PKG_VERSION")));
                    if ui
                        .add(Button::new(RichText::new("Quit Metal").color(DIM)).frame(false))
                        .clicked()
                    {
                        self.confirm = Some((
                            "Quit Metal and stop recording? Unsaved replay history will be lost."
                                .into(),
                            json!({"cmd":"quit"}),
                        ));
                    }
                    if ui
                        .add_sized(
                            [ui.available_width(), 34.],
                            Button::new("Open clips folder"),
                        )
                        .clicked()
                    {
                        self.act(json!({"cmd":"folder"}));
                    }
                    ui.separator();
                    hint(
                        ui,
                        format!(
                            "{:.1} GB free",
                            self.state["free_mb"].as_f64().unwrap_or_default() / 1024.
                        ),
                    );
                    let ratio = if !self.recording() {
                        0.
                    } else {
                        self.state["seconds"].as_f64().unwrap_or_default()
                            / self.state["settings"]["seconds"].as_f64().unwrap_or(30.)
                    };
                    ui.add(
                        ProgressBar::new(ratio.min(1.) as f32)
                            .fill(LIME)
                            .desired_height(4.),
                    );
                    ui.label(if self.state["settings"]["session"] == true {
                        "Full session".to_string()
                    } else {
                        format!("{}s replay", self.state["settings"]["seconds"])
                    });
                });
            });
    }
    fn header(&mut self, ui: &mut Ui) {
        let rec = self.recording();
        let games = self.state["settings"]["mode"] == "games";
        let paused = self.state["paused"] == true;
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(11.), Sense::hover());
            ui.painter()
                .circle_filled(dot.center(), 4.5, if rec { RED } else if games && !paused {LIME} else { DIM });
            let status = if rec {
                format!(
                    "Recording   {}",
                    clock(self.state["seconds"].as_u64().unwrap_or(0))
                )
            } else if paused {"Capture paused".into()} else if games {"Waiting for a game".into()}else{"Manual capture".into()};
            ui.label(status);
            if self.state["jobs"] != 0 {
                hint(ui, format!("{} processing", self.state["jobs"]));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if rec {
                    let text = if self.state["settings"]["session"] == true {
                        "Bookmark"
                    } else {
                        "Save replay"
                    };
                    if primary(
                        ui,
                        &format!("{}   F{}", text, self.state["settings"]["hotkey"]),
                    ) {
                        self.act(json!({"cmd":"clip"}));
                    }
                    if ui.button("Screenshot").clicked() {
                        self.act(json!({"cmd":"screenshot"}));
                    }
                    if ui.button("Stop recording").clicked() {
                        self.act(json!({"cmd":"stop"}));
                    }
                } else {
                    if primary(ui, "Start recording") {self.act(json!({"cmd":"start"}));}
                    if (!games || paused) && ui.button(if games {"Resume detection"}else{"Enable game detection"}).on_hover_text("Automatically record when a listed game runs. Display capture includes all visible windows.").clicked(){
                        let mut saved=self.state["settings"].clone();
                        saved["mode"]=json!("games");
                        self.act(json!({"cmd":"settings","settings":saved}));
                        if self.message.is_empty(){self.config.mode="games".into();}
                    }
                }
            });
        });
        ui.separator();
        ui.add_space(4.);
    }
    fn thumbnail(&mut self, ui: &mut Ui, c: &Clip, max: f32) {
        if !self.textures.contains_key(&c.id) && self.textures.len() < 60 {
            if let Ok(img) = image::open(media::path(&c.id, "jpg")) {
                let img = img.into_rgb8();
                let pixels =
                    ColorImage::from_rgb([img.width() as usize, img.height() as usize], &img);
                self.textures.insert(
                    c.id.clone(),
                    ui.ctx()
                        .load_texture(c.id.clone(), pixels, Default::default()),
                );
            }
        }
        if let Some(t) = self.textures.get(&c.id) {
            let size = vec2(max, max * 0.5625);
            let image = t.size_vec2();
            let ratio = (image.x / image.y) / (size.x / size.y);
            let crop = vec2((1. / ratio).min(1.), ratio.min(1.));
            ui.add(
                egui::Image::new(t)
                    .uv(Rect::from_center_size(pos2(0.5, 0.5), crop))
                    .maintain_aspect_ratio(false)
                    .fit_to_exact_size(size)
                    .corner_radius(8.),
            );
        }
    }
    fn library(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Library").size(26.));
            if !self.library.is_empty() {
                hint(ui, self.library.len().to_string());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Import media").clicked() {
                    self.dialog = FileDialog::new();
                    self.pick = "files".into();
                    self.dialog.pick_multiple();
                }
                if ui.button("Import Medal folder").clicked() {
                    self.dialog = FileDialog::new();
                    self.pick = "medal".into();
                    self.dialog.pick_directory();
                }
            });
        });
        ui.add_space(5.);
        if self.library.is_empty() {
            self.welcome(ui);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (i, t) in ["All", "Highlights", "Sessions", "Exports", "Cloud"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.filter, i, *t);
            }
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .background_color(PANEL)
                    .margin(8)
                    .hint_text("Search clips, games or tags")
                    .desired_width(220.),
            );
        });
        let q = self.search.to_lowercase();
        let indices: Vec<_> = self
            .library
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                let matches = match self.filter {
                    1 => c.auto,
                    2 => c.name == "Session",
                    3 => c.game == "Edit",
                    4 => !c.link.is_empty(),
                    _ => true,
                };
                matches
                    && format!("{} {} {}", c.name, c.game, c.tags)
                        .to_lowercase()
                        .contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            hint(ui, "No matching clips.")
        }
        let cols = (ui.available_width() / 245.).floor().clamp(2., 5.) as usize;
        let mut visible = Vec::new();
        for row in indices.chunks(cols) {
            ui.columns(cols, |columns| {
                for (col, &idx) in row.iter().enumerate() {
                    let ui = &mut columns[col];
                    let c = self.library[idx].clone();
                    let w = ui.available_width() - 26.;
                    let card = box_frame().inner_margin(12).show(ui, |ui| {
                        let size = vec2(w, w * 0.5625);
                        let area = Rect::from_min_size(ui.next_widget_position(), size);
                        if ui.is_rect_visible(area) {
                            visible.push(c.id.clone());
                            self.thumbnail(ui, &c, w);
                        }
                        if !self.textures.contains_key(&c.id) || !ui.is_rect_visible(area) {
                            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().rect_filled(r, 6., INK);
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                c.kind.to_uppercase(),
                                FontId::proportional(15.),
                                DIM,
                            );
                        }
                        if c.duration > 0. {
                            let badge = Rect::from_min_size(
                                area.right_bottom() - vec2(68., 32.),
                                vec2(60., 24.),
                            );
                            ui.painter()
                                .rect_filled(badge, 6., Color32::from_black_alpha(195));
                            ui.painter().text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                clock(c.duration.round() as u64),
                                FontId::proportional(13.),
                                LIGHT,
                            );
                        }
                        ui.add(
                            Label::new(RichText::new(&c.name).size(16.).color(LIGHT)).truncate(),
                        );
                        let game = if c.game.is_empty() {
                            "Desktop"
                        } else {
                            &c.game
                        };
                        ui.add(
                            Label::new(
                                RichText::new(format!(
                                    "{game}   ·   {}{}",
                                    if c.auto { "Highlight" } else { &c.kind },
                                    if c.link.is_empty() {
                                        ""
                                    } else {
                                        "   ·   Cloud"
                                    }
                                ))
                                .color(DIM),
                            )
                            .truncate(),
                        );
                    });
                    let resp = ui
                        .interact(card.response.rect, ui.id().with(&c.id), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if resp.hovered() {
                        ui.painter().rect_stroke(
                            resp.rect,
                            12.,
                            Stroke::new(1_f32, LIME),
                            StrokeKind::Inside,
                        );
                    }
                    if resp.clicked() {
                        self.selection = Some(c);
                    }
                }
            });
        }
        self.textures.retain(|id, _| visible.contains(id));
    }
    fn welcome(&mut self, ui: &mut Ui) {
        let rec = self.recording();
        let s = &self.state["settings"];
        let session = s["session"] == true;
        let watching = s["mode"] == "games" && self.state["paused"] != true;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 236.), Sense::hover());
        horizon::paint(ui, r);
        let x = r.left() + 30.;
        let text = |dy: f32, t: &str, size: f32, c| {
            ui.painter().text(
                pos2(x, r.top() + dy),
                Align2::LEFT_CENTER,
                t,
                FontId::proportional(size),
                c,
            );
        };
        text(
            38.,
            if session {
                "FULL SESSION"
            } else {
                "INSTANT REPLAY"
            },
            12.,
            LIME,
        );
        text(
            86.,
            if rec {
                "Recording now"
            } else if watching {
                "Ready for your game"
            } else {
                "Your first clip"
            },
            if r.width() < 720. { 26. } else { 32. },
            LIGHT,
        );
        text(
            124.,
            if rec {
                "Your clips will appear here."
            } else if watching {
                "Capture starts when a listed game opens."
            } else {
                "Start recording to capture your gameplay."
            },
            14.,
            Color32::from_rgb(195, 207, 218),
        );
        let key = Rect::from_min_size(pos2(x, r.top() + 160.), vec2(50., 34.));
        let p = ui.painter();
        p.rect_filled(key, 8., LIME);
        p.text(
            key.center(),
            Align2::CENTER_CENTER,
            format!("F{}", s["hotkey"]),
            FontId::proportional(16.),
            INK,
        );
        p.text(
            key.right_center() + vec2(13., 0.),
            Align2::LEFT_CENTER,
            if session {
                "Add a bookmark".to_string()
            } else {
                format!("Save the last {} seconds", s["seconds"])
            },
            FontId::proportional(15.),
            LIGHT,
        );
        ui.add_space(12.);
        ui.horizontal(|ui| {
            title(ui, "Capture settings");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.link("Edit settings").clicked() {
                    self.page = 1;
                }
            });
        });
        ui.columns(3, |cols| {
            for (ui, (name, value, detail)) in cols.iter_mut().zip([
                (
                    "Video",
                    format!("{} px   /   {} fps", s["width"], s["fps"]),
                    format!("Display {}", s["monitor"]),
                ),
                (
                    "Audio",
                    if s["audio"] == "" || (s["encoder"] == "lean" && !cfg!(windows)) {
                        "Muted"
                    } else {
                        "Enabled"
                    }
                    .to_owned(),
                    if s["encoder"] == "lean" && !cfg!(windows) {
                        "Lean is video only"
                    } else if s["audio"] == "" {
                        "No tracks"
                    } else {
                        "Input configured"
                    }
                    .to_owned(),
                ),
                (
                    "Save alerts",
                    if s["alerts"] == true {
                        "Sound + popup"
                    } else {
                        "Off"
                    }
                    .to_owned(),
                    "After each clip".to_owned(),
                ),
            ]) {
                box_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    hint(ui, name);
                    ui.label(RichText::new(value).size(17.).color(LIGHT));
                    hint(ui, detail);
                });
            }
        });
        ui.add_space(6.);
        hint(
            ui,
            if s["window"] == "" {
                "Display capture includes other visible windows. Close this window to keep Metal running in the background."
            } else {
                "Window capture is configured. Close this window to keep Metal running in the background."
            },
        );
    }
}
impl Desktop {
    fn preferences(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(PAGES[self.page]).size(26.));
            if self.recording() {
                hint(ui, "Stop recording before saving settings.");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.recording() && primary(ui, "Save settings") {
                    let restart = self.state["settings"]["api"] != self.config.api;
                    self.act(json!({"cmd":"settings","settings":self.config}));
                    if self.message.is_empty() && restart {
                        self.message =
                            "Saved. Quit and reopen Metal to change integration access.".into();
                    }
                }
                if ui.button("Reset changes").clicked() {
                    if let Ok(c) = serde_json::from_value(self.state["settings"].clone()) {
                        self.config = c;
                    }
                }
            });
        });
        let c = &mut self.config;
        if self.page == 3 {
            box_frame().show(ui,|ui|{
                ui.set_width(ui.available_width());
                title(ui,"Discord");
                hint(ui,"Send individual videos to a channel after confirmation. Keep the webhook private.");
                field(ui,"Channel webhook",&mut c.webhook,true);
            });
            box_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                title(ui, "Self-hosted cloud");
                hint(
                    ui,
                    "Connect your own Metal server to back up clips and create viewing links.",
                );
                field(ui, "Server URL", &mut c.cloud, false);
                field(ui, "Upload secret", &mut c.key, true);
                ui.checkbox(
                    &mut c.auto_upload,
                    "Automatically upload new videos with permanent unlisted links",
                );
            });
            if ui.button("Sync library").clicked() {
                self.act(json!({"cmd":"sync"}));
            }
            return;
        }
        box_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            title(ui, "Recording");
            ui.horizontal_wrapped(|ui| {
                for (mode, label) in [
                    ("games", "Game detection"),
                    ("manual", "Manual"),
                    ("desktop", "Desktop"),
                ] {
                    ui.selectable_value(&mut c.mode, mode.to_string(), label);
                }
            });
            hint(
                ui,
                match c.mode.as_str() {
                    "games" => "Recording starts when a listed game opens and stops when it exits.",
                    "desktop" => "Capture starts when Metal opens.",
                    _ => "Use Start recording to begin capture.",
                },
            );
            ui.horizontal_wrapped(|ui| {
                number(ui, "Monitor", &mut c.monitor, 0, 32);
                number(ui, "Replay (seconds)", &mut c.seconds, 15, 1200);
                number(ui, "Hotkey  F", &mut c.hotkey, 1, 12);
            });
            hint(
                ui,
                "Display capture records everything visible on your monitor.",
            );
            ui.checkbox(
                &mut c.session,
                "Record full sessions and use the hotkey for bookmarks",
            );
            ui.checkbox(
                &mut c.alerts,
                "Play a sound and show a popup when a clip is saved",
            );
            ui.checkbox(&mut c.login, "Start in the background at sign-in");
            ui.horizontal(|ui| {
                number(
                    ui,
                    "Free space reserve (MB)",
                    &mut c.reserve_mb,
                    512,
                    1000000,
                )
            });
            #[cfg(windows)]
            field(
                ui,
                "Window title (exact, requires Auto or H.264). Leave blank for the whole display.",
                &mut c.window,
                false,
            );
        });
        box_frame().show(ui,|ui|{
            ui.set_width(ui.available_width());
            title(ui,"Video and audio");
            ui.horizontal_wrapped(|ui|{
                for (title,w,fps,enc) in controls::PRESETS{
                    if ui.selectable_label((c.width,c.fps,c.encoder.as_str())==(w,fps,enc),title).clicked(){
                        c.width=w;c.fps=fps;c.encoder=enc.into();
                    }
                }
            });
            ui.horizontal_wrapped(|ui|{
                ui.label("Encoder");
                let encoders:&[&str]=if cfg!(target_os="macos"){&["lean","auto","h264_videotoolbox","libx264"]}else{&["lean","auto","h264_nvenc","h264_qsv","h264_amf","libx264"]};
                choice(ui,"encoder",&mut c.encoder,encoders);
                number(ui,"Width (px)",&mut c.width,320,3840);
                number(ui,"FPS",&mut c.fps,10,120);
            });
            field(ui,"Audio tracks, separated by commas",&mut c.audio,false);
            hint(ui,if cfg!(windows){"Use system or separate tracks like game, Discord.exe, mic. Leave blank for silent video."}else if cfg!(target_os="macos"){"Select Auto for audio and enter AVFoundation device indices. Lean is silent."}else{"Select Auto for audio and enter PulseAudio sources. Lean is silent."});
        });
        box_frame().show(ui,|ui|{
            ui.set_width(ui.available_width());
            title(ui,"Games and integrations");
            field(ui,"Game process names (comma-separated)",&mut c.games,false);
            ui.label("Per-game presets");
            ui.add(TextEdit::multiline(&mut c.profiles).desired_rows(2).desired_width(f32::INFINITY).hint_text("cs2 = Competitive\ndota2 = Balanced"));
            ui.checkbox(&mut c.api,"Enable local HTTP API and game integrations after restart");
            hint(ui,"Optional for CS2 and Dota 2. Save the private configuration in the game's integration folder.");
            ui.horizontal(|ui|{
                for (game,label) in [("cs2","Save CS2 config"),("dota2","Save Dota 2 config")]{
                    if ui.button(label).clicked(){
                        self.pick=game.into();
                        self.dialog=FileDialog::new().default_file_name("gamestate_integration_metal.cfg");
                        self.dialog.save_file();
                    }
                }
            });
        });
        if ui.button("Check for updates").clicked() {
            self.act(json!({"cmd":"updates"}));
        }
    }
    fn detail(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.selection.take() else {
            return;
        };
        let mut open_detail = true;
        let mut done = false;
        let id = c.id.clone();
        let local = c.path().is_file();
        Window::new("Clip details").open(&mut open_detail).collapsible(false).resizable(true).default_width(456.).vscroll(true).show(ctx,|ui|{
            self.thumbnail(ui,&c,ui.available_width().min(480.));
            ui.horizontal_wrapped(|ui|{
                if local && primary(ui,"Open file"){
                    if let Err(e)=open_file(&c){self.message=e.to_string();}
                }
                if local && ui.button("Add to editor").clicked(){
                    self.project.add(&c);self.page=2;done=true;
                }
                if local && ui.button("Save copy").clicked(){
                    self.pick=format!("copy:{id}");
                    let name=if c.kind=="sticker"{if c.name=="Screenshot"{"Screenshot.png"}else{&c.name}}else{"Metal.mp4"};
                    self.dialog=FileDialog::new().default_file_name(name);
                    self.dialog.save_file();
                }
            });
            field(ui,"Name",&mut c.name,false);
            field(ui,"Tags",&mut c.tags,false);
            if ui.button("Save details").clicked(){
                self.act(json!({"cmd":"tag","id":id,"name":c.name,"tags":c.tags}));
                self.refresh();done=true;
            }
            for mark in &c.marks{hint(ui,format!("{}  {}",clock(mark["time"].as_f64().unwrap_or_default() as u64),mark["name"].as_str().unwrap_or("")));}
            if local && c.kind=="video"{
                ui.separator();
                if self.state["settings"]["webhook"]!="" && ui.button("Send to Discord").clicked(){
                    self.confirm=Some(("Send this video to your Discord channel?".into(),json!({"cmd":"discord","id":id})));done=true;
                }
                if self.state["settings"]["cloud"]!=""{
                    ui.checkbox(&mut self.public,"Publish to profile");
                    ui.checkbox(&mut self.permanent,"Permanent link (otherwise expires in 14 days)");
                    if ui.button("Upload and share").clicked(){
                        self.act(json!({"cmd":"upload","id":id,"public":self.public,"days":if self.permanent{0}else{14}}));done=true;
                    }
                }else if ui.button("Set up sharing").clicked(){self.page=3;done=true;}
            }
            if !c.link.is_empty(){
                if ui.button("Copy viewing link").clicked(){ctx.copy_text(c.link.clone());self.message="Link copied".into();}
                if local && ui.button("Free local space").clicked(){
                    self.confirm=Some(("Remove the local copy after verifying the cloud backup?".into(),json!({"cmd":"free","id":id})));done=true;
                }
                if !local && ui.button("Download").clicked(){self.act(json!({"cmd":"download","id":id}));done=true;}
            }
        });
        if open_detail && !done {
            self.selection = Some(c)
        } else {
            self.public = false;
            self.permanent = false;
        }
    }
    fn files(&mut self, ctx: &egui::Context) -> Result<()> {
        self.dialog.update(ctx);
        if let Some(paths) = self.dialog.take_picked_multiple() {
            self.act(json!({"cmd":"import_local","paths":paths}));
        }
        if let Some(path) = self.dialog.take_picked() {
            if self.pick == "medal" {
                self.confirm=Some(("Copy MP4s from this folder and its subfolders? Originals stay in place. No cloud uploads.".into(),json!({"cmd":"import_local","medal":true,"paths":[path]})));
            } else if let Some(id) = self.pick.strip_prefix("copy:") {
                let clip = media::get(id)?;
                let mut out = File::create_new(path).context("Choose a new file name")?;
                std::io::copy(&mut File::open(clip.path())?, &mut out)?;
                self.message = "Copy saved".into();
            } else {
                let result = ipc::call(json!({"cmd":"integration","game":self.pick}))?;
                fs::write(
                    path,
                    result["config"].as_str().context("No config returned")?,
                )?;
                self.message = "Game configuration saved".into();
            }
        }
        Ok(())
    }
}
fn open_file(c: &Clip) -> Result<()> {
    let path = env::current_dir()?.join(c.path());
    open(path.to_str().context("Unsupported file path")?)
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.sidebar(ctx);
        TopBottomPanel::bottom("status")
            .frame(Frame::new().fill(PANEL).inner_margin(12))
            .show(ctx, |ui| {
                let warn = self.state["warnings"].as_str().unwrap_or_default();
                let text = if !self.message.is_empty() {
                    &self.message
                } else if !warn.is_empty() {
                    warn
                } else if self.state["hotkey"] == false {
                    "Shortcut unavailable. Choose a different F-key."
                } else {
                    self.state["message"].as_str().unwrap_or_default()
                };
                ui.horizontal(|ui| {
                    if !self.message.is_empty() && ui.small_button("Dismiss").clicked() {
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(Id::new("dismiss"), true));
                    }
                    ui.add(
                        Label::new(
                            RichText::new(if text.is_empty() { "Ready" } else { text })
                                .color(if warn.is_empty() { DIM } else { RED }),
                        )
                        .truncate(),
                    )
                    .on_hover_text(text);
                });
                if ctx
                    .data_mut(|d| d.remove_temp::<bool>(Id::new("dismiss")))
                    .is_some()
                {
                    self.message.clear();
                }
            });
        CentralPanel::default()
            .frame(Frame::new().fill(INK).inner_margin(24))
            .show(ctx, |ui| {
                self.header(ui);
                ScrollArea::vertical()
                    .id_salt(self.page)
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        0 => self.library(ui),
                        2 => {
                            if let Some(cmd) = self.project.draw(ui, &self.library) {
                                self.act(cmd);
                            }
                        }
                        _ => self.preferences(ui),
                    });
            });
        self.detail(ctx);
        if let Err(e) = self.files(ctx) {
            self.message = format!("{e:#}");
        }
        if let Some((prompt, cmd)) = self.confirm.clone() {
            Modal::new(Id::new("confirm")).show(ctx, |ui| {
                ui.set_max_width(380.);
                title(ui, "Metal Replay");
                ui.label(prompt);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                    }
                    if primary(ui, "Confirm") {
                        let quit = cmd["cmd"] == "quit";
                        self.act(cmd);
                        self.confirm = None;
                        if quit && self.message.is_empty() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                    }
                });
            });
        }
    }
}

#[derive(Serialize)]
struct Cut {
    id: String,
    start: f64,
    end: f64,
    speed: f64,
    volumes: Vec<f64>,
}
#[derive(Serialize)]
struct Layer {
    id: String,
    start: f64,
    end: f64,
    x: u32,
    y: u32,
    text: String,
    size: u32,
    color: String,
    volume: f64,
    animate: bool,
}
#[derive(Default, Serialize)]
struct Project {
    name: String,
    cuts: Vec<Cut>,
    layers: Vec<Layer>,
    format: String,
    effect: String,
    watermark: bool,
    outro: bool,
}
impl Project {
    fn add(&mut self, c: &Clip) {
        if c.kind == "video" {
            self.cuts.push(Cut {
                id: c.id.clone(),
                start: 0.,
                end: c.duration,
                speed: 1.,
                volumes: vec![1.; c.tracks.len()],
            });
        } else {
            self.layer(c.id.clone());
        }
    }
    fn layer(&mut self, id: String) {
        self.layers.push(Layer {
            size: if id.is_empty() { 50 } else { 200 },
            id,
            start: 0.,
            end: 3.,
            x: 8,
            y: 12,
            text: "Caption".into(),
            color: "#ffffff".into(),
            volume: 1.,
            animate: false,
        });
    }
    fn draw(&mut self, ui: &mut Ui, items: &[Clip]) -> Option<Value> {
        if self.format.is_empty() {
            self.format = "1080".into();
            self.effect = "none".into();
            self.name = "Highlight".into();
        }
        let mut export = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Editor").size(26.));
            let total: f64 = self.cuts.iter().map(|c| (c.end - c.start) / c.speed).sum();
            hint(ui, clock(total as u64));
            if !self.cuts.is_empty() && primary(ui, "Export MP4") {
                export = Some(json!({"cmd":"edit","edit":self}));
            }
        });
        box_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            field(ui, "Video name", &mut self.name, false);
            ui.horizontal_wrapped(|ui| {
                ui.label("Format");
                choice(
                    ui,
                    "format",
                    &mut self.format,
                    &["1080", "720", "vertical", "square"],
                );
                ui.label("Effect");
                choice(
                    ui,
                    "effect",
                    &mut self.effect,
                    &["none", "mono", "vivid", "negative", "fade", "mirror"],
                );
                ui.checkbox(&mut self.watermark, "Watermark");
                ui.checkbox(&mut self.outro, "Outro");
            });
            ui.horizontal(|ui| {
                ui.menu_button("Add media", |ui| {
                    ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                        for c in items.iter().filter(|c| c.path().is_file()) {
                            if ui.button(&c.name).clicked() {
                                self.add(c);
                                ui.close_menu();
                            }
                        }
                    });
                });
                if ui.button("Add caption").clicked() {
                    self.layer(String::new());
                }
            });
        });
        if self.cuts.is_empty() {
            hint(
                ui,
                "Add a local video from your library. Cut and layer times are in seconds.",
            );
        }
        let mut change = None;
        let count = self.cuts.len();
        for (i, cut) in self.cuts.iter_mut().enumerate() {
            let Some(c) = items.iter().find(|c| c.id == cut.id) else {
                continue;
            };
            ui.push_id(("cut", i), |ui| {
                box_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        title(ui, &format!("{}   {}", i + 1, c.name));
                        if ui.button("Play source").clicked() {
                            let _ = open_file(c);
                        }
                        if i > 0 && ui.button("Up").clicked() {
                            change = Some((i, i - 1));
                        }
                        if i + 1 < count && ui.button("Down").clicked() {
                            change = Some((i, i + 1));
                        }
                        if ui.button("Remove").clicked() {
                            change = Some((i, i));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        number(ui, "In", &mut cut.start, 0., cut.end);
                        number(ui, "Out", &mut cut.end, cut.start, c.duration);
                        number(ui, "Speed", &mut cut.speed, 0.25, 4.);
                    });
                    for (track, v) in c.tracks.iter().zip(&mut cut.volumes) {
                        ui.add(Slider::new(v, 0.0..=4.0).text(track));
                    }
                })
            });
        }
        if let Some((a, b)) = change {
            if a == b {
                self.cuts.remove(a);
            } else {
                self.cuts.swap(a, b);
            }
        }
        let mut remove = None;
        for (i, l) in self.layers.iter_mut().enumerate() {
            ui.push_id(("layer", i), |ui| {
                box_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if l.id.is_empty() {
                        field(ui, "Caption", &mut l.text, false);
                    } else if let Some(item) = items.iter().find(|c| c.id == l.id) {
                        title(ui, &item.name);
                    }
                    ui.horizontal_wrapped(|ui| {
                        number(ui, "Start", &mut l.start, 0., l.end);
                        number(ui, "End", &mut l.end, l.start, 86400.);
                        number(ui, "X %", &mut l.x, 0, 100);
                        number(ui, "Y %", &mut l.y, 0, 100);
                        number(ui, "Size", &mut l.size, 8, 1400);
                        number(ui, "Gain", &mut l.volume, 0., 4.);
                        ui.checkbox(&mut l.animate, "Slide in");
                        if ui.button("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                })
            });
        }
        if let Some(i) = remove {
            self.layers.remove(i);
        }
        export
    }
}

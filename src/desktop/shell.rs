use super::*;
use egui_phosphor::fill as i;

pub(super) fn fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Fill);
    for path in [
        "C:/Windows/Fonts/segoeui.ttf",
        "/usr/share/fonts/truetype/open-sans/OpenSans-Regular.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
    ] {
        if let Ok(bytes) = fs::read(path) {
            f.font_data
                .insert("ui".into(), FontData::from_owned(bytes).into());
            f.families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .insert(0, "ui".into());
            break;
        }
    }
    ctx.set_fonts(f);
}
// Include clickable widgets outside egui's standard Button implementation.
pub(super) fn cursor(ctx: &egui::Context) {
    if ctx.output(|o| o.cursor_icon) != CursorIcon::Default {
        return;
    }
    let ids = ctx.interaction_snapshot(|s| s.hovered.clone());
    if ids.iter().any(|id| {
        ctx.read_response(*id)
            .is_some_and(|r| r.enabled() && r.sense.senses_click() && !r.sense.senses_drag())
    }) {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}
pub(super) fn icon(ui: &mut Ui, glyph: &str, label: &str, active: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(42.), Sense::click());
    if active || resp.hovered() {
        ui.painter().circle_filled(
            r.center(),
            21.,
            if active { Color32::from_gray(62) } else { LINE },
        );
    }
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(22.),
        if active || resp.hovered() { LIGHT } else { DIM },
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
}
pub(super) fn game(name: &str) -> &str {
    match name {
        "robloxplayerbeta" => "Roblox",
        "cs2" => "Counter-Strike 2",
        "valorant-win64-shipping" => "VALORANT",
        "fortniteclient-win64-shipping" => "Fortnite",
        "rocketleague" => "Rocket League",
        "r5apex" => "Apex Legends",
        "dota2" => "Dota 2",
        "gta5" => "GTA V",
        "minecraft.windows" => "Minecraft",
        "league of legends" => "League of Legends",
        "" => "Desktop",
        s => s,
    }
}
impl Desktop {
    pub(super) fn go(&mut self, page: usize) {
        if self.page != page {
            self.history.push(self.page);
            self.forward.clear();
            self.page = page;
        }
    }
    pub(super) fn rail(&mut self, ctx: &egui::Context) {
        SidePanel::left("rail")
            .exact_width(67.)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(12, 10)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 17.;
                for (page, glyph, name) in [
                    (4, i::HOUSE, "Home"),
                    (0, i::FILM_SLATE, "Library"),
                    (5, i::GAME_CONTROLLER, "Games"),
                    (2, i::SCISSORS, "Editor"),
                    (3, i::SHARE_NETWORK, "Sharing"),
                ] {
                    if icon(ui, glyph, name, self.page == page) {
                        self.go(page);
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    if icon(ui, i::GEAR_SIX, "Capture settings", self.page == 1) {
                        self.go(1);
                    }
                    if icon(ui, i::POWER, "Quit Metal", false) {
                        self.confirm = Some((
                            "Quit Metal and stop recording? Unsaved replay history will be lost."
                                .into(),
                            json!({"cmd":"quit"}),
                        ));
                    }
                    if icon(ui, i::FOLDER_OPEN, "Open clips folder", false) {
                        self.act(json!({"cmd":"folder"}));
                    }
                });
            });
    }
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        TopBottomPanel::top("bar")
            .exact_height(61.)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(12, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    if ui
                        .add(Button::image((self.logo.id(), Vec2::splat(34.))).frame(false))
                        .on_hover_text("Home")
                        .clicked()
                    {
                        self.go(4);
                    }
                    for back in [true, false] {
                        let enabled = if back {
                            !self.history.is_empty()
                        } else {
                            !self.forward.is_empty()
                        };
                        let arrow = if back { i::ARROW_LEFT } else { i::ARROW_RIGHT };
                        if ui
                            .add_enabled(
                                enabled,
                                Button::new(RichText::new(arrow).size(17.))
                                    .frame(false)
                                    .min_size(vec2(31., 32.)),
                            )
                            .on_hover_text(if back { "Back" } else { "Forward" })
                            .clicked()
                        {
                            if back {
                                self.forward.push(self.page);
                                self.page = self.history.pop().unwrap();
                            } else {
                                self.history.push(self.page);
                                self.page = self.forward.pop().unwrap();
                            }
                        }
                    }
                    let rec = self.recording();
                    let paused = self.state["paused"] == true;
                    let games = self.state["settings"]["mode"] == "games";
                    let title = if rec {
                        "Now Clipping"
                    } else if paused {
                        "Paused"
                    } else if games {
                        "Game detection"
                    } else {
                        "Manual capture"
                    };
                    let subtitle = if rec {
                        game(self.state["game"].as_str().unwrap_or(""))
                    } else if games && !paused {
                        "Waiting for game"
                    } else {
                        "Standby"
                    };
                    let (r, response) = ui.allocate_exact_size(
                        vec2(
                            if ui.available_width() > 1060. {
                                245.
                            } else {
                                163.
                            },
                            54.,
                        ),
                        Sense::click(),
                    );
                    let p = ui.painter().with_clip_rect(r);
                    if response.hovered() {
                        p.rect_filled(r, 6., LINE);
                    }
                    p.circle_filled(
                        r.left_center() + vec2(9., 0.),
                        4.,
                        if rec {
                            RED
                        } else if paused {
                            DIM
                        } else {
                            LIME
                        },
                    );
                    for (y, t, size, c) in [(-11., title, 12., DIM), (9., subtitle, 15., LIGHT)] {
                        p.text(
                            r.left_center() + vec2(22., y),
                            Align2::LEFT_CENTER,
                            t,
                            FontId::proportional(size),
                            c,
                        );
                    }
                    if response.on_hover_text("Capture settings").clicked() {
                        self.go(1);
                    }
                    let s = &self.state["settings"];
                    let label = if s["session"] == true {
                        "Bookmark".to_string()
                    } else {
                        format!("Clip {}s", s["seconds"])
                    };
                    let key = format!("F{}", s["hotkey"]);
                    let hot = ui
                        .add(Button::new(key).fill(LINE))
                        .on_hover_text(if rec { "Save now" } else { "Configure hotkey" })
                        .clicked();
                    if ui.add(Button::new(label).frame(false)).clicked() || hot {
                        if rec {
                            self.act(json!({"cmd":"clip"}));
                        } else {
                            self.go(1);
                        }
                    }
                    ui.add_space(12.);
                    if rec {
                        if icon(ui, i::CAMERA, "Take screenshot", false) {
                            self.act(json!({"cmd":"screenshot"}));
                        }
                        hint(ui, clock(self.state["seconds"].as_u64().unwrap_or(0)));
                    }
                    if ui
                        .add(
                            Button::new(if rec {
                                "Stop recording"
                            } else {
                                "Start recording"
                            })
                            .frame(false),
                        )
                        .clicked()
                    {
                        self.act(json!({"cmd":if rec{"stop"}else{"start"}}));
                    }
                    if !rec
                        && (!games || paused)
                        && ui
                            .button(if games {
                                "Resume detection"
                            } else {
                                "Enable game detection"
                            })
                            .clicked()
                    {
                        let mut saved = self.state["settings"].clone();
                        saved["mode"] = json!("games");
                        self.act(json!({"cmd":"settings","settings":saved}));
                        if self.message.is_empty() {
                            self.config.mode = "games".into();
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon(ui, i::BELL, "Save alerts and settings", false) {
                            self.go(1);
                        }
                        if icon(ui, i::MAGNIFYING_GLASS, "Search clips", false) {
                            self.go(0);
                            self.gallery.focus = true;
                        }
                        if ui.available_width() > 180.
                            && ui
                                .add(
                                    Button::new(format!("{}   MY RECAP", i::PLAY))
                                        .corner_radius(16.)
                                        .stroke(Stroke::new(1_f32, DIM))
                                        .fill(Color32::from_rgb(50, 27, 84)),
                                )
                                .clicked()
                        {
                            self.go(4);
                        }
                    });
                });
            });
    }
}

#[test]
fn pointer_follows_enabled_controls() {
    let ctx = egui::Context::default();
    let mut style = Style::default();
    style.visuals.interact_cursor = Some(CursorIcon::PointingHand);
    ctx.set_style(style);
    let mut centers = vec![];
    let mut value = false;
    let mut text = String::new();
    for index in 0..6 {
        let mut input = RawInput::default();
        if index > 0 {
            input.events.push(Event::PointerMoved(centers[index - 1]));
        }
        let output = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                centers = vec![
                    ui.button("Start").rect.center(),
                    ui.checkbox(&mut value, "Alerts").rect.center(),
                    ui.selectable_label(false, "Games").rect.center(),
                    ui.text_edit_singleline(&mut text).rect.center(),
                    ui.add_enabled(false, Button::new("Disabled")).rect.center(),
                ];
            });
            cursor(ctx);
        });
        if index > 0 {
            assert_eq!(
                output.platform_output.cursor_icon,
                match index {
                    4 => CursorIcon::Text,
                    5 => CursorIcon::Default,
                    _ => CursorIcon::PointingHand,
                },
                "control {index}"
            );
        }
    }
}

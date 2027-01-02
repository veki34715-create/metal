use super::shell::{game, icon};
use super::*;
use chrono::{DateTime, Local};
use egui_phosphor::fill as i;

const SUB: Color32 = Color32::from_rgb(32, 32, 34);
const TYPES: [(&str, &str); 7] = [
    (i::GRID_FOUR, "All"),
    (i::CAMERA, "Screenshots"),
    (i::FILM_STRIP, "Projects"),
    (i::STAR, "Highlights"),
    (i::CLOUD, "Shared"),
    (i::CLOCK, "Sessions"),
    (i::FOLDER, "Imports"),
];
#[derive(Default)]
pub(super) struct Gallery {
    pub sizes: HashMap<String, Option<u64>>,
    pub focus: bool,
    filter: usize,
    collapsed: bool,
    oldest: bool,
    game: String,
    tag: String,
    feature: usize,
    pub credits: bool,
}
fn matches(c: &Clip, n: usize) -> bool {
    match n {
        1 => c.kind == "sticker",
        2 => c.game == "Edit",
        3 => c.auto,
        4 => !c.link.is_empty(),
        5 => c.name == "Session",
        6 => c.game == "Import",
        _ => true,
    }
}
fn date(c: &Clip) -> DateTime<Local> {
    DateTime::from_timestamp(c.created as i64, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}
fn row(ui: &mut Ui, glyph: &str, label: &str, count: Option<usize>, active: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    if active || resp.hovered() {
        p.rect_filled(r, 0., if active { Color32::from_gray(50) } else { LINE });
    }
    let color = if active || resp.hovered() { LIGHT } else { DIM };
    for (x, t, size) in [(23., glyph, 16.), (41., label, 14.)] {
        p.text(
            r.left_center() + vec2(x, 0.),
            if x < 30. {
                Align2::CENTER_CENTER
            } else {
                Align2::LEFT_CENTER
            },
            t,
            FontId::proportional(size),
            color,
        );
    }
    if let Some(n) = count {
        p.text(
            r.right_center() - vec2(20., 0.),
            Align2::RIGHT_CENTER,
            n,
            FontId::proportional(13.),
            color,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn item_count(n: usize) -> String {
    format!("{n} {}", if n == 1 { "item" } else { "items" })
}
fn filtered(clips: &[Clip], g: &Gallery, search: &str) -> Vec<usize> {
    let q = search.to_lowercase();
    let mut ids: Vec<_> = clips
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            matches(c, g.filter)
                && (g.game.is_empty() || game(&c.game) == g.game)
                && (g.tag.is_empty() || c.tags.split(',').any(|t| t.trim() == g.tag))
                && (q.is_empty()
                    || format!("{} {} {} {}", c.name, c.game, game(&c.game), c.tags)
                        .to_lowercase()
                        .contains(&q))
        })
        .map(|(idx, _)| idx)
        .collect();
    if g.oldest {
        ids.reverse();
    }
    ids
}
impl Desktop {
    fn import(&mut self, folder: bool) {
        self.dialog = FileDialog::new();
        self.pick = if folder { "medal" } else { "files" }.into();
        if folder {
            self.dialog.pick_directory();
        } else {
            self.dialog.pick_multiple();
        }
    }
    fn reset_filters(&mut self, n: usize) {
        self.gallery.filter = n;
        self.gallery.game.clear();
        self.gallery.tag.clear();
        self.search.clear();
    }
    pub(super) fn collections(&mut self, ctx: &egui::Context) {
        if self.gallery.collapsed {
            return;
        }
        let width = (ctx.screen_rect().width() * 0.176).clamp(204., 262.);
        SidePanel::left("collections")
            .resizable(false)
            .exact_width(width)
            .show_separator_line(false)
            .frame(Frame::new().fill(SUB))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                ui.horizontal(|ui| {
                    ui.set_height(56.);
                    ui.add_space(16.);
                    ui.label(RichText::new("Library").size(17.).color(LIGHT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(10.);
                        if icon(ui, i::SIDEBAR, "Collapse library", false) {
                            self.gallery.collapsed = true;
                        }
                    });
                });
                let h = ui.available_height() - 142.;
                ScrollArea::vertical()
                    .id_salt("left")
                    .max_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_height(h);
                        for (n, (glyph, label)) in TYPES.iter().enumerate() {
                            let count = self.library.iter().filter(|c| matches(c, n)).count();
                            if row(ui, glyph, label, Some(count), self.gallery.filter == n) {
                                self.reset_filters(n);
                            }
                        }
                        if row(ui, i::GAME_CONTROLLER, "Games", None, false) {
                            self.go(5);
                        }
                        ui.add_space(24.);
                        ui.horizontal(|ui| {
                            ui.add_space(16.);
                            hint(ui, "IMPORT");
                        });
                        ui.add_space(7.);
                        if row(ui, i::DESKTOP, "Browse your PC", None, false) {
                            self.import(false);
                        }
                        if row(ui, i::FOLDER_PLUS, "Medal folder", None, false) {
                            self.import(true);
                        }
                        ui.add_space(24.);
                        ui.horizontal(|ui| {
                            ui.add_space(16.);
                            hint(ui, "MORE");
                        });
                        ui.add_space(7.);
                        if row(ui, i::FOLDER_OPEN, "Open clips folder", None, false) {
                            self.act(json!({"cmd":"folder"}));
                        }
                        if row(ui, i::GEAR, "Capture settings", None, false) {
                            self.go(1);
                        }
                    });
                ui.separator();
                if row(ui, i::CLOUD_ARROW_UP, "Backup settings", None, false) {
                    self.go(3);
                }
                ui.separator();
                Frame::new().inner_margin(12).show(ui, |ui| {
                    let free = self.state["free_mb"].as_f64().unwrap_or_default() / 1024.;
                    let total = fs2::total_space(".").unwrap_or(0) as f64 / 1073741824.;
                    ui.horizontal(|ui| {
                        hint(ui, "PC STORAGE");
                    });
                    ui.add_space(6.);
                    ui.add(
                        ProgressBar::new((1. - free / total.max(1.)).clamp(0., 1.) as f32)
                            .desired_height(5.)
                            .fill(LIGHT),
                    );
                    ui.add_space(4.);
                    hint(ui, format!("{free:.1} GB free"));
                });
            });
    }
    pub(super) fn filters(&mut self, ui: &mut Ui) -> Vec<usize> {
        let mut ids = Vec::new();
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding = vec2(7., 6.);
            if self.gallery.collapsed && icon(ui, i::SIDEBAR, "Expand library", false) {
                self.gallery.collapsed = false;
            }
            if ui
                .add(Button::new(RichText::new("Filters").size(13.)).frame(false))
                .on_hover_text("Clear filters")
                .clicked()
            {
                self.reset_filters(0);
            }
            ui.visuals_mut().widgets.inactive.weak_bg_fill = INK;
            let mut games: Vec<_> = self.library.iter().map(|c| game(&c.game)).collect();
            games.sort_unstable();
            games.dedup();
            let mut tags: Vec<_> = self
                .library
                .iter()
                .flat_map(|c| c.tags.split(',').map(str::trim))
                .filter(|t| !t.is_empty())
                .collect();
            tags.sort_unstable();
            tags.dedup();
            let g = &mut self.gallery;
            for (glyph, name, list, v) in [
                (i::GAME_CONTROLLER, "games", games, &mut g.game),
                (i::HASH, "tags", tags, &mut g.tag),
            ] {
                ComboBox::from_id_salt(name)
                    .width(55.)
                    .selected_text(RichText::new(glyph).size(18.).color(if v.is_empty() {
                        LIGHT
                    } else {
                        LIME
                    }))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(v, String::new(), format!("All {name}"));
                        for t in list {
                            ui.selectable_value(v, t.to_string(), t);
                        }
                    })
                    .response
                    .on_hover_text(if v.is_empty() {
                        format!("Filter by {name}")
                    } else {
                        v.clone()
                    });
            }
            ComboBox::from_id_salt("type")
                .width(55.)
                .selected_text(RichText::new(TYPES[g.filter].0).size(17.))
                .show_ui(ui, |ui| {
                    for (n, (_, label)) in TYPES.iter().enumerate() {
                        ui.selectable_value(&mut g.filter, n, *label);
                    }
                })
                .response
                .on_hover_text("Media type");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let resp = ui.add(
                    TextEdit::singleline(&mut self.search)
                        .hint_text(format!("{}  Search", i::MAGNIFYING_GLASS))
                        .desired_width(145.)
                        .margin(6)
                        .background_color(PANEL),
                );
                if std::mem::take(&mut g.focus) {
                    resp.request_focus();
                }
                if icon(
                    ui,
                    if g.oldest {
                        i::SORT_ASCENDING
                    } else {
                        i::SORT_DESCENDING
                    },
                    "Reverse date order",
                    false,
                ) {
                    g.oldest = !g.oldest;
                }
                ids = filtered(&self.library, g, &self.search);
                if ui.available_width() > 85. {
                    hint(ui, item_count(ids.len()));
                }
            });
        });
        ids
    }
    fn card(&mut self, ui: &mut Ui, c: &Clip) {
        let w = ui.available_width();
        let h = w * 0.5625;
        let (r, _) = ui.allocate_exact_size(vec2(w, h + 107.), Sense::hover());
        if !ui.is_rect_visible(r) {
            return;
        }
        let preview = Rect::from_min_size(r.min, vec2(w, h));
        let foot = Rect::from_min_size(r.left_bottom() - vec2(0., 46.), vec2(w, 46.));
        let body = ui
            .interact(
                Rect::from_min_max(r.min, foot.right_top()),
                ui.id().with((&c.id, "view")),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let share = ui
            .interact(foot, ui.id().with((&c.id, "share")), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        p.rect_filled(r, 7., if body.hovered() { LINE } else { PANEL });
        p.rect_filled(
            foot,
            CornerRadius {
                sw: 7,
                se: 7,
                ..Default::default()
            },
            if share.hovered() { LINE } else { SUB },
        );
        ui.scope_builder(UiBuilder::new().max_rect(preview), |ui| {
            self.thumbnail(ui, c, w);
        });
        if !self.textures.contains_key(&c.id) {
            p.text(
                preview.center(),
                Align2::CENTER_CENTER,
                if c.kind == "audio" {
                    i::MUSIC_NOTE
                } else {
                    i::FILM_SLATE
                },
                FontId::proportional(42.),
                DIM,
            );
        }
        if body.hovered() {
            p.circle_filled(preview.center(), 23., Color32::from_black_alpha(165));
            p.text(
                preview.center(),
                Align2::CENTER_CENTER,
                i::PLAY,
                FontId::proportional(22.),
                LIGHT,
            );
        }
        if c.duration > 0. {
            let b = Rect::from_min_size(preview.right_bottom() - vec2(68., 32.), vec2(60., 24.));
            p.rect_filled(b, 6., Color32::from_black_alpha(195));
            p.text(
                b.center(),
                Align2::CENTER_CENTER,
                clock(c.duration.round() as u64),
                FontId::proportional(13.),
                LIGHT,
            );
        }
        let bytes = *self
            .gallery
            .sizes
            .entry(c.id.clone())
            .or_insert_with(|| c.path().metadata().ok().map(|m| m.len()));
        let meta = bytes.map_or_else(
            || "Cloud".into(),
            |n| {
                if n < 100000 {
                    format!("On Device   •   {} KB", n / 1000)
                } else {
                    format!("On Device   •   {:.1} MB", n as f64 / 1e6)
                }
            },
        );
        let at = preview.left_bottom() + vec2(13., 0.);
        p.text(
            at + vec2(0., 19.),
            Align2::LEFT_CENTER,
            &c.name,
            FontId::proportional(15.),
            LIGHT,
        );
        p.text(
            at + vec2(0., 41.),
            Align2::LEFT_CENTER,
            format!(
                "{}  {}   •   {}",
                i::DESKTOP,
                meta,
                date(c).format("%b %-d, %Y")
            ),
            FontId::proportional(12.),
            DIM,
        );
        let link = !c.link.is_empty();
        let action = if link {
            "Copy Link"
        } else if c.kind == "video" {
            "Create Link"
        } else {
            "Details"
        };
        p.text(
            foot.left_center() + vec2(14., 0.),
            Align2::LEFT_CENTER,
            format!(
                "{}  {action}",
                if link {
                    i::COPY
                } else {
                    i::LINK_SIMPLE_HORIZONTAL
                }
            ),
            FontId::proportional(14.),
            LIGHT,
        );
        p.text(
            foot.right_center() - vec2(14., 0.),
            Align2::RIGHT_CENTER,
            if link { i::CLOUD } else { i::ARROW_UP_RIGHT },
            FontId::proportional(18.),
            LIGHT,
        );
        if body.clicked() {
            self.selection = Some(c.clone());
        }
        if share.clicked() {
            if link {
                ui.ctx().copy_text(c.link.clone());
                self.message = "Link copied".into();
            } else if c.kind != "video" {
                self.selection = Some(c.clone());
            } else if self.state["settings"]["cloud"] == "" {
                self.go(3);
                self.message = "Connect a server to create a viewing link.".into();
            } else {
                self.confirm = Some((
                    "Upload this clip and create an unlisted link for 14 days?".into(),
                    json!({"cmd":"upload","id":c.id,"public":false,"days":14}),
                ));
            }
        }
    }
    pub(super) fn library(&mut self, ui: &mut Ui, mut ids: &[usize]) {
        if ids.is_empty() {
            if self.library.is_empty() {
                self.recap(ui);
                if primary(ui, "Browse your PC") {
                    self.import(false);
                }
            } else if ui.button("No matches   ·   Clear filters").clicked() {
                self.reset_filters(0);
            }
            return;
        }
        let cols = ((ui.available_width() + 16.) / 342.).floor().clamp(2., 6.) as usize;
        ui.spacing_mut().item_spacing = vec2(16., 12.);
        let mut month = String::new();

        while !ids.is_empty() {
            let d = date(&self.library[ids[0]]);
            let key = d.format("%B %Y").to_string();
            if month != key {
                if !month.is_empty() {
                    ui.add_space(15.);
                    title(ui, &key);
                }
                month = key;
            }
            let n = ids
                .iter()
                .take_while(|&&idx| date(&self.library[idx]).date_naive() == d.date_naive())
                .count();
            for chunk in ids[..n].chunks(cols) {
                ui.columns(cols, |columns| {
                    let mut last: Option<String> = None;
                    for (ui, &idx) in columns.iter_mut().zip(chunk) {
                        let c = self.library[idx].clone();
                        let (r, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 21.), Sense::hover());
                        if last.as_ref() != Some(&c.game) {
                            let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                            let text = p.text(
                                r.left_center(),
                                Align2::LEFT_CENTER,
                                d.format("%B %-d, %Y").to_string(),
                                FontId::proportional(16.),
                                LIGHT,
                            );
                            p.text(
                                text.right_center() + vec2(9., 0.),
                                Align2::LEFT_CENTER,
                                game(&c.game),
                                FontId::proportional(14.),
                                DIM,
                            );
                        }
                        self.card(ui, &c);
                        last = Some(c.game);
                    }
                });
            }
            ids = &ids[n..];
        }
    }

    fn recap(&mut self, ui: &mut Ui) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 236.), Sense::click());
        if !ui.is_rect_visible(r) {
            return;
        }
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        p.rect_filled(r, 9., if resp.hovered() { SUB } else { PANEL });
        for x in 0..(r.width() as usize / 8) {
            for y in 1..29 {
                let u = x as f32 * 8. / r.width();
                let v = y as f32 / 30.;
                let f = (1. - (v - 0.5 - 0.32 * (u * 9.).sin()).abs() * 2.2).max(0.) * u;
                if f > 0.05 {
                    p.circle_filled(
                        r.min + vec2(x as f32 * 8., y as f32 * 8.),
                        f * 2.7,
                        Color32::from_rgb(
                            (255. * (1. - v)) as u8,
                            (245. * v) as u8,
                            (220. * u) as u8,
                        ),
                    );
                }
            }
        }
        let empty = self.library.is_empty();
        let seconds = self.library.iter().map(|c| c.duration).sum::<f64>() as u64;
        let heading = if empty {
            "Your first clip".to_string()
        } else {
            format!("{} saved", item_count(self.library.len()))
        };
        let info = if empty {
            format!(
                "Press F{} while recording to save a replay.",
                self.state["settings"]["hotkey"]
            )
        } else {
            format!("{} min {} sec in your library", seconds / 60, seconds % 60)
        };
        for (y, t, size) in [
            (36., "METAL   /   RECAP", 13.),
            (92., heading.as_str(), 32.),
            (135., info.as_str(), 16.),
            (
                198.,
                if empty {
                    "Capture settings"
                } else {
                    "Open library"
                },
                14.,
            ),
        ] {
            p.text(
                r.min + vec2(28., y),
                Align2::LEFT_CENTER,
                t,
                FontId::proportional(size),
                LIGHT,
            );
        }
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.reset_filters(0);
            self.go(if empty { 1 } else { 0 });
        }
    }

    pub(super) fn activity(&mut self, ctx: &egui::Context) {
        if ctx.screen_rect().width() < 1080. {
            return;
        }
        SidePanel::right("activity")
            .resizable(false)
            .show_separator_line(false)
            .exact_width((ctx.screen_rect().width() * 0.19).min(352.))
            .frame(
                Frame::new()
                    .fill(INK)
                    .inner_margin(Margin::symmetric(10, 16)),
            )
            .show(ctx, |ui| {
                let today = Local::now().date_naive();
                let mut days = [0; 7];
                for c in &self.library {
                    let age = (today - date(c).date_naive()).num_days();
                    if (0..7).contains(&age) {
                        days[6 - age as usize] += 1;
                    }
                }
                box_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, "Last 7 days");
                    hint(
                        ui,
                        format!("{} saved", item_count(days.iter().sum::<usize>())),
                    );
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 90.), Sense::hover());
                    for (j, &n) in days.iter().enumerate() {
                        let x = r.left() + (j as f32 + 0.5) * r.width() / 7.;
                        let h = n as f32 / (*days.iter().max().unwrap()).max(1) as f32 * 54.;
                        let p = ui.painter();
                        p.rect_filled(
                            Rect::from_min_max(
                                pos2(x - 6., r.bottom() - 25. - h),
                                pos2(x + 6., r.bottom() - 20.),
                            ),
                            5.,
                            if n > 0 { LIME } else { LINE },
                        );
                        let day = today - chrono::Duration::days(6 - j as i64);
                        p.text(
                            pos2(x, r.bottom() - 7.),
                            Align2::CENTER_CENTER,
                            day.format("%a").to_string(),
                            FontId::proportional(11.),
                            DIM,
                        );
                    }
                });
                box_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    title(ui, "Quick access");
                    if row(ui, i::FOLDER_PLUS, "Import clips", None, false) {
                        self.import(false);
                    }
                    if row(ui, i::GAME_CONTROLLER, "Games", None, false) {
                        self.go(5);
                    }
                    if row(ui, i::GEAR_SIX, "Capture", None, false) {
                        self.go(1);
                    }
                    if row(ui, i::SHARE_NETWORK, "Sharing", None, false) {
                        self.go(3);
                    }
                });
                if ui
                    .add(
                        Button::new(RichText::new("Icon credits").color(DIM).size(12.))
                            .frame(false),
                    )
                    .clicked()
                {
                    self.gallery.credits = true;
                }
            });
    }
    fn covers(&mut self, ui: &mut Ui, width: f32, select: bool) {
        let mut seen = std::collections::HashSet::new();
        let indices: Vec<_> = self
            .library
            .iter()
            .enumerate()
            .filter(|(_, c)| seen.insert(c.game.clone()))
            .map(|(j, _)| j)
            .collect();
        ScrollArea::horizontal()
            .id_salt(("covers", select))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for j in indices {
                        let c = self.library[j].clone();
                        let (r, response) =
                            ui.allocate_exact_size(vec2(width, width * 1.36), Sense::click());
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        self.load_thumbnail(ui, &c);
                        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                        p.rect_filled(r, 9., SUB);
                        if let Some(texture) = self.textures.get(&c.id) {
                            let aspect = texture.size_vec2().y / texture.size_vec2().x;
                            let uv = Rect::from_center_size(
                                pos2(0.5, 0.5),
                                vec2((aspect / 1.36).min(1.), (1.36 / aspect).min(1.)),
                            );
                            p.add(
                                egui::epaint::RectShape::filled(r, 9., LIGHT)
                                    .with_texture(texture.id(), uv),
                            );
                        }
                        p.rect_filled(
                            Rect::from_min_max(r.left_bottom() - vec2(0., 39.), r.max),
                            6.,
                            Color32::from_black_alpha(212),
                        );
                        p.text(
                            r.left_bottom() + vec2(10., -20.),
                            Align2::LEFT_CENTER,
                            game(&c.game),
                            FontId::proportional(14.),
                            LIGHT,
                        );
                        if response.hovered()
                            || select
                                && self
                                    .library
                                    .get(self.gallery.feature)
                                    .is_some_and(|x| x.game == c.game)
                        {
                            p.rect_stroke(r, 9., Stroke::new(2_f32, LIGHT), StrokeKind::Inside);
                        }
                        if response
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(game(&c.game))
                            .clicked()
                        {
                            if select {
                                self.gallery.feature = j;
                            } else {
                                self.reset_filters(0);
                                self.gallery.game = game(&c.game).into();
                                self.go(0);
                            }
                        }
                    }
                });
            });
    }
    pub(super) fn discover(&mut self, ui: &mut Ui) {
        ui.add_space(5.);
        let home = self.page == 4;
        if home {
            self.recap(ui);
            ui.add_space(12.);
            title(ui, "Recently saved");
        } else {
            ui.horizontal(|ui| {
                title(ui, "Your games");
                if icon(ui, i::CARET_LEFT, "Previous", false) {
                    self.gallery.feature = self
                        .gallery
                        .feature
                        .checked_sub(1)
                        .unwrap_or_else(|| self.library.len().saturating_sub(1));
                }
                if icon(ui, i::CARET_RIGHT, "Next", false) {
                    self.gallery.feature = (self.gallery.feature + 1) % self.library.len().max(1);
                }
            });
            if self.library.is_empty() {
                self.recap(ui);
            } else {
                self.gallery.feature %= self.library.len();
                let c = self.library[self.gallery.feature].clone();
                ui.horizontal_top(|ui| {
                    let width = (ui.available_width() * 0.56).min(1010.);
                    ui.allocate_ui(vec2(width, width * 0.5625), |ui| {
                        self.card(ui, &c);
                    });
                    ui.vertical(|ui| {
                        self.covers(ui, 128., true);
                        ui.add_space(16.);
                        title(ui, game(&c.game));
                        hint(ui, &c.name);
                        if primary(ui, "View game clips") {
                            self.reset_filters(0);
                            self.gallery.game = game(&c.game).into();
                            self.go(0);
                        }
                        if ui.button("Manage game detection").clicked() {
                            self.go(1);
                        }
                    });
                });
            }
        }
        let num = (ui.available_width() / 330.).floor().clamp(2., 5.) as usize;
        if home {
            ui.columns(num, |cols| {
                for (j, col) in cols.iter_mut().enumerate() {
                    if let Some(c) = self.library.get(j).cloned() {
                        self.card(col, &c);
                    }
                }
            });
        }
        ui.add_space(15.);
        if !self.library.is_empty() {
            title(ui, "Games in your library");
            self.covers(ui, 165., false);
        }
    }
}

#[test]
fn filter_counts_match_visible_clips() {
    let mut c = Clip::new("Replay".into(), "robloxplayerbeta".into(), false, vec![]);
    c.tags = "Solo, Round 2".into();
    let clips = [c, Clip::new("Match".into(), "cs2".into(), false, vec![])];
    let mut gallery = Gallery::default();
    assert_eq!(item_count(filtered(&clips, &gallery, "").len()), "2 items");
    assert_eq!(
        item_count(filtered(&clips, &gallery, "ROBLOX").len()),
        "1 item"
    );
    gallery.tag = "Round 2".into();
    assert_eq!(filtered(&clips, &gallery, ""), [0]);
    assert!(filtered(&clips, &gallery, "Counter-Strike").is_empty());
}

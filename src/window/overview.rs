//! Vue de la session sur trois volets. La cible reste l’index de la conversation.
use super::{
    catalog::draw_cell,
    chrome::{self, Icon, Tone},
    style::bold,
    *,
};
use crate::desktop::{Change, Layout, Panel};
use egui::{Button, Rect, Sense, Stroke, StrokeKind, Ui, vec2};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct State {
    focus: usize,
    query: String,
    reverse: bool,
    linked: bool,
    pub(super) pinned: bool,
    pub(super) group: Option<&'static str>,
    batch: BTreeSet<usize>,
    anchor: Option<usize>,
    previous: Option<(usize, usize, u8, bool)>,
}

impl State {
    pub(super) fn reset_filters(&mut self) {
        self.query.clear();
        self.pinned = false;
        self.linked = false;
        self.group = None;
        self.previous = None;
    }
    fn rows(&self, chats: &[Conversation], desktop: &crate::desktop::Desktop) -> Vec<usize> {
        let terms: Vec<_> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let mut rows: Vec<_> = chats
            .iter()
            .enumerate()
            .filter(|(index, c)| {
                self.group.is_none_or(|g| {
                    if g == "Communes" {
                        c.sources.len() > 1
                    } else {
                        c.sources.is_empty()
                    }
                }) && (!self.linked || !c.sources.is_empty())
                    && (!self.pinned || desktop.pinned.contains(index))
                    && terms.iter().all(|t| {
                        subject(c).to_lowercase().contains(t)
                            || c.sources.iter().any(|s| {
                                product_name(&s.app).to_lowercase().contains(t)
                                    || s.reference.to_lowercase().contains(t)
                            })
                    })
            })
            .map(|(index, _)| index)
            .collect();
        if self.reverse {
            rows.reverse()
        }
        rows
    }
    pub(super) fn count(&self) -> usize {
        self.batch.len()
    }
}
fn subject(c: &Conversation) -> &str {
    c.turns
        .first()
        .map_or("Nouvelle conversation", |t| t.question.as_str())
}
fn apps(c: &Conversation) -> String {
    if c.sources.is_empty() {
        return "Sans liaison".into();
    }
    c.sources
        .iter()
        .map(|s| product_name(&s.app))
        .collect::<Vec<_>>()
        .join(" · ")
}
fn areas(rect: Rect, split: [u8; 2]) -> [Rect; 3] {
    let [x, y] = split.map(|v| f32::from(v) / 100.);
    let middle = rect.lerp_inside(vec2(x, y));
    let x = middle.x.clamp(
        rect.left() + rect.width().min(800.) * 0.5,
        rect.right() - rect.width().min(800.) * 0.5,
    );
    let y = middle.y.clamp(
        rect.top() + rect.height().min(560.) * 0.5,
        rect.bottom() - rect.height().min(560.) * 0.5,
    );
    [
        rect.with_max_x(x),
        rect.with_min_x(x).with_max_y(y),
        rect.with_min_x(x).with_min_y(y),
    ]
    .map(|r| r.shrink(1.))
}
#[derive(Clone, Copy)]
struct Moving(usize);

fn frame(ui: &mut Ui, area: Rect, i: usize, focus: bool) -> bool {
    let p = palette(ui.visuals().dark_mode);
    let pen = ui.painter();
    pen.rect_filled(area, 5., p.panel);
    pen.rect_filled(area.with_max_y(area.top() + 33.), 5., p.bg);
    pen.rect_stroke(
        area,
        5.,
        Stroke::new(1.0_f32, if focus { p.accent } else { p.line }),
        StrokeKind::Inside,
    );
    let center = area.left_top() + vec2(18., 17.);
    let accent = [
        p.accent,
        if ui.visuals().dark_mode {
            p.accent
        } else {
            Color32::from_rgb(99, 76, 204)
        },
        p.success,
    ][i];
    chrome::icon(
        ui,
        center,
        [Icon::Chat, Icon::Book, Icon::Box][i],
        accent,
        15.,
    );
    pen.text(
        center + vec2(14., 0.),
        egui::Align2::LEFT_CENTER,
        ["Conversations", "Échange actif", "Sources et commandes"][i],
        bold(ui, 12.5),
        p.ink,
    );
    let anchor = area.right_top() + vec2(-18., 17.);
    let detach_label = if i == 1 {
        "Détacher dans une fenêtre interactive · Alt Maj D"
    } else {
        "Détacher en lecture seule"
    };
    let detach = ui
        .interact(
            Rect::from_center_size(anchor, vec2(26., 26.)),
            ui.id().with(("detach", i)),
            Sense::click(),
        )
        .on_hover_text(detach_label);
    detach.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), detach_label)
    });
    chrome::icon(
        ui,
        anchor,
        Icon::External,
        if detach.hovered() { accent } else { p.muted },
        15.,
    );
    pen.hline(
        area.x_range(),
        area.top() + 33.,
        Stroke::new(1.0_f32, p.line),
    );
    detach.clicked()
}

fn title_id(index: usize) -> egui::Id {
    egui::Id::new(("relais-panel", index))
}
fn split_id(axis: usize) -> egui::Id {
    egui::Id::new(("relais-split", axis))
}
impl Window {
    pub(super) fn pane_keys(&mut self, ctx: &egui::Context, focused: Option<egui::Id>) -> bool {
        use egui::{Key::*, Modifiers};
        let Some(id) = focused else { return false };
        let key = |mods, k| ctx.input_mut(|input| input.consume_key(mods, k));
        let mut settings = self.core.desktop.settings;
        if let Some(slot) = settings.order.iter().position(|&i| title_id(i) == id) {
            self.nav.overview.focus = settings.order[slot];
            let to = if key(Modifiers::ALT, ArrowLeft) || key(Modifiers::ALT, ArrowUp) {
                slot.saturating_sub(1)
            } else if key(Modifiers::ALT, ArrowRight) || key(Modifiers::ALT, ArrowDown) {
                (slot + 1).min(2)
            } else {
                return true;
            };
            settings.order.swap(slot, to);
        } else if let Some(axis) = (0..2).find(|&n| split_id(n) == id) {
            let (minus, plus) = [(ArrowLeft, ArrowRight), (ArrowUp, ArrowDown)][axis];
            let delta = if key(Modifiers::SHIFT, minus) {
                -5
            } else if key(Modifiers::SHIFT, plus) {
                5
            } else if key(Modifiers::NONE, minus) {
                -1
            } else if key(Modifiers::NONE, plus) {
                1
            } else if key(Modifiers::NONE, Home) {
                50 - i16::from(settings.split[axis])
            } else {
                return true;
            };
            settings.split[axis] = (i16::from(settings.split[axis]) + delta).clamp(30, 70) as u8;
        } else {
            return false;
        }
        self.set_preferences(settings);
        true
    }
    pub(super) fn show_trio(&self, ctx: &egui::Context) -> bool {
        ctx.viewport_id() == egui::ViewportId::ROOT
            && self.core.desktop.settings.overview
            && self.core.desktop.layout == Layout::Single
            && !self.nav.tools
            && ctx.screen_rect().width() >= 1080.
            && ctx.screen_rect().height() >= 730.
    }
    pub(super) fn overview(&mut self, ui: &mut Ui) {
        let whole = ui.available_rect_before_wrap();
        let mut settings = self.core.desktop.settings;
        let pane = areas(whole, settings.split);
        let quick = bureau::quick_drag(ui);
        let mut quick_swap = None;
        let mut next = None;
        for (slot, area) in pane.into_iter().enumerate() {
            let i = settings.order[slot];
            let focus = self.nav.overview.focus == i;
            if frame(ui, area, i, focus) {
                if focus {
                    self.change(match i {
                        1 => Change::Float(crate::desktop::Placement::new(Tab::Chat(
                            self.core.desktop.current,
                        ))),
                        _ => Change::Project {
                            panel: if i == 0 {
                                Panel::Conversations
                            } else {
                                Panel::Commands
                            },
                            open: true,
                        },
                    })
                } else {
                    next = Some(i)
                }
            }
            let margin = [16., 9., if area.height() < 355. { 13. } else { 24. }][i];
            let body = area.shrink(margin).with_min_y(area.top() + 33. + margin);
            if i != 1 {
                let card = area.shrink(7.).with_min_y(area.top() + 39.);
                let radius = if i == 0 { 5. } else { 13. };
                ui.painter().rect_filled(
                    card.translate(vec2(0., 2.)),
                    radius,
                    Color32::from_rgba_unmultiplied(25, 49, 94, 9),
                );
                ui.painter().rect(
                    card,
                    radius,
                    palette(ui.visuals().dark_mode).panel,
                    Stroke::new(1.0_f32, palette(ui.visuals().dark_mode).line),
                    StrokeKind::Inside,
                );
            }
            ui.scope_builder(
                egui::UiBuilder::new().id_salt(("trio", i)).max_rect(body),
                |ui| {
                    ui.set_clip_rect(body.intersect(ui.clip_rect()));
                    // Un calque au-dessus du contenu absorbe le premier clic.
                    // Bloquer aussi les raccourcis et les saisies du volet inactif.
                    if !focus
                        && ui.input(|input| {
                            input.events.iter().any(|e| {
                                matches!(
                                    e,
                                    egui::Event::Key { .. }
                                        | egui::Event::Paste(_)
                                        | egui::Event::Text(_)
                                )
                            })
                        })
                    {
                        ui.disable()
                    }
                    match i {
                        0 => self.list_chats(ui),
                        1 => {
                            egui::TopBottomPanel::bottom("write")
                                .frame(egui::Frame::NONE)
                                .show_inside(ui, |ui| {
                                    ui.separator();
                                    self.compose(ui)
                                });
                            egui::ScrollArea::vertical()
                                .stick_to_bottom(
                                    !self.core.chats[self.core.desktop.current].turns.is_empty(),
                                )
                                .id_salt(("chat", self.core.desktop.current))
                                .show(ui, |ui| self.conversation(ui));
                        }
                        _ => self.commands(ui),
                    }
                },
            );
            if !focus
                && ui
                    .interact(area, ui.id().with(("focus", i)), Sense::click())
                    .clicked()
            {
                next = Some(i)
            }
            let header = area
                .with_max_y(area.top() + 32.)
                .with_max_x(area.right() - 35.);
            let title = ui
                .interact(header, title_id(i), Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(
                    "Glissez le titre ou utilisez Alt et les flèches pour permuter les volets.",
                );
            title.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    ui.is_enabled(),
                    ["Conversations", "Échange actif", "Commandes"][i],
                )
            });
            if title.clicked() {
                title.request_focus();
                next = Some(i)
            }
            if let Some((a, b)) = quick
                && header.contains(a)
                && let Some(target) = pane.iter().position(|r| r.contains(b))
            {
                quick_swap = Some((slot, target));
            }
            title.dnd_set_drag_payload(Moving(slot));
            let drop = ui.interact(area, ui.id().with(("swap", slot)), Sense::hover());
            if quick.is_none()
                && let Some(from) = drop.dnd_hover_payload::<Moving>()
                && from.0 != slot
            {
                ui.painter().rect_filled(
                    area,
                    4.,
                    Color32::from_rgba_unmultiplied(35, 110, 255, 42),
                );
                if drop.dnd_release_payload::<Moving>().is_some() {
                    settings.order.swap(from.0, slot);
                    next = Some(settings.order[slot])
                }
            }
        }
        if let Some((from, to)) = quick_swap {
            settings.order.swap(from, to);
            next = Some(settings.order[to]);
        }
        let [left, upper, _] = pane;
        for (axis, line, icon) in [
            (
                0,
                left.with_min_x(left.right() - 3.)
                    .with_max_x(left.right() + 5.),
                egui::CursorIcon::ResizeHorizontal,
            ),
            (
                1,
                upper
                    .with_min_y(upper.bottom() - 3.)
                    .with_max_y(upper.bottom() + 5.),
                egui::CursorIcon::ResizeVertical,
            ),
        ] {
            let handle = ui
                .interact(line, split_id(axis), Sense::click_and_drag())
                .on_hover_cursor(icon)
                .on_hover_text("Flèches pour ajuster, Maj pour accélérer, Début ou double clic pour recentrer.");
            handle.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Slider,
                    ui.is_enabled(),
                    ["Largeur du volet gauche", "Hauteur du volet supérieur"][axis],
                )
            });
            if handle.clicked() {
                handle.request_focus()
            }
            if handle.hovered() || handle.dragged() || handle.has_focus() {
                ui.painter().rect_filled(
                    line.shrink(2.),
                    1.,
                    palette(ui.visuals().dark_mode).accent,
                );
            }
            if handle.double_clicked() {
                settings.split[axis] = 50
            } else if let Some(p) = quick
                .filter(|(a, _)| line.contains(*a))
                .map(|(_, b)| b)
                .or_else(|| handle.interact_pointer_pos().filter(|_| handle.dragged()))
            {
                let share = if axis == 0 {
                    (p.x - whole.left()) / whole.width()
                } else {
                    (p.y - whole.top()) / whole.height()
                };
                settings.split[axis] = (share * 100.).round().clamp(30., 70.) as u8;
            }
        }
        if settings != self.core.desktop.settings {
            self.set_preferences(settings)
        }
        self.drop_tab(ui, whole);
        if let Some(i) = next {
            ui.memory_mut(|m| m.request_focus(title_id(i)));
            self.nav.overview.focus = i;
            ui.ctx().request_repaint()
        }
    }
    fn list_chats(&mut self, ui: &mut Ui) {
        let p = palette(ui.visuals().dark_mode);
        let state = &mut self.nav.overview;
        let desktop = &self.core.desktop;
        let current = desktop.current;
        let chats = &self.core.chats;
        let large = ui.available_width() > 660. && ui.available_height() > 410.;
        let mut new_chat = false;
        ui.spacing_mut().item_spacing.y = if large { 8. } else { 4. };
        ui.horizontal(|ui| {
            ui.set_min_height(31.);
            ui.label(
                RichText::new(if chats.len() == 1 {
                    "1 conversation".to_owned()
                } else {
                    format!("{} conversations", chats.len())
                })
                .color(p.muted),
            );
            if large {
                let (r, _) = ui.allocate_exact_size(vec2(145., 26.), Sense::hover());
                chrome::badge(ui, r, &format!("Active · {:04}", current + 1), true);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                new_chat = chrome::button(
                    ui,
                    Icon::Plus,
                    if large {
                        "Nouvelle conversation"
                    } else {
                        "Nouvelle"
                    },
                    Tone::Solid,
                )
                .clicked();
                if large {
                    if chrome::button(ui, Icon::Settings, "", Tone::Outline)
                        .on_hover_text("Colonnes et disposition")
                        .clicked()
                    {
                        self.nav.settings = true
                    }
                    if chrome::button(ui, Icon::Clock, "", Tone::Outline)
                        .on_hover_text("Journal")
                        .clicked()
                    {
                        self.nav.journal = true
                    }
                }
            });
        });
        if new_chat {
            state.focus = 1;
            state.reset_filters();
            self.core.new_chat();
            return;
        }
        if large {
            ui.horizontal(|ui| {
                let all = !state.pinned && !state.linked && state.group.is_none();
                for (title, icon, selected) in [
                    ("Toutes", Icon::List, all),
                    ("Avec liaison", Icon::Link, state.linked),
                    ("Communes", Icon::Group, state.group == Some("Communes")),
                    ("Épinglées", Icon::Star, state.pinned),
                ] {
                    if chrome::button(
                        ui,
                        icon,
                        title,
                        if selected { Tone::Pale } else { Tone::Outline },
                    )
                    .clicked()
                    {
                        state.linked = title == "Avec liaison";
                        state.pinned = title == "Épinglées";
                        state.group = (title == "Communes").then_some("Communes")
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            let remaining = if large { 240. } else { 116. };
            chrome::search(
                ui,
                &mut state.query,
                ui.available_width() - remaining,
                "Sujet, produit ou référence…",
            );
            if large && chrome::button(ui, Icon::Filter, "Réinitialiser", Tone::Outline).clicked()
            {
                state.reset_filters()
            }
            if chrome::button(ui, Icon::Settings, "Colonnes", Tone::Outline).clicked() {
                self.nav.settings = true
            }
        });
        if !large {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Toutes").clicked() {
                    state.reset_filters()
                }
                ui.toggle_value(&mut state.linked, "Avec liaison");
                ui.toggle_value(&mut state.pinned, "Épinglées");
            });
        }
        let rows = state.rows(chats, desktop);
        let hidden = state.batch.len() - rows.iter().filter(|i| state.batch.contains(i)).count();
        let mut pin = false;
        ui.horizontal_wrapped(|ui| {
            let (r, _) =
                ui.allocate_exact_size(vec2(if large { 156. } else { 96. }, 26.), Sense::hover());
            chrome::badge(
                ui,
                r,
                &format!(
                    "{} / {}{}",
                    rows.len(),
                    chats.len(),
                    if large { " lignes" } else { "" }
                ),
                false,
            );
            if large {
                ui.label(
                    RichText::new(format!("{} cochées", state.batch.len()))
                        .font(bold(ui, 12.))
                        .color(p.muted),
                );
            }
            if hidden > 0 {
                ui.small(format!("{hidden} hors filtre"));
            }
            if chrome::button(
                ui,
                Icon::Check,
                if large { "Tout cocher" } else { "" },
                Tone::Pale,
            )
            .on_hover_text("Tout cocher")
            .clicked()
            {
                state.batch.extend(&rows)
            }
            if chrome::button(
                ui,
                Icon::Close,
                if large { "Vider le lot" } else { "" },
                Tone::Outline,
            )
            .on_hover_text("Vider le lot")
            .clicked()
            {
                state.batch.clear();
                state.anchor = None
            }
            ui.add_enabled_ui(hidden == 0 && !state.batch.is_empty(), |ui| {
                pin = chrome::button(
                    ui,
                    Icon::Pin,
                    if large { "Épingler" } else { "" },
                    Tone::Outline,
                )
                .on_hover_text("Épingler le lot")
                .clicked();
            });
        });
        let mut target = None;
        let width = (ui.available_width() - 36.).max(60.);
        let columns = desktop.settings.conversations;
        let height = f32::from(desktop.settings.row_height);
        let widths = columns.widths(width, [0.16, 0.39, 0.29, 0.16]);
        ui.spacing_mut().item_spacing.y = 0.;
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
        ui.painter().rect(
            head,
            4.,
            p.bg,
            Stroke::new(1.0_f32, p.line),
            StrokeKind::Inside,
        );
        ui.painter().rect_stroke(
            Rect::from_center_size(head.left_center() + vec2(14., 0.), vec2(14., 14.)),
            2.,
            Stroke::new(1.0_f32, p.muted),
            StrokeKind::Inside,
        );
        let check = head.with_max_x(head.left() + 28.);
        let all = !rows.is_empty() && rows.iter().all(|i| state.batch.contains(i));
        if all {
            chrome::icon(ui, check.center(), Icon::Check, p.accent, 13.);
        }
        if ui
            .interact(check, ui.id().with("check-visible"), Sense::click())
            .on_hover_text("Cocher ou décocher les lignes visibles")
            .clicked()
        {
            if all {
                for i in &rows {
                    state.batch.remove(i);
                }
            } else {
                state.batch.extend(&rows);
            }
            state.anchor = None;
        }
        let mut x = check.right();
        let labels = [
            if state.reverse { "N° ↓" } else { "N° ↑" },
            "Sujet",
            "Applications",
            "Échanges",
        ];
        for j in columns.order {
            if !columns.visible[j] {
                continue;
            }
            let text = &labels[j];
            draw_cell(
                ui,
                Rect::from_min_size(egui::pos2(x, head.top()), vec2(widths[j], 32.)),
                text,
                p.accent,
            );
            ui.painter()
                .vline(x, head.y_range(), Stroke::new(1.0_f32, p.line));
            if j == 0
                && ui
                    .interact(
                        Rect::from_min_size(egui::pos2(x, head.top()), vec2(widths[j], 32.)),
                        ui.id().with("reverse"),
                        Sense::click(),
                    )
                    .on_hover_text("Inverser l’ordre des conversations")
                    .clicked()
            {
                state.reverse = !state.reverse;
            }
            x += widths[j];
        }
        let visible = (ui.available_height() / height).floor().max(1.) as usize;
        let view = (current, visible, desktop.settings.row_height, state.reverse);
        let mut scroll = egui::ScrollArea::vertical().id_salt((
            "list",
            &state.query,
            state.linked,
            state.pinned,
            state.reverse,
        ));
        if state.previous.replace(view) != Some(view)
            && let Some(n) = rows.iter().position(|i| *i == current)
        {
            scroll = scroll.vertical_scroll_offset(n.saturating_sub(visible - 1) as f32 * height)
        }
        scroll.show_rows(ui, height, rows.len(), |ui, range| {
            for n in range {
                let i = rows[n];
                let chat = &chats[i];
                let (_, r) = ui.allocate_space(vec2(ui.available_width(), height));
                let id = ui.id().with(i);
                let check = ui.interact(
                    r.with_max_x(r.left() + 28.),
                    id.with("check"),
                    Sense::click(),
                );
                let row = ui.interact(r.with_min_x(r.left() + 28.), id, Sense::click());
                row.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        ui.is_enabled(),
                        i == current,
                        subject(chat),
                    )
                });
                let pen = ui.painter();
                if current == i || row.hovered() {
                    pen.rect_filled(r, 0., if current == i { p.selected } else { p.bar });
                }
                if current == i {
                    pen.line_segment(
                        [r.left_top(), r.left_bottom()],
                        Stroke::new(3.0_f32, p.accent),
                    );
                }
                pen.line_segment(
                    [r.left_bottom(), r.right_bottom()],
                    Stroke::new(1.0_f32, p.line),
                );
                let selected = state.batch.contains(&i);
                let square = Rect::from_center_size(check.rect.center(), vec2(14., 14.));
                pen.rect(
                    square,
                    2.,
                    if selected { p.accent } else { p.panel },
                    Stroke::new(1.0_f32, p.muted),
                    StrokeKind::Inside,
                );
                if selected {
                    pen.text(
                        square.center(),
                        egui::Align2::CENTER_CENTER,
                        "✓",
                        egui::FontId::proportional(12.),
                        p.panel,
                    );
                }
                let mut x = row.rect.left();
                let number = format!(
                    "{:04}{}",
                    i + 1,
                    if desktop.pinned.contains(&i) {
                        "  ★"
                    } else {
                        ""
                    }
                );
                let labels = [
                    number,
                    subject(chat)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                    apps(chat),
                    chat.turns.len().to_string(),
                ];
                for j in columns.order {
                    if !columns.visible[j] {
                        continue;
                    }
                    let text = &labels[j];
                    let cell = Rect::from_min_size(egui::pos2(x, r.top()), vec2(widths[j], height));
                    pen.vline(x, cell.y_range(), Stroke::new(1.0_f32, p.line));
                    if j == 2 && !chat.sources.is_empty() {
                        chrome::badge(ui, cell, text, chat.sources.len() > 1)
                    } else {
                        draw_cell(ui, cell, text, [p.accent, p.ink, p.muted, p.success][j]);
                    }
                    x += widths[j];
                }
                let m = ui.input(|i| i.modifiers);
                if check.clicked() || row.clicked() && (m.command || m.ctrl || m.shift) {
                    if m.shift
                        && let Some(a) = state
                            .anchor
                            .and_then(|index| rows.iter().position(|&i| i == index))
                    {
                        state.batch.extend(&rows[a.min(n)..=a.max(n)]);
                    } else {
                        if !state.batch.remove(&i) {
                            state.batch.insert(i);
                        }
                        state.anchor = Some(i)
                    }
                } else if row.clicked() {
                    target = Some(i)
                }
                row.on_hover_text(subject(chat));
            }
        });
        if pin {
            for &index in &state.batch {
                if !self.core.desktop.pinned.contains(&index) {
                    let _ = self.core.desktop.apply(Change::Pin { index }, chats.len());
                }
            }
        }
        if let Some(index) = target {
            self.change(Change::Select { index })
        }
    }
    fn commands(&mut self, ui: &mut Ui) {
        let p = palette(ui.visuals().dark_mode);
        let compact = ui.available_height() < 270.;
        if compact {
            ui.spacing_mut().item_spacing.y = 3.;
        }
        ui.spacing_mut().button_padding = vec2(10., 7.);
        let thread = self.core.desktop.current;
        let grid = &mut self.nav.grid;
        if grid.thread != thread {
            *grid = Default::default();
            grid.thread = thread;
        }
        let chat = &self.core.chats[thread];
        let mut rows = commands(&self.core);
        let total = rows.len();
        ui.horizontal(|ui| {
            chrome::symbol(ui, Icon::Box, p.success, 18.);
            chrome::heading(ui, "Commandes disponibles");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if chrome::button(
                    ui,
                    Icon::Expand,
                    if ui.available_width() > 148. {
                        "Catalogue"
                    } else {
                        ""
                    },
                    Tone::Outline,
                )
                .on_hover_text("Catalogue")
                .clicked()
                {
                    self.nav.tools = true
                }
            });
        });
        if ui.available_height() > 245. {
            ui.add(egui::Label::new(RichText::new(apps(chat)).color(p.muted)).truncate());
        }
        ui.horizontal(|ui| {
            chrome::search(
                ui,
                &mut self.filter,
                ui.available_width() - 142.,
                "Commande ou description…",
            );
            egui::ComboBox::from_id_salt("effects")
                .selected_text(grid.effect.map_or("Disponibles", effect_label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut grid.effect, None, "Disponibles");
                    for effect in [
                        Effect::Read,
                        Effect::Draft,
                        Effect::Write,
                        Effect::Navigate,
                        Effect::Unavailable,
                    ] {
                        ui.selectable_value(&mut grid.effect, Some(effect), effect_label(effect));
                    }
                });
        });
        grid.filter(&mut rows, &self.filter);
        let busy = self.core.task.is_some();
        let target = grid.target(&rows);
        let mut launch = None;
        if !compact || target.is_some() {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(150., 25.), Sense::hover());
                chrome::badge(ui, r, &format!("{} / {total} commandes", rows.len()), false);
                if ui
                    .add_enabled(
                        !busy && target.is_some_and(|(_, c)| c.effect != Effect::Unavailable),
                        Button::new("Ouvrir la commande"),
                    )
                    .clicked()
                {
                    launch = target
                }
            });
        }
        if rows.is_empty() {
            ui.small(if total == 0 {
                "Liez une application puis ouvrez une conversation avec elle."
            } else {
                "Aucun résultat pour ce filtre."
            });
            return;
        }
        let identity = (
            "actions",
            thread,
            &self.filter,
            grid.column,
            grid.descending,
            grid.effect.map(effect_label),
        );
        if let Some(row) = grid.table(ui, &rows, identity, busy, self.core.desktop.settings) {
            launch = Some(row)
        }
        if grid.detail
            && launch.is_none()
            && ui.is_enabled()
            && let Some(row) = grid.target(&rows)
        {
            egui::Window::new("Fiche de la commande")
                .default_width(345.)
                .open(&mut grid.detail)
                .vscroll(true)
                .show(ui.ctx(), |ui| {
                    if catalog::details(ui, row, busy) {
                        launch = Some(row)
                    }
                });
        }
        if let Some((source, c)) = launch
            && ui.is_enabled()
            && grid
                .target(&rows)
                .is_some_and(|(s, cmd)| s == source && cmd.name == c.name)
        {
            grid.detail = false;
            self.form = Some((source.app.clone(), c.clone(), Default::default()))
        }
    }
    pub(super) fn projections(&mut self, ctx: &egui::Context) {
        for panel in self.core.desktop.projections.clone() {
            let title = match panel {
                Panel::Commands => "Commandes",
                Panel::Conversations => "Conversations",
            };
            let mut attach = false;
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of(("projection", panel)),
                egui::ViewportBuilder::default()
                    .with_title(format!("Relais · {title} · Lecture seule"))
                    .with_inner_size([680., 540.]),
                |ctx, class| {
                    let mut show = |ui: &mut Ui| {
                        ui.horizontal(|ui| {
                            ui.heading(title);
                            ui.label("Lecture seule");
                            attach = ui.button("Rattacher").clicked()
                        });
                        ui.separator();
                        match panel {
                            Panel::Conversations => {
                                let chats = &self.core.chats;
                                let rows = self.nav.overview.rows(chats, &self.core.desktop);
                                egui::ScrollArea::vertical().show_rows(
                                    ui,
                                    30.,
                                    rows.len(),
                                    |ui, range| {
                                        for n in range {
                                            let i = rows[n];
                                            ui.add(
                                                egui::Label::new(format!(
                                                    "{:04}  ·  {}  ·  {}",
                                                    i + 1,
                                                    subject(&chats[i]),
                                                    apps(&chats[i])
                                                ))
                                                .truncate(),
                                            );
                                        }
                                    },
                                );
                            }
                            Panel::Commands => {
                                let mut rows = commands(&self.core);
                                self.nav.grid.filter(&mut rows, &self.filter);
                                egui::ScrollArea::vertical().show_rows(
                                    ui,
                                    30.,
                                    rows.len(),
                                    |ui, range| {
                                        for &(s, c) in &rows[range] {
                                            ui.add(
                                                egui::Label::new(format!(
                                                    "{}  ·  {}  ·  {}",
                                                    product_name(&s.app),
                                                    c.name,
                                                    effect_label(c.effect)
                                                ))
                                                .truncate(),
                                            );
                                        }
                                    },
                                );
                            }
                        }
                    };
                    if class == egui::ViewportClass::Embedded {
                        let mut open = true;
                        egui::Window::new(title).open(&mut open).show(ctx, show);
                        attach |= !open;
                    } else {
                        self.nav.restart.track(ctx, restart::Owner::Panel(panel));
                        egui::CentralPanel::default().show(ctx, &mut show);
                        attach |= ctx.input(|i| i.viewport().close_requested());
                    }
                },
            );
            if attach {
                self.change(Change::Project { panel, open: false })
            }
        }
    }
}

fn commands(core: &Assistant) -> Vec<catalog::Row<'_>> {
    let chat = &core.chats[core.desktop.current];
    let time = now();
    core.links
        .iter()
        .filter(|l| chat.sources.contains(&l.source))
        .flat_map(|l| l.catalog.commands(time).map(move |c| (&l.source, c)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overview_preserves_selection_and_does_not_invoke_on_activation() {
        let (mut core, tx, rx) = crate::controller::fixture();
        let sources = core.chats[0].sources.clone();
        core.chats = (0..2844)
            .map(|i| Conversation {
                sources: sources.clone(),
                turns: vec![Exchange {
                    question: format!("Demande {}", i + 1),
                    answer: "En cours".into(),
                    report: None,
                }],
                ..Default::default()
            })
            .collect();
        core.desktop.select(6);
        let mut window = Window {
            core,
            nav: Default::default(),
            transfer: None,
            use_tools: true,
            filter: String::new(),
            form: None,
        };
        let ctx = egui::Context::default();
        style::configure(&ctx);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(1920., 1080.));
        let [left, upper, lower] = areas(screen, [50, 50]);
        assert!(
            left.height() > upper.height()
                && left.right() < upper.left()
                && upper.bottom() < lower.top()
        );
        let pos = egui::pos2(1530., 790.);
        for press in [None, None, Some(true), Some(false)] {
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if let Some(pressed) = press {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| window.render(ctx),
            );
        }
        let state = &window.nav.overview;
        assert_eq!(state.focus, 2);
        assert_eq!(state.rows(&window.core.chats, &window.core.desktop)[6], 6);
        assert_eq!(window.core.desktop.current, 6);
        assert_eq!(state.count(), 0);
        assert!(window.form.is_none() && !window.nav.grid.detail);
        assert_eq!(product_name("glpi-pilot"), "GLPI Pilot");
        for panel in [Panel::Commands, Panel::Conversations] {
            window.change(Change::Project { panel, open: true });
        }
        assert_eq!(window.core.desktop.projections.len(), 2);
        tx.send(Event::Revoke { v: 1 }).unwrap();
        window.core.poll();
        assert!(window.core.desktop.projections.is_empty());
        assert!(window.core.chats.iter().all(|c| c.turns.is_empty()));
        assert!(rx.try_recv().is_err() && window.core.journal.entries.is_empty());
    }
    #[test]
    fn drag_panel_headers_and_splitters_without_dispatch() {
        let (core, _tx, rx) = crate::controller::fixture();
        let mut window = Window {
            core,
            nav: Default::default(),
            transfer: None,
            use_tools: true,
            filter: String::new(),
            form: None,
        };
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(1600., 900.));
        let mut drag = |start: egui::Pos2, end: egui::Pos2| {
            for (pos, press) in [
                (start, None),
                (start, None),
                (start, Some(true)),
                (start + vec2(12., 2.), None),
                (end, None),
                (end, Some(false)),
                (end, None),
            ] {
                let mut events = vec![egui::Event::PointerMoved(pos)];
                if let Some(pressed) = press {
                    events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| window.overview(ui));
                    },
                );
            }
            window.core.desktop.settings
        };
        let p = drag(egui::pos2(95., 18.), egui::pos2(1050., 125.));
        assert_eq!(p.order, [1, 0, 2]);
        let p = drag(egui::pos2(800., 240.), egui::pos2(960., 240.));
        assert_eq!(p.split, [60, 50]);
        let p = drag(egui::pos2(1120., 450.), egui::pos2(1120., 540.));
        assert_eq!(p.split, [60, 60]);
        // Une seule image pour l’appui, le déplacement et le relâchement.
        let press = |x, y, pressed| egui::Event::PointerButton {
            pos: egui::pos2(x, y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let events = vec![
            press(1140., 18., true),
            egui::Event::PointerMoved(egui::pos2(1120., 670.)),
            press(1120., 670., false),
        ];
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| window.overview(ui));
            },
        );
        assert_eq!(window.core.desktop.settings.order, [1, 2, 0]);
        assert!(window.form.is_none() && window.core.task.is_none());
        assert!(window.core.journal.entries.is_empty() && rx.try_recv().is_err());
    }
    #[test]
    fn keyboard_moves_the_focused_panel_or_divider_only() {
        use egui::{Key::*, Modifiers};
        let (mut core, _tx, rx) = crate::controller::fixture();
        core.new_chat();
        let mut window = Window {
            core,
            nav: Default::default(),
            transfer: None,
            use_tools: true,
            filter: String::new(),
            form: None,
        };
        let ctx = egui::Context::default();
        style::configure(&ctx);
        let mut send = |id, key, modifiers| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1600., 900.))),
                modifiers,
                events: vec![egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat: false,
                    physical_key: None,
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                ctx.memory_mut(|m| m.request_focus(id));
                window.render(ctx)
            });
            window.core.desktop.settings
        };
        let p = send(title_id(1), ArrowLeft, Modifiers::ALT);
        assert_eq!(p.order, [1, 0, 2]);
        let p = send(split_id(0), ArrowLeft, Modifiers::NONE);
        assert_eq!(p.split, [49, 50]);
        let p = send(split_id(1), ArrowDown, Modifiers::SHIFT);
        assert_eq!(p.split, [49, 55]);
        let p = send(split_id(0), Home, Modifiers::NONE);
        assert_eq!(p.split, [50, 55]);
        assert_eq!(window.core.desktop.tabs, vec![0, 1]);
        assert_eq!(window.core.desktop.current, 1);
        assert!(window.core.journal.entries.is_empty() && rx.try_recv().is_err());
    }
}

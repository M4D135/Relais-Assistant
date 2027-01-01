use super::chrome::{self, Icon, Tone};
use super::style::bold;
use super::*;
use crate::desktop::{
    Change::{self, *},
    Layout, Placement,
};
use egui::{Button, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

#[derive(Default)]
pub(super) struct Navigation {
    pub(super) search: String,
    pub(super) collapsed: bool,
    pub(super) epoch: u64,
    pub(super) narrow: bool,
    pub(super) masked: bool,
    pub(super) overview: super::overview::State,
    pub(super) settings: bool,
    pub(super) last_theme: Option<crate::preferences::Theme>,
    pub(super) was_collapsed: Option<bool>,
    pub(super) feedback: String,
    pub(super) preset: u8,
    pub(super) grid: super::catalog::Grid,
    placement: bool,
    pub(super) journal: bool,
    pub(super) engine: Option<(usize, crate::inference::Engine)>,
    pub(super) tools: bool,
    help: bool,
    drag: Option<usize>,
    tab_focus: Option<egui::Id>,
    pub(super) windows: super::windows::Windows,
    pub(super) restart: super::restart::Memory,
}
fn cell(rect: Rect, [x, y, r, b]: [f32; 4]) -> Rect {
    Rect::from_min_max(rect.lerp_inside(vec2(x, y)), rect.lerp_inside(vec2(r, b)))
}
fn edge(rect: Rect, p: egui::Pos2) -> Option<Layout> {
    if !rect.contains(p) {
        return None;
    }
    let margin = (rect.width().min(rect.height()) * 0.2).min(60.);
    if p.x < rect.left() + margin {
        Some(Layout::Left)
    } else if p.x > rect.right() - margin {
        Some(Layout::Right)
    } else if p.y < rect.top() + margin {
        Some(Layout::Top)
    } else if p.y > rect.bottom() - margin {
        Some(Layout::Bottom)
    } else {
        None
    }
}

// Un poste lent peut fournir l’appui, le déplacement et le relâchement dans la même image.
// Restreindre le rattrapage aux gestes locaux du bureau, hors fenêtres superposées.
pub(super) fn quick_drag(ui: &Ui) -> Option<(egui::Pos2, egui::Pos2)> {
    if !ui.is_enabled() {
        return None;
    }
    let (a, b) = ui.input(|input| {
        let mut start = None;
        for event in &input.events {
            match event {
                egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    pos,
                    ..
                } => start = Some(*pos),
                egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    pos,
                    ..
                } => return start.map(|a| (a, *pos)),
                egui::Event::PointerGone
                | egui::Event::Key {
                    key: Key::Escape, ..
                } => return None,
                _ => {}
            }
        }
        None
    })?;
    (a.distance(b) >= 7.
        && ui.clip_rect().contains(a)
        && [a, b]
            .iter()
            .all(|&p| ui.ctx().layer_id_at(p) == Some(ui.layer_id())))
    .then_some((a, b))
}

impl Window {
    pub(super) fn change(&mut self, change: Change) {
        self.nav.placement = false;
        if matches!(
            change,
            Overview { .. }
                | Select { .. }
                | Back {}
                | Forward {}
                | Arrange { .. }
                | Merge {}
                | Undo {}
        ) {
            self.nav.tools = false
        }
        if self
            .core
            .desktop
            .apply(change, self.core.chats.len())
            .is_err()
        {
            self.core.notice =
                "Ce placement est indisponible. Vérifiez les onglets ouverts et épinglés.".into();
        } else if let Float(w) = change {
            if w.tab == Tab::Catalog {
                self.nav.tools = false;
            }
            if w.screen.is_some() || w.slot.is_some() {
                self.nav.windows.pending.insert(w.tab, w);
            }
            self.nav.windows.focus = Some(w.tab);
        }
    }
    fn placement(&mut self, ui: &mut Ui) {
        let colors = palette(ui.visuals().dark_mode);
        if ui.button("Trio assistance").clicked() {
            self.change(Overview { enabled: true });
            ui.close_menu()
        }
        ui.strong("Placer la conversation active");
        for group in [
            [
                ("Gauche", Layout::Left),
                ("Droite", Layout::Right),
                ("Haut", Layout::Top),
                ("Bas", Layout::Bottom),
            ],
            [
                ("Réunir", Layout::Single),
                ("Deux tiers", Layout::Wide),
                ("3 chats", Layout::Trio),
                ("Quarts", Layout::Grid),
            ],
        ] {
            ui.horizontal(|ui| {
                for (title, layout) in group {
                    let enabled = self.core.desktop.tabs.len() >= layout.cells().len();
                    ui.add_enabled_ui(enabled, |ui| {
                        ui.vertical(|ui| {
                            let (area, response) =
                                ui.allocate_exact_size(vec2(54., 28.), Sense::click());
                            let rect = area.shrink2(vec2(7., 2.));
                            for (i, &bounds) in layout.cells().iter().enumerate() {
                                ui.painter().rect_filled(
                                    cell(rect, bounds).shrink(1.),
                                    2.,
                                    if i == 0 && enabled {
                                        colors.ink
                                    } else {
                                        Color32::from_rgb(180, 193, 213)
                                    },
                                );
                            }
                            if ui.small_button(title).clicked() || response.clicked() {
                                self.change(Arrange {
                                    layout,
                                    index: None,
                                });
                                ui.close_menu();
                            }
                        });
                    });
                }
            });
            ui.separator();
        }
        if ui
            .add_enabled(
                self.core.desktop.can_undo(),
                Button::new("Annuler le placement"),
            )
            .clicked()
        {
            self.change(Undo {});
            ui.close_menu();
        }
        if ui.button("Tout réunir").clicked() {
            self.change(Merge {});
            ui.close_menu()
        }
        let index = self.core.desktop.current;
        if ui.button("Détacher en lecture seule   Alt D").clicked() {
            self.change(Detach { index });
            ui.close_menu()
        }
        self.window_menu(ui, self.active_tab());
    }
    fn tabs(&mut self, ui: &mut Ui) {
        let colors = palette(ui.visuals().dark_mode);
        let mut action = None;
        let mut add = false;
        let desktop = &self.core.desktop;
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let release = ui.input(|i| i.pointer.any_released());
        let quick = quick_drag(ui);
        let mut from_tab = None;
        let mut to_tab = None;
        egui::ScrollArea::horizontal()
            .id_salt("tabs")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = vec2(7., 6.);
                    ui.spacing_mut().item_spacing.x = 0.;
                    struct CatalogTab;
                    for to in 0..=desktop.tabs.len() {
                        if to == desktop.settings.catalog_slot.min(desktop.tabs.len()) {
                            let open = desktop.floating(Tab::Catalog);
                            let tab = chrome::tab(
                                ui,
                                if open { Icon::External } else { Icon::Box },
                                "Catalogue",
                                self.nav.tools,
                                false,
                            );
                            tab.context_menu(|ui| {
                                if let Some(cmd) = windows::menu(ui, Tab::Catalog, open) {
                                    action = Some(cmd);
                                }
                            });
                            tab.dnd_set_drag_payload(CatalogTab);
                            if quick.is_some_and(|(a, _)| tab.interact_rect.contains(a)) {
                                from_tab = Some(None)
                            }
                            if tab.clicked() && open {
                                self.nav.windows.focus = Some(Tab::Catalog);
                            } else if tab.clicked() {
                                self.nav.tools = true
                            }
                        }
                        let Some(&index) = desktop.tabs.get(to) else {
                            break;
                        };
                        let pinned = desktop.pinned.contains(&index);
                        let chat = &self.core.chats[index];
                        let title = chat.turns.first().map_or_else(
                            || format!("Conversation {}", index + 1),
                            |turn| {
                                let title = turn
                                    .question
                                    .split_whitespace()
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                let length = usize::from(desktop.settings.tab_length);
                                if title.chars().count() > length {
                                    let short = title.chars().take(length - 1).collect::<String>();
                                    format!("{}…", short.trim_end())
                                } else {
                                    title
                                }
                            },
                        );
                        let response = ui
                            .push_id(index, |ui| {
                                chrome::tab(
                                    ui,
                                    if desktop.floating(Tab::Chat(index)) {
                                        Icon::External
                                    } else {
                                        Icon::Chat
                                    },
                                    &title,
                                    !self.nav.tools && desktop.current == index,
                                    pinned,
                                )
                            })
                            .inner;
                        if let Some((a, b)) = quick {
                            if response.interact_rect.contains(a) {
                                from_tab = Some(Some(index))
                            }
                            if response.interact_rect.contains(b) {
                                to_tab = Some((to, b.x >= response.rect.center().x))
                            }
                        }
                        if response.dnd_hover_payload::<CatalogTab>().is_some() {
                            let before = pointer.is_none_or(|p| p.x < response.rect.center().x);
                            let x = if before {
                                response.rect.left()
                            } else {
                                response.rect.right()
                            };
                            ui.painter().vline(
                                x,
                                response.rect.y_range(),
                                Stroke::new(3.0_f32, colors.accent),
                            );
                            if response.dnd_release_payload::<CatalogTab>().is_some() {
                                let mut settings = desktop.settings;
                                settings.catalog_slot = to + usize::from(!before);
                                action = Some(Customize { settings })
                            }
                        }
                        if response.has_focus() || response.clicked() {
                            self.nav.tab_focus = Some(response.id)
                        }
                        if response.clicked() {
                            response.request_focus();
                            if desktop.floating(Tab::Chat(index)) {
                                self.nav.windows.focus = Some(Tab::Chat(index));
                            }
                            action = Some(Select { index })
                        }
                        if response.middle_clicked() && !pinned {
                            action = Some(Close { index })
                        }
                        if response.drag_started() {
                            self.nav.drag = Some(index)
                        }
                        if let Some(from) = self.nav.drag
                            && from != index
                            && pointer.is_some_and(|p| response.rect.contains(p))
                        {
                            ui.painter().line_segment(
                                [response.rect.left_top(), response.rect.left_bottom()],
                                Stroke::new(3.0_f32, colors.accent),
                            );
                            if release {
                                self.nav.drag = None;
                                action = Some(Move { index: from, to })
                            }
                        }
                        response.context_menu(|ui| {
                            let tab = Tab::Chat(index);
                            if let Some(cmd) = windows::menu(ui, tab, desktop.floating(tab)) {
                                action = Some(cmd);
                            }
                            for (title, cmd, enabled) in [
                                (
                                    if pinned { "Désépingler" } else { "Épingler" },
                                    Pin { index },
                                    true,
                                ),
                                ("Détacher en lecture seule", Detach { index }, true),
                                (
                                    "Fermer l’onglet",
                                    Close { index },
                                    !pinned && desktop.tabs.len() > 1,
                                ),
                            ] {
                                if ui.add_enabled(enabled, Button::new(title)).clicked() {
                                    action = Some(cmd);
                                    ui.close_menu()
                                }
                            }
                        });
                    }
                    if ui
                        .button("+")
                        .on_hover_text("Nouvelle conversation")
                        .clicked()
                    {
                        add = true
                    }
                });
            });
        if let Some(from) = from_tab {
            match (from, to_tab) {
                (Some(index), Some((to, _))) => action = Some(Move { index, to }),
                (None, Some((to, after))) => {
                    let mut settings = desktop.settings;
                    settings.catalog_slot = to + usize::from(after);
                    action = Some(Customize { settings });
                }
                (Some(index), None) => self.nav.drag = Some(index),
                _ => {}
            }
        }
        if add {
            self.nav.tools = false;
            self.core.new_chat()
        }
        if let Some(cmd) = action {
            self.change(cmd)
        }
    }
    pub(super) fn header(&mut self, ctx: &egui::Context, active: bool) {
        let colors = palette(ctx.theme() == egui::Theme::Dark);
        let index = self.core.desktop.current;
        let key = |mods, key| active && ctx.input_mut(|i| i.consume_key(mods, key));
        if key(Modifiers::COMMAND, Key::T) {
            self.nav.tools = false;
            self.core.new_chat()
        }
        if key(Modifiers::ALT, Key::P) {
            self.nav.settings = true
        }
        if key(Modifiers::ALT | Modifiers::SHIFT, Key::D) {
            self.change(Float(Placement::new(self.active_tab())));
        } else if key(Modifiers::ALT, Key::D) {
            self.change(Detach { index })
        }
        if key(Modifiers::ALT, Key::M) {
            self.nav.placement = true
        }
        if key(Modifiers::ALT, Key::Z) && self.core.desktop.can_undo() {
            self.change(Undo {})
        }
        if key(Modifiers::ALT, Key::R) {
            self.change(if self.core.desktop.windows.is_empty() {
                Merge {}
            } else {
                Recall { tab: None }
            })
        }
        let focused = ctx.memory(|m| m.focused());
        let tab = focused.is_some() && focused == self.nav.tab_focus;
        let pane = active && self.show_trio(ctx) && self.pane_keys(ctx, focused);
        if !pane && (!ctx.wants_keyboard_input() || tab) {
            let tabs = &self.core.desktop.tabs;
            let n = tabs.iter().position(|&i| i == index).unwrap_or_default();
            let last = tabs.len() - 1;
            for (k, to) in [
                (Key::ArrowLeft, n.saturating_sub(1)),
                (Key::ArrowRight, (n + 1).min(last)),
                (Key::Home, 0),
                (Key::End, last),
            ] {
                if key(Modifiers::ALT, k) {
                    self.change(Move { index, to });
                    break;
                }
                if key(Modifiers::NONE, k) {
                    self.change(Select {
                        index: self.core.desktop.tabs[to],
                    });
                    break;
                }
            }
        }
        if key(Modifiers::CTRL, Key::Tab) {
            let tabs = &self.core.desktop.tabs;
            let n = tabs.iter().position(|&i| i == index).unwrap_or_default();
            self.change(Select {
                index: tabs[(n + 1) % tabs.len()],
            })
        }
        if key(Modifiers::NONE, Key::Escape) {
            self.nav.drag = None;
            self.nav.placement = false;
            self.nav.help = false;
            self.nav.journal = false;
            self.nav.grid.detail = false;
            self.nav.engine = None;
            self.nav.settings = false;
        }
        egui::TopBottomPanel::top("banner")
            .frame(
                egui::Frame::new()
                    .fill(colors.panel)
                    .inner_margin(egui::Margin::symmetric(12, 9)),
            )
            .show(ctx, |ui| {
                if !active {
                    ui.disable()
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(42.);
                    let width = ctx.screen_rect().width();
                    let brand = if self.nav.narrow {
                        52.
                    } else if self.core.desktop.settings.sidebar_right {
                        214.
                    } else {
                        f32::from(self.core.desktop.settings.sidebar_width)
                    };
                    let (space, _) = ui.allocate_exact_size(vec2(brand - 5., 42.), Sense::hover());
                    let pen = ui.painter();
                    pen.rect_filled(
                        Rect::from_min_size(egui::Pos2::ZERO, vec2(brand, 60.)),
                        0.,
                        colors.bar,
                    );
                    pen.vline(brand - 0.5, 0. ..=60., Stroke::new(1.0_f32, colors.line));
                    let m = space.left_center() + vec2(21., 0.);
                    let logo = Rect::from_center_size(m, vec2(34., 34.));
                    for j in 1..=4 {
                        pen.rect_filled(
                            logo.translate(vec2(0., 2.)).expand(j as f32),
                            11.,
                            Color32::from_rgba_unmultiplied(25, 82, 178, 9),
                        );
                    }
                    chrome::gradient(
                        ui,
                        logo,
                        10.,
                        Color32::from_rgb(14, 183, 183),
                        Color32::from_rgb(46, 68, 214),
                        true,
                    );
                    pen.text(
                        m - vec2(1., 0.),
                        egui::Align2::CENTER_CENTER,
                        "R",
                        bold(ui, 23.),
                        Color32::WHITE,
                    );
                    pen.circle_filled(m + vec2(9., 8.), 2.6, Color32::from_rgb(99, 255, 220));
                    if !self.nav.narrow {
                        pen.text(
                            m + vec2(27., -8.),
                            egui::Align2::LEFT_CENTER,
                            "RELAIS",
                            bold(ui, 16.),
                            colors.ink,
                        );
                        pen.text(
                            m + vec2(27., 10.),
                            egui::Align2::LEFT_CENTER,
                            if brand < 178. {
                                "Assistant IA"
                            } else {
                                "Parc et assistance"
                            },
                            egui::FontId::proportional(11.),
                            colors.muted,
                        );
                    }
                    ui.spacing_mut().item_spacing.x = 14.;
                    if width > 1200. {
                        ui.add_space(13.)
                    }
                    let search = chrome::search(
                        ui,
                        &mut self.nav.search,
                        if width > 1350. { 230. } else { 185. },
                        "Recherche rapide",
                    );
                    if key(Modifiers::COMMAND, Key::K) {
                        self.nav.collapsed = false;
                        search.request_focus()
                    }
                    if self.nav.search.is_empty() && width > 1350. {
                        let keybox = Rect::from_center_size(
                            search.rect.right_center() - vec2(39., 0.),
                            vec2(52., 19.),
                        );
                        ui.painter().rect_stroke(
                            keybox,
                            4.,
                            Stroke::new(1.0_f32, colors.line),
                            StrokeKind::Inside,
                        );
                        ui.painter().text(
                            keybox.center(),
                            egui::Align2::CENTER_CENTER,
                            if cfg!(target_os = "macos") {
                                "Cmd K"
                            } else {
                                "Ctrl K"
                            },
                            bold(ui, 10.5),
                            colors.muted,
                        );
                    } else if !self.nav.search.is_empty()
                        && chrome::button(ui, Icon::Close, "", Tone::Flat).clicked()
                    {
                        self.nav.search.clear()
                    }
                    let chat = &self.core.chats[self.core.desktop.current];
                    if ui.available_width() > 710. {
                        let title = chat.turns.first().map_or_else(
                            || {
                                if chat.sources.is_empty() {
                                    "Nouvelle conversation".to_owned()
                                } else {
                                    chat.sources
                                        .iter()
                                        .map(|s| product_name(&s.app))
                                        .collect::<Vec<_>>()
                                        .join("   /   ")
                                }
                            },
                            |t| t.question.split_whitespace().collect::<Vec<_>>().join(" "),
                        );
                        let remaining = ui.available_width();
                        let w = (remaining - if remaining > 960. { 720. } else { 475. })
                            .clamp(150., 490.);
                        let (r, hover) = ui.allocate_exact_size(vec2(w, 38.), Sense::hover());
                        ui.painter().rect_filled(r, 10., colors.bar);
                        chrome::icon(
                            ui,
                            r.left_center() + vec2(22., 0.),
                            Icon::Chat,
                            colors.muted,
                            18.,
                        );
                        catalog::draw_cell(ui, r.with_min_x(r.left() + 37.), &title, colors.ink);
                        hover.on_hover_text(&title);
                        if ui.available_width() > 650. {
                            let (r, _) = ui.allocate_exact_size(vec2(94., 36.), Sense::hover());
                            ui.painter().rect(
                                r,
                                9.,
                                colors.bar,
                                Stroke::new(1.0_f32, colors.line),
                                StrokeKind::Inside,
                            );
                            chrome::icon(
                                ui,
                                r.left_center() + vec2(20., 0.),
                                Icon::List,
                                colors.accent,
                                16.,
                            );
                            ui.painter().text(
                                r.left_center() + vec2(35., 0.),
                                egui::Align2::LEFT_CENTER,
                                format!("Lot    {}", self.nav.overview.count()),
                                bold(ui, 12.),
                                colors.accent,
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dark = ui.visuals().dark_mode;
                        if ui.available_width() > 555. {
                            let (r, res) = ui.allocate_exact_size(vec2(188., 38.), Sense::click());
                            let pen = ui.painter();
                            let center = r.left_center() + vec2(18., 0.);
                            pen.circle_filled(center, 18., colors.selected);
                            chrome::icon(ui, center, Icon::User, colors.accent, 18.);
                            pen.text(
                                center + vec2(28., -8.),
                                egui::Align2::LEFT_CENTER,
                                "Conversation",
                                egui::FontId::proportional(11.),
                                colors.muted,
                            );
                            pen.text(
                                center + vec2(28., 8.),
                                egui::Align2::LEFT_CENTER,
                                match self.core.chats[self.core.desktop.current].sources.len() {
                                    0 => "Sans liaison".to_owned(),
                                    1 => "1 source active".into(),
                                    n => format!("{n} sources actives"),
                                },
                                bold(ui, 12.5),
                                colors.ink,
                            );
                            chrome::icon(
                                ui,
                                r.right_center() - vec2(10., 0.),
                                Icon::Arrow,
                                colors.muted,
                                13.,
                            );
                            if res
                                .on_hover_text("Ouvrir la navigation des applications")
                                .clicked()
                            {
                                self.nav.collapsed = false
                            }
                        }
                        if chrome::button(
                            ui,
                            Icon::Monitor,
                            if dark {
                                "Thème clair"
                            } else {
                                "Thème sombre"
                            },
                            Tone::Outline,
                        )
                        .clicked()
                        {
                            use crate::preferences::{Preferences, Theme};
                            self.set_preferences(Preferences {
                                theme: if dark { Theme::Light } else { Theme::Dark },
                                ..self.core.desktop.settings
                            })
                        }
                        if ui.available_width() > 240.
                            && chrome::button(ui, Icon::Book, "Journal", Tone::Outline).clicked()
                        {
                            self.nav.journal = true
                        }
                        let n = self.core.links.len();
                        let (text, fg, bg) = if n == 0 {
                            ("Aucune liaison".into(), colors.muted, colors.bar)
                        } else {
                            (
                                if n == 1 {
                                    "1 application liée".into()
                                } else {
                                    format!("{n} applications liées")
                                },
                                colors.success,
                                if dark {
                                    colors.bar
                                } else {
                                    Color32::from_rgb(226, 250, 242)
                                },
                            )
                        };
                        let (r, _) = ui.allocate_exact_size(vec2(151., 32.), Sense::hover());
                        ui.painter().rect(
                            r,
                            16.,
                            bg,
                            Stroke::new(1.0_f32, fg.gamma_multiply(0.35)),
                            StrokeKind::Inside,
                        );
                        ui.painter()
                            .circle_filled(r.left_center() + vec2(17., 0.), 4., fg);
                        ui.painter().text(
                            r.left_center() + vec2(29., 0.),
                            egui::Align2::LEFT_CENTER,
                            text,
                            bold(ui, 12.),
                            fg,
                        );
                    });
                });
            });
        egui::TopBottomPanel::bottom("session")
            .frame(
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(16, 7))
                    .fill(colors.panel),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(18.);
                    chrome::symbol(ui, Icon::Lock, colors.muted, 14.);
                    ui.small("Session en mémoire");
                    ui.separator();
                    chrome::symbol(ui, Icon::Link, colors.muted, 14.);
                    ui.small(format!("Liaisons   {}", self.core.links.len()));
                    ui.separator();
                    ui.small(format!(
                        "Sources actives   {}",
                        self.core.chats[self.core.desktop.current].sources.len()
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(format!("Journal   {}", self.core.journal.entries.len()))
                            .clicked()
                        {
                            self.nav.journal = true
                        }
                    });
                })
            });
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(colors.panel)
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(28.);
                    chrome::symbol(ui, Icon::Info, colors.muted, 15.);
                    ui.small(if self.core.task.is_some() {
                        "En cours"
                    } else {
                        "Prêt"
                    });
                    ui.separator();
                    ui.small(format!(
                        "Conversation {}   /   {}",
                        self.core.desktop.current + 1,
                        self.core.chats.len()
                    ));
                    ui.separator();
                    match self.core.chats[self.core.desktop.current].engine.adapter() {
                        Some(name) => {
                            ui.colored_label(colors.accent, format!("IA privée · {name}"))
                        }
                        None if cfg!(windows) => ui.small("IA locale · CPU"),
                        None => ui.small("Lectures directes · IA locale sous Windows"),
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if chrome::button(ui, Icon::Eye, "Masquer", Tone::Flat).clicked() {
                            self.nav.masked = true
                        }
                        if ui.available_width() > 200. && !self.core.notice.is_empty() {
                            if ui.small_button("×").clicked() {
                                self.core.notice.clear()
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&self.core.notice).color(colors.accent),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&self.core.notice);
                        }
                    });
                });
            });
    }
    pub(super) fn menus(&mut self, ctx: &egui::Context, active: bool) {
        let colors = palette(ctx.theme() == egui::Theme::Dark);
        let index = self.core.desktop.current;
        egui::TopBottomPanel::top("navigation")
            .frame(
                egui::Frame::new()
                    .fill(colors.bar)
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(ctx, |ui| {
                if !active {
                    ui.disable()
                }
                ui.spacing_mut().button_padding = vec2(6., 4.);
                ui.spacing_mut().item_spacing = vec2(4., 2.);
                let strip = ui.available_rect_before_wrap();
                ui.painter().rect(
                    strip.with_max_y(strip.top() + 29.),
                    5.,
                    colors.panel,
                    Stroke::new(1.0_f32, colors.line),
                    StrokeKind::Inside,
                );
                egui::menu::bar(ui, |ui| {
                    ui.set_min_height(29.);
                    if ui
                        .button("☰")
                        .on_hover_text("Volet de navigation")
                        .clicked()
                    {
                        self.nav.collapsed = !self.nav.collapsed
                    }
                    ui.menu_button("Conversation", |ui| {
                        if ui.button("Nouvelle conversation   Ctrl T").clicked() {
                            self.nav.tools = false;
                            self.core.new_chat();
                            ui.close_menu()
                        }
                        if ui.button("Épingler / désépingler").clicked() {
                            self.change(Pin { index });
                            ui.close_menu()
                        }
                        if ui
                            .add_enabled(
                                !self.core.desktop.pinned.contains(&index)
                                    && self.core.desktop.tabs.len() > 1,
                                Button::new("Fermer l’onglet"),
                            )
                            .clicked()
                        {
                            self.change(Close { index });
                            ui.close_menu()
                        }
                    });
                    ui.menu_button("Affichage", |ui| {
                        if ui.button("Personnaliser le bureau…   Alt P").clicked() {
                            self.nav.settings = true;
                            ui.close_menu()
                        }
                        if ui.button("Volet de navigation").clicked() {
                            self.nav.collapsed = !self.nav.collapsed;
                            ui.close_menu()
                        }
                        self.window_menu(ui, self.active_tab());
                        if ui.button("Détacher en lecture seule   Alt D").clicked() {
                            self.change(Detach { index });
                            ui.close_menu()
                        }
                        if ui.button("Tout réunir").clicked() {
                            self.change(Merge {});
                            ui.close_menu()
                        }
                    });
                    ui.menu_button("Outils", |ui| {
                        if ui.button("IA locale sur ce poste").clicked() {
                            if let Err(e) = self.core.engine(crate::inference::Mode::Local, false) {
                                self.core.notice = e.into()
                            }
                            ui.close_menu()
                        }
                        if ui
                            .add_enabled(
                                self.core.chats[index].turns.is_empty() && self.core.task.is_none(),
                                Button::new("IA privée déportée…"),
                            )
                            .on_disabled_hover_text(
                                "Ouvrez une nouvelle conversation sans tâche en cours.",
                            )
                            .clicked()
                        {
                            match crate::inference::Engine::private() {
                                Ok(engine) => self.nav.engine = Some((index, engine)),
                                Err(e) => {
                                    self.nav.tools = false;
                                    self.core.notice = e.into();
                                }
                            }
                            ui.close_menu()
                        }
                        ui.separator();
                        if ui.button("Catalogue de la conversation").clicked() {
                            self.nav.tools = true;
                            ui.close_menu()
                        }
                        if ui.button("Journal de la session").clicked() {
                            self.nav.journal = true;
                            ui.close_menu()
                        }
                    });
                    if ui.button("Aide").clicked() {
                        self.nav.help = true
                    }
                    if ui
                        .add_enabled(self.core.desktop.can_back(), Button::new("‹"))
                        .on_hover_text("Précédent")
                        .clicked()
                    {
                        self.change(Back {})
                    }
                    if ui
                        .add_enabled(self.core.desktop.can_forward(), Button::new("›"))
                        .on_hover_text("Suivant")
                        .clicked()
                    {
                        self.change(Forward {})
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(
                            RichText::new("Répartir").strong().color(colors.accent),
                            |ui| self.placement(ui),
                        );
                    });
                });
                self.tabs(ui);
                ui.horizontal(|ui| {
                    ui.set_min_height(28.);
                    chrome::symbol(ui, Icon::Split, colors.muted, 17.);

                    ui.label(
                        RichText::new(if self.nav.tools {
                            "Catalogue"
                        } else if self.show_trio(ctx) {
                            "Conversations"
                        } else {
                            "Échange actif"
                        })
                        .font(bold(ui, 20.))
                        .color(colors.accent),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.available_width() > 710.
                            && chrome::button(ui, Icon::Copy, "", Tone::Outline)
                                .on_hover_text("Réunir les volets · Alt R")
                                .clicked()
                        {
                            self.change(Merge {})
                        }
                        if ui.available_width() > 545.
                            && chrome::button(ui, Icon::Settings, "Personnaliser", Tone::Flat)
                                .clicked()
                        {
                            self.nav.settings = true
                        }
                        let wide = self.show_trio(ctx);
                        if ctx.screen_rect().width() >= 1080.
                            && ctx.screen_rect().height() >= 730.
                            && ui
                                .button(if wide {
                                    "Pleine largeur"
                                } else {
                                    "Trio assistance"
                                })
                                .clicked()
                        {
                            self.change(Overview { enabled: !wide });
                        }
                        if ui.available_width() > 200.
                            && chrome::button(ui, Icon::Plus, "Nouvelle conversation", Tone::Flat)
                                .clicked()
                        {
                            self.nav.tools = false;
                            self.core.new_chat();
                        }
                    });
                });
            });
    }
    pub(super) fn panes(&mut self, ui: &mut Ui) {
        let colors = palette(ui.visuals().dark_mode);
        let whole = ui.available_rect_before_wrap();
        let layout = self.core.desktop.layout;
        let mut focus = None;
        for (i, index) in self.core.desktop.panes.clone().into_iter().enumerate() {
            let active = index == self.core.desktop.current;
            let rect = cell(whole, layout.cells()[i]).shrink(2.);
            if rect.width() < 16. || rect.height() < 16. {
                continue;
            }
            ui.painter().rect_filled(rect, 4., colors.panel);
            ui.painter().rect_stroke(
                rect,
                4.,
                Stroke::new(
                    1.0_f32,
                    if active && layout != Layout::Single {
                        colors.accent
                    } else {
                        colors.line
                    },
                ),
                StrokeKind::Inside,
            );
            ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("pane", index))
                    .max_rect(rect.shrink(7.)),
                |ui| {
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                    egui::ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            if active {
                                self.conversation(ui)
                            } else {
                                ui.small(format!(
                                    "Conversation {} · Cliquer pour activer",
                                    index + 1
                                ));
                                preview(ui, &self.core.chats[index]);
                            }
                        });
                },
            );
            if !active
                && ui
                    .interact(rect, ui.id().with(("activate", index)), Sense::click())
                    .clicked()
            {
                focus = Some(index)
            }
        }
        if let Some(index) = focus {
            self.change(Select { index })
        }
        self.drop_tab(ui, whole)
    }
    pub(super) fn drop_tab(&mut self, ui: &mut Ui, whole: Rect) {
        let colors = palette(ui.visuals().dark_mode);
        if let Some(index) = self.nav.drag {
            let release = ui.input(|i| i.pointer.any_released());
            if ui.is_enabled()
                && self.core.desktop.tabs.len() > 1
                && let Some(p) = ui.input(|i| i.pointer.interact_pos())
                && let Some(layout) = edge(whole, p)
            {
                let rect = cell(whole, layout.cells()[0]);
                ui.painter().rect_filled(
                    rect,
                    3.,
                    Color32::from_rgba_unmultiplied(35, 110, 255, 52),
                );
                ui.painter().rect_stroke(
                    rect,
                    3.,
                    Stroke::new(2.0_f32, colors.accent),
                    StrokeKind::Inside,
                );
                if release {
                    self.change(Arrange {
                        layout,
                        index: Some(index),
                    })
                }
            }
            if release
                && ui.is_enabled()
                && ui.input(|i| {
                    i.pointer
                        .interact_pos()
                        .is_none_or(|p| !i.screen_rect().contains(p))
                })
            {
                self.change(Float(Placement::new(Tab::Chat(index))));
            }
            if release || !ui.input(|i| i.pointer.any_down()) {
                self.nav.drag = None
            }
        }
    }
    pub(super) fn panels(&mut self, ctx: &egui::Context, active: bool) {
        if active {
            if self.nav.placement {
                let mut keep = true;
                egui::Window::new("Répartir")
                    .open(&mut keep)
                    .resizable(false)
                    .show(ctx, |ui| self.placement(ui));
                self.nav.placement &= keep;
            }
            egui::Window::new("Journal de la session")
                .open(&mut self.nav.journal)
                .default_width(650.)
                .show(ctx, |ui| {
                    egui::ScrollArea::both().show(ui, |ui| {
                        egui::Grid::new("journal").striped(true).show(ui, |ui| {
                            for key in [
                                "Plan",
                                "Heure Unix",
                                "Produit",
                                "Rév.",
                                "ID",
                                "Commande",
                                "Origine",
                                "État",
                            ] {
                                ui.strong(key);
                            }
                            ui.end_row();
                            for entry in self.core.journal.entries.iter().rev() {
                                let e = &entry.event;
                                for value in [
                                    entry.plan.to_string(),
                                    e.ts.to_string(),
                                    product_name(&e.app).into(),
                                    e.revision.to_string(),
                                    e.id.to_string(),
                                    e.name.clone(),
                                    format!("{:?}", e.origin),
                                    format!("{:?}", e.status),
                                ] {
                                    ui.label(value);
                                }
                                ui.end_row();
                            }
                        });
                    });
                });
            egui::Window::new("Aide · Relais").open(&mut self.nav.help).show(ctx,|ui|{
                ui.label("Affichage › Personnaliser le bureau · Réglages, colonnes et sauvegarde");
                ui.label("Titre de volet · Alt et flèches pour permuter les volets");
                ui.label("Séparation · Flèches pour ajuster, Maj pour accélérer, Début ou double clic pour recentrer.");
                ui.label("Ctrl/Cmd K · Rechercher une conversation ou une application");
                ui.label("Ctrl/Cmd T · Nouvelle conversation    Ctrl Tab · Onglet suivant");
                ui.label("Flèches, Début et Fin · Navigation    Alt + flèches · Déplacer");
                ui.label("Alt M · Répartir    Alt Z · Annuler le placement    Alt R · Réunir");
                ui.label("Alt Maj D · Fenêtre interactive    Alt D · Aperçu en lecture seule");
                ui.label("Alt Espace · Écran et position    Alt R · Rattacher ici ou tout rappeler depuis le bureau");
                ui.label("Ctrl/Cmd Entrée · Demander");
                ui.label("Clic droit sur un onglet pour l’épingler ou le détacher. Glissez-le sur un autre onglet pour le déplacer ou sur un bord pour répartir les conversations. Échap annule le glissement.");
            });
        }
        for index in self.core.desktop.detached.clone() {
            let title = format!("Relais · Conversation {} · Lecture seule", index + 1);
            let mut close = false;
            let chat = &self.core.chats[index];
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of(("projection", index)),
                egui::ViewportBuilder::default()
                    .with_title(&title)
                    .with_inner_size([680., 540.])
                    .with_min_inner_size([320., 240.]),
                |ctx, class| {
                    let show = |ui: &mut Ui| {
                        ui.horizontal(|ui| {
                            ui.heading("Lecture seule");
                            if ui.button("Rattacher").clicked() {
                                close = true;
                            }
                        });
                        ui.separator();
                        egui::ScrollArea::vertical().show(ui, |ui| preview(ui, chat));
                    };
                    if class == egui::ViewportClass::Embedded {
                        let mut open = true;
                        egui::Window::new(&title).open(&mut open).show(ctx, show);
                        close |= !open;
                    } else {
                        self.nav.restart.track(ctx, restart::Owner::Preview(index));
                        egui::CentralPanel::default().show(ctx, show);
                        close |= ctx.input(|i| i.viewport().close_requested());
                    }
                },
            );
            if close {
                self.change(Attach { index })
            }
        }
    }
}
pub(super) fn preview(ui: &mut Ui, chat: &Conversation) {
    for s in &chat.sources {
        ui.strong(format!("{} · {}", product_name(&s.app), s.title));
        ui.label(&s.excerpt);
    }
    if chat.sources.is_empty() && chat.turns.is_empty() {
        ui.label("Conversation vide");
    }
    for t in &chat.turns {
        ui.separator();
        ui.strong(&t.question);
        ui.label(&t.answer);
        if let Some(report) = &t.report {
            ui.monospace(report);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inactive_pane_consumes_first_click_and_layout_never_dispatches() {
        let (mut core, _tx, rx) = crate::controller::fixture();
        for _ in 1..4 {
            core.new_chat()
        }
        let mut window = Window {
            core,
            nav: Default::default(),
            transfer: None,
            use_tools: true,
            filter: String::new(),
            form: None,
        };
        let ctx = egui::Context::default();
        for _ in 0..30 {
            window.change(Arrange {
                layout: Layout::Grid,
                index: Some(0),
            });
            window.change(Merge {});
        }
        window.change(Arrange {
            layout: Layout::Left,
            index: Some(0),
        });
        let second = window.core.desktop.panes[1];
        for press in [None, Some(true), Some(false)] {
            let pos = egui::pos2(650., 120.);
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
                    events,
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 500.))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| window.panes(ui));
                },
            );
        }
        assert_eq!(window.core.desktop.current, second);
        assert!(window.form.is_none() && window.core.task.is_none());
        assert!(rx.try_recv().is_err());
        assert!(window.core.journal.entries.is_empty());
        assert!(window.core.chats.iter().all(|c| c.sources[0].revision == 2));
        window.change(Detach { index: second });
        window.nav.masked = true;
        let _ = ctx.run(Default::default(), |ctx| window.render(ctx));
        assert!(window.core.desktop.detached.is_empty());
    }
    #[test]
    fn desktop_renders_both_themes_at_reference_sizes_and_scales() {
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
        style::configure(&ctx);
        for theme in [egui::ThemePreference::Light, egui::ThemePreference::Dark] {
            window.core.desktop.settings.theme = match theme {
                egui::ThemePreference::Dark => crate::preferences::Theme::Dark,
                _ => crate::preferences::Theme::Light,
            };
            ctx.set_theme(theme);
            for (w, h) in [
                (1920., 1080.),
                (1366., 768.),
                (1280., 1024.),
                (900., 615.),
                (780., 510.),
            ] {
                for scale in [1., 1.25, 1.5] {
                    for tools in [false, true] {
                        window.nav.tools = tools;
                        let mut input = egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h))),
                            ..Default::default()
                        };
                        input
                            .viewports
                            .get_mut(&egui::ViewportId::ROOT)
                            .unwrap()
                            .native_pixels_per_point = Some(scale);
                        let out = ctx.run(input, |ctx| window.render(ctx));
                        assert!(!out.shapes.is_empty());
                        assert_eq!(out.pixels_per_point, scale);
                        assert_eq!(window.nav.collapsed, w < 1040.);
                    }
                }
            }
        }
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn reorder_conversations_and_catalog_by_dragging_tabs() {
        let (mut core, _tx, rx) = crate::controller::fixture();
        core.new_chat();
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
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(1250., 300.));
        let mut draw = |events| {
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| window.tabs(ui));
                },
            );
            out.shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
                    }
                    _ => None,
                })
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        for (src, dst) in [
            ("Conversation 1", "Conversation 3"),
            ("Catalogue", "Conversation 1"),
        ] {
            let positions = draw(vec![]);
            let start = positions[src];
            let end = positions[dst] + vec2(10., 0.);
            for (pos, press) in [
                (start, None),
                (start, Some(true)),
                (start + vec2(14., 0.), None),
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
                draw(events);
            }
        }
        let positions = draw(vec![]);
        let start = positions["Conversation 1"];
        let end = positions["Conversation 2"];
        let click = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        draw(vec![
            click(start, true),
            egui::Event::PointerMoved(end),
            click(end, false),
        ]);
        assert_eq!(window.core.desktop.tabs, vec![0, 1, 2]);
        assert_eq!(window.core.desktop.settings.catalog_slot, 3);
        assert!(window.core.journal.entries.is_empty() && rx.try_recv().is_err());
    }
}

use super::{
    chrome::{self, Icon},
    style::bold,
    *,
};
use egui::{Align2, Sense, Stroke, StrokeKind, Ui, vec2};

fn item(
    ui: &mut Ui,
    kind: Icon,
    label: &str,
    count: Option<usize>,
    active: bool,
) -> egui::Response {
    let p = palette(ui.visuals().dark_mode);
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 29.), Sense::click());
    let pen = ui.painter();
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            active,
            label,
        )
    });
    let fg = if active { p.accent } else { p.ink };
    if active || response.hovered() || response.has_focus() {
        pen.rect(
            r,
            7.,
            if active { p.panel } else { p.bar },
            Stroke::new(1.0_f32, p.line),
            StrokeKind::Inside,
        );
    }
    if active {
        pen.vline(
            r.left() + 2.,
            r.shrink(7.).y_range(),
            Stroke::new(3.0_f32, fg),
        );
    }
    chrome::icon(
        ui,
        r.left_center() + vec2(16., 0.),
        kind,
        if active { fg } else { p.muted },
        15.,
    );
    let mut right = r.right() - 4.;
    if let Some(n) = count {
        let used = pen.text(
            r.right_center() - vec2(9., 0.),
            Align2::RIGHT_CENTER,
            n.to_string(),
            bold(ui, 11.),
            if active { fg } else { p.muted },
        );
        right = used.left() - 5.;
    }
    pen.with_clip_rect(r.with_max_x(right).intersect(ui.clip_rect()))
        .text(
            r.left_center() + vec2(31., 0.),
            Align2::LEFT_CENTER,
            label,
            if active {
                bold(ui, 12.5)
            } else {
                egui::FontId::proportional(12.5)
            },
            fg,
        );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section(ui: &mut Ui, title: &str, open: bool) -> bool {
    let p = palette(ui.visuals().dark_mode);
    let id = ui.id().with(("section", title));
    let mut expanded = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(open);
    let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::click());
    if r.clicked() {
        expanded = !expanded;
        ui.data_mut(|d| d.insert_temp(id, expanded));
    }
    let color = if r.hovered() { p.accent } else { p.muted };
    ui.painter().text(
        area.left_center() + vec2(8., 0.),
        Align2::LEFT_CENTER,
        title,
        bold(ui, 12.5),
        color,
    );
    let m = area.right_center() - vec2(12., 0.);
    if expanded {
        ui.painter().add(egui::Shape::line(
            vec![m - vec2(3., 1.), m + vec2(0., 2.), m + vec2(3., -1.)],
            Stroke::new(1.0_f32, color),
        ));
    } else {
        chrome::icon(ui, m, Icon::Arrow, color, 12.)
    }
    expanded
}
fn workspace(ui: &mut Ui, kind: Icon, title: &str, sub: &str, active: bool, fg: Color32) -> bool {
    let p = palette(ui.visuals().dark_mode);
    let h = if ui.ctx().screen_rect().height() < 860. {
        43.
    } else {
        57.
    };
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    res.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            active,
            title,
        )
    });
    let pen = ui.painter();
    if active || res.hovered() || res.has_focus() {
        if active {
            pen.rect_filled(
                r.translate(vec2(0., 2.)).expand(1.),
                9.,
                Color32::from_rgba_unmultiplied(45, 76, 166, 19),
            );
            chrome::gradient(ui, r, 9., p.selected, p.panel, false);
            chrome::gradient(
                ui,
                r.shrink2(vec2(0., 7.)).with_max_x(r.left() + 3.),
                1.,
                p.accent,
                p.success,
                true,
            )
        }
        pen.rect_stroke(
            r,
            9.,
            Stroke::new(1.0_f32, p.accent.gamma_multiply(0.35)),
            StrokeKind::Inside,
        );
    }
    let center = r.left_center() + vec2(23., 0.);
    let iconbox = egui::Rect::from_center_size(center, vec2(27., 27.));
    if active {
        chrome::gradient(
            ui,
            iconbox,
            7.,
            Color32::from_rgb(15, 100, 203),
            Color32::from_rgb(79, 72, 200),
            false,
        )
    } else {
        pen.rect_filled(iconbox, 7., fg.gamma_multiply(0.12));
    }
    chrome::icon(
        ui,
        center,
        kind,
        if active { Color32::WHITE } else { fg },
        16.,
    );
    let text = pen.with_clip_rect(r.shrink(5.).intersect(ui.clip_rect()));
    text.text(
        center + vec2(23., -8.),
        Align2::LEFT_CENTER,
        title,
        bold(ui, 13.),
        if active { p.ink } else { p.muted },
    );
    text.text(
        center + vec2(23., 9.),
        Align2::LEFT_CENTER,
        sub,
        egui::FontId::proportional(11.5),
        p.muted,
    );
    res.on_hover_text(sub)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

impl Window {
    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        let p = palette(ui.visuals().dark_mode);
        ui.spacing_mut().item_spacing.y = 3.;
        let search = self.nav.search.trim().to_lowercase();
        if !ui.visuals().dark_mode {
            chrome::gradient(
                ui,
                ui.max_rect().with_max_y(ui.clip_rect().bottom()),
                0.,
                Color32::from_rgb(228, 235, 244),
                Color32::from_rgb(240, 240, 246),
                true,
            );
        }
        let mut forget = None;
        let mut launch = None;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if item(
                    ui,
                    Icon::List,
                    "Tous les échanges",
                    Some(self.core.chats.len()),
                    false,
                )
                .clicked()
                {
                    self.nav.overview.reset_filters();
                    self.nav.search.clear();
                    self.nav.tools = false
                }
                if section(ui, "Applications", true) {
                    for (i, l) in self.core.links.iter().enumerate() {
                        let app = &l.source.app;
                        let name = product_name(app);
                        if !search.is_empty() && !name.to_lowercase().contains(&search) {
                            continue;
                        }
                        let chosen = self.core.selected.contains(app);
                        let count = l
                            .catalog
                            .commands(now())
                            .filter(|c| c.effect != Effect::Unavailable)
                            .count();
                        if item(
                            ui,
                            if chosen { Icon::Check } else { Icon::Monitor },
                            name,
                            Some(count),
                            chosen,
                        )
                        .on_hover_text(
                            "Inclure ou retirer cette source de la prochaine conversation",
                        )
                        .clicked()
                        {
                            if chosen {
                                self.core.selected.retain(|s| s != app)
                            } else {
                                self.core.selected.push(app.to_owned())
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.add_space(12.);
                            let label = if l.busy() {
                                "En attente"
                            } else if l.catalog.ready(now()) {
                                &l.catalog.role
                            } else {
                                "Liaison"
                            };
                            let info = if l.catalog.active(now()) {
                                format!(
                                    "{} · {}\n{} · {} min",
                                    l.catalog.account,
                                    l.catalog.role,
                                    l.source.reference,
                                    l.catalog.expires.saturating_sub(now()).div_ceil(60)
                                )
                            } else {
                                l.source.reference.clone()
                            };
                            ui.add_sized(
                                [(ui.available_width() - 60.).max(30.), 20.],
                                egui::Label::new(RichText::new(label).size(12.).color(p.success))
                                    .truncate(),
                            )
                            .on_hover_text(info);
                            if ui
                                .small_button("Délier")
                                .on_hover_text("Révoquer la liaison et effacer ses conversations")
                                .clicked()
                            {
                                forget = Some(i)
                            }
                        });
                    }
                    for product in &self.core.apps {
                        if self.core.links.iter().any(|l| l.source.app == product.app)
                            || !product_name(&product.app).to_lowercase().contains(&search)
                        {
                            continue;
                        }
                        let waiting = self
                            .core
                            .waiting
                            .iter()
                            .any(|w| w.expected.as_ref() == Some(&product.app));
                        let title = if waiting {
                            "Autorisation…".into()
                        } else {
                            format!("Lier {}", product_name(&product.app))
                        };
                        if item(ui, Icon::Link, &title, None, false)
                            .on_hover_text(product.executable.display().to_string())
                            .clicked()
                            && !waiting
                        {
                            launch = Some(product.app.clone())
                        }
                    }
                    if self.core.apps.is_empty() && self.core.links.is_empty() {
                        ui.small("Ouvrez Relais depuis un produit ou configurez ses connecteurs.");
                    }
                }
                if section(ui, "Groupes", true) {
                    for (title, icon) in [("Communes", Icon::Group), ("Sans liaison", Icon::Folder)]
                    {
                        let n = self
                            .core
                            .chats
                            .iter()
                            .filter(|c| {
                                if title == "Communes" {
                                    c.sources.len() > 1
                                } else {
                                    c.sources.is_empty()
                                }
                            })
                            .count();
                        let active = self.nav.overview.group == Some(title);
                        if item(ui, icon, title, Some(n), active).clicked() {
                            self.nav.tools = false;
                            self.nav.overview.reset_filters();
                            self.nav.overview.group = (!active).then_some(title);
                        }
                    }
                }
            });
        if let Some(i) = forget {
            self.core.revoke(i)
        }
        if let Some(app) = launch
            && let Err(e) = self.core.connect(&app)
        {
            self.core.notice = e.into()
        }
        let y = ui.cursor().min.y;
        ui.painter()
            .hline(ui.max_rect().x_range(), y, Stroke::new(1.0_f32, p.line));
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let desktop = &self.core.desktop;
                if section(ui, "Espace de travail", true) {
                    let on = !self.nav.tools;
                    if workspace(
                        ui,
                        Icon::Chat,
                        "Conversations",
                        "Questions et réponses",
                        on && !self.nav.overview.pinned && self.nav.overview.group.is_none(),
                        p.accent,
                    ) {
                        self.nav.tools = false;
                        self.nav.overview.reset_filters()
                    }
                    if workspace(
                        ui,
                        Icon::Pin,
                        "Épinglées",
                        &format!("{} dans la session", desktop.pinned.len()),
                        on && self.nav.overview.pinned,
                        Color32::from_rgb(96, 77, 205),
                    ) {
                        self.nav.tools = false;
                        self.nav.overview.reset_filters();
                        self.nav.overview.pinned = true
                    }
                    if item(ui, Icon::Plus, "Nouvelle conversation", None, false)
                        .on_hover_text("Utiliser les applications cochées en haut")
                        .clicked()
                    {
                        self.nav.tools = false;
                        self.nav.overview.reset_filters();
                        self.core.new_chat();
                    }
                }
                if section(ui, "Outils", true) {
                    if workspace(
                        ui,
                        Icon::Box,
                        "Catalogue",
                        "Sources et commandes",
                        self.nav.tools,
                        p.success,
                    ) {
                        self.nav.tools = true
                    }
                    if workspace(
                        ui,
                        Icon::Clock,
                        "Journal",
                        &format!("{} événements", self.core.journal.entries.len()),
                        self.nav.journal,
                        p.accent,
                    ) {
                        self.nav.journal = true
                    }
                }
                if search.is_empty() {
                    ui.add_space(
                        (ui.clip_rect().bottom() - ui.cursor().min.y - 161.).clamp(0., 340.),
                    );
                }
                ui.separator();
                if section(ui, "Affichage", true) {
                    if item(ui, Icon::Settings, "Personnaliser", None, self.nav.settings).clicked()
                    {
                        self.nav.settings = true
                    }
                    if item(ui, Icon::Split, "Réunir les volets", None, false).clicked() {
                        self.change(crate::desktop::Change::Merge {})
                    }
                }
                if section(ui, "Conversations récentes", false)
                    || !search.is_empty()
                    || !self.show_trio(ui.ctx())
                {
                    let chats = &self.core.chats;
                    let rows: Vec<_> = chats
                        .iter()
                        .enumerate()
                        .rev()
                        .filter(|(_, c)| {
                            search.is_empty()
                                || c.turns
                                    .first()
                                    .is_some_and(|t| t.question.to_lowercase().contains(&search))
                                || c.sources
                                    .iter()
                                    .any(|s| product_name(&s.app).to_lowercase().contains(&search))
                        })
                        .map(|(i, _)| i)
                        .collect();
                    egui::ScrollArea::vertical()
                        .id_salt("recent")
                        .max_height(280.)
                        .show_rows(ui, 29., rows.len(), |ui, range| {
                            for &i in &rows[range] {
                                let label = chats[i].turns.first().map_or_else(
                                    || format!("Conversation {}", i + 1),
                                    |t| t.question.split_whitespace().collect::<Vec<_>>().join(" "),
                                );
                                if item(
                                    ui,
                                    Icon::Chat,
                                    &label,
                                    None,
                                    self.core.desktop.current == i,
                                )
                                .on_hover_text(&label)
                                .clicked()
                                {
                                    self.core.desktop.select(i);
                                    self.nav.tools = false
                                }
                            }
                        });
                }
            });
    }
}

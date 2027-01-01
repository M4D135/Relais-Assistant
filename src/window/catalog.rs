use super::*;
use egui::{Button, Frame, Layout, Sense, Stroke, Ui, vec2};
use std::collections::BTreeSet;

type Key = (String, u64, String);
pub(super) type Row<'a> = (&'a Source, &'a Command);
fn key((source, cmd): Row<'_>) -> Key {
    (source.app.clone(), source.revision, cmd.name.clone())
}
#[derive(Default)]
pub(super) struct Grid {
    selected: BTreeSet<Key>,
    anchor: Option<Key>,
    pub(super) effect: Option<Effect>,
    pub(super) descending: bool,
    pub(super) column: usize,
    pub(super) thread: usize,
    pub(super) detail: bool,
}
impl Grid {
    fn select(&mut self, rows: &[Row<'_>], i: usize, mods: egui::Modifiers) {
        let item = key(rows[i]);
        if !mods.command && !mods.ctrl {
            self.selected.clear()
        }
        if mods.shift
            && let Some(anchor) = &self.anchor
            && let Some(a) = rows.iter().position(|&r| key(r) == *anchor)
        {
            self.selected
                .extend(rows[a.min(i)..=a.max(i)].iter().copied().map(key));
        } else {
            if !self.selected.remove(&item) {
                self.selected.insert(item.clone());
            }
            self.anchor = Some(item);
        }
        self.detail = self.selected.len() == 1;
    }
    pub(super) fn filter(&self, rows: &mut Vec<Row<'_>>, search: &str) {
        let terms: Vec<_> = search.split_whitespace().map(str::to_lowercase).collect();
        rows.retain(|(source, c)| {
            self.effect
                .map_or(c.effect != Effect::Unavailable, |e| c.effect == e)
                && (terms.is_empty() || {
                    let label =
                        format!("{} {} {}", product_name(&source.app), c.name, c.description)
                            .to_lowercase();
                    terms.iter().all(|word| label.contains(word))
                })
        });
        rows.sort_by(|(a, c), (b, d)| {
            let cmp = match self.column {
                1 => a.app.cmp(&b.app),
                3 => c.description.cmp(&d.description),
                2 => effect_label(c.effect).cmp(effect_label(d.effect)),
                _ => c.name.cmp(&d.name),
            }
            .then_with(|| c.name.cmp(&d.name))
            .then_with(|| a.app.cmp(&b.app));
            if self.descending { cmp.reverse() } else { cmp }
        });
    }
    pub(super) fn target<'a>(&self, rows: &[Row<'a>]) -> Option<Row<'a>> {
        if self.selected.len() != 1 {
            return None;
        }
        rows.iter()
            .copied()
            .find(|&r| self.selected.contains(&key(r)))
    }
}
pub(super) fn details(ui: &mut Ui, (s, c): Row<'_>, busy: bool) -> bool {
    let colors = palette(ui.visuals().dark_mode);
    ui.colored_label(colors.accent, RichText::new(&c.name).strong());
    ui.label(&c.description);
    ui.separator();
    for (field, value) in [
        ("Application", product_name(&s.app)),
        ("Référence", &s.reference),
        ("Effet", effect_label(c.effect)),
    ] {
        ui.small(field);
        ui.strong(value);
    }
    ui.small(format!("Révision {}", s.revision));
    ui.separator();
    ui.strong("Paramètres");
    if c.params.is_empty() {
        ui.label("Aucun");
    }
    for (name, kind) in &c.params {
        ui.label(format!(
            "{name} · {}",
            match kind {
                Kind::Text => "Texte",
                Kind::Integer => "Entier",
                Kind::Boolean => "Booléen",
            }
        ));
    }
    ui.separator();
    ui.add_enabled(
        !busy && c.effect != Effect::Unavailable,
        Button::new(RichText::new("Ouvrir la commande").color(colors.panel)).fill(colors.accent),
    )
    .clicked()
}

impl Window {
    pub(super) fn catalog(&mut self, ctx: &egui::Context, active: bool) {
        let colors = palette(ctx.theme() == egui::Theme::Dark);
        let grid = &mut self.nav.grid;
        let thread = self.core.desktop.current;
        if grid.thread != thread {
            *grid = Grid {
                thread,
                ..Default::default()
            }
        }
        let chat = &self.core.chats[thread];
        let time = now();
        let mut rows: Vec<Row<'_>> = self
            .core
            .links
            .iter()
            .filter(|l| chat.sources.contains(&l.source))
            .flat_map(|l| l.catalog.commands(time).map(move |c| (&l.source, c)))
            .collect();
        let total = rows.len();
        egui::TopBottomPanel::top("filters")
            .frame(Frame::new().fill(colors.panel).inner_margin(10.))
            .show(ctx, |ui| {
                if !active {
                    ui.disable()
                }
                ui.horizontal(|ui| {
                    ui.colored_label(colors.muted, format!("Conversation {}   /", thread + 1));
                    ui.heading("Commandes");
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if ctx.viewport_id() == egui::ViewportId::ROOT
                            && ui.button("Retour au chat").clicked()
                        {
                            self.nav.tools = false
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 145.).max(80.);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .desired_width(width)
                            .margin(6.)
                            .hint_text("Commande, produit ou description…"),
                    );
                    egui::ComboBox::from_id_salt("effect")
                        .selected_text(grid.effect.map_or("Disponibles", effect_label))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut grid.effect, None, "Disponibles");
                            for e in [
                                Effect::Read,
                                Effect::Draft,
                                Effect::Navigate,
                                Effect::Write,
                                Effect::Unavailable,
                            ] {
                                ui.selectable_value(&mut grid.effect, Some(e), effect_label(e));
                            }
                        });
                });
            });
        grid.filter(&mut rows, &self.filter);
        let mut launch = None;
        let busy = self.core.task.is_some();
        let target = grid.target(&rows);
        let hidden = grid.selected.len()
            - rows
                .iter()
                .filter(|&&r| grid.selected.contains(&key(r)))
                .count();
        if grid.detail
            && let Some(row) = target
        {
            let mut draw = |ui: &mut Ui| {
                if !active {
                    ui.disable()
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if details(ui, row, busy) {
                        launch = Some(row)
                    }
                });
            };
            if ctx.available_rect().width() > 820. {
                egui::SidePanel::right("details")
                    .default_width(273.)
                    .width_range(220. ..=390.)
                    .frame(Frame::new().fill(colors.panel).inner_margin(12.))
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.heading("Aperçu");
                            if ui.small_button("Fermer").clicked() {
                                grid.detail = false
                            }
                        });
                        ui.separator();
                        draw(ui)
                    });
            } else {
                egui::Window::new("Fiche de la commande")
                    .open(&mut grid.detail)
                    .default_width(335.)
                    .show(ctx, draw);
            }
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(colors.panel).inner_margin(10.))
            .show(ctx, |ui| {
                if !active {ui.disable()}
                ui.horizontal_wrapped(|ui|{
                    ui.colored_label(colors.accent,format!("{} / {total} commandes",rows.len()));
                    ui.label(format!("Sélection · {} · hors filtre {hidden}",grid.selected.len()));
                    if ui.small_button("Tout désélectionner").clicked(){
                        grid.selected.clear();
                        grid.detail=false;
                        grid.anchor=None;
                    }
                });
                ui.separator();
                if rows.is_empty(){
                    ui.label(if total==0{
                        "Aucun catalogue disponible. Liez une application puis ouvrez une conversation avec elle."
                    }else{"Aucune commande ne correspond aux filtres."});
                    return
                }
                let identity=("commands",thread,&self.filter,grid.column,grid.descending,grid.effect.map(effect_label));
                if let Some(row)=grid.table(ui,&rows,identity,busy,self.core.desktop.settings){launch=Some(row)}
            });
        if let Some((s, c)) = launch
            && active
            && grid.target(&rows).is_some_and(|r| key(r) == key((s, c)))
        {
            self.form = Some((s.app.clone(), c.clone(), Default::default()));
            grid.detail = false;
        }
    }
}

impl Grid {
    pub(super) fn table<'a>(
        &mut self,
        ui: &mut Ui,
        rows: &[Row<'a>],
        identity: impl std::hash::Hash,
        busy: bool,
        settings: crate::preferences::Preferences,
    ) -> Option<Row<'a>> {
        let colors = palette(ui.visuals().dark_mode);
        let width = ui.available_width();
        let cols = settings.commands;
        let height = f32::from(settings.row_height);
        let widths = cols.widths(width, [0.34, 0.2, 0.2, 0.26]);
        let mut launch = None;
        ui.spacing_mut().item_spacing.y = 0.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            for i in cols.order {
                if !cols.visible[i] {
                    continue;
                }
                let label = ["Commande", "Produit", "Effet", "Description"][i];
                let suffix = if self.column != i {
                    ""
                } else if self.descending {
                    "  ↓"
                } else {
                    "  ↑"
                };
                let (r, response) = ui.allocate_exact_size(vec2(widths[i], 28.), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
                });
                ui.painter().rect(
                    r,
                    0.,
                    colors.bg,
                    Stroke::new(1.0_f32, colors.line),
                    egui::StrokeKind::Inside,
                );
                draw_cell(ui, r, &format!("{label}{suffix}"), colors.accent);
                if response.clicked() {
                    self.descending = self.column == i && !self.descending;
                    self.column = i;
                }
            }
        });
        egui::ScrollArea::vertical().id_salt(identity).show_rows(
            ui,
            height,
            rows.len(),
            |ui, range| {
                for i in range {
                    let row = rows[i];
                    let (s, c) = row;
                    let k = key(row);
                    let selected = self.selected.contains(&k);
                    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), height));
                    let response = ui.interact(rect, ui.id().with(&k), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            ui.is_enabled(),
                            selected,
                            format!(
                                "{} · {} · {}",
                                product_name(&s.app),
                                c.name,
                                effect_label(c.effect)
                            ),
                        )
                    });
                    let p = ui.painter();
                    if selected || response.hovered() {
                        p.rect_filled(
                            rect,
                            2.,
                            if selected {
                                colors.selected
                            } else {
                                colors.bar
                            },
                        );
                    }
                    if selected || response.has_focus() {
                        p.line_segment(
                            [rect.left_top(), rect.left_bottom()],
                            Stroke::new(3.0_f32, colors.accent),
                        );
                    }
                    p.line_segment(
                        [rect.left_bottom(), rect.right_bottom()],
                        Stroke::new(1.0_f32, colors.line),
                    );
                    let mut x = rect.left();
                    let labels = [
                        c.name.as_str(),
                        product_name(&s.app),
                        effect_label(c.effect),
                        c.description.as_str(),
                    ];
                    for j in cols.order {
                        if !cols.visible[j] {
                            continue;
                        }
                        let text = labels[j];
                        let cell = egui::Rect::from_min_size(
                            egui::pos2(x, rect.top()),
                            vec2(widths[j], height),
                        );
                        let color = match j {
                            0 => colors.accent,
                            2 if c.effect == Effect::Read => colors.success,
                            _ => colors.ink,
                        };
                        p.vline(x, cell.y_range(), Stroke::new(1.0_f32, colors.line));
                        if j == 2 {
                            chrome::badge(ui, cell, text, c.effect == Effect::Read)
                        } else {
                            draw_cell(ui, cell, text, color)
                        }
                        x += widths[j];
                    }
                    if response.clicked() {
                        self.select(rows, i, ui.input(|i| i.modifiers));
                    }
                    if response.double_clicked() || (response.secondary_clicked() && !selected) {
                        self.select(rows, i, Default::default());
                    }
                    response.context_menu(|ui| {
                        let exact = self.target(rows).is_some_and(|r| key(r) == k);
                        if ui
                            .add_enabled(exact, Button::new("Afficher la fiche"))
                            .clicked()
                        {
                            self.detail = true;
                            ui.close_menu()
                        }
                        if ui
                            .add_enabled(
                                exact && !busy && c.effect != Effect::Unavailable,
                                Button::new("Ouvrir la commande"),
                            )
                            .clicked()
                        {
                            launch = Some(row);
                            ui.close_menu()
                        }
                    });
                    response.on_hover_text(&c.description);
                }
            },
        );
        launch
    }
}
pub(super) fn draw_cell(ui: &Ui, rect: egui::Rect, text: &str, color: egui::Color32) {
    let cell = rect.shrink2(vec2(6., 0.));
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        if color == palette(ui.visuals().dark_mode).accent {
            style::bold(ui, 12.5)
        } else {
            egui::FontId::proportional(12.5)
        },
        color,
    );
    job.wrap.max_width = cell.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let painter = ui.painter().with_clip_rect(cell.intersect(ui.clip_rect()));
    let galley = painter.layout_job(job);
    painter.galley(
        cell.left_center() - vec2(0., galley.size().y * 0.5),
        galley,
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_commands_require_an_explicit_filter_and_cannot_mask_active_rows() {
        let (core, _tx, _rx) = crate::controller::fixture();
        let source = &core.chats[0].sources[0];
        let available = Command {
            name: "inventory.count".into(),
            description: "Inventaire".into(),
            effect: Effect::Read,
            params: Default::default(),
        };
        let unavailable = Command {
            name: "inventory.other".into(),
            effect: Effect::Unavailable,
            ..available.clone()
        };
        let rows = vec![(source, &available), (source, &unavailable)];
        let mut grid = Grid::default();
        let mut visible = rows.clone();
        grid.filter(&mut visible, "inventaire");
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].1.name, available.name);
        grid.select(&visible, 0, Default::default());
        grid.effect = Some(Effect::Unavailable);
        let mut restricted = rows;
        grid.filter(&mut restricted, "");
        assert_eq!(restricted.len(), 1);
        assert_eq!(restricted[0].1.name, unavailable.name);
        assert!(grid.target(&restricted).is_none());
    }
    #[test]
    fn stable_target_and_hidden_selections_on_large_catalogs() {
        let source = Source {
            app: "Demo".into(),
            reference: "Note".into(),
            revision: 2,
            title: "Essai".into(),
            excerpt: "Essai".into(),
            draft: false,
        };
        for n in [0, 1, 100, 2844, 10000] {
            let commands: Vec<_> = (0..n)
                .map(|i| Command {
                    name: format!("demo.{i:05}"),
                    description: "Liste".into(),
                    effect: if i % 2 == 0 {
                        Effect::Read
                    } else {
                        Effect::Draft
                    },
                    params: Default::default(),
                })
                .collect();
            let mut rows: Vec<_> = commands.iter().map(|c| (&source, c)).collect();
            let mut g = Grid::default();
            g.filter(&mut rows, "DEMO liste");
            assert_eq!(rows.len(), n);
            if n == 0 {
                assert!(g.target(&rows).is_none());
                continue;
            }
            g.select(&rows, n - 1, Default::default());
            let expected = key(rows[n - 1]);
            g.descending = true;
            g.filter(&mut rows, "");
            assert_eq!(key(g.target(&rows).unwrap()), expected);
            if n > 1 {
                g.select(&rows, 3, egui::Modifiers::SHIFT);
                assert_eq!(g.selected.len(), 4);
                g.select(&rows, 3, egui::Modifiers::COMMAND);
                assert_eq!(g.selected.len(), 3);
                g.effect = Some(Effect::Read);
                g.filter(&mut rows, "");
                assert!(g.target(&rows).is_none());
                g.select(&rows, 0, Default::default());
            }
            g.filter(&mut rows, "introuvable");
            assert!(g.target(&rows).is_none());
            assert_eq!(g.selected.len(), 1);
        }
    }
}

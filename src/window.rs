mod bureau;
mod catalog;
mod chrome;
mod navigation;
mod overview;
mod style;
use style::palette;
mod restart;
mod screens;
mod windows;
use crate::desktop::Tab;
mod settings;
use crate::{
    controller::{Assistant, Stage},
    link::products,
    session::*,
};
use eframe::egui::{self, Color32, RichText};
use std::time::Duration;
fn product_name(app: &str) -> &str {
    crate::support::label(app)
}
fn effect_label(effect: Effect) -> &'static str {
    match effect {
        Effect::Read => "Lecture",
        Effect::Write => "Écriture",
        Effect::Draft => "Brouillon",
        Effect::Navigate => "Navigation",
        Effect::Unavailable => "Indisponible",
    }
}
struct Window {
    core: Assistant,
    nav: bureau::Navigation,
    transfer: Option<(Source, String)>,
    use_tools: bool,
    filter: String,
    form: Option<(String, Command, std::collections::BTreeMap<String, String>)>,
}

pub fn run(parent: bool) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1480., 920.])
            .with_min_inner_size([700., 480.]),
        ..Default::default()
    };
    eframe::run_native(
        "Relais Assistant",
        options,
        Box::new(move |cc| {
            style::configure(&cc.egui_ctx);
            let config = products();
            let notice = config.as_ref().err().copied().unwrap_or_default().into();
            let mut core = Assistant::new(config.unwrap_or_default());
            core.notice = notice;
            if core
                .desktop
                .apply(crate::desktop::Change::Restore {}, 1)
                .is_err()
            {
                core.notice = "Préférences illisibles. Présentation par défaut.".into()
            }
            core.origin = crate::journal::Origin::Gui;
            if parent {
                core.parent()
            }
            let mut app = Window {
                core,
                nav: Default::default(),
                transfer: None,
                use_tools: true,
                filter: String::new(),
                form: None,
            };
            if let Some(path) = restart::path()
                && let Err(e) = app.reopen(path, screens::scale(&cc.egui_ctx))
            {
                app.core.notice = e.into();
            }
            Ok(Box::new(app))
        }),
    )
}
impl Window {
    fn manual(
        &mut self,
        app: String,
        cmd: Command,
        fields: &std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        if self.core.task.is_some() {
            return Err(STALE);
        }
        let mut args = Args::new();
        for (name, kind) in cmd.params {
            let value = fields.get(&name).ok_or(INVALID)?;
            args.insert(
                name,
                match kind {
                    Kind::Text => value.clone().into(),
                    Kind::Boolean | Kind::Integer => {
                        serde_json::from_str(value).map_err(|_| INVALID)?
                    }
                },
            );
        }
        self.core.call(app, cmd.name, args)?;
        self.nav.tools = false;
        Ok(())
    }
    fn compact_chat(&self, ui: &egui::Ui) -> bool {
        self.show_trio(ui.ctx())
            && (ui.ctx().screen_rect().height() < 900. || ui.available_width() < 575.)
    }
    fn compose(&mut self, ui: &mut egui::Ui) {
        let index = self.core.desktop.current;
        if self.core.desktop.floating(Tab::Chat(index)) {
            self.return_strip(ui, Tab::Chat(index));
        } else {
            self.compose_at(ui, index);
        }
    }
    fn compose_at(&mut self, ui: &mut egui::Ui, thread: usize) {
        let compact = self.compact_chat(ui);
        let colors = palette(ui.visuals().dark_mode);
        if !self.core.notice.is_empty() && !self.show_trio(ui.ctx()) {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Fermer").clicked() {
                    self.core.notice.clear()
                }
                ui.colored_label(colors.accent, &self.core.notice);
            });
        }
        let busy = self.core.task.as_ref().is_some_and(|t| t.thread == thread);
        let chat = &mut self.core.chats[thread];
        let input = ui.add_enabled(
            !busy,
            egui::TextEdit::multiline(&mut chat.input)
                .id(egui::Id::new(("question", thread, self.core.epoch)))
                .margin(egui::Margin::same(if compact { 6 } else { 8 }))
                .desired_width(f32::INFINITY)
                .desired_rows(if compact { 1 } else { 2 })
                .hint_text("Poser une question sur les sources sélectionnées…")
                .char_limit(1200),
        );
        let mut send = ui.is_enabled()
            && self.core.task.is_none()
            && input.has_focus()
            && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        let mut cancel = false;
        let mut pilot = false;
        let mut clear = false;
        let commands = self
            .core
            .links
            .iter()
            .any(|l| chat.sources.contains(&l.source) && l.catalog.ready(now()));
        ui.horizontal_wrapped(|ui| {
            if commands {
                ui.checkbox(&mut self.use_tools,"Utiliser les commandes").on_hover_text("Les lectures sans paramètre peuvent partir automatiquement. Toute autre transmission est à confirmer.");
            }
            if let Some(t) = &self.core.task {
                if t.thread != thread {ui.label("Une autre conversation est en cours de traitement.");return;}
                ui.spinner();
                ui.label(match &t.stage {
                    Stage::Model(_, Some(_), _) => "Préparation du plan…",
                    Stage::Model(_, None, _) => "Préparation de la réponse…",
                    Stage::Calls(_) => "Commandes en cours…",
                });
                cancel = ui.button("Annuler").clicked();
            } else {
                ui.add_enabled_ui(!chat.input.trim().is_empty(),|ui|{
                    send|=chrome::button(ui,chrome::Icon::Send,"Demander",chrome::Tone::Solid).clicked();
                    if self.use_tools && self.core.links.iter().any(|link|chat.sources.contains(&link.source) && link.catalog.commands(now()).any(|c|c.effect==Effect::Navigate)) {
                        pilot=ui.button("Piloter").on_hover_text("Proposer un parcours dans les fenêtres liées. Chaque navigation nécessite votre accord.").clicked()
                    }
                });
            }
            for s in &chat.sources {
                if self.core.task.is_none()
                    && s.draft
                    && !chat.input.trim().is_empty()
                    && ui
                        .button(format!("Préparer dans {}…", product_name(&s.app)))
                        .clicked()
                {
                    self.transfer = Some((s.clone(), chat.input.clone()));
                }
            }
            ui.add_enabled_ui(!busy,|ui|{
                clear=chrome::button(ui,chrome::Icon::Close,if ui.available_width()>166.{"Effacer la conversation"}else{""},chrome::Tone::Outline).on_hover_text("Effacer cette conversation").clicked();
            });
        });
        if cancel {
            self.core.cancel(
                "Demande arrêtée. Les appels déjà transmis restent à vérifier dans les produits.",
            );
        } else if clear {
            self.filter.clear();
            let _ = self.core.clear_at(thread);
        } else if pilot {
            match self
                .core
                .pilot_at(thread, self.core.chats[thread].input.trim().into())
            {
                Ok(()) => self.core.chats[thread].input.clear(),
                Err(e) => self.core.notice = e.into(),
            }
        } else if send && let Err(e) = self.core.ask_at(thread, self.use_tools) {
            self.core.notice = e.into()
        }
    }
    fn conversation(&mut self, ui: &mut egui::Ui) {
        let index = self.core.desktop.current;
        if self.core.desktop.floating(Tab::Chat(index)) {
            bureau::preview(ui, &self.core.chats[index]);
        } else {
            self.conversation_at(ui, index);
        }
    }
    fn conversation_at(&mut self, ui: &mut egui::Ui, thread: usize) {
        let colors = palette(ui.visuals().dark_mode);
        let chat = &self.core.chats[thread];
        let trio = self.show_trio(ui.ctx());
        let compact = self.compact_chat(ui);
        if compact {
            ui.spacing_mut().item_spacing.y = 2.;
        }
        if trio {
            ui.horizontal_wrapped(|ui| {
                chrome::symbol(ui, chrome::Icon::Link, colors.muted, 15.);
                ui.label(RichText::new("Sources").font(style::bold(ui, 12.)));
                for (i, source) in chat.sources.iter().enumerate() {
                    ui.menu_button(
                        format!("[{}]  {}", i + 1, product_name(&source.app)),
                        |ui| {
                            ui.set_max_width(320.);
                            ui.strong(&source.title);
                            ui.small(&source.reference);
                            ui.label(&source.excerpt);
                        },
                    );
                }
                if chat.sources.is_empty() {
                    ui.small("Aucune application liée");
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(colors.muted, "Conversations   /");
                ui.heading(match chat.sources.as_slice() {
                    [] => "Sans liaison",
                    [s] => product_name(&s.app),
                    _ => "Commune",
                });
                if ui.ctx().viewport_id() == egui::ViewportId::ROOT
                    && !chat.sources.is_empty()
                    && ui.button("Commandes").clicked()
                {
                    self.nav.tools = true
                }
            });
            ui.separator();
            for (i, s) in chat.sources.iter().enumerate() {
                let catalog = self
                    .core
                    .links
                    .iter()
                    .find(|l| l.source == *s && l.catalog.ready(now()))
                    .map(|l| &l.catalog);
                ui.collapsing(
                    format!(
                        "[{}]  {} · {}   {}",
                        i + 1,
                        product_name(&s.app),
                        s.reference,
                        if catalog.is_some() {
                            "Commandes disponibles"
                        } else if s.draft {
                            "Brouillons autorisés"
                        } else {
                            "Lecture seule"
                        }
                    ),
                    |ui| {
                        ui.strong(&s.title);
                        ui.label(&s.excerpt);
                        if let Some(catalog) = catalog {
                            let id = egui::Id::new(("filtre", thread, &s.app, self.core.epoch));
                            let mut query =
                                ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
                            ui.add(
                                egui::TextEdit::singleline(&mut query)
                                    .id(id)
                                    .hint_text("Filtrer les commandes…"),
                            );
                            let filter = query.to_lowercase();
                            ui.data_mut(|d| d.insert_temp(id, query));
                            let available: Vec<_> = catalog
                                .commands(now())
                                .filter(|c| {
                                    filter.is_empty()
                                        || c.name.to_lowercase().contains(&filter)
                                        || c.description.to_lowercase().contains(&filter)
                                })
                                .collect();
                            egui::ScrollArea::vertical()
                                .id_salt(&s.app)
                                .max_height(190.)
                                .show_rows(ui, 32., available.len(), |ui, range| {
                                    for c in &available[range] {
                                        let button = egui::Button::new(format!(
                                            "{} · {}",
                                            effect_label(c.effect),
                                            c.name
                                        ));
                                        if ui
                                            .add_enabled(
                                                self.core.task.is_none()
                                                    && c.effect != Effect::Unavailable,
                                                button,
                                            )
                                            .on_hover_text(&c.description)
                                            .clicked()
                                        {
                                            self.form = Some((
                                                s.app.clone(),
                                                (*c).clone(),
                                                Default::default(),
                                            ));
                                        }
                                    }
                                });
                        }
                    },
                );
            }
        }
        if !compact {
            ui.separator();
        }
        let mut reuse = false;
        let mut suggestion = None;
        if chat.turns.is_empty() && self.core.task.as_ref().is_none_or(|t| t.thread != thread) {
            if !compact {
                ui.add_space(12.);
            }
            if chat.sources.is_empty() {
                chrome::card(ui,if compact{8}else{14}).show(ui,|ui|{
                    ui.set_width(ui.available_width());
                    chrome::heading(ui,"Que souhaitez-vous vérifier ?");
                    if self.core.selected.is_empty(){
                        ui.label("Liez WAPT ou GLPI Pilot dans Applications. Vous choisissez ensuite les sources de la conversation.");
                    }else{
                        let names=self.core.selected.iter().map(|s|product_name(s)).collect::<Vec<_>>().join(" · ");
                        ui.label(names);
                        reuse=ui.add_enabled(chat.input.is_empty() && self.core.task.is_none() && chat.engine.adapter().is_none(),
                            egui::Button::new("Associer les sources cochées à cet onglet")).on_disabled_hover_text("Utilisez un onglet vide avec le moteur local, hors traitement.").clicked();
                    }
                });
            } else if !self.show_trio(ui.ctx()) {
                ui.strong("Sources de la conversation");
                for s in &chat.sources {
                    egui::Frame::new()
                        .fill(colors.bar)
                        .corner_radius(6)
                        .inner_margin(10.)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.colored_label(
                                colors.accent,
                                format!("{}   /   {}", product_name(&s.app), s.title),
                            );
                            ui.label(&s.excerpt);
                        });
                }
                ui.label("Ouvrez les commandes pour interroger directement une application.");
            }
            if chat.input.is_empty() && self.use_tools {
                use crate::support::{Product::*, product};
                let can = |app, name: &str| {
                    self.core.links.iter().any(|l| {
                        product(&l.source.app) == Some(app)
                            && chat.sources.contains(&l.source)
                            && l.catalog
                                .get(now(), name)
                                .is_ok_and(|cmd| cmd.effect == Effect::Read)
                    })
                };
                let count = can(Wapt, "inventory.count") || can(Glpi, "inventory.count");
                let summary = can(Wapt, "inventory.summary");
                let search = can(Glpi, "tickets.search");
                ui.horizontal_wrapped(|ui|{
                    for (available,title,question) in [
                        (count,"Compter les postes", "Combien de postes dans l’inventaire ?"),
                        (summary,"État du parc", "Résume le parc WAPT."),
                        (search,"Chercher des tickets", "Cherche dans GLPI Pilot les tickets sur « impression »."),
                        (summary && search,"Croiser les sources", "Résume le parc WAPT et cherche dans GLPI Pilot les tickets sur « impression »."),
                    ]{
                        if available && ui.button(title).on_hover_text(question).clicked(){suggestion=Some(question)}
                    }
                });
            }
            if !cfg!(windows) && chat.engine.adapter().is_none() {
                ui.small("Les lectures proposées fonctionnent sans modèle. Pour les autres questions, choisissez une IA privée dans Outils.");
            }
        }
        for (index, turn) in chat.turns.iter().enumerate() {
            let wide = trio && !compact;
            let question = |ui: &mut egui::Ui| {
                let mut card = chrome::card(ui, 14);
                card.fill = colors.bar;
                card.stroke.color = colors.accent.gamma_multiply(0.35);
                card.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        chrome::symbol(ui, chrome::Icon::Chat, colors.accent, 16.);
                        ui.label(
                            RichText::new(format!("Question  ·  {}", index + 1))
                                .font(style::bold(ui, 12.))
                                .color(colors.accent),
                        );
                    });
                    ui.add_space(3.);
                    ui.label(RichText::new(&turn.question).font(style::bold(ui, 16.)));
                    if wide {
                        ui.add_space(6.);
                        ui.separator();
                        ui.label(
                            RichText::new(if turn.report.is_some() {
                                "Résultats disponibles"
                            } else {
                                "Échange de la session"
                            })
                            .size(12.)
                            .color(colors.muted),
                        );
                    }
                });
            };
            let answer = |ui: &mut egui::Ui| {
                chrome::card(ui, 14).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        chrome::symbol(ui, chrome::Icon::Check, colors.success, 16.);
                        chrome::heading(ui, "Réponse de Relais");
                    });
                    ui.add_space(2.);
                    ui.label(RichText::new(&turn.answer).size(13.5));
                });
            };
            if compact {
                ui.add(
                    egui::Label::new(
                        RichText::new(&turn.question)
                            .font(style::bold(ui, 13.))
                            .color(colors.accent),
                    )
                    .truncate(),
                )
                .on_hover_text(&turn.question);
                ui.label(
                    RichText::new(turn.answer.replace(
                        "

", "
",
                    ))
                    .size(12.5),
                );
            } else if wide {
                ui.columns(2, |parts| {
                    question(&mut parts[0]);
                    answer(&mut parts[1]);
                })
            } else {
                question(ui);
                answer(ui);
            }
            if let Some(report) = &turn.report {
                egui::CollapsingHeader::new("Résultats des applications")
                    .id_salt(index)
                    .default_open(
                        !chat
                            .sources
                            .iter()
                            .any(|s| crate::support::product(&s.app).is_some()),
                    )
                    .show(ui, |ui| {
                        ui.monospace(report);
                    });
            }
            for s in &chat.sources {
                if self.core.task.is_none()
                    && s.draft
                    && ui
                        .button(format!(
                            "Proposer cette réponse à {}…",
                            product_name(&s.app)
                        ))
                        .clicked()
                {
                    self.transfer = Some((s.clone(), turn.answer.clone()));
                }
            }
            if index + 1 < chat.turns.len() {
                ui.separator();
            }
        }
        if let Some(task) = &self.core.task
            && task.thread == thread
        {
            ui.strong("Vous");
            ui.label(&task.question.question);
        }
        if reuse {
            let apps = self.core.selected.clone();
            if let Err(e) = self.core.fill_blank(thread, &apps) {
                self.core.notice = e.into();
            }
        }
        if let Some(text) = suggestion {
            self.core.chats[thread].input = text.into()
        }
    }
}
impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.nav.restart.begin(ctx);
        self.render(ctx);
        self.remember(ctx);
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.nav.restart.finish();
    }
}
impl Window {
    fn render(&mut self, ctx: &egui::Context) {
        let colors = palette(ctx.theme() == egui::Theme::Dark);
        if self.core.piloting()
            && (self.nav.masked
                || ctx.input_mut(|input| {
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                        || input.modifiers.command && input.key_pressed(egui::Key::L)
                }))
        {
            self.core
                .cancel("Pilotage arrêté. Vérifiez les commandes déjà transmises.");
        }
        self.core.poll();
        if self.core.epoch != self.nav.epoch {
            self.nav.epoch = self.core.epoch;
            self.nav.engine = None;
            self.nav.grid = Default::default();
            self.nav.tools = false;
            ctx.memory_mut(|m| m.data.clear());
            self.form = None;
            self.transfer = None;
            self.filter.clear();
            self.nav.search.clear();
            self.nav.overview = Default::default();
        }
        if !self.core.links.is_empty() || !self.core.waiting.is_empty() || self.core.task.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let review = match self.core.task.as_ref().map(|t| &t.stage) {
            Some(Stage::Calls(exec)) => exec.review().is_some() || exec.run.choice().is_some(),
            _ => false,
        };
        if !self.nav.masked
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::L))
        {
            self.nav.masked = true
        }
        let active =
            self.nav.engine.is_none() && self.transfer.is_none() && self.form.is_none() && !review;
        if self.nav.masked {
            self.core.desktop.recall_all();
            self.nav.windows = Default::default();
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.);
                    ui.heading("Affichage masqué");
                    if ui.button("Réafficher la session").clicked() {
                        self.nav.masked = false
                    }
                });
            });
            return;
        }
        self.apply_display(ctx);
        self.header(ctx, active);
        if self.nav.masked {
            if self.core.piloting() {
                self.core.cancel("Pilotage arrêté.");
            }
            self.core.desktop.recall_all();
            self.nav.windows = Default::default();
            ctx.request_repaint();
            return;
        }
        let preferences = self.core.desktop.settings;
        let side = |id: &'static str| {
            if preferences.sidebar_right {
                egui::SidePanel::right(id)
            } else {
                egui::SidePanel::left(id)
            }
        };
        if self.nav.collapsed {
            side("compact").exact_width(60.).show(ctx, |ui| {
                if !active {
                    ui.disable()
                }
                ui.vertical_centered(|ui| {
                    if ui.button("☰").on_hover_text("Navigation").clicked() {
                        self.nav.collapsed = false
                    }
                    if ui.button("Chat").clicked() {
                        self.nav.tools = false
                    }
                    if ui.button("Liste").on_hover_text("Catalogue").clicked() {
                        self.nav.tools = true
                    }
                    if ui.button("Suivi").on_hover_text("Journal").clicked() {
                        self.nav.journal = true
                    }
                });
            });
        } else {
            side("apps")
                .frame(
                    egui::Frame::new()
                        .fill(colors.bg)
                        .stroke(egui::Stroke::new(1.0_f32, colors.line)),
                )
                .exact_width(f32::from(preferences.sidebar_width))
                .resizable(false)
                .show(ctx, |ui| {
                    if !active {
                        ui.disable()
                    }
                    let bounds = ui.max_rect();
                    egui::ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
                    let right = preferences.sidebar_right;
                    let grip = if right {
                        bounds.with_max_x(bounds.left() + 5.)
                    } else {
                        bounds.with_min_x(bounds.right() - 5.)
                    };
                    let drag = ui
                        .interact(grip, ui.id().with("resize-side"), egui::Sense::drag())
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                    if drag.dragged() {
                        let delta = drag.drag_delta().x * if right { -1. } else { 1. };
                        self.set_preferences(crate::preferences::Preferences {
                            sidebar_width: (f32::from(preferences.sidebar_width) + delta)
                                .round()
                                .clamp(160., 440.)
                                as u16,
                            ..preferences
                        });
                    }
                });
        }
        self.menus(ctx, active);
        if self.nav.tools && self.core.desktop.floating(Tab::Catalog) {
            egui::CentralPanel::default().show(ctx, |ui| {
                if !active {
                    ui.disable()
                }
                self.return_strip(ui, Tab::Catalog);
            });
        } else if self.nav.tools {
            self.catalog(ctx, active);
        } else if self.show_trio(ctx) {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(colors.bg).inner_margin(3.))
                .show(ctx, |ui| {
                    if !active {
                        ui.disable()
                    }
                    self.overview(ui)
                });
        } else {
            egui::TopBottomPanel::bottom("compose")
                .frame(egui::Frame::new().inner_margin(10.).fill(colors.panel))
                .show(ctx, |ui| {
                    if !active {
                        ui.disable()
                    }
                    self.compose(ui)
                });
            egui::CentralPanel::default().show(ctx, |ui| {
                if !active {
                    ui.disable()
                }
                self.panes(ui);
            });
        }
        if !self.nav.narrow && self.nav.collapsed != preferences.collapsed {
            self.set_preferences(crate::preferences::Preferences {
                collapsed: self.nav.collapsed,
                ..self.core.desktop.settings
            });
        }
        self.panels(ctx, active);
        if active && self.nav.settings {
            self.customize(ctx)
        }
        self.projections(ctx);
        self.windows(ctx, active);
        if self.nav.masked {
            ctx.request_repaint();
            return;
        }
        if let Some((index, engine)) = self.nav.engine.take()
            && index == self.core.desktop.current
            && !review
        {
            let mut keep = true;
            let mut accept = false;
            egui::Window::new("Activer l’IA privée pour cette conversation ?")
              .collapsible(false).resizable(false).default_width(430.)
              .anchor(egui::Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{
                ui.strong(format!("Adaptateur · {}",engine.adapter().unwrap_or_default()));
                ui.label("Lorsque le modèle est sollicité, cet adaptateur recevra la question, les extraits choisis et l’historique récent. Avec les commandes, il recevra aussi les outils proposés et leurs résultats.");
                ui.label("Confirmez uniquement si cette destination privée est autorisée pour ces données. Aucun service cloud.");
                ui.horizontal(|ui|{
                    if ui.button("Annuler").clicked(){keep=false}
                    accept=ui.button("Activer pour cette conversation").clicked()
                });
            });
            if accept {
                if let Err(e) = self.core.set_engine(engine) {
                    self.core.notice = e.into()
                }
            } else if keep {
                self.nav.engine = Some((index, engine))
            }
        }
        if review
            && let Some(Stage::Calls(exec)) = self.core.task.as_ref().map(|t| &t.stage)
            && let Some(choice) = exec.run.choice()
        {
            let id = choice.id;
            let mut selected = None;
            let mut stop = false;
            egui::Window::new("Choisir une cible").collapsible(false).default_width(430.).show(ctx,|ui|{
                ui.heading(format!("{} · {}",product_name(&choice.app),choice.name));
                ui.label("Plusieurs résultats correspondent. Sélectionnez une ligne pour vérifier la commande avant l’envoi.");
                egui::ScrollArea::vertical().max_height(280.).show(ui,|ui|{
                    for (n,label) in choice.labels.iter().enumerate(){
                        if ui.button(format!("{} · {label}",n+1)).clicked(){selected=Some(n)}
                    }
                });
                stop=ui.button("Arrêter le plan").clicked();
            });
            if stop {
                self.core.cancel("Pilotage arrêté.")
            } else if let Some(n) = selected
                && let Err(e) = self.core.choose(id, n)
            {
                self.core.cancel(e)
            }
        } else if review
            && let Some(task) = &mut self.core.task
            && let Stage::Calls(exec) = &mut task.stage
            && let Some(item) = exec.review()
        {
            let id = item.call.id;
            let mut approve = false;
            let mut cancel = false;
            egui::Window::new("Vérifier la commande").collapsible(false).default_width(520.).show(ctx,|ui|{
                ui.heading(format!("{} · {}",product_name(&item.app),item.call.name));
                if let Some(link)=self.core.links.iter().find(|l|l.source.app==item.app){
                    ui.label(format!("{} · {} · {}",effect_label(item.effect),link.catalog.account,link.catalog.role));
                }
                ui.label(&task.question.question);
                if item.effect==Effect::Navigate{ui.strong("L’application va changer de vue. Vous gardez la main sur sa fenêtre.");}
                if item.call.name=="tickets.requester" {
                    ui.strong("Lire le compte du demandeur du ticket affiché pour rechercher ses postes dans WAPT. L’envoi à WAPT nécessitera votre accord séparé.");
                }
                ui.label("Vérifiez les valeurs transmises, y compris celles provenant des autres applications. Toute action sensible doit encore être confirmée dans le produit.");
                egui::ScrollArea::vertical().max_height(240.).show(ui,|ui|{
                    for (key,value) in &item.call.args{
                        ui.strong(key);
                        ui.monospace(value.to_string());
                    }
                });
                ui.horizontal_wrapped(|ui|{
                    cancel=ui.button("Arrêter le plan").on_hover_text("Échap interrompt aussi le pilotage.").clicked();
                    approve=ui.button(format!("Transmettre à {}",product_name(&item.app))).clicked();
                });
            });
            if cancel {
                self.core
                    .cancel("Plan arrêté. Aucun nouvel appel ne sera transmis.");
            } else if approve && let Err(e) = self.core.approve(id) {
                self.core.cancel(e);
            }
        } else if let Some((app, cmd, mut fields)) = self.form.take() {
            let mut keep = true;
            let mut send = false;
            egui::Window::new("Commande du produit")
                .collapsible(false)
                .default_width(470.)
                .show(ctx, |ui| {
                    ui.heading(format!("{} · {}", product_name(&app), cmd.name));
                    ui.label(&cmd.description);
                    egui::ScrollArea::vertical()
                        .max_height(240.)
                        .show(ui, |ui| {
                            for (name, kind) in &cmd.params {
                                let value = fields.entry(name.clone()).or_default();
                                if *kind == Kind::Boolean {
                                    let mut checked = value == "true";
                                    ui.checkbox(&mut checked, name);
                                    *value = checked.to_string();
                                } else {
                                    ui.label(format!(
                                        "{} · {}",
                                        name,
                                        if *kind == Kind::Integer {
                                            "entier"
                                        } else {
                                            "texte"
                                        }
                                    ));
                                    ui.text_edit_singleline(value);
                                }
                            }
                        });
                    ui.horizontal(|ui| {
                        if ui.button("Annuler").clicked() {
                            keep = false
                        }
                        send = ui
                            .button(if cmd.effect == Effect::Read && cmd.params.is_empty() {
                                "Lire"
                            } else {
                                "Vérifier…"
                            })
                            .clicked();
                    });
                    if send {
                        match self.manual(app.clone(), cmd.clone(), &fields) {
                            Ok(()) => keep = false,
                            Err(_) => {
                                ui.label("Vérifiez les paramètres et la session.");
                            }
                        }
                    }
                });
            if keep {
                self.form = Some((app, cmd, fields));
            }
        } else if let Some((target, mut text)) = self.transfer.take() {
            let mut keep = true;
            egui::Window::new("Vérifier le transfert").collapsible(false).resizable(true).default_width(500.).show(ctx,|ui|{
                ui.heading(format!("{} · {}",product_name(&target.app),target.reference));
                ui.label("Seuls ce texte et les noms des applications sources seront transmis. Le produit destinataire doit valider ses droits. Aucun envoi final.");
                ui.label(format!("Sources · {}",self.core.chats[self.core.desktop.current].sources.iter().map(|s|product_name(&s.app)).collect::<Vec<_>>().join(", ")));
                ui.add(egui::TextEdit::multiline(&mut text).desired_width(f32::INFINITY).desired_rows(8));
                ui.horizontal(|ui|{
                    if ui.button("Annuler").clicked(){keep=false}
                    if ui.button("Transmettre le brouillon").clicked(){
                        keep=false;
                        self.core.notice=match self.core.draft(&target.app,&text){
                                Ok(())=>"Brouillon transmis au connecteur. Accusé en attente.",
                                Err(e)=>e
                            }.to_string();
                    }
                });
            });
            if keep {
                self.transfer = Some((target, text))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escape_returns_control_while_choosing_an_authorized_target() {
        let (mut core, tx, rx) = crate::controller::fixture();
        let plan=serde_json::from_value(serde_json::json!({"steps":[
             {"id":"a","app":"Demo","name":"list","args":{}},
             {"id":"b","app":"Demo","name":"view.open","args":{"name":{"from":"a","pointer":"","pick":{"label":"","value":""}}}}
        ]})).unwrap();
        core.pilot_plan(plan).unwrap();
        core.poll();
        let call: Call = serde_json::from_slice(&rx.try_recv().unwrap()).unwrap();
        tx.send(Event::Result {
            v: 1,
            id: call.id,
            revision: call.revision,
            ok: true,
            value: serde_json::json!(["A", "B"]),
        })
        .unwrap();
        let mut window = Window {
            core,
            nav: Default::default(),
            transfer: None,
            use_tools: true,
            filter: String::new(),
            form: None,
        };
        let ctx = egui::Context::default();
        for _ in 0..3 {
            let _ = ctx.run(Default::default(), |ctx| window.render(ctx));
        }
        assert_eq!(
            window
                .core
                .request(crate::commands::Request::Status {})
                .unwrap()["state"],
            "choice"
        );
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            },
            |ctx| window.render(ctx),
        );
        assert!(window.core.task.is_none() && rx.try_recv().is_err());
        assert_eq!(window.core.links.len(), 1);
    }
    #[test]
    fn review_and_revocation_render_at_both_window_sizes() {
        let (core, tx, rx) = crate::controller::fixture();
        let mut window = Window {
            core,
            nav: Default::default(),
            transfer: None,
            use_tools: true,
            filter: String::new(),
            form: None,
        };
        let ctx = egui::Context::default();
        for size in [[700., 480.], [1080., 710.]] {
            let command = window.core.links[0]
                .catalog
                .get(now(), "save")
                .unwrap()
                .clone();
            window
                .manual("Demo".into(), command, &Default::default())
                .unwrap();
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
                    ..Default::default()
                },
                |ctx| window.render(ctx),
            );
            assert!(!output.shapes.is_empty());
            assert!(rx.try_recv().is_err());
            assert_eq!(
                window
                    .core
                    .request(crate::commands::Request::Status {})
                    .unwrap()["state"],
                "review"
            );
            window.core.cancel("Arrêt");
        }
        window.transfer = Some((window.core.chats[0].sources[0].clone(), "Essai".into()));
        tx.send(Event::Revoke { v: 1 }).unwrap();
        let _ = ctx.run(Default::default(), |ctx| window.render(ctx));
        assert!(window.transfer.is_none() && window.core.chats[0].sources.is_empty());
    }
}

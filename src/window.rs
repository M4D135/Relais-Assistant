mod bureau;
mod catalog;
mod overview;
mod style;
use style::palette;
mod screens;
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
            .with_inner_size([1320., 840.])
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
            Ok(Box::new(Window {
                core,
                nav: Default::default(),
                transfer: None,
                use_tools: true,
                filter: String::new(),
                form: None,
            }))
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
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let colors = palette(ui.visuals().dark_mode);
        let search = self.nav.search.trim().to_lowercase();
        ui.add_space(6.);
        ui.colored_label(
            colors.accent,
            RichText::new("Applications").strong().size(14.),
        );
        let mut forget = None;
        for (i, l) in self.core.links.iter().enumerate() {
            let app = &l.source.app;
            if !product_name(app).to_lowercase().contains(&search) {
                continue;
            }
            let mut selected = self.core.selected.contains(app);
            if ui.checkbox(&mut selected, product_name(app)).changed() {
                if selected {
                    self.core.selected.push(app.to_owned());
                } else {
                    self.core.selected.retain(|s| s != app);
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.small(&l.source.reference);
                if ui.small_button("Délier").clicked() {
                    forget = Some(i)
                }
            });
            if l.catalog.active(now()) {
                ui.small(format!("{} · {}", l.catalog.account, l.catalog.role));
                if l.catalog.ready(now()) {
                    let count = l.catalog.commands(now()).count();
                    ui.small(format!(
                        "{count} commande{} · encore {} min",
                        if count == 1 { "" } else { "s" },
                        l.catalog.expires.saturating_sub(now()).div_ceil(60)
                    ));
                } else {
                    ui.small("Réception du catalogue…");
                }
            }
            if l.busy() {
                ui.small("Réponse en attente");
            }
            ui.separator();
        }
        if let Some(i) = forget {
            self.core.revoke(i)
        }
        if self.core.links.is_empty() && self.core.apps.is_empty() {
            ui.label("Ouvrez Relais depuis une application ou configurez un connecteur local.");
        }
        let mut launch = None;
        for product in &self.core.apps {
            if !product_name(&product.app).to_lowercase().contains(&search) {
                continue;
            }
            if self.core.links.iter().any(|l| l.source.app == product.app)
                || self
                    .core
                    .waiting
                    .iter()
                    .any(|w| w.expected.as_ref() == Some(&product.app))
            {
                continue;
            }
            if ui
                .button(format!("Lier {}", product_name(&product.app)))
                .on_hover_text(product.executable.display().to_string())
                .clicked()
            {
                launch = Some(product.app.clone());
            }
        }
        if let Some(app) = launch
            && let Err(e) = self.core.connect(&app)
        {
            self.core.notice = e.into()
        }
        if !self.core.waiting.is_empty() {
            ui.spinner();
            ui.small("Autorisation en attente…");
        }
        ui.add_space(4.);
        if ui.button("+  Nouvelle conversation").clicked() {
            self.nav.tools = false;
            self.core.new_chat()
        }
        ui.small("La sélection s’applique à la prochaine conversation.");
        ui.separator();
        ui.colored_label(
            colors.accent,
            RichText::new("Conversations").strong().size(14.),
        );
        let mut groups = std::collections::BTreeMap::<&str, Vec<_>>::new();
        for (i, chat) in self.core.chats.iter().enumerate().rev() {
            let label = chat.turns.first().map_or_else(
                || format!("Conversation {}", i + 1),
                |t| t.question.chars().take(28).collect(),
            );
            let group = match chat.sources.as_slice() {
                [] => "Sans liaison",
                [s] => product_name(&s.app),
                _ => "Communes",
            };
            if label.to_lowercase().contains(&search)
                || group.to_lowercase().contains(&search)
                || chat
                    .sources
                    .iter()
                    .any(|s| product_name(&s.app).to_lowercase().contains(&search))
            {
                groups.entry(group).or_default().push((i, label))
            }
        }
        for (group, items) in groups {
            egui::CollapsingHeader::new(format!("{}   ({})", group, items.len()))
                .default_open(items.len() <= 10)
                .id_salt(group)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(240.)
                        .id_salt(("group", group))
                        .show_rows(ui, 25., items.len(), |ui, range| {
                            for (i, label) in items[range].iter().cloned() {
                                ui.push_id(i, |ui| {
                                    if ui
                                        .selectable_label(i == self.core.desktop.current, label)
                                        .clicked()
                                    {
                                        self.nav.tools = false;
                                        self.core.desktop.select(i)
                                    }
                                });
                            }
                        });
                });
        }
        ui.separator();
        ui.colored_label(colors.accent, RichText::new("Outils").strong().size(14.));
        if ui.button("Catalogue des commandes").clicked() {
            self.nav.tools = true
        }
        if ui.button("Journal de la session").clicked() {
            self.nav.journal = true
        }
    }
    fn compose(&mut self, ui: &mut egui::Ui) {
        let colors = palette(ui.visuals().dark_mode);
        if !self.core.notice.is_empty() && !self.show_trio(ui.ctx()) {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Fermer").clicked() {
                    self.core.notice.clear()
                }
                ui.colored_label(colors.accent, &self.core.notice);
            });
        }
        let busy = self
            .core
            .task
            .as_ref()
            .is_some_and(|t| t.thread == self.core.desktop.current);
        let chat = &mut self.core.chats[self.core.desktop.current];
        let input = ui.add_enabled(
            !busy,
            egui::TextEdit::multiline(&mut chat.input)
                .id_salt(("question", self.core.desktop.current, self.core.epoch))
                .margin(egui::Margin::same(8))
                .desired_width(f32::INFINITY)
                .desired_rows(2)
                .hint_text("Poser une question sur les sources sélectionnées…")
                .char_limit(1200),
        );
        let mut send = input.has_focus()
            && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
        let mut cancel = false;
        let mut clear = false;
        if self
            .core
            .links
            .iter()
            .any(|l| chat.sources.contains(&l.source) && l.catalog.ready(now()))
        {
            ui.checkbox(
                &mut self.use_tools,
                "Utiliser les commandes des applications · lectures sans paramètre automatiques",
            );
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(t) = &self.core.task {
                ui.spinner();
                ui.label(match &t.stage {
                    Stage::Model(_, Some(_), _) => "Préparation du plan…",
                    Stage::Model(_, None, _) => "Préparation de la réponse…",
                    Stage::Calls(_) => "Commandes en cours…",
                });
                cancel = ui.button("Annuler").clicked();
            } else {
                send |= ui
                    .add_enabled(
                        !chat.input.trim().is_empty(),
                        egui::Button::new(RichText::new("Demander").color(colors.panel))
                            .fill(colors.accent),
                    )
                    .clicked();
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
            clear = ui
                .add_enabled(!busy, egui::Button::new("Effacer la conversation"))
                .clicked();
        });
        if cancel {
            self.core.cancel(
                "Demande arrêtée. Les appels déjà transmis restent à vérifier dans les produits.",
            );
        } else if clear {
            self.filter.clear();
            let _ = self.core.clear();
        } else if send && let Err(e) = self.core.ask(self.use_tools) {
            self.core.notice = e.into()
        }
    }
    fn conversation(&mut self, ui: &mut egui::Ui) {
        let colors = palette(ui.visuals().dark_mode);
        let chat = &self.core.chats[self.core.desktop.current];
        let trio = self.show_trio(ui.ctx());
        if trio {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Sources");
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
                if !chat.sources.is_empty() && ui.button("Commandes").clicked() {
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
                            ui.add(
                                egui::TextEdit::singleline(&mut self.filter)
                                    .hint_text("Filtrer les commandes…"),
                            );
                            let filter = self.filter.to_lowercase();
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
        ui.separator();
        let mut suggestion = None;
        if chat.turns.is_empty()
            && self
                .core
                .task
                .as_ref()
                .is_none_or(|t| t.thread != self.core.desktop.current)
        {
            ui.add_space(12.);
            if chat.sources.is_empty() {
                ui.heading("Assistance et gestion de parc");
                ui.label("Pour lire les données du parc, liez WAPT ou GLPI Pilot dans Applications puis ouvrez une nouvelle conversation.");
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
                ui.small("Les lectures proposées fonctionnent sans modèle avec les applications liées. Pour les autres questions, choisissez une IA privée dans Outils ou le pack local sous Windows.");
            }
        }
        for (index, turn) in chat.turns.iter().enumerate() {
            ui.label(RichText::new(&turn.question).strong().size(16.));
            egui::Frame::new()
                .inner_margin(12.)
                .corner_radius(10)
                .stroke(egui::Stroke::new(1.0_f32, colors.line))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.colored_label(colors.accent, RichText::new("Relais").strong());
                    ui.label(RichText::new(&turn.answer).size(14.));
                });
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
            ui.separator();
        }
        if let Some(task) = &self.core.task
            && task.thread == self.core.desktop.current
        {
            ui.strong("Vous");
            ui.label(&task.question.question);
        }
        if let Some(text) = suggestion {
            self.core.chats[self.core.desktop.current].input = text.into()
        }
    }
}
impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.render(ctx);
    }
}
impl Window {
    fn render(&mut self, ctx: &egui::Context) {
        let colors = palette(ctx.theme() == egui::Theme::Dark);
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
            Some(Stage::Calls(exec)) => exec.review().is_some(),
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
            self.core.desktop.detached.clear();
            self.core.desktop.projections.clear();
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
            self.core.desktop.detached.clear();
            self.core.desktop.projections.clear();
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
                                .clamp(175., 340.)
                                as u16,
                            ..preferences
                        });
                    }
                });
        }
        self.menus(ctx, active);
        if self.nav.tools {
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
                ui.label("Vérifiez les valeurs transmises, y compris celles provenant des autres applications. Toute action sensible doit encore être confirmée dans le produit.");
                egui::ScrollArea::vertical().max_height(240.).show(ui,|ui|{
                    for (key,value) in &item.call.args{
                        ui.strong(key);
                        ui.monospace(value.to_string());
                    }
                });
                ui.horizontal_wrapped(|ui|{
                    cancel=ui.button("Arrêter le plan").clicked();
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

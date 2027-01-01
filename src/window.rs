use crate::{
    controller::{Assistant, Stage},
    link::products,
    session::*,
};
use eframe::egui::{self, Color32, RichText};
use std::time::Duration;
const INK: Color32 = Color32::from_rgb(25, 49, 61);
const TEAL: Color32 = Color32::from_rgb(3, 105, 98);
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
    transfer: Option<(Source, String)>,
    use_tools: bool,
    filter: String,
    form: Option<(String, Command, std::collections::BTreeMap<String, String>)>,
}

pub fn run(parent: bool) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080., 710.])
            .with_min_inner_size([700., 480.]),
        ..Default::default()
    };
    eframe::run_native(
        "Relais Assistant",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            cc.egui_ctx.style_mut(|s| {
                s.spacing.item_spacing = egui::vec2(9., 9.);
                s.spacing.button_padding = egui::vec2(12., 7.);
                s.visuals.override_text_color = Some(INK);
                s.visuals.selection.bg_fill = TEAL;
                s.visuals.panel_fill = Color32::from_rgb(250, 251, 249);
                for font in s.text_styles.values_mut() {
                    font.size *= 1.13
                }
            });
            let config = products();
            let notice = config.as_ref().err().copied().unwrap_or_default().into();
            let mut core = Assistant::new(config.unwrap_or_default());
            core.notice = notice;
            core.origin = crate::journal::Origin::Gui;
            if parent {
                core.parent()
            }
            Ok(Box::new(Window {
                core,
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
        self.core.call(app, cmd.name, args)
    }
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.heading(RichText::new("Relais").size(28.).color(TEAL).strong());
        ui.label("ASSISTANT LOCAL");
        ui.add_space(12.);
        ui.strong("Applications liées");
        let mut forget = None;
        for (i, l) in self.core.links.iter().enumerate() {
            let app = &l.source.app;
            let mut selected = self.core.selected.contains(app);
            if ui.checkbox(&mut selected, app).changed() {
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
                    ui.small(format!(
                        "{} commandes · session valide encore {} min",
                        l.catalog.commands(now()).count(),
                        l.catalog.expires.saturating_sub(now()).div_ceil(60)
                    ));
                } else {
                    ui.small("Réception du catalogue…");
                }
            }
            if l.busy() {
                ui.small("Réponse en attente");
            }
        }
        if let Some(i) = forget {
            self.core.revoke(i)
        }
        if self.core.links.is_empty() && self.core.apps.is_empty() {
            ui.label("Ouvrez Relais depuis une application ou configurez un connecteur local.");
        }
        let mut launch = None;
        for product in &self.core.apps {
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
                .button(format!("Lier {}", product.app))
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
            self.core.new_chat()
        }
        ui.small("La sélection s’applique à la prochaine conversation.");
        ui.separator();
        ui.collapsing("Journal de la session", |ui| {
            for entry in self.core.journal.entries.iter().rev() {
                let e = &entry.event;
                ui.small(format!(
                    "Plan {} · {} · {} #{} · {} · {:?} · {:?}",
                    entry.plan, e.ts, e.app, e.id, e.name, e.origin, e.status
                ))
                .on_hover_text(format!("Révision {}", e.revision));
            }
        });
        ui.strong("Conversations");
        for (i, chat) in self.core.chats.iter().enumerate().rev() {
            let label = chat.turns.first().map_or_else(
                || format!("Conversation {}", i + 1),
                |t| t.question.chars().take(28).collect(),
            );
            if ui.selectable_label(i == self.core.current, label).clicked() {
                self.core.current = i
            }
        }
    }
    fn compose(&mut self, ui: &mut egui::Ui) {
        if !self.core.notice.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Fermer").clicked() {
                    self.core.notice.clear()
                }
                ui.colored_label(TEAL, &self.core.notice);
            });
        }
        let busy = self
            .core
            .task
            .as_ref()
            .is_some_and(|t| t.thread == self.core.current);
        let chat = &mut self.core.chats[self.core.current];
        let input = ui.add_enabled(
            !busy,
            egui::TextEdit::multiline(&mut chat.input)
                .desired_width(f32::INFINITY)
                .desired_rows(3)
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
                    Stage::Model(_, Some(_)) => "Préparation du plan…",
                    Stage::Model(_, None) => "Génération locale…",
                    Stage::Calls(_) => "Commandes en cours…",
                });
                cancel = ui.button("Annuler").clicked();
            } else {
                send |= ui
                    .add_enabled(
                        !chat.input.trim().is_empty(),
                        egui::Button::new(RichText::new("Demander").color(Color32::WHITE))
                            .fill(TEAL),
                    )
                    .clicked();
            }
            for s in &chat.sources {
                if self.core.task.is_none()
                    && s.draft
                    && !chat.input.trim().is_empty()
                    && ui.button(format!("Préparer dans {}…", s.app)).clicked()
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
        let chat = &self.core.chats[self.core.current];
        ui.heading(if chat.sources.is_empty() {
            "Conversation locale"
        } else if chat.sources.len() == 1 {
            "Conversation liée"
        } else {
            "Conversation commune"
        });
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
                    s.app,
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
                                        self.form =
                                            Some((s.app.clone(), (*c).clone(), Default::default()));
                                    }
                                }
                            });
                    }
                },
            );
        }
        ui.separator();
        if chat.turns.is_empty()
            && self
                .core
                .task
                .as_ref()
                .is_none_or(|t| t.thread != self.core.current)
        {
            ui.add_space(26.);
            ui.heading("Que souhaitez-vous éclaircir ?");
            ui.label("Dépliez une source pour consulter son extrait et ses commandes. Seuls les produits de cette conversation peuvent être interrogés.");
            ui.label("Les échanges restent en mémoire jusqu’à la fermeture. Chaque transfert de brouillon demande votre accord.");
        }
        for (index, turn) in chat.turns.iter().enumerate() {
            ui.strong("Vous");
            ui.label(&turn.question);
            ui.colored_label(TEAL, "Relais");
            ui.label(&turn.answer);
            if let Some(report) = &turn.report {
                egui::CollapsingHeader::new("Résultats des applications")
                    .id_salt(index)
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.monospace(report);
                    });
            }
            for s in &chat.sources {
                if self.core.task.is_none()
                    && s.draft
                    && ui
                        .button(format!("Proposer cette réponse à {}…", s.app))
                        .clicked()
                {
                    self.transfer = Some((s.clone(), turn.answer.clone()));
                }
            }
            ui.separator();
        }
        if let Some(task) = &self.core.task
            && task.thread == self.core.current
        {
            ui.strong("Vous");
            ui.label(&task.question.question);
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
        let epoch = self.core.epoch;
        self.core.poll();
        if self.core.epoch != epoch {
            self.form = None;
            self.transfer = None;
            self.filter.clear();
        }
        if !self.core.links.is_empty() || !self.core.waiting.is_empty() || self.core.task.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let review = match self.core.task.as_ref().map(|t| &t.stage) {
            Some(Stage::Calls(exec)) => exec.review().is_some(),
            _ => false,
        };
        let active = self.transfer.is_none() && self.form.is_none() && !review;
        egui::SidePanel::left("apps")
            .default_width(255.)
            .min_width(210.)
            .show(ctx, |ui| {
                if !active {
                    ui.disable()
                }
                egui::ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
            });
        egui::TopBottomPanel::bottom("compose").show(ctx, |ui| {
            if !active {
                ui.disable()
            }
            self.compose(ui)
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            if !active {
                ui.disable()
            }
            egui::ScrollArea::vertical()
                .id_salt(self.core.current)
                .stick_to_bottom(true)
                .show(ui, |ui| self.conversation(ui));
        });
        if review
            && let Some(task) = &mut self.core.task
            && let Stage::Calls(exec) = &mut task.stage
            && let Some(item) = exec.review()
        {
            let id = item.call.id;
            let mut approve = false;
            let mut cancel = false;
            egui::Window::new("Vérifier la commande").collapsible(false).default_width(520.).show(ctx,|ui|{
                ui.heading(format!("{} · {}",item.app,item.call.name));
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
                    approve=ui.button(format!("Transmettre à {}",item.app)).clicked();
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
                    ui.heading(format!("{} · {}", app, cmd.name));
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
                ui.heading(format!("{} · {}",target.app,target.reference));
                ui.label("Seuls ce texte et les noms des applications sources seront transmis. Le produit destinataire doit valider ses droits. Aucun envoi final.");
                ui.label(format!("Sources · {}",self.core.chats[self.core.current].sources.iter().map(|s|s.app.as_str()).collect::<Vec<_>>().join(", ")));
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

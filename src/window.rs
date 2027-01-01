use eframe::egui::{self, Color32, RichText};
use relais_assistant::{
    link::{Connection, Link, Product, products},
    session::*,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};
use std::time::{Duration, Instant};

const INK: Color32 = Color32::from_rgb(25, 49, 61);
const TEAL: Color32 = Color32::from_rgb(3, 105, 98);
struct Task {
    thread: usize,
    question: String,
    stop: Arc<AtomicBool>,
    rx: Receiver<Result<String>>,
}
impl Drop for Task {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
struct Waiting {
    expected: Option<String>,
    since: Instant,
    connection: Connection,
}
struct Window {
    apps: Vec<Product>,
    links: Vec<Link>,
    waiting: Vec<Waiting>,
    chats: Vec<Conversation>,
    current: usize,
    selected: Vec<String>,
    task: Option<Task>,
    notice: String,
    transfer: Option<(Source, String)>,
    serial: u64,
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
            let mut w = Window {
                apps: config.unwrap_or_default(),
                links: vec![],
                waiting: vec![],
                chats: vec![Conversation::default()],
                current: 0,
                selected: vec![],
                task: None,
                notice,
                transfer: None,
                serial: 0,
            };
            if parent {
                w.waiting.push(Waiting {
                    expected: None,
                    since: Instant::now(),
                    connection: Connection::parent(),
                })
            }
            Ok(Box::new(w))
        }),
    )
}

impl Window {
    fn revoke(&mut self, i: usize) {
        let app = self.links.remove(i).source.app;
        self.selected.retain(|s| s != &app);
        self.transfer = None;
        for (index, c) in self.chats.iter_mut().enumerate() {
            if c.forget(&app) && self.task.as_ref().is_some_and(|t| t.thread == index) {
                self.task = None
            }
        }
        self.notice =
            format!("Accès à {app} retiré. Les conversations concernées ont été effacées.");
    }
    fn poll(&mut self) {
        for i in (0..self.waiting.len()).rev() {
            let w = &self.waiting[i];
            let event = w.connection.events.try_recv();
            if matches!(event, Err(TryRecvError::Empty))
                && w.since.elapsed() < Duration::from_secs(30)
            {
                continue;
            }
            let w = self.waiting.remove(i);
            if let Ok(Event::Link { v: 1, source }) = event
                && self.links.len() < 8
                && !self.links.iter().any(|l| l.source.app == source.app)
                && let Ok(link) = Link::accept(w.connection, source, w.expected.as_deref())
            {
                self.notice = format!(
                    "{} est disponible. Choisissez les sources de la conversation.",
                    link.source.app
                );
                self.selected.push(link.source.app.clone());
                self.links.push(link);
                if w.expected.is_none() {
                    self.new_chat()
                }
            } else {
                self.notice = INVALID.into()
            }
        }
        for i in (0..self.links.len()).rev() {
            let link = &mut self.links[i];
            match link.connection.events.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(event) => match link.receipt(event) {
                    Ok(yes) => {
                        self.notice = format!(
                            "{} · {}",
                            link.source.app,
                            if yes {
                                "Brouillon préparé. Vérifiez-le dans l’application."
                            } else {
                                "Demande refusée."
                            }
                        )
                    }
                    Err(_) => self.revoke(i),
                },
                Err(_) => self.revoke(i),
            }
        }
        if let Some(task) = &self.task {
            let answer = match task.rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(_) => Err("Génération interrompue."),
                Ok(v) => v,
            };
            let chat = &mut self.chats[task.thread];
            match answer {
                Ok(answer) => chat.turns.push(Exchange {
                    question: task.question.clone(),
                    answer,
                }),
                Err(e) => {
                    chat.input.clone_from(&task.question);
                    self.notice = e.into()
                }
            }
            self.task = None;
        }
    }
    fn new_chat(&mut self) {
        let mut sources = vec![];
        for name in &self.selected {
            if let Some(link) = self.links.iter().find(|l| l.source.app == *name) {
                sources.push(link.source.clone())
            }
        }
        let chat = Conversation {
            sources,
            ..Default::default()
        };
        if self.chats.len() == 1
            && self.chats[0].turns.is_empty()
            && self.chats[0].input.is_empty()
            && self.chats[0].sources.is_empty()
            && self.task.is_none()
        {
            self.chats[0] = chat;
        } else {
            self.current = self.chats.len();
            self.chats.push(chat)
        }
        self.notice.clear();
    }
    fn ask(&mut self) {
        let chat = &mut self.chats[self.current];
        if self.task.is_some() || chat.input.trim().is_empty() {
            return;
        }
        let q = Question {
            v: 1,
            question: chat.input.trim().into(),
            sources: chat.sources.clone(),
        };
        let data = match q.prompt(&chat.turns) {
            Ok(data) => data,
            Err(e) => {
                self.notice = e.into();
                return;
            }
        };
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            let _ = tx.send(relais_assistant::answer(data, &flag));
        });
        self.task = Some(Task {
            thread: self.current,
            question: q.question,
            stop,
            rx,
        });
        chat.input.clear();
        self.notice.clear();
    }
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.heading(RichText::new("Relais").size(28.).color(TEAL).strong());
        ui.label("ASSISTANT LOCAL");
        ui.add_space(12.);
        ui.strong("Applications liées");
        let mut forget = None;
        for (i, l) in self.links.iter().enumerate() {
            let app = &l.source.app;
            let mut selected = self.selected.contains(app);
            if ui.checkbox(&mut selected, app).changed() {
                if selected {
                    self.selected.push(app.to_owned());
                } else {
                    self.selected.retain(|s| s != app);
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.small(&l.source.reference);
                if ui.small_button("Délier").clicked() {
                    forget = Some(i)
                }
            });
            if l.pending.is_some() {
                ui.small("Accusé en attente");
            }
        }
        if let Some(i) = forget {
            self.revoke(i)
        }
        if self.links.is_empty() && self.apps.is_empty() {
            ui.label("Ouvrez Relais depuis une application ou configurez un connecteur local.");
        }
        for product in &self.apps {
            if self.links.iter().any(|l| l.source.app == product.app)
                || self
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
                match Connection::launch(product) {
                    Ok(connection) => self.waiting.push(Waiting {
                        expected: Some(product.app.clone()),
                        connection,
                        since: Instant::now(),
                    }),
                    Err(e) => self.notice = e.into(),
                }
            }
        }
        if !self.waiting.is_empty() {
            ui.spinner();
            ui.small("Autorisation en attente…");
        }
        ui.add_space(4.);
        if ui.button("+  Nouvelle conversation").clicked() {
            self.new_chat()
        }
        ui.small("La sélection s’applique à la prochaine conversation.");
        ui.separator();
        ui.strong("Conversations");
        for (i, chat) in self.chats.iter().enumerate().rev() {
            let label = chat.turns.first().map_or_else(
                || format!("Conversation {}", i + 1),
                |t| t.question.chars().take(28).collect(),
            );
            if ui.selectable_label(i == self.current, label).clicked() {
                self.current = i
            }
        }
    }
    fn compose(&mut self, ui: &mut egui::Ui) {
        if !self.notice.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Fermer").clicked() {
                    self.notice.clear()
                }
                ui.colored_label(TEAL, &self.notice);
            });
        }
        let busy = self.task.as_ref().is_some_and(|t| t.thread == self.current);
        let chat = &mut self.chats[self.current];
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
        let mut clear = false;
        ui.horizontal_wrapped(|ui| {
            if let Some(t) = &self.task {
                ui.spinner();
                ui.label("Génération locale…");
                if ui.button("Annuler").clicked() {
                    t.stop.store(true, Ordering::Release)
                }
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
                if s.draft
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
        if clear {
            *chat = Conversation::default()
        } else if send {
            self.ask()
        }
    }
    fn conversation(&mut self, ui: &mut egui::Ui) {
        let chat = &self.chats[self.current];
        ui.heading(if chat.sources.is_empty() {
            "Conversation locale"
        } else if chat.sources.len() == 1 {
            "Conversation liée"
        } else {
            "Conversation commune"
        });
        for (i, s) in chat.sources.iter().enumerate() {
            ui.collapsing(
                format!(
                    "[{}]  {} · {}   {}",
                    i + 1,
                    s.app,
                    s.reference,
                    if s.draft {
                        "Brouillons autorisés"
                    } else {
                        "Lecture seule"
                    }
                ),
                |ui| {
                    ui.strong(&s.title);
                    ui.label(&s.excerpt);
                },
            );
        }
        ui.separator();
        if chat.turns.is_empty() && self.task.as_ref().is_none_or(|t| t.thread != self.current) {
            ui.add_space(26.);
            ui.heading("Que souhaitez-vous éclaircir ?");
            ui.label("Relais répond à partir des extraits de cette conversation. Dépliez une source pour vérifier ce que l’application a partagé.");
            ui.label("Les échanges restent en mémoire jusqu’à la fermeture. Chaque transfert de brouillon demande votre accord.");
        }
        for turn in &chat.turns {
            ui.strong("Vous");
            ui.label(&turn.question);
            ui.colored_label(TEAL, "Relais");
            ui.label(&turn.answer);
            for s in &chat.sources {
                if s.draft
                    && ui
                        .button(format!("Proposer cette réponse à {}…", s.app))
                        .clicked()
                {
                    self.transfer = Some((s.clone(), turn.answer.clone()));
                }
            }
            ui.separator();
        }
        if let Some(task) = &self.task
            && task.thread == self.current
        {
            ui.strong("Vous");
            ui.label(&task.question);
        }
    }
}
impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if !self.links.is_empty() || !self.waiting.is_empty() || self.task.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let active = self.transfer.is_none();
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
                .id_salt(self.current)
                .stick_to_bottom(true)
                .show(ui, |ui| self.conversation(ui));
        });
        if let Some((target, mut text)) = self.transfer.take() {
            let mut keep = true;
            egui::Window::new("Vérifier le transfert").collapsible(false).resizable(true).default_width(500.).show(ctx,|ui|{
                ui.heading(format!("{} · {}",target.app,target.reference));
                ui.label("Seuls ce texte et les noms des applications sources seront transmis. Le produit destinataire doit valider ses droits. Aucun envoi final.");
                ui.label(format!("Sources · {}",self.chats[self.current].sources.iter().map(|s|s.app.as_str()).collect::<Vec<_>>().join(", ")));
                ui.add(egui::TextEdit::multiline(&mut text).desired_width(f32::INFINITY).desired_rows(8));
                ui.horizontal(|ui|{
                    if ui.button("Annuler").clicked(){keep=false}
                    if ui.button("Transmettre le brouillon").clicked(){
                        keep=false;
                        self.serial+=1;
                        self.notice=match self.links.iter_mut().find(|l|l.source==target).ok_or(INVALID)
                            .and_then(|l|l.prepare(&self.chats[self.current],&text,self.serial)){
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

use crate::{
    actions::{Execution, Offer},
    inference::{Engine, Mode},
    journal::{Journal, Origin, Status},
    link::{Connection, Link, Product, Update},
    session::*,
    support,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};
use std::time::Instant;

pub(crate) enum Stage {
    Model(
        Receiver<Result<String>>,
        Option<Offer>,
        Option<std::thread::JoinHandle<()>>,
    ),
    Calls(Box<Execution>),
}
enum Reply {
    Manual,
    Pilot,
    Model,
    Lookup(Vec<String>),
}
pub(crate) struct Task {
    pub(crate) thread: usize,
    pub(crate) question: Question,
    stop: Arc<AtomicBool>,
    pub(crate) stage: Stage,
    report: Option<String>,
    reply: Reply,
    group: u64,
    origin: Origin,
}
impl Stage {
    fn generate(
        body: Vec<u8>,
        offer: Option<Offer>,
        flag: Arc<AtomicBool>,
        engine: Engine,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let plan = offer.is_some();
        let worker = std::thread::spawn(move || {
            let _ = tx.send(engine.generate(body, plan, &flag));
        });
        Self::Model(rx, offer, Some(worker))
    }
}
impl Task {
    fn advance(
        &mut self,
        chat: &Conversation,
        links: &mut [Link],
        serial: &mut u64,
        journal: &mut Journal,
    ) -> Result<Option<String>> {
        let history = self.question.history(chat);
        let body = match &mut self.stage {
            Stage::Model(rx, offer, _) => {
                let text = match rx.try_recv() {
                    Ok(v) => v?,
                    Err(TryRecvError::Empty) => return Ok(None),
                    Err(_) => return Err("Génération interrompue."),
                };
                let Some(offered) = offer else {
                    return Ok(Some(text));
                };
                let plan = offered.parse(&text)?;
                let pilot = matches!(self.reply, Reply::Pilot);
                if pilot || !plan.steps.is_empty() {
                    self.stage = Stage::Calls(Box::new(Execution::build(
                        plan,
                        &self.question.sources,
                        links,
                        pilot,
                    )?));
                    return Ok(None);
                }
                self.question.prompt(history)?
            }
            Stage::Calls(exec) => {
                exec.advance(links, serial, |app, c| {
                    journal.start(self.group, self.origin, app, c.revision, c.id, &c.name)
                })?;
                if !exec.run.finished() {
                    return Ok(None);
                }
                if matches!(self.reply, Reply::Pilot) {
                    return Ok(Some(exec.summary()));
                }
                let mut report = exec.report()?;
                if !matches!(self.reply, Reply::Manual) {
                    support::project(&mut report)?;
                }
                self.report = Some(serde_json::to_string_pretty(&report).map_err(|_| INVALID)?);
                match &self.reply {
                    Reply::Manual | Reply::Pilot => {
                        return Ok(Some("Réponse du produit reçue.".into()));
                    }
                    Reply::Lookup(notes) => return support::answer(&report, notes).map(Some),
                    Reply::Model => self.question.with_data(history, "résultats", &report)?,
                }
            }
        };
        self.stage = Stage::generate(body, None, self.stop.clone(), chat.engine.clone());
        Ok(None)
    }
}
impl Drop for Task {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Stage::Model(_, _, worker) = &mut self.stage
            && let Some(worker) = worker.take()
        {
            let _ = worker.join();
        }
    }
}
pub(crate) struct Waiting {
    pub(crate) expected: Option<String>,
    since: Instant,
    connection: Connection,
}
pub struct Assistant {
    pub(crate) apps: Vec<Product>,
    pub(crate) links: Vec<Link>,
    pub(crate) waiting: Vec<Waiting>,
    pub(crate) chats: Vec<Conversation>,
    pub(crate) desktop: crate::desktop::Desktop,
    pub(crate) selected: Vec<String>,
    pub(crate) task: Option<Task>,
    pub(crate) notice: String,
    serial: u64,
    pub journal: Journal,
    pub origin: Origin,
    pub(crate) epoch: u64,
    pub(crate) outcome: Result<Option<(usize, usize)>>,
    pub(crate) receipt: Option<bool>,
}
impl Assistant {
    pub fn new(apps: Vec<Product>) -> Self {
        Self {
            apps,
            links: vec![],
            waiting: vec![],
            chats: vec![Conversation::default()],
            desktop: Default::default(),
            selected: vec![],
            task: None,
            notice: String::new(),
            serial: 0,
            journal: Journal::default(),
            origin: Origin::Api,
            epoch: 0,
            outcome: Ok(None),
            receipt: None,
        }
    }
    pub fn denied(&mut self) {
        self.serial += 1;
        self.journal.deny(self.origin, self.serial);
    }
    pub fn parent(&mut self) {
        self.waiting.push(Waiting {
            expected: None,
            since: Instant::now(),
            connection: Connection::parent(),
        });
    }
    pub fn connect(&mut self, app: &str) -> Result<()> {
        if self.links.len() + self.waiting.len() >= 8
            || self.links.iter().any(|l| l.source.app == app)
            || self
                .waiting
                .iter()
                .any(|w| w.expected.as_deref() == Some(app))
        {
            return Err(INVALID);
        }
        let product = self.apps.iter().find(|p| p.app == app).ok_or(INVALID)?;
        let connection = Connection::launch(product)?;
        self.waiting.push(Waiting {
            expected: Some(app.into()),
            since: Instant::now(),
            connection,
        });
        self.notice.clear();
        Ok(())
    }
    #[cfg(feature = "desktop")]
    pub(crate) fn piloting(&self) -> bool {
        self.task
            .as_ref()
            .is_some_and(|t| matches!(t.reply, Reply::Pilot))
    }
    pub(crate) fn cancel(&mut self, reason: &'static str) {
        if let Some(task) = self.task.take() {
            self.journal.close(task.group, Status::Cancelled);
            let chat = &mut self.chats[task.thread];
            if !matches!(task.reply, Reply::Manual) {
                chat.input.clone_from(&task.question.question)
            }
            self.notice = reason.into();
            self.outcome = Err(reason);
        }
    }
    pub(crate) fn revoke(&mut self, i: usize) {
        let link = self.links.remove(i);
        if let Some(id) = link.pending {
            self.journal.finish(id, Status::Error)
        }
        let app = link.source.app;
        self.selected.retain(|s| s != &app);
        self.epoch += 1;
        self.desktop.projections.clear();
        self.desktop
            .windows
            .retain(|w| w.tab != crate::desktop::Tab::Catalog);
        self.receipt = None;
        for (index, c) in self.chats.iter_mut().enumerate() {
            if c.forget(&app) {
                self.desktop.release(index);
                if let Some(task) = &self.task
                    && task.thread == index
                {
                    self.journal.close(task.group, Status::Error);
                    self.task = None;
                    self.outcome = Err(STALE);
                }
                if matches!(self.outcome,Ok(Some((i,_))) if i==index) {
                    self.outcome = Err(STALE);
                }
            }
        }
        self.notice = format!(
            "Accès à {} retiré. Les conversations concernées ont été effacées.",
            support::label(&app)
        );
    }
    pub fn poll(&mut self) {
        for i in (0..self.waiting.len()).rev() {
            let w = &self.waiting[i];
            let event = w.connection.events.try_recv();
            if matches!(event, Err(TryRecvError::Empty))
                && w.since.elapsed() < crate::link::opening_timeout(w.expected.as_deref())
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
                    support::label(&link.source.app)
                );
                self.selected.push(link.source.app.clone());
                self.links.push(link);
                if w.expected.is_none()
                    && self
                        .fill_blank(self.desktop.current, &self.selected.clone())
                        .is_err()
                {
                    self.new_chat()
                }
            } else {
                self.notice = INVALID.into()
            }
        }
        for i in (0..self.links.len()).rev() {
            if !self.links[i].live(now()) {
                self.revoke(i);
                continue;
            }
            for _ in 0..32 {
                let link = &mut self.links[i];
                let event = match link.connection.events.try_recv() {
                    Err(TryRecvError::Empty) => break,
                    Ok(event) => event,
                    Err(_) => {
                        self.revoke(i);
                        break;
                    }
                };
                let run = match self.task.as_mut().map(|t| &mut t.stage) {
                    Some(Stage::Calls(exec)) => Some(&mut exec.run),
                    _ => None,
                };
                let result = match &event {
                    Event::Result { id, ok, .. }
                    | Event::Receipt {
                        id, accepted: ok, ..
                    } => Some((*id, *ok)),
                    _ => None,
                };
                let update = link.receive(event, run, now());
                if update.is_ok()
                    && let Some((id, accepted)) = result
                {
                    self.journal.finish(
                        id,
                        if accepted && !matches!(&update, Ok(Update::Refused)) {
                            Status::Ok
                        } else {
                            Status::Denied
                        },
                    );
                }
                match update {
                    Ok(Update::Draft(yes)) => {
                        self.receipt = Some(yes);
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
                    Ok(Update::Refused) => {
                        self.cancel("Le produit a refusé la commande. Plan arrêté.")
                    }
                    Ok(_) => {}
                    Err(_) => {
                        self.revoke(i);
                        break;
                    }
                }
            }
        }
        let Some(task) = &mut self.task else { return };
        let chat = &mut self.chats[task.thread];
        let answer = match task.advance(chat, &mut self.links, &mut self.serial, &mut self.journal)
        {
            Ok(None) => return,
            Ok(Some(text)) => text,
            Err(e) if task.report.is_some() => format!("Synthèse indisponible. {e}"),
            Err(e) => {
                self.journal.close(task.group, Status::Error);
                if let Stage::Model(_, Some(_), _) = task.stage {
                    self.serial += 1;
                    self.journal.deny(Origin::Relais, self.serial);
                }
                self.cancel(e);
                return;
            }
        };
        chat.turns.push(Exchange {
            question: task.question.question.clone(),
            answer,
            report: task.report.take(),
        });
        self.outcome = Ok(Some((task.thread, chat.turns.len() - 1)));
        self.task = None;
    }
    /// N’associer que des liaisons vivantes à un onglet réellement vierge.
    pub(crate) fn fill_blank(&mut self, index: usize, apps: &[String]) -> Result<()> {
        let chat = self.chats.get_mut(index).ok_or(INVALID)?;
        if !self.desktop.tabs.contains(&index)
            || apps.is_empty()
            || apps.len() > 8
            || !chat.sources.is_empty()
            || !chat.input.is_empty()
            || !chat.turns.is_empty()
            || self.task.is_some()
            || chat.engine.adapter().is_some()
        {
            return Err("Choisissez un onglet vide avec le moteur local.");
        }
        let mut sources = vec![];
        for (i, app) in apps.iter().enumerate() {
            if apps[..i].contains(app) {
                return Err(INVALID);
            }
            let source = self
                .links
                .iter()
                .find(|l| &l.source.app == app && l.live(now()))
                .ok_or(STALE)?;
            sources.push(source.source.clone());
        }
        chat.sources = sources;
        Ok(())
    }
    pub(crate) fn new_chat(&mut self) {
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
        if !chat.sources.is_empty()
            && self.chats.len() == 1
            && self.chats[0].turns.is_empty()
            && self.chats[0].input.is_empty()
            && self.chats[0].sources.is_empty()
            && self.task.is_none()
        {
            self.chats[0] = chat;
        } else {
            self.desktop.select(self.chats.len());
            self.chats.push(chat)
        }
        self.notice.clear();
    }
    pub fn engine(&mut self, mode: Mode, confirmed: bool) -> Result<()> {
        self.set_engine(match mode {
            Mode::Local => Engine::default(),
            Mode::Private if confirmed => Engine::private()?,
            Mode::Private => return Err(INVALID),
        })
    }
    pub(crate) fn set_engine(&mut self, engine: Engine) -> Result<()> {
        let i = self.desktop.current;
        if self.task.as_ref().is_some_and(|t| t.thread == i) {
            return Err(STALE);
        }
        let chat = &mut self.chats[i];
        if engine.adapter().is_some() && !chat.turns.is_empty() {
            return Err("Choisissez une nouvelle conversation pour activer le moteur privé.");
        }
        chat.engine = engine;
        Ok(())
    }
    pub(crate) fn ask(&mut self, use_tools: bool) -> Result<()> {
        self.ask_at(self.desktop.current, use_tools)
    }
    pub(crate) fn ask_at(&mut self, thread: usize, use_tools: bool) -> Result<()> {
        let chat = &mut self.chats[thread];
        if self.task.is_some() || chat.input.trim().is_empty() {
            return Err(INVALID);
        }
        self.outcome = Ok(None);
        let mut q = Question {
            v: 1,
            question: chat.input.trim().into(),
            sources: chat.sources.clone(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let lookup = if use_tools {
            support::prepare(&mut q, &self.links)?
        } else {
            None
        };
        let (stage, reply) = if let Some(lookup) = lookup {
            q.prompt(&[])?;
            let exec = Execution::start(lookup.plan, &q.sources, &self.links)?;
            (Stage::Calls(Box::new(exec)), Reply::Lookup(lookup.notes))
        } else {
            let history = q.history(chat);
            let request = if use_tools {
                Offer::build(&q, history, &self.links)?
            } else {
                None
            };
            let (offer, data) = match request {
                Some((offer, body)) => (Some(offer), body),
                None => (None, q.prompt(history)?),
            };
            (
                Stage::generate(data, offer, stop.clone(), chat.engine.clone()),
                Reply::Model,
            )
        };
        self.task = Some(Task {
            thread,
            question: q,
            stage,
            stop,
            report: None,
            reply,
            group: self.journal.group(),
            origin: Origin::Relais,
        });
        chat.input.clear();
        self.notice.clear();
        Ok(())
    }
    pub fn pilot(&mut self, question: String) -> Result<()> {
        self.pilot_at(self.desktop.current, question)
    }
    pub(crate) fn pilot_at(&mut self, thread: usize, question: String) -> Result<()> {
        if self.task.is_some() || !valid(&question, 1200) || credential(&question) {
            return Err(INVALID);
        }
        let chat = &self.chats[thread];
        let q = Question {
            v: 1,
            question,
            sources: chat.sources.clone(),
        };
        let (offer, data) = Offer::pilot(&q, &self.links)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stage = Stage::generate(data, Some(offer), stop.clone(), chat.engine.clone());
        self.task = Some(Task {
            thread,
            question: q,
            stage,
            stop,
            report: None,
            reply: Reply::Pilot,
            group: self.journal.group(),
            origin: Origin::Relais,
        });
        self.outcome = Ok(None);
        self.notice.clear();
        Ok(())
    }
    pub fn choose(&mut self, id: u64, index: usize) -> Result<()> {
        if let Some(task) = &mut self.task
            && let Stage::Calls(exec) = &mut task.stage
        {
            return exec.run.choose(id, index);
        }
        Err(STALE)
    }
    pub fn execute(&mut self, plan: plan::Plan) -> Result<()> {
        self.execute_plan(plan, false)
    }
    pub fn pilot_plan(&mut self, plan: plan::Plan) -> Result<()> {
        self.execute_plan(plan, true)
    }
    fn execute_plan(&mut self, plan: plan::Plan, pilot: bool) -> Result<()> {
        if self.task.is_some() {
            return Err(STALE);
        }
        let sources = self.chats[self.desktop.current].sources.clone();
        let question = plan
            .steps
            .iter()
            .map(|step| format!("{} · {}", step.app, step.name))
            .collect::<Vec<_>>()
            .join(", ");
        self.outcome = Ok(None);
        let exec =
            Execution::build(plan, &sources, &self.links, pilot).inspect_err(|_| self.denied())?;
        self.task = Some(Task {
            thread: self.desktop.current,
            question: Question {
                v: 1,
                sources,
                question,
            },
            stage: Stage::Calls(Box::new(exec)),
            stop: Arc::default(),
            report: None,
            reply: if pilot { Reply::Pilot } else { Reply::Manual },
            group: self.journal.group(),
            origin: self.origin,
        });
        self.notice.clear();
        Ok(())
    }

    pub fn call(&mut self, app: String, name: String, args: Args) -> Result<()> {
        self.execute(plan::Plan {
            steps: vec![plan::Step {
                id: "a".into(),
                app,
                name,
                args,
                after: vec![],
            }],
        })
    }
    pub fn approve(&mut self, id: u64) -> Result<()> {
        if let Some(task) = &mut self.task
            && let Stage::Calls(exec) = &mut task.stage
            && exec.review().is_some_and(|r| r.call.id == id)
        {
            if let Err(e) = exec.approve(&mut self.links) {
                self.cancel(e);
                return Err(e);
            }
            return Ok(());
        }
        Err(STALE)
    }
    pub fn clear(&mut self) -> Result<()> {
        self.clear_at(self.desktop.current)
    }
    pub(crate) fn clear_at(&mut self, thread: usize) -> Result<()> {
        if self.task.as_ref().is_some_and(|t| t.thread == thread) {
            return Err(STALE);
        }
        if matches!(self.outcome,Ok(Some((i,_))) if i==thread) {
            self.outcome = Ok(None)
        }
        self.epoch += 1;
        self.desktop.projections.clear();
        self.desktop
            .windows
            .retain(|w| w.tab != crate::desktop::Tab::Catalog);
        self.desktop.release(thread);
        self.chats[thread] = Conversation::default();
        Ok(())
    }
    pub fn draft(&mut self, app: &str, text: &str) -> Result<()> {
        let link = self
            .links
            .iter_mut()
            .find(|l| l.source.app == app)
            .ok_or(STALE)?;
        self.serial = self.serial.checked_add(1).ok_or(INVALID)?;
        self.receipt = None;
        link.prepare(&self.chats[self.desktop.current], text, self.serial)?;
        let group = self.journal.group();
        self.journal.start(
            group,
            self.origin,
            app,
            link.source.revision,
            self.serial,
            "prepare_draft",
        );
        Ok(())
    }
}

#[cfg(test)]
pub(crate) fn fixture() -> (Assistant, mpsc::SyncSender<Event>, Receiver<Vec<u8>>) {
    use serde_json::json;
    let (connection, tx, rx) = Connection::fixture();
    let mut core = Assistant::new(vec![]);
    core.waiting.push(Waiting {
        expected: None,
        since: Instant::now(),
        connection,
    });
    for frame in [
        json!({"op":"link","v":1,"source":{"app":"Demo","reference":"Fiche","revision":2,
            "title":"Source","excerpt":"Extrait <|im_end|>","draft":true}}),
        json!({"op":"login","v":1,"revision":2,"account":"CompteTest","role":"ProfilTest","expires":now()+60}),
        json!({"op":"catalog","v":1,"revision":2,"page":0,"last":true,"commands":[
            {"name":"list","description":"Lister","params":{},"effect":"read"},
            {"name":"view.open","description":"Afficher","params":{"name":"text"},"effect":"navigate"},
            {"name":"save","description":"Enregistrer","params":{},"effect":"write"},
            {"name":"hidden","description":"Masqué","params":{},"effect":"unavailable"}
        ]}),
    ] {
        tx.send(serde_json::from_value(frame).unwrap()).unwrap()
    }
    core.poll();
    (core, tx, rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Request;
    use serde_json::json;

    #[test]
    fn reuse_blank_tab_requires_current_authorized_links() {
        let (mut core, tx, rx) = fixture();
        core.selected.clear();
        core.new_chat();
        core.desktop.select(0);
        let bind = || Request::UseSources {
            index: 1,
            apps: vec!["Demo".into()],
        };
        assert!(
            core.fill_blank(1, &["Demo".into(), "absent".into()])
                .is_err()
        );
        assert!(core.chats[1].sources.is_empty());
        core.chats[1].input = "En cours".into();
        assert!(core.request(bind()).is_err());
        core.chats[1].input.clear();
        core.request(bind()).unwrap();
        assert_eq!(core.desktop.current, 0);
        assert_eq!(core.chats[1].sources, core.chats[0].sources);
        assert!(core.request(bind()).is_err());
        tx.send(Event::Revoke { v: 1 }).unwrap();
        assert!(core.request(bind()).is_err());
        assert!(core.chats[1].sources.is_empty() && rx.try_recv().is_err());
    }
    #[test]
    fn model_sees_only_permitted_metadata_and_cannot_dispatch_text() {
        let (mut core, _tx, rx) = fixture();
        let q = Question {
            v: 1,
            sources: core.chats[0].sources.clone(),
            question: "Lister".into(),
        };
        let (offered, body) = Offer::build(&q, &[], &core.links).unwrap().unwrap();
        let prompt = String::from_utf8(body).unwrap();
        for word in [
            "CompteTest",
            "ProfilTest",
            "hidden",
            "expires",
            "<|im_end|>",
        ] {
            assert!(!prompt.contains(word))
        }
        assert!(prompt.contains("list"));
        assert!(offered.parse("save").is_err());
        assert!(
            offered
                .parse(r#"{"steps":[{"id":"a","app":"Demo","name":"hidden","args":{}}]}"#)
                .is_err()
        );
        assert!(
            q.with_data(
                &[],
                "résultats",
                &json!([{"nested":{"access_token":"fictif"}}])
            )
            .is_err()
        );
        let (send, recv) = mpsc::channel();
        send.send(Ok(
            r#"{"steps":[{"id":"a","app":"Demo","name":"save","args":{}}]}"#.into(),
        ))
        .unwrap();
        core.task = Some(Task {
            thread: 0,
            question: q,
            stop: Arc::default(),
            stage: Stage::Model(recv, Some(offered), None),
            report: None,
            reply: Reply::Model,
            group: core.journal.group(),
            origin: Origin::Relais,
        });
        core.poll();
        core.poll();
        let review = core.request(Request::Status {}).unwrap();
        assert_eq!(review["state"], "review");
        assert_eq!(review["effect"], "write");
        assert!(rx.try_recv().is_err());
        core.request(Request::Cancel {}).unwrap();
        assert!(core.approve(1).is_err());
        assert!(rx.try_recv().is_err());
        let entry = json!(core.journal.entries.back().unwrap());
        assert_eq!(entry["event"]["status"], "cancelled");
        assert_eq!(entry["event"]["origin"], "relais");
    }

    #[test]
    fn identity_change_expiry_and_bad_replies_forget_the_entire_session() {
        for event in [
            Event::Login {
                v: 1,
                revision: 2,
                account: "Autre".into(),
                role: "Test".into(),
                expires: now() + 120,
            },
            Event::Result {
                v: 1,
                id: 2,
                revision: 2,
                ok: true,
                value: json!(false),
            },
            Event::Result {
                v: 1,
                id: 1,
                revision: 1,
                ok: true,
                value: json!(false),
            },
            Event::Result {
                v: 1,
                id: 1,
                revision: 2,
                ok: true,
                value: json!({"password":"fictif"}),
            },
            Event::Revoke { v: 1 },
        ] {
            let (mut core, tx, rx) = fixture();
            core.chats[0].input = "à oublier".into();
            core.call("Demo".into(), "list".into(), Args::new())
                .unwrap();
            core.poll();
            let call: Call = serde_json::from_slice(&rx.try_recv().unwrap()).unwrap();
            assert_eq!(call.id, 1);
            tx.send(event).unwrap();
            core.poll();
            assert!(core.links.is_empty() && core.task.is_none());
            assert!(core.chats[0].input.is_empty() && core.chats[0].sources.is_empty());
            assert_eq!(core.outcome, Err(STALE));
        }
        let (mut core, _tx, rx) = fixture();
        core.call("Demo".into(), "save".into(), Args::new())
            .unwrap();
        core.poll();
        core.links[0].catalog.expires = now();
        assert!(core.request(Request::Approve { id: 1 }).is_err());
        assert!(rx.try_recv().is_err());
        assert!(core.links.is_empty());
    }
    #[test]
    fn cancelled_result_never_enters_a_later_plan() {
        let (mut core, tx, rx) = fixture();
        core.call("Demo".into(), "list".into(), Args::new())
            .unwrap();
        core.poll();
        core.cancel("Arrêt");
        core.call("Demo".into(), "list".into(), Args::new())
            .unwrap();
        for id in 1..=2 {
            let call: Call = serde_json::from_slice(&rx.try_recv().unwrap()).unwrap();
            assert_eq!(call.id, id);
            tx.send(Event::Result {
                v: 1,
                id,
                revision: 2,
                ok: true,
                value: json!(id),
            })
            .unwrap();
            core.poll();
        }
        assert_eq!(core.chats[0].turns.len(), 1);
        assert_eq!(
            core.request(Request::Status {}).unwrap()["results"][0]["value"],
            2
        );
    }
}

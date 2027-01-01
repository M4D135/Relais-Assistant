//! Commandes locales typées. Le même contrôleur pilote le terminal et la fenêtre.
use crate::{
    controller::{Assistant, Stage},
    link::Link,
    session::*,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Help {},
    Desktop {},
    View {
        change: crate::desktop::Change,
    },
    Products {},
    Engine {
        mode: crate::inference::Mode,
        confirmed: bool,
    },
    Link {
        app: String,
        #[serde(default)]
        catalog: bool,
    },
    Unlink {
        app: String,
    },
    Links {},
    Source {
        app: String,
    },
    Catalog {
        app: String,
        #[serde(default)]
        offset: usize,
    },
    New {
        apps: Vec<String>,
    },
    UseSources {
        index: usize,
        apps: Vec<String>,
    },
    Chats {
        #[serde(default)]
        offset: usize,
    },
    Select {
        index: usize,
    },
    Turn {
        index: usize,
        #[serde(default)]
        part: usize,
    },
    Clear {},
    Ask {
        question: String,
        tools: bool,
    },
    Pilot {
        question: String,
    },
    PilotPlan {
        steps: Vec<plan::Step>,
    },
    Choose {
        id: u64,
        index: usize,
    },
    Call {
        app: String,
        name: String,
        args: Args,
    },
    Plan {
        steps: Vec<plan::Step>,
    },
    Approve {
        id: u64,
    },
    Draft {
        app: String,
        text: String,
        confirmed: bool,
    },
    Cancel {},
    Status {},
    Wait {},
    Journal {
        #[serde(default)]
        offset: usize,
    },
    Quit {},
}
pub fn help() -> Value {
    json!({
        "desktop":cfg!(feature="desktop"),
        "usage":["relais-assistant help","relais-assistant products","relais-assistant bind-wapt","relais-assistant catalog APP","relais-assistant call APP NOM [--stdin]","relais-assistant plan","relais-assistant run","relais-assistant session","relais-assistant --ask","relais-assistant --link","relais-assistant --relais-ia-v1"],
        "recherche":{"conversation":["wapt","glpi-pilot"],"exemple":{"op":"ask","question":"Résume le parc WAPT et cherche dans GLPI Pilot les tickets sur « impression ».","tools":true},"confirmation":"wait puis vérifier app, compte et paramètres avant approve id ou cancel."},
        "pilotage":"En session, pilot reçoit une question, pilot_plan des étapes typées. Pour choice utiliser choose id index (à partir de zéro), pour review utiliser approve id, ou cancel pour arrêter.",
        "fenêtres":"view float détache un onglet de la session, screen à partir de 1 et slot de 0 à 12. view recall rappelle un onglet ou toutes les fenêtres. La console seule ne commande pas un autre processus.",
        "affichage":"desktop et view avec customize, save ou restore pour le démarrage, save_preset et load_preset avec slot de 1 à 3 pour les présentations locales.",
        "moteur":"Local par défaut. En session, engine accepte local ou private, ce dernier uniquement sur une conversation vierge avec confirmed=true et un adaptateur privé configuré.",
        "entrée":"run et session lisent une requête JSON par ligne sur stdin. run ouvre les produits des commandes catalog, call et plan. Les confirmations nécessitent session.",
        "opérations":[
            "help","products","link app [catalog]","links","source app","catalog app [offset]","unlink app",
            "new apps","use_sources index apps","chats [offset]","select index","turn index [part]","clear","ask question tools",
            "pilot question","pilot_plan steps","choose id index","engine mode confirmed","desktop","view change","journal [offset]","call app name args","plan steps","status","wait","approve id","cancel","draft app text confirmed","quit"
        ],
        "session":[{"op":"link","app":"Exemple","catalog":true},{"op":"new","apps":["Exemple"]},
            {"op":"call","app":"Exemple","name":"inventory.count","args":{}},{"op":"wait"}],
        "codes":{"0":"succès","2":"requête invalide","3":"session absente ou périmée","4":"confirmation en session requise","5":"opération impossible","64":"syntaxe CLI"}
    })
}
impl Assistant {
    fn link(&self, app: &str) -> Result<&Link> {
        self.links
            .iter()
            .find(|l| l.source.app == app && l.live(now()))
            .ok_or(STALE)
    }
    fn open(&mut self, app: &str, catalog: bool) -> Result<()> {
        self.connect(app)?;
        let start = Instant::now();
        loop {
            self.poll();
            if let Ok(link) = self.link(app) {
                if !catalog || link.catalog.ready(now()) {
                    return Ok(());
                }
            } else if !self
                .waiting
                .iter()
                .any(|w| w.expected.as_deref() == Some(app))
            {
                return Err(STALE);
            }
            if start.elapsed() >= crate::link::opening_timeout(Some(app)) {
                self.waiting.retain(|w| w.expected.as_deref() != Some(app));
                if let Some(i) = self.links.iter().position(|l| l.source.app == app) {
                    self.revoke(i)
                }
                return Err(STALE);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn turn(&self, thread: usize, index: usize, part: usize) -> Result<Value> {
        let t = self
            .chats
            .get(thread)
            .and_then(|c| c.turns.get(index))
            .ok_or(INVALID)?;
        let report = t
            .report
            .as_ref()
            .map(|s| serde_json::from_str::<Value>(s))
            .transpose()
            .map_err(|_| INVALID)?;
        let value = json!({"state":"done","thread":thread,"index":index,"question":t.question,"answer":t.answer,"results":report});
        let raw = value.to_string();
        if raw.len() < 16000 {
            return if part == 0 { Ok(value) } else { Err(INVALID) };
        }
        let offset = part.checked_mul(1800).ok_or(INVALID)?;
        let mut chars = raw.chars().skip(offset);
        let chunk: String = chars.by_ref().take(1800).collect();
        if chunk.is_empty() {
            return Err(INVALID);
        }
        Ok(
            json!({"state":"done","thread":thread,"index":index,"part":part,"last":chars.next().is_none(),"chunk":chunk}),
        )
    }
    fn status(&self) -> Result<Value> {
        if let Some(task) = &self.task {
            if let Stage::Calls(exec) = &task.stage
                && let Some(choice) = exec.run.choice()
            {
                return Ok(json!({"state":"choice","thread":task.thread,"choice":choice}));
            }
            if let Stage::Calls(exec) = &task.stage
                && let Some(item) = exec.review()
            {
                let c = &self.link(&item.app)?.catalog;
                return Ok(
                    json!({"state":"review","thread":task.thread,"app":item.app,"account":c.account,"role":c.role,"effect":item.effect,"call":item.call}),
                );
            }
            return Ok(json!({"state":"running","thread":task.thread}));
        }
        match self.outcome? {
            Some((thread, index)) => self.turn(thread, index, 0),
            None => Ok(json!({"state":"idle"})),
        }
    }
    pub fn request(&mut self, request: Request) -> Result<Value> {
        self.poll();
        use Request::*;
        match request {
            Help {} => return Ok(help()),
            Desktop {} => return Ok(json!(self.desktop)),
            Engine { mode, confirmed } => {
                self.engine(mode, confirmed)?;
                return Ok(json!({"mode":mode}));
            }
            View { change } => {
                self.desktop.apply(change, self.chats.len())?;
                return Ok(json!(self.desktop));
            }
            Journal { offset } => {
                return Ok(
                    json!({"total":self.journal.entries.len(),"entries":self.journal.entries.iter().skip(offset).take(32).collect::<Vec<_>>()}),
                );
            }
            Products {} => return Ok(json!(self.apps.iter().map(|p| &p.app).collect::<Vec<_>>())),
            Link { app, catalog } => self.open(&app, catalog)?,
            Links {} => {
                return Ok(json!(self.links.iter().map(|l|json!({
                "app":l.source.app,"revision":l.source.revision,"account":l.catalog.account,
                "role":l.catalog.role,"expires":l.catalog.expires,"ready":l.catalog.ready(now()),
                "commands":l.catalog.commands(now()).count(),"busy":l.busy()
            })).collect::<Vec<_>>()));
            }
            Unlink { app } => self.revoke(
                self.links
                    .iter()
                    .position(|l| l.source.app == app)
                    .ok_or(STALE)?,
            ),
            Source { app } => return Ok(json!(self.link(&app)?.source)),
            Catalog { app, offset } => {
                let c = &self.link(&app)?.catalog;
                let time = now();
                if !c.ready(time) {
                    return Err(STALE);
                }
                let mut commands = vec![];
                let mut size = 0;
                let mut next = None;
                for cmd in c.commands(time).skip(offset) {
                    size += serde_json::to_vec(cmd).map_err(|_| INVALID)?.len() + 1;
                    if size > 15000 {
                        next = Some(offset + commands.len());
                        break;
                    }
                    commands.push(cmd);
                }
                return Ok(json!({"app":app,"commands":commands,"next":next}));
            }
            UseSources { index, apps } => self.fill_blank(index, &apps)?,
            New { apps } => {
                if apps.len() > 8 {
                    return Err(INVALID);
                }
                for (i, app) in apps.iter().enumerate() {
                    if apps[..i].contains(app) {
                        return Err(INVALID);
                    }
                    self.link(app)?;
                }
                self.selected = apps;
                self.new_chat()
            }
            Chats { offset } => {
                return Ok(
                    json!({"current":self.desktop.current,"total":self.chats.len(),"chats":self.chats.iter().enumerate().skip(offset).take(25).map(|(i,c)|
                json!({"index":i,"turns":c.turns.len(),"engine":c.engine.mode(),"apps":c.sources.iter().map(|s|&s.app).collect::<Vec<_>>()})
            ).collect::<Vec<_>>()}),
                );
            }
            Select { index } => {
                if index >= self.chats.len() {
                    return Err(INVALID);
                }
                self.desktop.select(index)
            }
            Turn { index, part } => return self.turn(self.desktop.current, index, part),
            Clear {} => self.clear()?,
            Ask { question, tools } => {
                if self.task.is_some() || !valid(&question, 1200) {
                    return Err(INVALID);
                }
                self.chats[self.desktop.current].input = question;
                self.ask(tools)?;
                return self.status();
            }
            Pilot { question } => {
                self.pilot(question)?;
                return self.status();
            }
            PilotPlan { steps } => {
                self.pilot_plan(plan::Plan { steps })?;
                return self.status();
            }
            Choose { id, index } => {
                self.choose(id, index)?;
                return self.status();
            }
            Call { app, name, args } => {
                self.call(app, name, args)?;
                return self.status();
            }
            Plan { steps } => {
                self.execute(plan::Plan { steps })?;
                return self.status();
            }
            Approve { id } => {
                self.approve(id)?;
                return self.status();
            }
            Cancel {} => {
                if self.task.is_none() {
                    return Err(STALE);
                }
                self.cancel("Demande arrêtée. Vérifiez les appels déjà transmis.");
            }
            Draft {
                app,
                text,
                confirmed,
            } => {
                if !confirmed {
                    return Err(INVALID);
                }
                self.draft(&app, &text)?;
                while self.link(&app)?.pending.is_some() {
                    self.poll();
                    std::thread::sleep(Duration::from_millis(10))
                }
                return Ok(json!({"accepted":self.receipt.take().ok_or(STALE)?}));
            }
            Status {} => return self.status(),
            Wait {} => loop {
                let state = self.status()?;
                if state["state"] != "running" {
                    return Ok(state);
                }
                std::thread::sleep(Duration::from_millis(10));
                self.poll()
            },
            Quit {} => return Ok(json!({"state":"closed"})),
        }
        Ok(json!({"current":self.desktop.current}))
    }
    /// One-shot calls never grant approval. Only explicitly named connectors may be launched.
    pub fn once(&mut self, request: Request) -> Result<Value> {
        use Request::*;
        let mut apps = Vec::new();
        match &request {
            Catalog { app, .. } | Call { app, .. } => apps.push(app.clone()),
            Plan { steps } if steps.len() <= 32 => {
                for step in steps {
                    if !apps.contains(&step.app) {
                        apps.push(step.app.clone())
                    }
                }
            }
            Products {} | Help {} | Ask { .. } => {}
            _ => return Err(INVALID),
        }
        for app in &apps {
            self.open(app, true)?
        }
        self.request(New { apps })?;
        let reply = self.request(request)?;
        if reply["state"] == "running" {
            self.request(Wait {})
        } else {
            Ok(reply)
        }
    }
}

/// Console interactive sans interpréteur. Les données libres passent exclusivement par JSON.
pub fn console(line: &[u8]) -> Result<Request> {
    let s = std::str::from_utf8(line).map_err(|_| INVALID)?.trim();
    if s.starts_with('{') {
        return serde_json::from_str(s).map_err(|_| INVALID);
    }
    use Request::*;
    Ok(match s.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["help"] => Help {},
        ["desktop"] => Desktop {},
        ["products"] => Products {},
        ["links"] => Links {},
        ["link", app] => Link {
            app: app.to_string(),
            catalog: true,
        },
        ["unlink", app] => Unlink {
            app: app.to_string(),
        },
        ["source", app] => Source {
            app: app.to_string(),
        },
        ["catalog", app] => Catalog {
            app: app.to_string(),
            offset: 0,
        },
        ["new", apps @ ..] => New {
            apps: apps.iter().map(|s| s.to_string()).collect(),
        },
        ["select", i] => Select {
            index: i.parse().map_err(|_| INVALID)?,
        },
        ["turn", i] => Turn {
            index: i.parse().map_err(|_| INVALID)?,
            part: 0,
        },
        ["chats"] => Chats { offset: 0 },
        ["clear"] => Clear {},
        ["call", app, name] => Call {
            app: app.to_string(),
            name: name.to_string(),
            args: Args::new(),
        },
        ["choose", id, index] => Choose {
            id: id.parse().map_err(|_| INVALID)?,
            index: index.parse().map_err(|_| INVALID)?,
        },
        ["approve", id] => Approve {
            id: id.parse().map_err(|_| INVALID)?,
        },
        ["wait"] => Wait {},
        ["status"] => Status {},
        ["cancel"] => Cancel {},
        ["journal"] => Journal { offset: 0 },
        ["quit"] => Quit {},
        _ => return Err(INVALID),
    })
}

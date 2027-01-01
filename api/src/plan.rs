//! Des appels typés et des références à leurs résultats. Aucun script ni expression exécutable.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub app: String,
    pub name: String,
    pub args: Args,
    #[serde(default)]
    pub after: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    from: String,
    pointer: String,
    #[serde(default)]
    pick: Option<Pick>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pick {
    value: String,
    label: String,
}

fn pointer(path: &str) -> bool {
    path.len() <= 512
        && (path.is_empty() || path.starts_with('/'))
        && path.split('~').skip(1).all(|s| s.starts_with(['0', '1']))
}

// En pilotage le modèle ne choisit pas silencieusement la première ligne.
fn traverses_array(source: &Value, path: &str) -> bool {
    path.match_indices('/')
        .any(|(i, _)| source.pointer(&path[..i]).is_some_and(Value::is_array))
}

impl Pick {
    fn labels(&self, rows: &[Value], kind: Kind) -> Result<Vec<String>> {
        let mut labels = Vec::new();
        let mut names = BTreeSet::new();
        let mut values = BTreeSet::new();
        for row in rows {
            let label = row
                .pointer(&self.label)
                .and_then(Value::as_str)
                .ok_or(INVALID)?;
            let value = row.pointer(&self.value).ok_or(INVALID)?;
            if traverses_array(row, &self.value)
                || traverses_array(row, &self.label)
                || !valid(label, 120)
                || label.chars().any(char::is_control)
                || !kind.accepts(value)
                || !names.insert(label.trim().to_lowercase())
                || !values.insert(value.to_string())
            {
                return Err("Cibles ambiguës. Précisez votre sélection dans le produit.");
            }
            labels.push(label.to_owned());
        }
        Ok(labels)
    }
}

/// Les libellés restent entre le contrôleur et la personne qui choisit.
#[derive(Debug, Serialize)]
pub struct Choice {
    pub id: u64,
    pub app: String,
    pub name: String,
    pub parameter: String,
    pub labels: Vec<String>,
    #[serde(skip)]
    source: (String, String),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub steps: Vec<Step>,
}

pub struct Run {
    steps: Vec<Step>,
    values: BTreeMap<String, Value>,
    revisions: BTreeMap<String, u64>,
    pending: BTreeMap<String, (u64, String)>,
    stopped: bool,
    pilot: bool,
    choice: Option<Choice>,
    chosen: BTreeMap<(String, String), usize>,
}
impl Plan {
    pub fn start(self, catalogs: &BTreeMap<String, &Catalog>, now: u64) -> Result<Run> {
        self.build(catalogs, now, false)
    }
    /// Navigation en série. Les plans ordinaires conservent leurs appels parallèles.
    pub fn start_pilot(self, catalogs: &BTreeMap<String, &Catalog>, now: u64) -> Result<Run> {
        self.build(catalogs, now, true)
    }
    fn build(self, catalogs: &BTreeMap<String, &Catalog>, now: u64, pilot: bool) -> Result<Run> {
        if self.steps.is_empty() || self.steps.len() > 32 {
            return Err(INVALID);
        }
        let mut ids = BTreeSet::new();
        let mut revisions = BTreeMap::new();
        let mut navigates = false;
        for step in &self.steps {
            let catalog = catalogs.get(&step.app).ok_or(INVALID)?;
            let cmd = catalog.get(now, &step.name)?;
            navigates |= cmd.effect == Effect::Navigate;
            if pilot && !matches!(cmd.effect, Effect::Read | Effect::Navigate) {
                return Err("Le pilotage autorise uniquement la lecture et la navigation.");
            }
            if !identifier(&step.id)
                || step.args.len() != cmd.params.len()
                || step.after.iter().any(|id| !ids.contains(id))
            {
                return Err(INVALID);
            }
            for (name, value) in &step.args {
                let kind = cmd.params.get(name).ok_or(INVALID)?;
                if value.is_object() {
                    let r: Reference =
                        serde_json::from_value(value.clone()).map_err(|_| INVALID)?;
                    if !ids.contains(&r.from)
                        || !pointer(&r.pointer)
                        || r.pick
                            .is_some_and(|p| !pilot || !pointer(&p.label) || !pointer(&p.value))
                    {
                        return Err(INVALID);
                    }
                } else if !kind.accepts(value) {
                    return Err(INVALID);
                }
            }
            if !ids.insert(step.id.clone()) {
                return Err(INVALID);
            }
            revisions.insert(step.app.clone(), catalog.revision);
        }
        if pilot && !navigates {
            return Err("Aucune navigation proposée. Utilisez le mode lecture.");
        }
        Ok(Run {
            steps: self.steps,
            values: BTreeMap::new(),
            pending: BTreeMap::new(),
            revisions,
            stopped: false,
            pilot,
            choice: None,
            chosen: BTreeMap::new(),
        })
    }
}
impl Run {
    pub fn choice(&self) -> Option<&Choice> {
        self.choice.as_ref()
    }
    pub fn choose(&mut self, id: u64, index: usize) -> Result<()> {
        if !self
            .choice
            .as_ref()
            .is_some_and(|c| c.id == id && index < c.labels.len())
        {
            return Err(STALE);
        }
        let choice = self.choice.take().ok_or(STALE)?;
        self.chosen.insert(choice.source, index);
        Ok(())
    }
    pub fn waiting(&self, app: &str, id: u64) -> bool {
        self.pending.get(app).is_some_and(|(sent, _)| *sent == id)
    }
    pub fn finished(&self) -> bool {
        !self.stopped && self.values.len() == self.steps.len()
    }
    pub fn results(&self) -> &BTreeMap<String, Value> {
        &self.values
    }
    pub fn stop(&mut self) {
        self.stopped = true;
        self.values.clear();
        self.pending.clear();
        self.choice = None;
        self.chosen.clear();
    }
    /// At most one outstanding call per product. Other products can proceed independently.
    pub fn next(
        &mut self,
        app: &str,
        catalog: &Catalog,
        now: u64,
        id: u64,
    ) -> Result<Option<Call>> {
        if self.stopped || id == 0 {
            return Err(STALE);
        }
        if !self.revisions.contains_key(app) || self.pending.contains_key(app) {
            return Ok(None);
        }
        if self.revisions[app] != catalog.revision || !catalog.ready(now) {
            self.stop();
            return Err(STALE);
        }
        let result = self.prepare(app, catalog, now, id);
        if result.is_err() {
            self.stop()
        }
        result
    }
    fn prepare(&mut self, app: &str, catalog: &Catalog, now: u64, id: u64) -> Result<Option<Call>> {
        if self.choice.is_some() {
            return Ok(None);
        }
        let Some(step) = self
            .steps
            .iter()
            .find(|s| (self.pilot || s.app == app) && !self.values.contains_key(&s.id))
        else {
            return Ok(None);
        };
        if step.app != app || !step.after.iter().all(|s| self.values.contains_key(s)) {
            return Ok(None);
        }
        let mut args = step.args.clone();
        for (parameter, value) in args.iter_mut().filter(|(_, v)| v.is_object()) {
            let r: Reference = serde_json::from_value(value.clone()).map_err(|_| INVALID)?;
            let Some(source) = self.values.get(&r.from) else {
                return Ok(None);
            };
            if self.pilot && traverses_array(source, &r.pointer) {
                return Err("Choisissez la cible dans la liste.");
            }
            let target = source.pointer(&r.pointer).ok_or(INVALID)?;
            *value = if let Some(pick) = r.pick {
                let rows = target.as_array().ok_or(INVALID)?;
                if rows.is_empty() {
                    return Err("Aucune cible autorisée. Pilotage arrêté.");
                }
                if rows.len() > 100 {
                    return Err("Trop de cibles. Précisez votre demande.");
                }
                let kind = catalog
                    .get(now, &step.name)?
                    .params
                    .get(parameter)
                    .ok_or(INVALID)?;
                let labels = pick.labels(rows, *kind)?;
                let key = (r.from, r.pointer);
                let index = if rows.len() == 1 {
                    0
                } else if let Some(i) = self.chosen.get(&key) {
                    *i
                } else {
                    self.choice = Some(Choice {
                        id,
                        app: app.into(),
                        name: step.name.clone(),
                        parameter: parameter.clone(),
                        labels,
                        source: key,
                    });
                    return Ok(None);
                };
                rows.get(index)
                    .and_then(|v| v.pointer(&pick.value))
                    .ok_or(INVALID)?
                    .clone()
            } else {
                target.clone()
            };
        }
        catalog.get(now, &step.name)?.check(&args)?;
        let call = Call {
            v: 1,
            id,
            op: "call".into(),
            revision: catalog.revision,
            name: step.name.clone(),
            args,
        };
        call.line()?;
        self.pending.insert(app.into(), (id, step.id.clone()));
        Ok(Some(call))
    }
    pub fn accept(&mut self, app: &str, catalog: &Catalog, now: u64, event: Event) -> Result<()> {
        if !self.stopped
            && let Event::Result {
                v: 1,
                id,
                revision,
                ok: true,
                value,
            } = event
            && self.revisions.get(app) == Some(&revision)
            && catalog.ready(now)
            && catalog.revision == revision
            && let Some((sent, step)) = self.pending.remove(app)
            && sent == id
        {
            if self.pilot
                && let Some(s) = self.steps.iter().find(|s| s.id == step)
                && catalog.get(now, &s.name)?.effect == Effect::Navigate
                && value.get(if s.name == "workspace.focus" {
                    "focused"
                } else {
                    "opened"
                }) != Some(&Value::Bool(true))
            {
                self.stop();
                return Err("L’application n’a pas confirmé le changement de vue.");
            }
            self.values.insert(step, value);
            return Ok(());
        }
        self.stop();
        Err(STALE)
    }
}

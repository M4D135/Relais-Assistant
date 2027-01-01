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
}
impl Plan {
    pub fn start(self, catalogs: &BTreeMap<String, &Catalog>, now: u64) -> Result<Run> {
        if self.steps.is_empty() || self.steps.len() > 32 {
            return Err(INVALID);
        }
        let mut ids = BTreeSet::new();
        let mut revisions = BTreeMap::new();
        for step in &self.steps {
            let catalog = catalogs.get(&step.app).ok_or(INVALID)?;
            let cmd = catalog.get(now, &step.name)?;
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
                        || r.pointer.len() > 512
                        || r.pointer
                            .split('~')
                            .skip(1)
                            .any(|s| !s.starts_with(['0', '1']))
                        || (!r.pointer.is_empty() && !r.pointer.starts_with('/'))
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
        Ok(Run {
            steps: self.steps,
            values: BTreeMap::new(),
            pending: BTreeMap::new(),
            revisions,
            stopped: false,
        })
    }
}
impl Run {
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
        let Some(step) = self
            .steps
            .iter()
            .find(|s| s.app == app && !self.values.contains_key(&s.id))
        else {
            return Ok(None);
        };
        if !step.after.iter().all(|s| self.values.contains_key(s)) {
            return Ok(None);
        }
        let mut args = step.args.clone();
        for value in args.values_mut().filter(|v| v.is_object()) {
            let r: Reference = serde_json::from_value(value.clone()).map_err(|_| INVALID)?;
            let Some(source) = self.values.get(&r.from) else {
                return Ok(None);
            };
            *value = source.pointer(&r.pointer).ok_or(INVALID)?.clone();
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
            self.values.insert(step, value);
            return Ok(());
        }
        self.stop();
        Err(STALE)
    }
}

//! Journal volatile borné. Aucun argument, texte libre, compte ou résultat.
use crate::session::now;
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};

#[derive(Serialize, Clone, Copy, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Cli,
    Gui,
    Relais,
    #[default]
    Api,
}
#[derive(Serialize, Clone, Copy, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Started,
    Ok,
    Denied,
    Error,
    Cancelled,
}
#[derive(Serialize, Clone)]
pub struct Event {
    pub ts: u64,
    pub app: String,
    pub revision: u64,
    pub id: u64,
    pub name: String,
    pub origin: Origin,
    pub status: Status,
}
#[derive(Serialize, Clone)]
pub struct Entry {
    pub plan: u64,
    pub event: Event,
}
#[derive(Default)]
pub struct Journal {
    next: u64,
    pub entries: VecDeque<Entry>,
    pending: BTreeMap<u64, Entry>,
}
impl Journal {
    pub(crate) fn group(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
    fn push(&mut self, entry: Entry) {
        if self.entries.len() >= 512 {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }
    pub(crate) fn start(
        &mut self,
        plan: u64,
        origin: Origin,
        app: &str,
        revision: u64,
        id: u64,
        name: &str,
    ) {
        let entry = Entry {
            plan,
            event: Event {
                ts: now(),
                app: app.into(),
                revision,
                id,
                name: name.into(),
                origin,
                status: Status::Started,
            },
        };
        self.pending.insert(id, entry.clone());
        self.push(entry)
    }
    pub(crate) fn deny(&mut self, origin: Origin, id: u64) {
        let plan = self.group();
        self.push(Entry {
            plan,
            event: Event {
                ts: now(),
                app: "Relais".into(),
                revision: 0,
                id,
                name: "unknown".into(),
                origin,
                status: Status::Denied,
            },
        })
    }
    pub(crate) fn finish(&mut self, id: u64, status: Status) {
        if let Some(mut entry) = self.pending.remove(&id) {
            entry.event.ts = now();
            entry.event.status = status;
            self.push(entry)
        }
    }
    pub(crate) fn close(&mut self, plan: u64, status: Status) {
        let ids: Vec<_> = self
            .pending
            .iter()
            .filter(|(_, e)| e.plan == plan)
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            self.finish(id, status)
        }
    }
}

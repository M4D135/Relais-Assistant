//! Une liaison est un instantané révoquable. Chaque conversation choisit ses sources.
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Read};

pub type Result<T> = std::result::Result<T, &'static str>;
pub const INVALID: &str = "Liaison refusée. Vérifiez le format et la version de l’application.";
pub const STALE: &str = "Contexte modifié. Recommencez sur une nouvelle sélection.";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub app: String,
    pub reference: String,
    pub revision: u64,
    pub title: String,
    pub excerpt: String,
    pub draft: bool,
}
impl Source {
    pub fn validate(&self) -> Result<()> {
        if self.revision == 0
            || self.app.len() > 40
            || self.app.is_empty()
            || !self
                .app
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            || !valid(&self.reference, 80)
            || !valid(&self.title, 180)
            || !valid(&self.excerpt, 1600)
            || self.title.contains('\n')
            || self.reference.contains('\n')
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
pub fn valid(text: &str, limit: usize) -> bool {
    !text.trim().is_empty()
        && text.encode_utf16().count() <= limit
        && !text.chars().any(|ch| {
            ch.is_control() && !matches!(ch, '\n' | '\t')
                || matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields, tag = "op", rename_all = "snake_case")]
pub enum Event {
    Link {
        v: u8,
        source: Source,
    },
    Receipt {
        v: u8,
        id: u64,
        revision: u64,
        accepted: bool,
    },
    Login {
        v: u8,
        revision: u64,
        account: String,
        role: String,
        expires: u64,
    },
    Catalog {
        v: u8,
        revision: u64,
        page: u32,
        last: bool,
        commands: Vec<Command>,
    },
    Result {
        v: u8,
        revision: u64,
        id: u64,
        ok: bool,
        value: Value,
    },
    Revoke {
        v: u8,
    },
}

pub fn read<T: serde::de::DeserializeOwned>(reader: &mut impl BufRead) -> Result<T> {
    let mut line = Vec::new();
    if reader.take(16385).read_until(b'\n', &mut line).is_err()
        || line.len() > 16384
        || line.last() != Some(&b'\n')
    {
        return Err(INVALID);
    }
    serde_json::from_slice(&line).map_err(|_| INVALID)
}
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub mod plan;

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(u64::MAX, |d| d.as_secs())
}
pub fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Read,
    Navigate,
    Draft,
    Write,
    Unavailable,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    Integer,
    Boolean,
}
impl Kind {
    pub fn accepts(self, v: &Value) -> bool {
        match self {
            Self::Text => v.as_str().is_some_and(|s| valid(s, 4000)),
            Self::Integer => v.is_i64() || v.is_u64(),
            Self::Boolean => v.is_boolean(),
        }
    }
}
pub type Args = BTreeMap<String, Value>;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub name: String,
    pub description: String,
    pub effect: Effect,
    pub params: BTreeMap<String, Kind>,
}
impl Command {
    fn validate(&self) -> Result<()> {
        if !identifier(&self.name)
            || !valid(&self.description, 240)
            || self.params.len() > 32
            || self.params.keys().any(|k| !identifier(k))
        {
            return Err(INVALID);
        }
        Ok(())
    }
    pub fn check(&self, args: &Args) -> Result<()> {
        self.validate()?;
        if self.effect == Effect::Unavailable
            || self.params.len() != args.len()
            || self
                .params
                .iter()
                .any(|(k, kind)| !args.get(k).is_some_and(|v| kind.accepts(v)))
        {
            return Err(INVALID);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub v: u8,
    pub op: String,
    pub id: u64,
    pub revision: u64,
    pub name: String,
    pub args: Args,
}
impl Call {
    pub fn line(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(self).map_err(|_| INVALID)?;
        if bytes.len() >= 16384 {
            return Err(INVALID);
        }
        Ok(bytes)
    }
}
#[derive(Debug, Default)]
pub struct Catalog {
    pub account: String,
    pub role: String,
    pub expires: u64,
    pub revision: u64,
    page: u32,
    complete: bool,
    commands: BTreeMap<String, Command>,
    last_id: u64,
}
impl Catalog {
    pub fn active(&self, now: u64) -> bool {
        self.revision != 0 && self.expires > now
    }
    pub fn ready(&self, now: u64) -> bool {
        self.complete && self.active(now)
    }
    pub fn commands(&self, now: u64) -> impl Iterator<Item = &Command> {
        self.commands.values().filter(move |_| self.ready(now))
    }
    pub fn get(&self, now: u64, name: &str) -> Result<&Command> {
        if !self.ready(now) {
            return Err(STALE);
        }
        self.commands
            .get(name)
            .filter(|c| c.effect != Effect::Unavailable)
            .ok_or(INVALID)
    }
    /// A channel belongs to exactly one product session. Invalid pages revoke it.
    pub fn receive(&mut self, expected: u64, now: u64, event: Event) -> Result<()> {
        match event {
            Event::Login {
                v: 1,
                revision,
                account,
                role,
                expires,
            } if self.revision == 0
                && revision != 0
                && revision == expected
                && expires > now
                && valid(&account, 80)
                && valid(&role, 64)
                && !account.contains('\n')
                && !role.contains('\n') =>
            {
                self.account = account;
                self.role = role;
                self.expires = expires;
                self.revision = revision;
                Ok(())
            }
            Event::Catalog {
                v: 1,
                revision,
                page,
                last,
                commands,
            } if self.active(now)
                && !self.complete
                && self.revision == expected
                && expected == revision
                && page == self.page
                && (last || !commands.is_empty())
                && self.commands.len() + commands.len() <= 100_000 =>
            {
                for c in commands {
                    if c.validate().is_err() || self.commands.insert(c.name.clone(), c).is_some() {
                        *self = Self::default();
                        return Err(INVALID);
                    }
                }
                self.page += 1;
                self.complete = last;
                Ok(())
            }
            _ => {
                *self = Self::default();
                Err(STALE)
            }
        }
    }
    /// The product must additionally check the live profile and its own business rules.
    /// Reserve the id before the operation. Even a failed operation cannot be replayed.
    pub fn reserve(&mut self, call: &Call, revision: u64, now: u64) -> Result<Effect> {
        if call.op != "call"
            || call.v != 1
            || call.id <= self.last_id
            || call.revision != revision
            || revision != self.revision
        {
            return Err(STALE);
        }
        let c = self.get(now, &call.name)?;
        c.check(&call.args)?;
        let effect = c.effect;
        self.last_id = call.id;
        Ok(effect)
    }
}

/// Compare independent UI and API inventories; a declaration is not a test result.
pub fn missing<'a>(
    ui: impl IntoIterator<Item = &'a str>,
    catalog: &Catalog,
    now: u64,
) -> BTreeSet<&'a str> {
    ui.into_iter()
        .filter(|n| catalog.get(now, n).is_err())
        .collect()
}

//! Inférence ponctuelle sur le poste ou par un adaptateur privé vérifié. Aucun client HTTP.
use crate::{
    link::{Connection, Product, configured},
    session::{INVALID, Result, credential, read, valid},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{BufReader, Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Local,
    Private,
}
#[derive(Default, Clone)]
pub struct Engine(Option<Product>);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    v: u8,
    plan: bool,
    context: Context,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Context {
    question: String,
    sources: Vec<Excerpt>,
    historique: Vec<crate::session::Exchange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outils: Option<Vec<(String, relais_api::Command)>>,
    #[serde(rename = "résultats", skip_serializing_if = "Option::is_none")]
    results: Option<Vec<Observation>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Excerpt {
    #[serde(rename = "numéro")]
    number: usize,
    application: String,
    #[serde(rename = "référence")]
    reference: String,
    titre: String,
    extrait: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    id: String,
    app: String,
    name: String,
    value: Value,
}

impl Input {
    fn prompt(&self) -> Result<Vec<u8>> {
        let c = &self.context;
        if self.v != 1
            || !valid(&c.question, 1200)
            || c.sources.len() > 8
            || c.historique.len() > 6
            || self.plan != c.outils.is_some()
            || (self.plan && c.results.is_some())
        {
            return Err(INVALID);
        }
        let text = serde_json::to_string(c)
            .map_err(|_| INVALID)?
            .replace('<', "\\u003c")
            .replace('>', "\\u003e");
        if text.len() > 8192 || credential(&text) {
            return Err(INVALID);
        }
        Ok(text.into_bytes())
    }
}
pub fn serve(input: Input) -> Result<Value> {
    let prompt = input.prompt()?;
    let (model, text) = crate::generate(
        prompt,
        &false.into(),
        if input.plan {
            crate::PLAN
        } else {
            crate::ANSWER
        },
    )?;
    Ok(json!({"model":model,"text":text}))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    v: u8,
    ok: bool,
    code: u8,
    value: Completion,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Completion {
    model: String,
    text: String,
}

impl Engine {
    pub(crate) fn private() -> Result<Self> {
        let [product]: [Product; 1] = configured("moteur.json")?
            .try_into()
            .map_err(|_| "Aucun adaptateur privé unique configuré dans moteur.json.")?;
        Ok(Self(Some(product)))
    }
    pub fn mode(&self) -> Mode {
        if self.0.is_some() {
            Mode::Private
        } else {
            Mode::Local
        }
    }
    pub fn adapter(&self) -> Option<&str> {
        self.0.as_ref().map(|p| p.app.as_str())
    }
    pub(crate) fn generate(self, body: Vec<u8>, plan: bool, stop: &AtomicBool) -> Result<String> {
        let Some(product) = self.0 else {
            return if plan {
                crate::propose(body, stop)
            } else {
                crate::answer(body, stop)
            };
        };
        let request = Input {
            v: 1,
            plan,
            context: serde_json::from_slice(&body).map_err(|_| INVALID)?,
        };
        request.prompt()?;
        let mut bytes = serde_json::to_vec(&request).map_err(|_| INVALID)?;
        if bytes.len() >= 16384 {
            return Err(INVALID);
        }
        bytes.push(b'\n');
        if stop.load(Ordering::Acquire) {
            return Err(crate::models::local::CANCELLED);
        }
        let mut child = Connection::spawn(&product, "--relais-ia-v1")?;
        let start = Instant::now();
        let result = (|| {
            if stop.load(Ordering::Acquire) {
                return Err(crate::models::local::CANCELLED);
            }
            let mut writer = child.stdin.take().ok_or(INVALID)?;
            let mut reader = BufReader::new(child.stdout.take().ok_or(INVALID)?);
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let result = writer.write_all(&bytes).map_err(|_| INVALID);
                drop(writer);
                let _ = tx.send(result.and_then(|_| {
                    let out = read::<Output>(&mut reader)?;
                    match reader.read(&mut [0]) {
                        Ok(0) => Ok(out),
                        _ => Err(INVALID),
                    }
                }));
            });
            let mut response = None;
            loop {
                if stop.load(Ordering::Acquire) {
                    return Err(crate::models::local::CANCELLED);
                }
                if start.elapsed() > Duration::from_secs(180) {
                    return Err("Délai du moteur privé dépassé.");
                }
                if response.is_some() {
                    if let Some(status) = child.try_wait().map_err(|_| INVALID)? {
                        if !status.success() {
                            return Err(INVALID);
                        }
                        break response.ok_or(INVALID);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                }
                match rx.recv_timeout(Duration::from_millis(30)) {
                    Ok(out) => response = Some(out?),
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Err(INVALID),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        })();
        let _ = child.kill();
        let _ = child.wait();
        let Output {
            v: 1,
            ok: true,
            code: 0,
            value,
        } = result.map_err(|e| {
            if e == INVALID {
                "Réponse du moteur privé absente ou invalide."
            } else {
                e
            }
        })?
        else {
            return Err(INVALID);
        };
        if !valid(&value.text, 16000)
            || !relais_api::identifier(&value.model)
            || credential(&value.text)
        {
            return Err(INVALID);
        }
        if plan {
            Ok(value.text)
        } else {
            Ok(format!("{}\n\nMoteur privé · {}", value.text, value.model))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_worker_limits_and_filters_before_inference() {
        let input = json!({"v":1,"plan":false,"context":{"question":"<test>","sources":[],"historique":[]}});
        let prompt = |v: Value| {
            serde_json::from_value::<Input>(v)
                .map_err(|_| INVALID)
                .and_then(|i| i.prompt())
        };
        let serialized = prompt(input.clone()).unwrap();
        assert!(!serialized.contains(&b'<'));
        for (k, v) in [
            (
                "historique",
                json!([{"question":"?","answer":"test","account":"Démo"}]),
            ),
            ("question", json!("mot de passe = fictif")),
            ("question", json!("x".repeat(1201))),
            ("outils", json!([])),
            (
                "résultats",
                json!([{"id":"a","app":"Test","name":"read","value":{"token":"fictif"}}]),
            ),
            (
                "sources",
                json!([{"numéro":1,"application":"Demo","titre":"Test","référence":"Test","extrait":"Texte","role":"Lecture"}]),
            ),
        ] {
            let mut i = input.clone();
            i["context"][k] = v;
            assert!(prompt(i).is_err())
        }
    }
}

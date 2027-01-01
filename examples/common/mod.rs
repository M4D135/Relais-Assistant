use relais_api::{Call, Catalog, Event, Source, now, read, valid};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    v: u8,
    op: String,
    id: u64,
    revision: u64,
    reference: String,
    text: String,
    origins: Vec<String>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Request {
    Call(Call),
    Draft(Draft),
}

fn emit(event: &Event) -> bool {
    let mut output = io::stdout().lock();
    writeln!(output, "{}", serde_json::to_string(event).unwrap())
        .and_then(|_| output.flush())
        .is_ok()
}
pub fn serve(app: &str) {
    if std::env::args().skip(1).collect::<Vec<_>>() != ["--relais-stdio-v1"] {
        return;
    }
    let revision = 1;
    let mut source = Source {
        app: app.into(),
        reference: "Note-7".into(),
        title: "Plan de renouvellement".into(),
        excerpt: "Le prêt du matériel de test se termine le 15 avril.".into(),
        revision,
        draft: true,
    };
    if matches!(app, "wapt" | "glpi-pilot") {
        source.reference = "Simulation".into();
        source.title = "Données fictives".into();
        source.excerpt = "Sélection de test en lecture seule.".into();
        source.draft = false;
    }
    let commands = if app == "wapt" {
        json!([
            {"name":"inventory.count","description":"Compter les postes fictifs","effect":"read","params":{}},
            {"name":"inventory.summary","description":"Résumer le parc fictif","effect":"read","params":{}},
            {"name":"workspace.sections","description":"Lister les rubriques fictives","effect":"read","params":{}}
        ])
    } else if app == "glpi-pilot" {
        json!([
            {"name":"inventory.count","description":"Compter les lignes sélectionnées","effect":"read","params":{}},
            {"name":"tickets.search","description":"Rechercher un numéro ou un titre autorisé","effect":"read","params":{"query":"text"}}
        ])
    } else if app == "Exemple" {
        json!([
            {"name":"inventory.count","description":"Compter les appareils fictifs","effect":"read","params":{}},
            {"name":"inventory.summary","description":"Résumer le parc fictif","effect":"read","params":{}},
            {"name":"view.open","description":"Simuler la consultation d’une rubrique fictive","effect":"navigate","params":{"section":"text"}},
            {"name":"tickets.search","description":"Chercher dans les incidents résolus fictifs","effect":"read","params":{"query":"text"}}
        ])
    } else {
        json!([
            {"name":"workspace.sections","description":"Lister les rubriques fictives","effect":"read","params":{}},
            {"name":"preview","description":"Afficher une quantité fictive sans modifier de document","effect":"read","params":{"count":"integer"}},
            {"name":"publish","description":"Publication désactivée pour la démonstration","effect":"unavailable","params":{}}
        ])
    };
    let mut catalog = Catalog::default();
    if !emit(&Event::Link {
        v: 1,
        source: source.clone(),
    }) {
        return;
    }
    for event in [
        Event::Login {
            v: 1,
            revision,
            account: "Démo".into(),
            role: "Lecture".into(),
            expires: now() + 900,
        },
        Event::Catalog {
            v: 1,
            revision,
            page: 0,
            last: true,
            commands: serde_json::from_value(commands).unwrap(),
        },
    ] {
        if !emit(&event) || catalog.receive(revision, now(), event).is_err() {
            return;
        }
    }
    let mut input = io::stdin().lock();
    let mut last = 0;
    let mut drafts = Vec::new();
    while let Ok(request) = read::<Request>(&mut input) {
        if !catalog.ready(now()) {
            emit(&Event::Revoke { v: 1 });
            break;
        }
        let response = match request {
            Request::Call(call) => {
                if call.id <= last || catalog.reserve(&call, revision, now()).is_err() {
                    emit(&Event::Revoke { v: 1 });
                    break;
                }
                last = call.id;
                let value = match call.name.as_str() {
                    "inventory.count" if app == "wapt" => json!(4),
                    "inventory.count" if app == "glpi-pilot" => json!(18),
                    "inventory.summary" if app == "wapt" => {
                        json!({"total":4,"ok":1,"upgrade":1,"error":1,"other":1})
                    }
                    "tickets.search" if app == "glpi-pilot" => {
                        let query = call.args["query"]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase();
                        if query == "7" || "panne d’impression".contains(&query) {
                            json!([{"id":7,"title":"Panne d’impression"}])
                        } else {
                            json!([])
                        }
                    }
                    "inventory.count" => json!({"count":3}),
                    "inventory.summary" => json!({"total":3,"available":2}),
                    "tickets.search" if call.args["query"] == "impression" => {
                        json!([{"reference":"TEST-7","date":"2025-03-04","resolution":"Réinstaller le pilote de test"}])
                    }
                    "tickets.search" => json!([]),
                    "workspace.sections" => json!(["Matériel", "Retours"]),
                    "view.open"
                        if app == "Exemple"
                            && matches!(
                                call.args["section"].as_str(),
                                Some("Matériel" | "Retours")
                            ) =>
                    {
                        json!({"opened":true})
                    }
                    "preview" => json!({"quantity":call.args["count"]}),
                    _ => Value::Null,
                };
                Event::Result {
                    v: 1,
                    revision,
                    id: call.id,
                    ok: !value.is_null(),
                    value,
                }
            }
            Request::Draft(r) => {
                let accepted = source.draft
                    && r.v == 1
                    && r.op == "prepare_draft"
                    && r.id > last
                    && r.revision == revision
                    && r.reference == source.reference
                    && valid(&r.text, 4000)
                    && r.origins.contains(&source.app)
                    && drafts.len() < 50;
                last = last.max(r.id);
                if accepted {
                    drafts.push(r.text)
                }
                Event::Receipt {
                    v: 1,
                    id: r.id,
                    revision,
                    accepted,
                }
            }
        };
        if !emit(&response) {
            break;
        }
    }
}

//! Connecteur de démonstration. Ne modifie aucun fichier et ne publie rien.
use relais_assistant::session::{Event, Source, read};
use serde::Deserialize;
use std::io::{self, Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    v: u8,
    op: String,
    id: u64,
    revision: u64,
    reference: String,
    text: String,
    origins: Vec<String>,
}
fn main() {
    if std::env::args().skip(1).collect::<Vec<_>>() != ["--relais-stdio-v1"] {
        return;
    }
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let source = Source {
        app: "Exemple".into(),
        reference: "Note-7".into(),
        title: "Plan de renouvellement".into(),
        excerpt: "Le prêt du matériel de test se termine le 15 avril.".into(),
        revision: 1,
        draft: true,
    };
    let mut emit = |event: Event| {
        writeln!(output, "{}", serde_json::to_string(&event).unwrap())
            .and_then(|_| output.flush())
            .is_ok()
    };
    if !emit(Event::Link {
        v: 1,
        source: source.clone(),
    }) {
        return;
    }
    let mut last = 0;
    let mut drafts = Vec::new();
    while let Ok(r) = read::<Request>(&mut input) {
        let accepted = r.v == 1
            && r.op == "prepare_draft"
            && r.id > last
            && r.revision == source.revision
            && r.reference == source.reference
            && !r.text.trim().is_empty()
            && r.text.encode_utf16().count() <= 4000
            && r.origins.contains(&source.app)
            && drafts.len() < 50;
        if accepted {
            drafts.push(r.text);
            last = r.id;
        }
        if !emit(Event::Receipt {
            v: 1,
            id: r.id,
            revision: source.revision,
            accepted,
        }) {
            break;
        }
    }
}

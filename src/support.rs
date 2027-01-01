//! Lectures du parc et des tickets sans intermédiaire de génération.
pub(crate) mod handoff;
use crate::{
    link::Link,
    session::{
        plan::{Plan, Step},
        *,
    },
};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Product {
    Wapt,
    Glpi,
}
use Product::*;

pub(crate) fn product(app: &str) -> Option<Product> {
    if app.eq_ignore_ascii_case("wapt") || crate::link::WAPT_APP.get().is_some_and(|id| id == app) {
        Some(Wapt)
    } else if app.eq_ignore_ascii_case("glpi-pilot") {
        Some(Glpi)
    } else {
        None
    }
}
pub(crate) fn label(app: &str) -> &str {
    match product(app) {
        Some(Wapt) => "WAPT",
        Some(Glpi) => "GLPI Pilot",
        None => app,
    }
}
pub(crate) struct Lookup {
    pub plan: Plan,
    pub notes: Vec<String>,
}

const CHOOSE: &str = "Ouvrez une conversation avec WAPT ou GLPI Pilot, ou avec les deux.";
const DENIED: &str = "Aucune lecture demandée n’est disponible pour cette sélection. Vérifiez les liaisons et les droits dans chaque application.";
const CLARIFY: &str =
    "Précisez un seul numéro ou sujet de ticket de 110 octets maximum, par exemple « impression ».";
const COUNT: &str = "inventory.count";
const SUMMARY: &str = "inventory.summary";
const SECTIONS: &str = "workspace.sections";
const SEARCH: &str = "tickets.search";
const TICKET: &str = "ticket.summary";

// Le chat ne transmet pas les futurs résultats de rapprochement au modèle.
pub(crate) fn model_read(name: &str) -> bool {
    matches!(name, COUNT | SUMMARY | SECTIONS | SEARCH | TICKET)
}
pub(crate) fn valid_query(text: &str) -> bool {
    text.len() <= 110 && valid(text, 110) && !text.chars().any(char::is_control)
}

// Isoler le terme avant de choisir les produits. Un nom cité dans le sujet
// d’un ticket ne constitue pas une demande de consulter cet autre produit.
fn subject(text: &str) -> Result<(&str, Option<&str>, &str)> {
    static QUOTED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"«([^«»]+)»|"([^"]+)"|“([^”]+)”"#).unwrap());
    static QUERY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)\b(?:tickets?|incidents?|demandes?|précédents?)\b(?:\s+(?:glpi(?:\s+pilot)?|accessibles?))?\s+(?:(?:sur|concernant|pour|avec)\s+([^?!;\n]+)|(?:n[°ºo]|#)?\s*(\d+)\b)"
    ).unwrap()
    });
    let Some(caps) = QUOTED.captures(text).or_else(|| QUERY.captures(text)) else {
        return Ok((text, None, ""));
    };
    let term = caps.iter().skip(1).flatten().next().ok_or(CLARIFY)?;
    let mut after = &text[term.end()..];
    if QUOTED.is_match(after) || QUERY.is_match(after) {
        return Err(CLARIFY);
    }
    let mut value = term.as_str();
    if !QUOTED.is_match(text) {
        static SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\s+(?:dans|sur|avec|via|chez)\s+(?:glpi|wapt)\b").unwrap()
        });
        static SECOND: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\s+(?:et|puis)\s+(?:cherche|résume|compte|vérifie|consulte|affiche|compare|liste)\b").unwrap()
        });
        if SECOND.is_match(value) {
            return Err(CLARIFY);
        }
        if let Some(suffix) = SUFFIX.find(value) {
            value = &value[..suffix.start()];
            after = &text[term.start() + suffix.start()..];
        }
    }
    let value = value.trim().trim_end_matches('.').trim();
    if !valid_query(value) || value.contains(['«', '»', '"', '“', '”']) {
        return Err(CLARIFY);
    }
    Ok((&text[..term.start()], Some(value), after))
}

/// Réduire la portée avant toute offre au moteur. Une lecture connue mais
/// absente du catalogue ne passe jamais par un second plan plus permissif.
pub(crate) fn prepare(q: &mut Question, links: &[Link]) -> Result<Option<Lookup>> {
    if !q.sources.iter().any(|s| product(&s.app).is_some()) {
        return if q
            .question
            .split(|c: char| !c.is_alphanumeric())
            .any(|s| s.eq_ignore_ascii_case("wapt") || s.eq_ignore_ascii_case("glpi"))
        {
            Err(CHOOSE)
        } else {
            Ok(None)
        };
    }
    let (before, term, after) = subject(&q.question)?;
    let words = format!("{before} {after}").to_lowercase();
    let has = |names: &[&str]| {
        words
            .split(|c: char| !c.is_alphanumeric())
            .any(|s| names.contains(&s))
    };
    let wapt = has(&["wapt"]);
    let glpi = has(&["glpi"]);
    let bound = |p| {
        q.sources
            .iter()
            .filter(|s| product(&s.app) == Some(p))
            .count()
    };
    let (nw, ng) = (bound(Wapt), bound(Glpi));
    if nw > 1 || ng > 1 || nw + ng != q.sources.len() {
        return Err(CHOOSE);
    }
    if has(&["sauf", "exclure", "ignore", "ignorer", "pas", "hormis"])
        || (has(&["sans", "uniquement", "seulement"]) && wapt && glpi)
        || ["sans wapt", "sans glpi"].iter().any(|s| words.contains(s))
    {
        return Err(
            "Précisez uniquement le produit à consulter ou ouvrez une conversation dédiée.",
        );
    }
    let want_wapt = wapt || (!glpi && nw == 1);
    let want_glpi = glpi || (!wapt && ng == 1);
    q.sources.retain(|s| match product(&s.app) {
        Some(Wapt) => want_wapt,
        Some(Glpi) => want_glpi,
        None => false,
    });
    if q.sources.is_empty() {
        return Err(CHOOSE);
    }
    let tickets = has(&[
        "ticket",
        "tickets",
        "incident",
        "incidents",
        "demande",
        "demandes",
        "précédent",
        "précédents",
    ]);
    let inventory = has(&[
        "parc",
        "inventaire",
        "relevé",
        "releve",
        "lignes",
        "postes",
        "poste",
        "machines",
        "machine",
        "ordinateurs",
        "ordinateur",
        "appareils",
        "appareil",
    ]);
    let count = has(&[
        "combien",
        "nombre",
        "compte",
        "compter",
        "comptez",
        "total",
        "dénombre",
    ]);
    let summary = has(&[
        "résume",
        "résumé",
        "résumer",
        "resume",
        "synthèse",
        "bilan",
        "état",
        "etat",
        "erreur",
        "erreurs",
        "mises",
        "mise",
        "mettre",
        "maj",
    ]);
    let sections = has(&["sections", "rubriques", "onglets"]);
    let current = has(&[
        "actif",
        "ouvert",
        "courant",
        "sélectionné",
        "lié",
        "partagé",
        "sélectionnée",
        "ouverte",
        "liée",
        "courante",
    ]);
    let date = has(&["quand", "date", "horodatage"]);
    let mut lookup = Lookup {
        plan: Plan { steps: vec![] },
        notes: vec![],
    };
    let mut request = |p, name: &str, args: Args| {
        let source = q.sources.iter().find(|s| product(&s.app) == Some(p));
        let title = if p == Wapt { "WAPT" } else { "GLPI Pilot" };
        let Some(s) = source else {
            lookup
                .notes
                .push(format!("{title} · source absente de cette conversation."));
            return;
        };
        let link = links.iter().find(|l| l.source == *s);
        let allowed = link.is_some_and(|l| {
            l.live(now())
                && l.catalog
                    .get(now(), name)
                    .is_ok_and(|cmd| cmd.effect == Effect::Read && cmd.check(&args).is_ok())
        });
        if !allowed {
            lookup.notes.push(format!(
                "{title} · lecture indisponible pour cette session."
            ));
            return;
        }
        lookup.plan.steps.push(Step {
            id: format!("r{}", lookup.plan.steps.len() + 1),
            app: s.app.clone(),
            name: name.into(),
            args,
            after: vec![],
        })
    };
    if tickets {
        match term {
            Some(query) => request(Glpi, SEARCH, Args::from([("query".into(), json!(query))])),
            None if current || (summary && !inventory) => request(Glpi, TICKET, Args::new()),
            None => return Err(CLARIFY),
        }
    }
    if sections {
        if want_wapt {
            request(Wapt, SECTIONS, Args::new())
        }
        if want_glpi {
            request(Glpi, SECTIONS, Args::new())
        }
    }
    if inventory || (!tickets && !sections && wapt && summary) {
        if want_wapt && !date && (summary || count || has(&["inventaire"])) {
            request(
                Wapt,
                if summary || !count { SUMMARY } else { COUNT },
                Args::new(),
            );
        }
        if want_glpi && !tickets && (count || date || (summary && (glpi || !want_wapt))) {
            request(
                Glpi,
                if count && !date { COUNT } else { SUMMARY },
                Args::new(),
            );
        }
    }
    if !lookup.plan.steps.is_empty() {
        Ok(Some(lookup))
    } else if !lookup.notes.is_empty() {
        Err(DENIED)
    } else if (wapt && nw == 0) || (glpi && ng == 0) {
        Err(CHOOSE)
    } else {
        // Pas de plan local. Ne proposer au moteur que les sélections encore
        // autorisées à effectuer des lectures.
        q.sources.retain(|source| {
            links.iter().any(|l| {
                &l.source == source
                    && l.live(now())
                    && l.catalog
                        .commands(now())
                        .any(|cmd| cmd.effect == Effect::Read)
            })
        });
        if q.sources.is_empty() {
            Err(DENIED)
        } else {
            Ok(None)
        }
    }
}

fn ticket_rows(value: &Value) -> Option<Vec<Value>> {
    let rows = value.as_array().or_else(|| {
        ["tickets", "items", "results", "matches"]
            .iter()
            .find_map(|k| value[k].as_array())
    })?;
    rows.iter()
        .map(|row| {
            let id = row
                .get("id")
                .or_else(|| row.get("number"))
                .or_else(|| row.get("reference"))
                .or_else(|| row.get("numero"))?;
            let title = row.get("title").or_else(|| row.get("titre"))?.as_str()?;
            if !(id.is_u64()
                || id
                    .as_str()
                    .is_some_and(|s| valid(s, 80) && !s.contains(['\n', '\t'])))
                || !valid(title, 512)
                || title.contains(['\n', '\t'])
            {
                return None;
            }
            Some(json!({"id":id,"title":title}))
        })
        .collect()
}

// Même projection pour la réponse directe et pour une synthèse par le modèle.
pub(crate) fn project(report: &mut Value) -> Result<()> {
    for row in report.as_array_mut().ok_or(INVALID)? {
        if row["app"].as_str().and_then(product) != Some(Glpi) {
            continue;
        }
        let err = "Format des tickets non reconnu. Résultat écarté.";
        if row["name"] == SEARCH {
            row["value"] = Value::Array(ticket_rows(&row["value"]).ok_or(err)?);
        } else if row["name"] == TICKET {
            row["value"] = ticket_rows(&json!([row["value"]]))
                .and_then(|mut items| items.pop())
                .ok_or(err)?;
        }
    }
    Ok(())
}

pub(crate) fn answer(report: &Value, notes: &[String]) -> Result<String> {
    let mut lines = vec![];
    for row in report.as_array().ok_or(INVALID)? {
        let app = label(row["app"].as_str().ok_or(INVALID)?);
        let value = &row["value"];
        let name = row["name"].as_str().ok_or(INVALID)?;
        let text = match name {
            COUNT => {
                let n = value
                    .as_u64()
                    .or_else(|| value["count"].as_u64())
                    .ok_or(INVALID)?;
                format!(
                    "{n} {}{} dans l’inventaire accessible",
                    if app == "WAPT" { "poste" } else { "ligne" },
                    if n == 1 { "" } else { "s" }
                )
            }
            SUMMARY if row["app"].as_str().and_then(product) == Some(Glpi) => {
                let rows = value["rows"].as_u64().ok_or(INVALID)?;
                let date = value["readAt"]
                    .as_str()
                    .filter(|s| valid(s, 180) && !s.contains(['\n', '\t']))
                    .ok_or(INVALID)?;
                format!(
                    "Relevé du {date} · {rows} ligne{}",
                    if rows == 1 { "" } else { "s" }
                )
            }
            SUMMARY => {
                let mut fields = vec![format!(
                    "{} poste{} au total",
                    value["total"].as_u64().ok_or(INVALID)?,
                    if value["total"] == 1 { "" } else { "s" }
                )];
                for (key, title) in [
                    ("ok", "à jour"),
                    ("upgrade", "à mettre à jour"),
                    ("error", "en erreur"),
                    (
                        "other",
                        if value["other"] == 1 {
                            "autre"
                        } else {
                            "autres"
                        },
                    ),
                ] {
                    if let Some(n) = value[key].as_u64() {
                        fields.push(format!("{n} {title}"))
                    }
                }
                fields.join(", ")
            }
            TICKET | SEARCH => {
                let rows = if name == TICKET {
                    std::slice::from_ref(value)
                } else {
                    value.as_array().ok_or(INVALID)?.as_slice()
                };
                if rows.is_empty() {
                    "Aucun ticket trouvé dans la sélection autorisée".into()
                } else {
                    let mut tickets = vec![];
                    for ticket in rows.iter().take(6) {
                        let id = &ticket["id"];
                        let number = id
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| id.to_string());
                        tickets.push(format!(
                            "n° {number} · {}",
                            ticket["title"].as_str().ok_or(INVALID)?
                        ));
                    }
                    if rows.len() > 6 {
                        tickets.push(format!("{} autres dans les résultats", rows.len() - 6))
                    }
                    tickets.join("\n")
                }
            }
            SECTIONS => value
                .as_array()
                .ok_or(INVALID)?
                .iter()
                .map(|v| v.as_str().ok_or(INVALID))
                .collect::<Result<Vec<_>>>()?
                .join(", "),
            _ => return Err(INVALID),
        };
        lines.push(format!("{app} · {name}\n{text}"));
    }
    lines.extend_from_slice(notes);
    Ok(lines.join("\n\n"))
}

#[cfg(test)]
mod tests;

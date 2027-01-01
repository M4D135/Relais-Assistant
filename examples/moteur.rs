//! Simulateur déterministe pour vérifier le protocole privé sans IA ni réseau.
use serde_json::{Value, json};
use std::io;

fn main() {
    if std::env::args().skip(1).collect::<Vec<_>>() != ["--relais-ia-v1"] {
        return;
    }
    let Ok(input) = relais_api::read::<Value>(&mut io::stdin().lock()) else {
        return;
    };
    let context = &input["context"];
    let raw = input.to_string();
    if input["v"] != 1
        || ["Démo", "Lecture", "account", "role"]
            .iter()
            .any(|key| raw.contains(key))
    {
        return;
    }
    let question = context["question"].as_str().unwrap_or_default();
    let result = &context["résultats"][0]["value"];
    let text = match (input["plan"].as_bool(), question) {
        (Some(true), "Ouvre dans Exemple une rubrique de l’Atelier.") => {
            if context["sources"] != json!([])
                || context["historique"] != json!([])
                || raw.contains("Matériel")
                || raw.contains("Retours")
                || raw.contains("publication")
                || !context["outils"].as_array().is_some_and(|tools| {
                    tools.iter().any(|pair| {
                        pair[0] == "Exemple"
                            && pair[1]["name"] == "view.open"
                            && pair[1]["effect"] == "navigate"
                    })
                })
            {
                return;
            }
            json!({"steps":[
                 {"id":"list","app":"Atelier","name":"workspace.sections","args":{}},
                 {"id":"show","app":"Exemple","name":"view.open","args":{"section":{"from":"list","pointer":"","pick":{"value":"","label":""}}}}
            ]}).to_string()
        }
        (Some(true), "Que faut-il contrôler dans WAPT ?") => {
            if context["sources"].as_array().is_none_or(|a| a.len() != 1)
                || context["sources"][0]["application"] != "wapt"
                || !context["outils"]
                    .as_array()
                    .is_some_and(|a| a.iter().all(|p| p[0] == "wapt" && p[1]["effect"] == "read"))
                || !context["historique"]
                    .as_array()
                    .is_some_and(|a| a.is_empty())
            {
                return;
            }
            json!({"steps":[{"id":"a","app":"wapt","name":"inventory.summary","args":{}}]})
                .to_string()
        }
        (Some(false), "Que faut-il contrôler dans WAPT ?")
            if result["error"] == 1 && !raw.contains("glpi-pilot") =>
        {
            "WAPT · inventory.summary · 1 en erreur".into()
        }
        (Some(true), question) => {
            let (name, args) = match question {
                "Combien de postes ?" => ("inventory.count", json!({})),
                "Un précédent pour une panne d’impression ?" => {
                    ("tickets.search", json!({"query":"impression"}))
                }
                "Hors catalogue" => ("unknown", json!({})),
                _ => return,
            };
            if name != "unknown"
                && !context["outils"].as_array().is_some_and(|tools| {
                    tools
                        .iter()
                        .any(|pair| pair[0] == "Exemple" && pair[1]["name"] == name)
                })
            {
                return;
            }
            json!({"steps":[{"id":"a","app":"Exemple","name":name,"args":args}]}).to_string()
        }
        (Some(false), "Combien de postes ?") if result["count"] == 3 => {
            "Le parc fictif contient 3 postes. Source Exemple, inventory.count.".into()
        }
        (Some(false), "Un précédent pour une panne d’impression ?")
            if result[0]["reference"] == "TEST-7" =>
        {
            "Exemple, tickets.search · TEST-7 du 4 mars 2025. Réinstaller le pilote de test.".into()
        }
        (Some(false), "Double réponse" | "Échec final") => "Texte à ignorer".into(),
        _ => return,
    };
    let reply = json!({"v":1,"ok":true,"code":0,"value":{"model":"simule","text":text}});
    println!("{reply}");
    match question {
        "Double réponse" => println!("{reply}"),
        "Échec final" => std::process::exit(5),
        _ => {}
    }
}

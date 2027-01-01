//! Deux vrais connecteurs locaux, une copie éphémère du binaire et aucune configuration utilisateur.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct Rig(PathBuf);
impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Rig {
    fn new() -> Self {
        let binary = Path::new(env!("CARGO_BIN_EXE_relais-assistant"));
        let target = binary.parent().unwrap();
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let rig = Self(target.join(format!(
            "test-session-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        fs::create_dir(&rig.0).unwrap();
        fs::copy(binary, rig.binary()).unwrap();
        let products = ["Exemple", "Atelier", "wapt", "glpi-pilot"].map(Self::config);
        fs::write(rig.0.join("connexions.json"), json!(products).to_string()).unwrap();
        rig
    }
    fn config(app: &str) -> Value {
        let target = Path::new(env!("CARGO_BIN_EXE_relais-assistant"))
            .parent()
            .unwrap();
        let path = target.join("examples").join(format!(
            "{}{}",
            if matches!(app, "wapt" | "glpi-pilot") {
                format!("simulation-{app}")
            } else {
                app.to_lowercase()
            },
            std::env::consts::EXE_SUFFIX
        ));
        let exe =
            fs::read(&path).expect("Exécuter cargo build --locked --examples avant ce contrôle");
        json!({"app":app,"executable":path,"sha256":format!("{:x}",Sha256::digest(exe))})
    }
    fn binary(&self) -> PathBuf {
        self.0
            .join(format!("relais-test{}", std::env::consts::EXE_SUFFIX))
    }
    #[track_caller]
    fn run(&self, args: &[&str], lines: &str, code: i32) -> Vec<Value> {
        let mut child = Command::new(self.binary())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(code));
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(!errors.contains("privé") && !errors.contains("inconnu"));
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|line| {
                assert!(line.len() < 16384);
                serde_json::from_str(line).unwrap()
            })
            .collect()
    }
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn two_products_cli_permissions_and_correlation() {
    let rig = Rig::new();
    let replies=rig.run(&["session"],concat!(
        "link Exemple\nlink Atelier\nnew Exemple Atelier\n",
        r#"{"op":"plan","steps":[{"id":"a","app":"Exemple","name":"inventory.count","args":{}},{"id":"b","app":"Atelier","name":"workspace.sections","args":{}},{"id":"c","app":"Atelier","name":"preview","args":{"count":{"from":"a","pointer":"/count"}}}]}"#,
        "\nwait\napprove 50\nstatus\napprove 3\nwait\n",
        r#"{"op":"draft","app":"Exemple","text":"texte privé","confirmed":true}"#,
        "\ncall Exemple inconnu\njournal\nnew Atelier\ncall Exemple inventory.count\nunlink Exemple\nchats\nquit\n"
    ),0);
    assert_eq!(replies.len(), 17);
    assert_eq!(replies[3]["value"]["state"], "running");
    let review = &replies[4]["value"];
    assert_eq!(review["state"], "review");
    assert_eq!(review["call"]["args"]["count"], 3);
    assert_eq!(replies[5]["code"], 3);
    assert_eq!(&replies[6]["value"], review);
    assert_eq!(replies[8]["value"]["results"][2]["value"]["quantity"], 3);
    assert_eq!(replies[9]["value"]["accepted"], true);
    assert_eq!(replies[10]["code"], 2);
    let entries = replies[11]["value"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 9);
    for id in 1..=3 {
        let events: Vec<_> = entries.iter().filter(|e| e["event"]["id"] == id).collect();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["plan"], entries[0]["plan"]);
        assert_eq!(events[0]["event"]["status"], "started");
        assert_eq!(events[1]["event"]["status"], "ok");
        assert_eq!(events[1]["event"]["origin"], "cli");
        assert_eq!(events[1]["event"].as_object().unwrap().len(), 7);
    }
    let log = json!(entries).to_string();
    for forbidden in [
        "privé",
        "inconnu",
        "quantity",
        "Démo",
        "Matériel",
        "args",
        "value",
    ] {
        assert!(!log.contains(forbidden))
    }
    assert_eq!(entries[8]["event"]["name"], "unknown");
    assert_eq!(replies[13]["code"], 2);
    let chats = &replies[15]["value"]["chats"];
    assert_eq!(chats[0]["turns"], 0);
    assert_eq!(chats[0]["apps"], json!([]));
    assert_eq!(chats[1]["apps"], json!(["Atelier"]));
    let single = rig.run(&["call", "Exemple", "inventory.count"], "", 0);
    assert_eq!(single[0]["value"]["results"][0]["value"]["count"], 3);
    let confirm = rig.run(
        &["call", "Atelier", "preview", "--stdin"],
        "{\"count\":2}\n",
        4,
    );
    assert_eq!(confirm[0]["value"]["state"], "review");
    assert_eq!(
        rig.run(&["call", "Atelier", "publish"], "", 2)[0]["ok"],
        false
    );
    assert_eq!(
        rig.run(&["catalog", "Atelier"], "", 0)[0]["value"]["commands"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let mut config: Value =
        serde_json::from_slice(&fs::read(rig.0.join("connexions.json")).unwrap()).unwrap();
    config[0]["sha256"] = json!("0".repeat(64));
    fs::write(rig.0.join("connexions.json"), config.to_string()).unwrap();
    assert_eq!(
        rig.run(&["call", "Exemple", "inventory.count"], "", 5)[0]["ok"],
        false
    );
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn private_adapter_and_ticket_history() {
    let rig = Rig::new();
    let select = r#"{"op":"engine","mode":"private","confirmed":true}"#;
    let absent = rig.run(&["session"], &format!("{select}\nchats\n"), 0);
    assert_eq!(absent[0]["ok"], false);
    assert_eq!(absent[1]["value"]["chats"][0]["engine"], "local");
    let config = rig.0.join("moteur.json");
    let mut adapter = Rig::config("Moteur");
    fs::write(&config, json!([adapter]).to_string()).unwrap();
    let replies = rig.run(
        &["session"],
        concat!(
            "link Exemple\nnew Exemple\n",
            r#"{"op":"engine","mode":"cloud","confirmed":true}
{"op":"engine","mode":"private","confirmed":false}
{"op":"engine","mode":"private","confirmed":true}
{"op":"ask","question":"Combien de postes ?","tools":true}
wait
{"op":"ask","question":"Un précédent pour une panne d’impression ?","tools":true}
wait
approve 3
wait
journal
{"op":"engine","mode":"local","confirmed":false}
{"op":"engine","mode":"private","confirmed":true}
chats
quit
"#
        ),
        0,
    );
    assert_eq!(replies.len(), 16);
    assert_eq!(replies[2]["code"], 2);
    assert_eq!(replies[3]["code"], 2);
    assert_eq!(replies[4]["value"]["mode"], "private");
    assert_eq!(replies[6]["value"]["results"][0]["value"]["count"], 3);
    assert!(
        replies[6]["value"]["answer"]
            .as_str()
            .unwrap()
            .contains("3 postes")
    );
    assert_eq!(replies[8]["value"]["state"], "review");
    assert_eq!(replies[8]["value"]["call"]["id"], 3);
    assert_eq!(replies[8]["value"]["call"]["args"]["query"], "impression");
    assert!(
        replies[10]["value"]["answer"]
            .as_str()
            .unwrap()
            .contains("TEST-7")
    );
    let journal = &replies[11]["value"]["entries"];
    assert_eq!(
        journal
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["event"]["origin"] == "relais" && e["event"]["status"] == "ok")
            .count(),
        2
    );
    for term in ["poste", "impression", "TEST-7", "Démo", "simule"] {
        assert!(!journal.to_string().contains(term))
    }
    assert_eq!(replies[12]["value"]["mode"], "local");
    assert_eq!(replies[13]["ok"], false);
    assert_eq!(replies[14]["value"]["chats"][0]["engine"], "local");
    let ask = |question: &str, tools: bool| {
        let request = json!({"op":"ask","question":question,"tools":tools});
        let out = rig.run(
            &["session"],
            &format!("link Exemple\nnew Exemple\n{select}\n{request}\nwait\njournal\n"),
            0,
        );
        assert_eq!(out[4]["ok"], false);
        assert!(!out[5].to_string().contains("started"));
    };
    ask("Hors catalogue", true);
    ask("Double réponse", false);
    ask("Échec final", false);
    adapter["sha256"] = json!("0".repeat(64));
    fs::write(config, json!([adapter]).to_string()).unwrap();
    ask("Combien de postes ?", true);
    let refused=rig.run(&["--relais-ia-v1"],r#"{"v":1,"plan":false,"context":{"question":"Test","sources":[],"historique":[],"account":"Démo"}}
"#,2);
    assert_eq!(refused[0]["ok"], false);
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn layout_is_explicit_local_and_content_free() {
    let rig = Rig::new();
    let file = rig.0.join("affichage.json");
    let prefs = r#"{"op":"view","change":{"action":"customize","settings":{"order":[1,2,0],"split":[40,60],"theme":"dark","sidebar_right":true}}}"#;
    let replies = rig.run(&["session"], &format!("{prefs}\nquit\n"), 0);
    assert_eq!(replies[0]["ok"], true);
    assert!(!file.exists());
    let replies = rig.run(
        &["session"],
        &format!(
            "link Exemple\nnew Exemple\ncall Exemple inventory.count\nwait\n{prefs}\n{}\nquit\n",
            r#"{"op":"view","change":{"action":"save"}}"#
        ),
        0,
    );
    assert_eq!(replies[5]["ok"], true);
    let bytes = fs::read_to_string(&file).unwrap();
    let saved: Value = serde_json::from_str(&bytes).unwrap();
    assert_eq!(saved, replies[5]["value"]["settings"]);
    assert!(!bytes.contains("Exemple") && !bytes.contains("inventory") && !bytes.contains("Démo"));
    let next = rig.run(
        &["session"],
        concat!(
            r#"{"op":"view","change":{"action":"restore"}}"#,
            "\njournal\nquit\n"
        ),
        0,
    );
    assert_eq!(next[0]["value"]["settings"], saved);
    assert_eq!(next[0]["value"]["current"], 0);
    assert_eq!(next[1]["value"]["total"], 0);
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn presets_restore_only_presentation_and_preserve_the_current_session() {
    let rig = Rig::new();
    let mut commands =
        String::from("link Exemple\nnew Exemple\ncall Exemple inventory.count\nwait\n");
    let widths = [160, 214, 440];
    for (i, width) in widths.into_iter().enumerate() {
        commands += &format!(
            "{}\n{}\n",
            json!({"op":"view","change":{"action":"customize","settings":{"sidebar_width":width}}}),
            json!({"op":"view","change":{"action":"save_preset","slot":i+1}})
        );
    }
    let saved = rig.run(&["session"], &(commands + "quit\n"), 0);
    for i in 1..=3 {
        let text = fs::read_to_string(rig.0.join(format!("affichage-{i}.json"))).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            saved[3 + 2 * i]["value"]["settings"]
        );
        assert!(!text.contains("Exemple") && !text.contains("inventory") && !text.contains("Démo"));
    }
    assert!(!rig.0.join("affichage.json").exists());
    let replies = rig.run(
        &["session"],
        r#"new
{"op":"view","change":{"action":"load_preset","slot":3}}
{"op":"view","change":{"action":"load_preset","slot":1}}
{"op":"view","change":{"action":"load_preset","slot":2}}
{"op":"view","change":{"action":"save_preset","slot":4}}
{"op":"view","change":{"action":"load_preset","slot":0}}
desktop
journal
quit
"#,
        0,
    );
    for (i, width) in [(1, 440), (2, 160), (3, 214), (6, 214)] {
        assert_eq!(replies[i]["value"]["settings"]["sidebar_width"], width);
        assert_eq!(replies[i]["value"]["current"], 1);
    }
    assert_eq!(replies[4]["ok"], false);
    assert_eq!(replies[5]["ok"], false);
    assert_eq!(replies[7]["value"]["total"], 0);
    assert!(!rig.0.join("affichage-4.json").exists());
    fs::remove_file(rig.0.join("affichage-2.json")).unwrap();
    let missing = rig.run(
        &["session"],
        r#"{"op":"view","change":{"action":"load_preset","slot":3}}
{"op":"view","change":{"action":"load_preset","slot":2}}
desktop
quit
"#,
        0,
    );
    assert_eq!(missing[1]["ok"], false);
    assert_eq!(missing[2]["value"]["settings"]["sidebar_width"], 440);
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn chat_reads_only_selected_products_without_a_model() {
    let rig = Rig::new();
    let replies = rig.run(&["session"], concat!(
        "link glpi-pilot\nlink wapt\nnew glpi-pilot wapt\n",
        r#"{"op":"ask","question":"Résume le parc WAPT et cherche dans GLPI Pilot les tickets sur « impression ».","tools":true}
wait
approve 1
wait
journal
{"op":"ask","question":"Combien de postes dans WAPT et GLPI Pilot ?","tools":true}
wait
{"op":"ask","question":"Quelles sont les rubriques de WAPT ?","tools":true}
wait
{"op":"ask","question":"Cherche le ticket GLPI Pilot n° 7","tools":true}
wait
cancel
new wapt
{"op":"ask","question":"Cherche dans GLPI Pilot les tickets sur « impression ».","tools":true}
status
journal
unlink glpi-pilot
chats
quit
"#),0);
    let review = &replies[4]["value"];
    assert_eq!(review["state"], "review");
    assert_eq!(review["app"], "glpi-pilot");
    assert_eq!(review["call"]["name"], "tickets.search");
    assert_eq!(review["call"]["args"], json!({"query":"impression"}));
    let answer = replies[6]["value"]["answer"].as_str().unwrap();
    for phrase in [
        "GLPI Pilot",
        "n° 7 · Panne d’impression",
        "WAPT",
        "4 postes",
        "1 en erreur",
    ] {
        assert!(answer.contains(phrase));
    }
    let events = replies[7]["value"]["entries"].as_array().unwrap();
    assert_eq!(events.len(), 4);
    assert!(
        events
            .iter()
            .all(|e| e["plan"] == events[0]["plan"] && e["event"]["origin"] == "relais")
    );
    let counts = &replies[9]["value"]["results"];
    assert_eq!(counts[0]["app"], "wapt");
    assert_eq!(counts[0]["value"], 4);
    assert_eq!(counts[1]["app"], "glpi-pilot");
    assert_eq!(counts[1]["value"], 18);
    let sections = replies[11]["value"]["results"].as_array().unwrap();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0]["name"], "workspace.sections");
    assert_eq!(replies[13]["value"]["call"]["args"], json!({"query":"7"}));
    assert_eq!(replies[16]["ok"], false);
    assert_eq!(replies[17]["value"]["state"], "idle");
    let log = &replies[18]["value"]["entries"];
    assert_eq!(log.as_array().unwrap().len(), 12);
    for term in [
        "impression",
        "Panne",
        "Démo",
        "Matériel",
        "query",
        "question",
        "total",
    ] {
        assert!(!log.to_string().contains(term));
    }
    assert_eq!(replies[20]["value"]["chats"][0]["turns"], 0);
    assert_eq!(replies[20]["value"]["chats"][1]["apps"], json!(["wapt"]));
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn scoped_private_planning_receives_only_selected_readers() {
    let rig = Rig::new();
    fs::write(
        rig.0.join("moteur.json"),
        json!([Rig::config("Moteur")]).to_string(),
    )
    .unwrap();
    let replies = rig.run(
        &["session"],
        concat!(
            "link glpi-pilot\nlink wapt\nnew glpi-pilot wapt\n",
            r#"{"op":"engine","mode":"private","confirmed":true}
{"op":"ask","question":"Combien de postes dans GLPI Pilot ?","tools":true}
wait
{"op":"ask","question":"Que faut-il contrôler dans WAPT ?","tools":true}
wait
quit
"#
        ),
        0,
    );
    assert_eq!(replies[5]["value"]["results"][0]["value"], 18);
    assert_eq!(
        replies[7]["value"]["answer"],
        "WAPT · inventory.summary · 1 en erreur\n\nMoteur privé · simule"
    );
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn explicit_wapt_profile_keeps_the_wire_name_and_permissions() {
    let rig = Rig::new();
    let config = rig.0.join("connexions.json");
    let mut entry = Rig::config("Atelier");
    entry["profile"] = json!("wapt");
    fs::write(&config, json!([entry]).to_string()).unwrap();
    let replies = rig.run(
        &["session"],
        concat!(
            "link Atelier\nnew Atelier\n",
            r#"{"op":"ask","question":"Quelles sont les sections de WAPT ?","tools":true}
wait
{"op":"ask","question":"Combien de postes dans WAPT ?","tools":true}
journal
quit
"#
        ),
        0,
    );
    assert_eq!(replies[3]["value"]["results"][0]["app"], "Atelier");
    assert!(
        replies[3]["value"]["answer"]
            .as_str()
            .unwrap()
            .contains("WAPT")
    );
    assert_eq!(replies[4]["ok"], false);
    assert_eq!(replies[5]["value"]["entries"][0]["event"]["app"], "Atelier");
    for invalid in [json!([entry, Rig::config("wapt")]), json!([entry, entry])] {
        fs::write(&config, invalid.to_string()).unwrap();
        rig.run(&["products"], "", 2);
    }
    entry["unexpected"] = json!(true);
    fs::write(&config, json!([entry]).to_string()).unwrap();
    rig.run(&["products"], "", 2);
    let mut glpi = Rig::config("glpi-pilot");
    glpi["profile"] = json!("wapt");
    fs::write(&config, json!([glpi]).to_string()).unwrap();
    rig.run(&["products"], "", 2);
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn wapt_registration_checks_hash_and_preserves_existing_profile() {
    let rig = Rig::new();
    let file = rig.0.join("connexions.json");
    let original = fs::read(&file).unwrap();
    let request = Rig::config("Atelier");
    let input = format!("{request}\n");
    rig.run(&["bind-wapt"], &input, 5);
    assert_eq!(fs::read(&file).unwrap(), original);
    fs::remove_file(&file).unwrap();
    let mut bad = request;
    bad["sha256"] = json!("0".repeat(64));
    rig.run(&["bind-wapt"], &format!("{bad}\n"), 5);
    assert!(!file.exists());
    let result = rig.run(&["bind-wapt"], &input, 0);
    assert_eq!(
        result[0]["value"],
        json!({"configured":true,"connected":false})
    );
    let catalog = rig.run(&["catalog", "Atelier"], "", 0);
    assert_eq!(catalog[0]["value"]["commands"].as_array().unwrap().len(), 3);
    assert!(!result[0].to_string().contains("executable"));
}

#[test]
#[ignore = "Exécuter après cargo build --locked --examples, comme dans la CI"]
fn agent_proposes_a_cross_product_view_operator_picks_and_confirms() {
    let rig = Rig::new();
    fs::write(
        rig.0.join("moteur.json"),
        json!([Rig::config("Moteur")]).to_string(),
    )
    .unwrap();
    let replies = rig.run(
        &["session"],
        r#"link Exemple
link Atelier
new Exemple Atelier
{"op":"engine","mode":"private","confirmed":true}
{"op":"pilot","question":"Ouvre dans Exemple une rubrique de l’Atelier."}
wait
choose 2 1
wait
approve 3
wait
journal
quit
"#,
        0,
    );
    assert_eq!(replies[5]["value"]["state"], "choice");
    assert_eq!(
        replies[5]["value"]["choice"]["labels"],
        json!(["Matériel", "Retours"])
    );
    assert_eq!(replies[7]["value"]["state"], "review");
    assert_eq!(replies[7]["value"]["call"]["args"]["section"], "Retours");
    assert_eq!(replies[9]["value"]["state"], "done");
    assert!(
        replies[9]["value"]["answer"]
            .as_str()
            .unwrap()
            .contains("view.open")
    );
    assert_eq!(replies[10]["value"]["total"], 4);
    for reply in &replies[9..] {
        assert!(!reply.to_string().contains("Retours"))
    }
}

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
        let products = ["Exemple", "Atelier"].map(Self::config);
        fs::write(rig.0.join("connexions.json"), json!(products).to_string()).unwrap();
        rig
    }
    fn config(app: &str) -> Value {
        let target = Path::new(env!("CARGO_BIN_EXE_relais-assistant"))
            .parent()
            .unwrap();
        let path = target.join("examples").join(format!(
            "{}{}",
            app.to_lowercase(),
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

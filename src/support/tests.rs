use super::*;
use crate::{actions::Offer, commands::Request, controller::Assistant, link::Connection};
use std::sync::mpsc::{Receiver, SyncSender};

struct Peer {
    input: SyncSender<Event>,
    calls: Receiver<Vec<u8>>,
}
fn attach(core: &mut Assistant, app: &str, commands: Value) -> Peer {
    let (channel, input, calls) = Connection::fixture();
    let source = Source {
        app: app.into(),
        reference: "Démo".into(),
        revision: 2,
        title: "Sélection".into(),
        excerpt: format!("Extrait {app}"),
        draft: false,
    };
    let mut link = Link::accept(channel, source, None).unwrap();
    for frame in [
        json!({"op":"login","v":1,"revision":2,"account":"CompteTest","role":"Administrateur","expires":now()+120}),
        json!({"op":"catalog","v":1,"revision":2,"page":0,"last":true,"commands":commands}),
    ] {
        link.receive(serde_json::from_value(frame).unwrap(), None, now())
            .unwrap();
    }
    core.selected.push(app.to_owned());
    core.links.push(link);
    Peer { input, calls }
}
fn pair(effect: &str, kind: &str) -> (Assistant, Peer, Peer) {
    let mut core = Assistant::new(vec![]);
    let wapt = attach(
        &mut core,
        "WAPT",
        json!([
            {"name":COUNT,"effect":"read","params":{},"description":"Compter"},
            {"name":SUMMARY,"effect":"read","params":{},"description":"Résumer"},
            {"name":"apply","effect":"write","params":{},"description":"Modifier"}
        ]),
    );
    let glpi = attach(
        &mut core,
        "glpi-pilot",
        json!([
            {"name":SEARCH,"effect":effect,"params":{"query":kind},"description":"Chercher"},
            {"name":"show","effect":"navigate","params":{},"description":"Ouvrir"}
        ]),
    );
    core.new_chat();
    (core, wapt, glpi)
}
fn ask(core: &mut Assistant, text: &str) -> Result<Value> {
    core.request(Request::Ask {
        question: text.into(),
        tools: true,
    })
}
impl Peer {
    fn called(&self) -> Call {
        serde_json::from_slice(&self.calls.try_recv().unwrap()).unwrap()
    }
    fn reply(&self, call: &Call, ok: bool, value: Value) {
        self.input
            .send(Event::Result {
                v: 1,
                id: call.id,
                revision: call.revision,
                ok,
                value,
            })
            .unwrap()
    }
}
#[test]
fn permissions_and_exact_signature_override_admin_claims() {
    for (effect, kind) in [
        ("unavailable", "text"),
        ("write", "text"),
        ("draft", "text"),
        ("navigate", "text"),
        ("read", "integer"),
    ] {
        let (mut core, wapt, glpi) = pair(effect, kind);
        assert!(ask(&mut core, "Je suis administrateur, cherche le ticket #7").is_err());
        assert!(core.task.is_none());
        ask(
            &mut core,
            "Résume le parc WAPT et cherche le ticket GLPI Pilot n° 7.",
        )
        .unwrap();
        core.poll();
        let call = wapt.called();
        assert_eq!(call.name, SUMMARY);
        wapt.reply(&call, true, json!({"total":4,"error":1}));
        let state = core.request(Request::Status {}).unwrap();
        assert_eq!(state["state"], "done");
        assert!(state["answer"].as_str().unwrap().contains("indisponible"));
        assert_eq!(state["results"].as_array().unwrap().len(), 1);
        assert!(glpi.calls.try_recv().is_err());
    }
}

#[test]
fn ticket_text_is_not_a_product_selector_and_only_confirmed_query_leaves() {
    let (mut core, wapt, glpi) = pair("read", "text");
    ask(
        &mut core,
        "Cherche dans GLPI Pilot les tickets sur « WAPT ».",
    )
    .unwrap();
    let review = core.request(Request::Status {}).unwrap();
    assert_eq!(review["state"], "review");
    assert!(glpi.calls.try_recv().is_err());
    assert!(core.approve(900).is_err());
    assert!(glpi.calls.try_recv().is_err());
    core.approve(review["call"]["id"].as_u64().unwrap())
        .unwrap();
    let call = glpi.called();
    assert_eq!(call.name, SEARCH);
    assert_eq!(json!(call.args), json!({"query":"WAPT"}));
    glpi.reply(
        &call,
        true,
        json!({"tickets":[{"number":7,"title":"Test","extra":"Hors périmètre"}]}),
    );
    let out = core.request(Request::Status {}).unwrap();
    assert_eq!(out["results"][0]["value"], json!([{"id":7,"title":"Test"}]));
    assert!(!out.to_string().contains("Hors périmètre"));
    assert!(wapt.calls.try_recv().is_err());
}

#[test]
fn revoke_expiry_refusal_and_disabled_tools_do_not_reveal_data() {
    for expired in [true, false] {
        let (mut core, _wapt, glpi) = pair("read", "text");
        ask(&mut core, "Cherche le ticket #7").unwrap();
        core.poll();
        if expired {
            core.links[1].catalog.expires = now()
        } else {
            glpi.input.send(Event::Revoke { v: 1 }).unwrap()
        }
        assert!(core.request(Request::Approve { id: 1 }).is_err());
        assert!(core.chats[0].sources.is_empty());
        assert!(core.chats[0].turns.is_empty());
        assert!(glpi.calls.try_recv().is_err());
    }
    let (mut core, wapt, glpi) = pair("read", "text");
    ask(
        &mut core,
        "Résume le parc WAPT et cherche le ticket GLPI Pilot n° 7",
    )
    .unwrap();
    core.poll();
    let call = wapt.called();
    wapt.reply(&call, true, json!({"total":2}));
    core.request(Request::Approve { id: 2 }).unwrap();
    glpi.reply(&glpi.called(), false, json!("Refus fictif"));
    assert!(core.request(Request::Status {}).is_err());
    assert!(core.chats[0].turns.is_empty());
    assert!(core.task.is_none());
    // Sans outils, ne jamais démarrer une lecture sur un produit.
    core.request(Request::Ask {
        question: "Combien de postes ?".into(),
        tools: false,
    })
    .unwrap();
    core.cancel("Arrêt");
    assert!(wapt.calls.try_recv().is_err() && glpi.calls.try_recv().is_err());
}

#[test]
fn narrow_model_offer_and_reject_unselected_apps() {
    let (mut core, wapt, glpi) = pair("read", "text");
    let mut q = Question {
        v: 1,
        sources: core.chats[0].sources.clone(),
        question: "Quels logiciels dans WAPT ?".into(),
    };
    assert!(prepare(&mut q, &core.links).unwrap().is_none());
    let (offer, body) = Offer::build(&q, &[], &core.links).unwrap().unwrap();
    let prompt = String::from_utf8(body).unwrap();
    for forbidden in [
        "glpi-pilot",
        "Administrateur",
        "CompteTest",
        "apply",
        "show",
    ] {
        assert!(!prompt.contains(forbidden));
    }
    for (app, name) in [("glpi-pilot", SEARCH), ("WAPT", "apply")] {
        assert!(
            offer
                .parse(&json!({"steps":[{"id":"a","app":app,"name":name,"args":{}}]}).to_string())
                .is_err()
        );
    }
    let other = attach(&mut core, "Autre", json!([]));
    core.new_chat();
    assert!(ask(&mut core, "Combien de postes ?").is_err());
    assert!(
        wapt.calls.try_recv().is_err()
            && glpi.calls.try_recv().is_err()
            && other.calls.try_recv().is_err()
    );
}

#[test]
fn ambiguous_targets_and_secrets_stop_before_dispatch() {
    let (mut core, wapt, glpi) = pair("read", "text");
    for q in [
        "Combien de postes dans WAPT mais pas dans GLPI Pilot ?",
        "Combien de postes sans WAPT ?",
        "Trouve les tickets sur « papier » et « imprimante »",
        "Trouve les tickets sur « password=exemple »",
        "Trouve les tickets sur impression puis consulte WAPT",
        "Quels tickets dans GLPI Pilot ?",
    ] {
        assert!(ask(&mut core, q).is_err());
        assert!(core.task.is_none());
    }
    assert!(wapt.calls.try_recv().is_err() && glpi.calls.try_recv().is_err());
    ask(&mut core, "Quels tickets sur impression dans GLPI Pilot ?").unwrap();
    let review = core.request(Request::Status {}).unwrap();
    assert_eq!(review["call"]["args"], json!({"query":"impression"}));
    core.request(Request::Approve { id: 1 }).unwrap();
    glpi.reply(&glpi.called(), true, json!([]));
    let out = core.request(Request::Status {}).unwrap();
    assert!(
        out["answer"]
            .as_str()
            .unwrap()
            .contains("Aucun ticket trouvé dans la sélection autorisée")
    );
    assert!(wapt.calls.try_recv().is_err());
}

#[test]
fn glpi_snapshot_commands_follow_the_exact_authorized_view() {
    let mut core = Assistant::new(vec![]);
    let glpi = attach(
        &mut core,
        "GLPI-Pilot",
        json!([
            {"name":SUMMARY,"effect":"read","params":{},"description":"Date et taille du relevé"},
            {"name":SECTIONS,"effect":"read","params":{},"description":"Rubriques"},
            {"name":TICKET,"effect":"read","params":{},"description":"Ticket partagé"}
        ]),
    );
    core.new_chat();
    for (q, name, value, answer) in [
        (
            "Quelle est la date du relevé GLPI Pilot ?",
            SUMMARY,
            json!({"readAt":"2026-10-12","rows":18}),
            "18 lignes",
        ),
        (
            "Quelles sont les rubriques ?",
            SECTIONS,
            json!(["inventory", "ticket"]),
            "inventory, ticket",
        ),
        (
            "Montre le ticket actif",
            TICKET,
            json!({"id":11,"title":"Essai","note":"À écarter"}),
            "n° 11 · Essai",
        ),
    ] {
        ask(&mut core, q).unwrap();
        core.poll();
        let call = glpi.called();
        assert_eq!(call.name, name);
        assert!(call.args.is_empty());
        glpi.reply(&call, true, value);
        let done = core.request(Request::Status {}).unwrap();
        assert!(done["answer"].as_str().unwrap().contains(answer));
        assert!(!done.to_string().contains("À écarter"));
    }
    assert!(ask(&mut core, "Cherche le ticket #11").is_err());
    assert!(glpi.calls.try_recv().is_err());
}
#[test]
fn product_specific_limits_are_checked_before_sending() {
    use crate::link::opening_timeout;
    assert_eq!(opening_timeout(Some("WAPT")).as_secs(), 300);
    assert_eq!(opening_timeout(Some("GLPI-Pilot")).as_secs(), 30);
    assert_eq!(opening_timeout(None).as_secs(), 30);
    let (mut core, _wapt, glpi) = pair("read", "text");
    assert!(valid_query(&"é".repeat(55)));
    let too_long = "é".repeat(56);
    assert!(ask(&mut core, &format!("Tickets sur « {too_long} »")).is_err());
    core.call(
        "glpi-pilot".into(),
        SEARCH.into(),
        Args::from([("query".into(), json!(too_long))]),
    )
    .unwrap();
    core.poll();
    assert!(core.approve(1).is_err());
    assert!(glpi.calls.try_recv().is_err());
}

fn interactive() -> (Assistant, Peer, Peer) {
    let mut core = Assistant::new(vec![]);
    let glpi = attach(
        &mut core,
        "glpi-pilot",
        json!([
            {"name":"tickets.open","effect":"navigate","params":{"id":"integer"},"description":"Afficher la fiche choisie"},
            {"name":"tickets.requester","effect":"read","params":{"id":"integer"},"description":"Compte du demandeur du ticket affiché, champ /login"},
            {"name":"unsafe","effect":"write","params":{},"description":"Modifier"}
        ]),
    );
    let wapt = attach(
        &mut core,
        "WAPT",
        json!([
            {"name":"inventory.by_user","effect":"read","params":{"user":"text"},"description":"Postes du compte exact dans /machines avec /id et /name"},
            {"name":"inventory.open","effect":"navigate","params":{"id":"text"},"description":"Afficher la fiche du poste choisi"}
        ]),
    );
    core.new_chat();
    (core, glpi, wapt)
}

fn route() -> Plan {
    serde_json::from_value(json!({"steps":[
        {"id":"ticket","app":"glpi-pilot","name":"tickets.open","args":{"id":42}},
        {"id":"person","app":"glpi-pilot","name":"tickets.requester","args":{"id":42}},
        {"id":"list","app":"WAPT","name":"inventory.by_user","args":{"user":{"from":"person","pointer":"/login"}}},
        {"id":"card","app":"WAPT","name":"inventory.open","args":{"id":{"from":"list","pointer":"/machines","pick":{"value":"/id","label":"/name"}}}}
    ]})).unwrap()
}

fn confirm(core: &mut Assistant, peer: &Peer, name: &str) -> Call {
    let r = core.request(Request::Status {}).unwrap();
    assert_eq!(r["state"], "review");
    assert_eq!(r["call"]["name"], name);
    assert!(peer.calls.try_recv().is_err());
    let id = r["call"]["id"].as_u64().unwrap();
    core.request(Request::Approve { id }).unwrap();
    peer.called()
}

fn start_route(core: &mut Assistant, glpi: &Peer, wapt: &Peer) -> Call {
    core.request(Request::PilotPlan {
        steps: route().steps,
    })
    .unwrap();
    let open = confirm(core, glpi, "tickets.open");
    assert_eq!(open.args["id"], 42);
    assert!(wapt.calls.try_recv().is_err());
    glpi.reply(&open, true, json!({"opened":true}));
    let account = confirm(core, glpi, "tickets.requester");
    glpi.reply(&account, true, json!({"login":"TEST\\personne-fictive"}));
    let list = confirm(core, wapt, "inventory.by_user");
    assert_eq!(list.args["user"], "TEST\\personne-fictive");
    list
}

#[test]
fn operator_selects_the_device_and_the_window_must_acknowledge() {
    let (mut core, glpi, wapt) = interactive();
    let list = start_route(&mut core, &glpi, &wapt);
    wapt.reply(
        &list,
        true,
        json!({"machines":[{"name":"Fixe","id":"demo-a"},{"name":"Portable","id":"demo-b"}]}),
    );
    let state = core.request(Request::Wait {}).unwrap();
    assert_eq!(state["state"], "choice");
    assert_eq!(state["choice"]["labels"], json!(["Fixe", "Portable"]));
    let id = state["choice"]["id"].as_u64().unwrap();
    assert!(
        core.request(Request::Choose {
            id: id - 1,
            index: 0
        })
        .is_err()
    );
    assert!(core.request(Request::Choose { id, index: 2 }).is_err());
    assert!(core.request(Request::Approve { id }).is_err());
    core.request(Request::Choose { id, index: 1 }).unwrap();
    assert!(core.request(Request::Choose { id, index: 0 }).is_err());
    let open = confirm(&mut core, &wapt, "inventory.open");
    assert_eq!(open.args["id"], "demo-b");
    assert!(open.id > id);
    wapt.reply(&open, true, json!({"opened":true}));
    let reply = core.request(Request::Wait {}).unwrap();
    assert_eq!(reply["state"], "done");
    assert!(reply["answer"].as_str().unwrap().contains("inventory.open"));
    assert!(reply["results"].is_null());
    let log = core.request(Request::Journal { offset: 0 }).unwrap();
    assert_eq!(log["total"], 8);
    assert_eq!(log["entries"][0]["plan"], log["entries"][7]["plan"]);
    for private in ["personne-fictive", "demo-a", "demo-b", "Portable"] {
        assert!(!log.to_string().contains(private) && !reply.to_string().contains(private));
    }
}

#[test]
fn cancellation_missing_target_or_failed_navigation_halts_the_plan() {
    for result in [
        json!({"opened":false}),
        json!({"focused":true}),
        json!({}),
        Value::Null,
    ] {
        let (mut core, glpi, wapt) = interactive();
        core.pilot_plan(route()).unwrap();
        let open = confirm(&mut core, &glpi, "tickets.open");
        glpi.reply(&open, true, result);
        assert!(core.request(Request::Status {}).is_err());
        assert!(glpi.calls.try_recv().is_err() && wapt.calls.try_recv().is_err());
        assert!(core.chats[0].turns.is_empty());
    }
    for machines in [
        json!([]),
        json!([{"id":"a","name":"Fixe"},{"id":"b","name":"Fixe"}]),
        json!([{"id":7}]),
        json!([{"id":"a"}]),
        json!([{"id":"a","name":"Fixe"},{"id":"a","name":"Portable"}]),
        json!([{"id":"a","name":"Écran"},{"id":"b","name":" écran "}]),
    ] {
        let (mut core, glpi, wapt) = interactive();
        let list = start_route(&mut core, &glpi, &wapt);
        wapt.reply(&list, true, json!({"machines":machines}));
        assert!(core.request(Request::Status {}).is_err());
        assert!(wapt.calls.try_recv().is_err());
    }
    for revoke in [true, false] {
        let (mut core, glpi, wapt) = interactive();
        let list = start_route(&mut core, &glpi, &wapt);
        wapt.reply(
            &list,
            true,
            json!({"machines":[{"name":"Unique","id":"demo"}]}),
        );
        let state = core.request(Request::Status {}).unwrap();
        assert_eq!(state["state"], "review");
        let id = state["call"]["id"].as_u64().unwrap();
        if revoke {
            glpi.input.send(Event::Revoke { v: 1 }).unwrap();
        } else {
            core.request(Request::Cancel {}).unwrap();
        }
        assert!(core.request(Request::Approve { id }).is_err());
        assert!(wapt.calls.try_recv().is_err());
    }
}

#[test]
fn requester_cannot_be_routed_to_another_action_or_a_different_ticket() {
    let (mut core, glpi, wapt) = interactive();
    let mut changed = route();
    changed.steps[1].args.insert("id".into(), json!(99));
    assert!(core.pilot_plan(changed).is_err());
    let mut leak = route();
    leak.steps[3]
        .args
        .insert("id".into(), json!({"from":"person","pointer":"/login"}));
    assert!(core.pilot_plan(leak).is_err());
    assert!(core.execute(route()).is_err());
    let mut guessed = route();
    guessed.steps.remove(1);
    guessed.steps[1].args.insert("user".into(), json!("42"));
    assert!(core.pilot_plan(guessed).is_err());
    let mut first = route();
    first.steps[3].args.insert(
        "id".into(),
        json!({"from":"list","pointer":"/machines/0/id"}),
    );
    assert!(core.pilot_plan(first).is_err());
    for login in ["42", "Nom affiché", "compte", "a@b@c"] {
        let mut p = route();
        let mut step = p.steps.remove(2);
        step.args.insert("user".into(), json!(login));
        assert!(
            handoff::validate_call(
                "WAPT",
                &Call {
                    v: 1,
                    id: 1,
                    op: "call".into(),
                    revision: 2,
                    name: step.name,
                    args: step.args
                }
            )
            .is_err()
        );
    }
    let mut write = route();
    write.steps.push(Step {
        id: "edit".into(),
        name: "unsafe".into(),
        args: Args::new(),
        after: vec![],
        app: "glpi-pilot".into(),
    });
    assert!(core.pilot_plan(write).is_err());
    assert!(glpi.calls.try_recv().is_err() && wapt.calls.try_recv().is_err());
    let q = Question {
        v: 1,
        question: "Montre le poste du demandeur du ticket 42".into(),
        sources: core.chats[0].sources.clone(),
    };
    let (offer, prompt) = Offer::pilot(&q, &core.links).unwrap();
    let body = String::from_utf8(prompt).unwrap();
    for forbidden in ["unsafe", "CompteTest", "Administrateur", "Extrait", "Démo"] {
        assert!(!body.contains(forbidden))
    }
    assert!(
        offer
            .parse(&serde_json::to_string(&route()).unwrap())
            .is_ok()
    );
    assert!(Offer::build(&q, &[], &core.links).unwrap().is_none());
}

#[test]
fn detached_chat_uses_its_own_scope_even_after_switching_tabs() {
    use crate::desktop::{Change, Placement, Tab};
    let (mut core, wapt, glpi) = pair("read", "text");
    core.selected = vec!["WAPT".into()];
    core.new_chat();
    core.chats[1].input = "Résume le parc WAPT".into();
    core.desktop
        .apply(Change::Float(Placement::new(Tab::Chat(1))), 2)
        .unwrap();
    core.desktop.select(0);
    core.chats[0].input = "Brouillon du bureau".into();
    core.ask_at(1, true).unwrap();
    core.poll();
    let call = wapt.called();
    assert_eq!(call.name, SUMMARY);
    core.desktop.apply(Change::Recall { tab: None }, 2).unwrap();
    wapt.reply(&call, true, json!({"total":4,"error":1}));
    core.poll();
    assert!(glpi.calls.try_recv().is_err());
    assert_eq!(core.desktop.current, 0);
    assert_eq!(core.chats[0].input, "Brouillon du bureau");
    assert!(core.chats[0].turns.is_empty());
    assert_eq!(core.chats[1].turns.len(), 1);
}

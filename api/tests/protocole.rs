use relais_api::{plan::Plan, *};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn event(value: Value) -> Event {
    read(&mut format!("{value}\n").as_bytes()).unwrap()
}
fn login() -> Event {
    event(json!({"v":1,"op":"login","revision":7,"account":"Démo","role":"Essai","expires":200}))
}
fn page(index: u32, last: bool) -> Event {
    event(
        json!({"v":1,"op":"catalog","revision":7,"page":index,"last":last,"commands":[
            {"name":"inventory.count","description":"Compter","effect":"read","params":{}},
            {"name":"combine","description":"Préparer","effect":"draft",
             "params":{"count":"integer","exact":"boolean","title":"text"}},
            {"name":"hidden","description":"Indisponible","effect":"unavailable","params":{}}
        ]}),
    )
}
fn ready() -> Catalog {
    let mut c = Catalog::default();
    c.receive(7, 100, login()).unwrap();
    c.receive(7, 100, page(0, true)).unwrap();
    c
}
fn reply(id: u64, value: Value) -> Event {
    event(json!({"op":"result","v":1,"revision":7,"ok":true,"id":id,"value":value}))
}

#[test]
fn login_pages_and_invalidation() {
    let mut c = Catalog::default();
    assert!(c.receive(7, 100, page(0, true)).is_err());
    assert!(c.receive(6, 100, login()).is_err());
    assert!(c.receive(7, 200, login()).is_err());
    for bad in [
        page(2, true),
        page(1, true),
        login(),
        Event::Revoke { v: 1 },
    ] {
        c.receive(7, 100, login()).unwrap();
        c.receive(7, 100, page(0, false)).unwrap();
        assert_eq!(c.commands(100).count(), 0);
        assert!(c.get(100, "inventory.count").is_err());
        assert!(c.receive(7, 100, bad).is_err());
        assert!(!c.active(100));
        assert!(c.account.is_empty());
    }
    c.receive(7, 100, login()).unwrap();
    c.receive(7, 100, page(0, false)).unwrap();
    c.receive(
        7,
        100,
        event(json!({"v":1,"op":"catalog","revision":7,"page":1,"last":true,"commands":[]})),
    )
    .unwrap();
    assert!(c.ready(199));
    assert_eq!(
        missing(["hidden", "absent", "inventory.count"], &c, 199),
        ["absent", "hidden"].into()
    );
    assert!(!c.ready(200));
    assert!(c.receive(7, 199, page(1, true)).is_err());
    assert!(!c.active(199));
}

#[test]
fn strict_arguments_and_replay_protection() {
    let mut c = ready();
    let mut call: Call = serde_json::from_value(
        json!({"v":1,"op":"call","id":1,"revision":7,"name":"combine",
         "args":{"count":0,"exact":false,"title":"Essai"}}),
    )
    .unwrap();
    for (name, bad) in [
        ("count", json!(1.2)),
        ("title", json!("  ")),
        ("exact", json!(0)),
        ("extra", json!(true)),
    ] {
        let mut wrong = call.clone();
        wrong.args.insert(name.into(), bad);
        assert!(c.reserve(&wrong, 7, 100).is_err());
    }
    assert!(c.reserve(&call, 8, 100).is_err());
    assert!(c.reserve(&call, 7, 200).is_err());
    assert_eq!(c.reserve(&call, 7, 100), Ok(Effect::Draft));
    assert!(c.reserve(&call, 7, 100).is_err());
    call.id = 2;
    call.args.insert("title".into(), json!("\n".repeat(9000)));
    assert!(call.line().is_err());
    for raw in [
        r#"{"op":"login","v":1,"revision":7,"account":"A","role":"B","expires":200,"password":"x"}"#,
        r#"{"op":"result","v":1,"revision":7,"id":1,"ok":true,"value":null,"other":true}"#,
        r#"{"op":"run","v":1}"#,
    ] {
        assert!(read::<Event>(&mut format!("{raw}\n").as_bytes()).is_err());
    }
}

fn steps() -> Value {
    json!({"steps":[
        {"id":"a","app":"A","name":"inventory.count","args":{}},
        {"id":"b","app":"B","name":"inventory.count","args":{},"after":[]},
        {"id":"c","app":"A","name":"combine","after":["a"],"args":{
            "count":{"from":"b","pointer":"/x~1y/~0/0"},"exact":false,"title":"Essai"
        }}
    ]})
}
fn plan(v: Value) -> Plan {
    serde_json::from_value(v).unwrap()
}

#[test]
fn parallel_products_wait_for_typed_results() {
    let (a, b) = (ready(), ready());
    let mut run = plan(steps())
        .start(&BTreeMap::from([("A".into(), &a), ("B".into(), &b)]), 100)
        .unwrap();
    assert_eq!(
        run.next("A", &a, 100, 1).unwrap().unwrap().name,
        "inventory.count"
    );
    assert!(run.next("A", &a, 100, 2).unwrap().is_none());
    assert!(run.next("B", &b, 100, 2).unwrap().is_some());
    run.accept("A", &a, 100, reply(1, json!(0))).unwrap();
    assert!(run.next("A", &a, 100, 3).unwrap().is_none());
    run.accept("B", &b, 100, reply(2, json!({"x/y":{"~":[12]}})))
        .unwrap();
    let call = run.next("A", &a, 100, 3).unwrap().unwrap();
    assert_eq!(call.args["count"], 12);
    assert_eq!(call.args["exact"], false);
    assert!(!run.finished());
    run.accept("A", &a, 100, reply(3, json!(true))).unwrap();
    assert!(run.finished());
    assert_eq!(run.results()["c"], true);
    assert!(run.accept("A", &a, 100, reply(3, json!(true))).is_err());
    assert!(run.results().is_empty());
}

#[test]
fn reject_entire_invalid_plan_before_first_call() {
    let c = ready();
    let catalogs = BTreeMap::from([("A".into(), &c), ("B".into(), &c)]);
    for (pointer, value) in [
        ("/steps/2/args/count/from", json!("c")),
        ("/steps/2/args/count/pointer", json!("/bad~2")),
        ("/steps/2/args/count/pointer", json!("bad")),
        ("/steps/1/id", json!("a")),
        ("/steps/1/after", json!(["c"])),
        ("/steps/1/app", json!("C")),
        ("/steps/1/name", json!("hidden")),
        ("/steps/1/name", json!("exec")),
        ("/steps/2/args", json!({})),
        ("/steps/2/args/exact", json!("false")),
    ] {
        let mut v = steps();
        *v.pointer_mut(pointer)
            .unwrap_or_else(|| panic!("{pointer}")) = value;
        assert!(plan(v).start(&catalogs, 100).is_err(), "{pointer}");
    }
    assert!(plan(steps()).start(&catalogs, 200).is_err());
    assert!(plan(json!({"steps":[]})).start(&catalogs, 100).is_err());
}
#[test]
fn failed_late_or_incompatible_results_erase_prior_values() {
    let c = ready();
    let catalogs = BTreeMap::from([("A".into(), &c), ("B".into(), &c)]);
    for (time, event) in [
        (200, reply(2, json!(0))),
        (100, reply(3, json!(0))),
        (
            100,
            Event::Result {
                v: 1,
                id: 2,
                revision: 7,
                ok: false,
                value: Value::Null,
            },
        ),
        (100, Event::Revoke { v: 1 }),
        (100, reply(2, json!({"x/y":{"~":["12"]}}))),
    ] {
        let mut run = plan(steps()).start(&catalogs, 100).unwrap();
        run.next("A", &c, 100, 1).unwrap();
        run.next("B", &c, 100, 2).unwrap();
        run.accept("A", &c, 100, reply(1, json!(0))).unwrap();
        if run.accept("B", &c, time, event).is_ok() {
            assert!(run.next("A", &c, 100, 3).is_err());
        }
        assert!(run.results().is_empty());
        assert!(run.next("A", &c, 100, 4).is_err());
    }
}

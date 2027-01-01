use super::*;
use controls::DispositionStage::*;
use governance_tests::{document, founded};
pub(crate) const OWNER: &str = "80000000-0000-4000-8000-000000000001";
const APPROVER: &str = "80000000-0000-4000-8000-000000000006";
const OTHER: &str = "80000000-0000-4000-8000-000000000007";
const DEPUTY: &str = "80000000-0000-4000-8000-000000000008";
fn grant(key: &str, subject: &str, role: &str) -> Value {
    json!({"key":key,"subject":subject,"role":role,"objects":(1..=24).map(|n|format!("order-{n}")).collect::<Vec<_>>(),"amountMinor":100,"from":100,"until":4102444800u64,"delegate":true,"need":{"scope":"orders"}})
}
pub(crate) fn matrix() -> Value {
    let mut doc = document(1);
    doc["articles"].as_array_mut().unwrap().push(json!({"key":"order","level":"charter","action":"order","text":"Routine internal orders","source":"test","owner":OWNER,"limit":"delegable","assembly":"council"}));
    doc["controls"] = json!({"officers":[OTHER],"rules":[{"action":"order","obligation":"internal","lowImpact":true,"reversible":true,"separate":true,"review":false,"perItem":10,"total":200,"emergencyMax":25,
       "grants":[grant("maker",OWNER,"handle"),grant("self",OWNER,"approve"),grant("boss",APPROVER,"approve"),grant("audit",OTHER,"review"),grant("help",DEPUTY,"consult"),grant("cc",DEPUTY,"inform")]}]});
    doc
}
pub(crate) fn process(grant: &str, n: u32) -> Value {
    json!({"kind":"process","action":"order","grant":grant,"entries":[{"object":format!("order-{n}"),"amountMinor":10}]})
}
fn apply(w: &mut Workspace, who: &str, at: u64, action: Value) -> Outcome<Receipt> {
    let cmd = ControlCommand {
        expected_revision: w.revision,
        edition: w.governance.effective(at).unwrap().version,
        need: DutyNeed {
            scope: "orders".into(),
            ..Default::default()
        },
        action: serde_json::from_value(action).unwrap(),
    };
    w.control(
        who,
        "member",
        cmd,
        DutyFacts {
            chart: None,
            staffing: None,
            present: true,
        },
        at,
    )
}
#[test]
fn actor_and_ancestor_separation_is_per_object() {
    let mut d = matrix();
    d["controls"]["rules"][0]["review"] = json!(true);
    let mut w = founded(d);
    assert!(apply(&mut w, OWNER, 110, process("self", 1)).is_err());
    for k in ["help", "cc"] {
        assert!(apply(&mut w, DEPUTY, 110, process(k, 1)).is_err())
    }
    apply(&mut w, OWNER, 110, process("maker", 1)).unwrap();
    let before = w.controls.clone();
    for (who, g) in [(OWNER, "self"), (OWNER, "boss"), (OTHER, "audit")] {
        let r = apply(&mut w, who, 111, process(g, 1)).unwrap_err();
        println!("control conflict {g} {r:?}");
        assert_eq!(before, w.controls);
    }
    assert_eq!(before.cases[0].stage, AwaitApproval);
    apply(&mut w, APPROVER, 112, process("boss", 1)).unwrap();
    assert_eq!(w.controls.cases[0].stage, AwaitReview);
    apply(&mut w, OTHER, 113, process("audit", 1)).unwrap();
    assert_eq!(w.controls.cases[0].stage, Authorized);
    assert!(apply(&mut w, OWNER, 114, process("maker", 1)).is_err());
    println!(
        "control decision {}",
        serde_json::to_string(&w.controls).unwrap()
    )
}

#[test]
fn delegation_is_intersection_no_cycles_or_expired_deputy() {
    let mut draft = matrix();
    let g = &mut draft["controls"]["rules"][0]["grants"];
    g[2]["amountMinor"] = json!(10);
    g[2]["until"] = json!(180);
    g[2]["objects"] = json!(["order-1", "order-2", "order-4"]);
    g[3] = grant("temp", OTHER, "approve");
    g[3]["via"] = json!("boss");
    g[3]["from"] = json!(115);
    g[4] = grant("sub", DEPUTY, "approve");
    g[4]["via"] = json!("temp");
    g[4]["until"] = json!(160);
    for (key, value) in [("via", json!("sub")), ("delegate", json!(false))] {
        let mut bad = draft.clone();
        bad["controls"]["rules"][0]["grants"][2][key] = value;
        assert!(serde_json::from_value::<Charter>(bad)
            .unwrap()
            .charter_valid(OWNER)
            .is_err())
    }
    let mut w = founded(draft);
    for n in 1..=3 {
        apply(&mut w, OWNER, 110, process("maker", n)).unwrap();
    }
    for (at, n) in [(114, 1), (160, 1), (125, 3), (180, 2)] {
        assert!(apply(&mut w, DEPUTY, at, process("sub", n)).is_err());
    }
    let mut p = process("maker", 4);
    p["entries"][0]["amountMinor"] = json!(11);
    apply(&mut w, OWNER, 110, p.clone()).unwrap();
    p["grant"] = json!("sub");
    assert!(apply(&mut w, DEPUTY, 121, p).is_err());
    apply(&mut w, DEPUTY, 159, process("sub", 1)).unwrap();
    let first = w.controls.cases[0].clone();
    assert_eq!(first.steps[1].chain.len(), 3);
    assert!(apply(&mut w, DEPUTY, 160, process("sub", 2)).is_err());
    apply(&mut w, APPROVER, 160, process("boss", 2)).unwrap();
    assert_eq!(first, w.controls.cases[0]);
    println!("delegation {}", serde_json::to_string(&first).unwrap())
}

#[test]
fn inactive_position_and_mismatched_chart_freeze_the_unfinished_step() {
    let mut d = matrix();
    let need = json!({"scope":"orders","workspace":"w","agent":"worker","position":"lead","node":"office","edge":"reports","version":5});
    d["controls"]["rules"][0]["grants"][2]["need"] = need.clone();
    let mut w = founded(d);
    for n in [1, 2] {
        apply(&mut w, OWNER, 110, process("maker", n)).unwrap();
    }
    assert!(apply(&mut w, APPROVER, 111, process("boss", 1)).is_err());
    for (n, chart, staffing, present, pass) in [
        (1, 4, Some(3), true, false),
        (1, 5, None, true, false),
        (1, 5, Some(3), true, true),
        (2, 5, Some(4), false, false),
    ] {
        let cmd = ControlCommand {
            expected_revision: w.revision,
            edition: 4,
            need: serde_json::from_value(need.clone()).unwrap(),
            action: serde_json::from_value(process("boss", n)).unwrap(),
        };
        assert_eq!(
            w.control(
                APPROVER,
                "admin",
                cmd,
                DutyFacts {
                    chart: Some(chart),
                    staffing,
                    present
                },
                115
            )
            .is_ok(),
            pass
        )
    }
    assert_eq!(w.controls.cases[0].steps[1].facts.staffing, Some(3));
    assert_eq!(w.controls.cases[1].stage, AwaitApproval)
}

#[test]
fn batch_waits_on_item_twenty_one_and_preserves_the_entire_prior_batch() {
    let mut d = matrix();
    d["controls"]["rules"][0]["separate"] = json!(false);
    let mut w = founded(d);
    let mut batch = process("maker", 1);
    batch["entries"] = json!((1..=21)
        .map(|n| process("maker", n)["entries"][0].clone())
        .collect::<Vec<_>>());
    let mut bad = batch.clone();
    bad["entries"][20]["object"] = json!("foreign");
    assert!(apply(&mut w, OWNER, 114, bad).is_err());
    assert!(w.controls.cases.is_empty());
    apply(&mut w, OWNER, 115, batch).unwrap();
    let items = &w.controls.cases;
    assert_eq!(items.len(), 21);
    assert!(items[..20]
        .iter()
        .all(|c| c.stage == Authorized && c.steps.len() == 1));
    assert_eq!(items[20].stage, AwaitApproval);
    println!(
        "batch {:?}",
        items
            .iter()
            .map(|c| (&c.item.object, c.stage))
            .collect::<Vec<_>>()
    );
    assert!(apply(&mut w, OWNER, 116, process("self", 21)).is_err());
    apply(&mut w, APPROVER, 116, process("boss", 21)).unwrap();
    let exception = json!({"kind":"emergency","action":"order","subject":OWNER,"object":"order-22","reason":"recall","amountMinor":11,"until":135});
    for (k, v) in [
        ("amountMinor", json!(26)),
        ("reason", json!(" ")),
        ("until", json!(120)),
        ("amountMinor", json!(0)),
    ] {
        let mut bad = exception.clone();
        bad[k] = v;
        assert!(apply(&mut w, OTHER, 120, bad).is_err())
    }
    assert!(apply(&mut w, OWNER, 120, exception.clone()).is_err());
    let id = apply(&mut w, OTHER, 120, exception).unwrap().revision;
    let mut p = process("maker", 22);
    p["entries"][0]["emergency"] = json!(id);
    assert!(apply(&mut w, OWNER, 135, p.clone()).is_err());
    apply(&mut w, OWNER, 134, p.clone()).unwrap();
    p["entries"][0]["object"] = json!("order-23");
    assert!(apply(&mut w, OWNER, 134, p).is_err());
    assert_eq!(w.controls.cases.last().unwrap().stage, Authorized)
}
#[test]
fn external_obligations_never_become_a_fulfilment_receipt() {
    for (kind, limit, stage) in [
        ("signature", "qualified", Handoff),
        ("medical", "delegable", Handoff),
        ("delivery", "delegable", Handoff),
        ("internal", "prohibited", Prohibited),
    ] {
        let mut doc = matrix();
        if limit != "delegable" {
            doc["articles"][5]["limit"] = json!(limit);
            doc["articles"][5]["assembly"] = Value::Null;
        }
        doc["controls"]["rules"][0]["obligation"] = json!(kind);
        doc["controls"]["rules"][0]["separate"] = json!(false);
        let mut w = founded(doc);
        apply(&mut w, OWNER, 110, process("maker", 1)).unwrap();
        assert_eq!(w.controls.cases[0].stage, stage);
        assert!(apply(&mut w, APPROVER, 111, process("boss", 1)).is_err());
        println!("{kind} {limit} {:?}", w.controls.cases[0].stage)
    }
}

#[test]
fn separate_stops_require_the_current_inventory_and_retain_risk_disposition() {
    let mut w = founded(matrix());
    apply(&mut w, OWNER, 110, process("maker", 1)).unwrap();
    let stop = |target: Value| json!({"kind":"stop","target":target,"reason":"freeze"});
    let resume = |id: i64, open: Value| json!({"kind":"resume","stop":id,"disposition":"Reconcile by original key","open":open});
    for target in [
        json!({"kind":"employee","agent":OWNER}),
        json!({"kind":"flow","flow":"order"}),
        json!({"kind":"company"}),
    ] {
        assert!(apply(&mut w, OWNER, 110, stop(target.clone())).is_err());
        let id = apply(&mut w, OTHER, 110, stop(target.clone()))
            .unwrap()
            .revision;
        assert!(w.controls.halted("order", None));
        assert_eq!(
            w.controls.halted("other", Some(APPROVER)),
            target["kind"] == "company"
        );
        assert!(apply(&mut w, OWNER, 111, process("maker", 2)).is_err());
        assert!(apply(&mut w, OTHER, 111, resume(id, json!([]))).is_err());
        apply(
            &mut w,
            OTHER,
            112,
            resume(id, json!(["case:order:order-1"])),
        )
        .unwrap();
        assert!(!w.controls.halted("order", None));
    }
    println!("stop timeline {:?}", w.controls.stops);
}

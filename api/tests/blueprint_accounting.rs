use super::*;
use controls_tests::OWNER;
use governance_tests::{founded, R};
const THIRD: &str = "80000000-0000-4000-8000-000000000006";

pub(crate) fn rules() -> Value {
    let mut d = strategy_tests::mandate();
    for k in ["key", "action"] {
        d["articles"][5][k] = json!("journal")
    }
    let rule = &mut d["controls"]["rules"][0];
    rule["action"] = json!("journal");
    rule["separate"] = json!(true);
    let grant = |name: &str, actor: &str, role: &str| json!({"key":name,"subject":actor,"role":role,"objects":["2027"],"amountMinor":10000,"from":100,"until":4102444800u64,"delegate":false,"need":{"scope":"journal"}});
    rule["grants"] = json!([
        grant("maker", OWNER, "handle"),
        grant("self", OWNER, "approve"),
        grant("checker", R, "approve"),
        grant("controller", R, "review"),
        grant("audit", THIRD, "review")
    ]);
    d
}
pub(crate) fn source(currency: &str, amount: u64) -> [Value; 3] {
    let mut g = tests::graph();
    g["objects"][0]["fields"].as_array_mut().unwrap().push(json!({"key":"price","label":"Contract amount","required":true,"fieldType":{"kind":"money","currency":currency}}));
    [
        json!({"kind":"draft","definition":g}),
        json!({"kind":"publish","draft":5}),
        json!({"kind":"create","version":6,"record":{"object":"brief","values":{"title":"Contract","price":{"minor":amount.to_string(),"currency":currency}}}}),
    ]
}
pub(crate) fn settings(bps: u32) -> Value {
    json!({"kind":"configure","settings":{"currency":"USD","basis":"Monthly delivery backed by record","centers":["ops"],"taxBps":bps,"cash":"101","receivable":"102","liability":"201","revenue":"301","tax":"202","loss":"401"}})
}
pub(crate) fn sale() -> Value {
    json!({"kind":"sale","field":"price","gross":1200,"currency":"USD","discount":0,"numerator":1,"denominator":1,"periods":12,"obligation":"monthly service","prepaid":true})
}
pub(crate) fn prepare(instance: &str, event: &str, month: u32, entry: Value) -> Value {
    json!({"kind":"prepare","input":{"event":event,"month":month,"object":"brief","center":"ops","chart":8,"version":6,"instance":instance,"evidence":format!("receipt-{event}"),"entry":entry}})
}
pub(crate) fn decide(id: i64) -> Value {
    json!({"kind":"decide","voucher":id,"accept":true,"evidence":"reconciled"})
}
pub(super) fn apply(w: &mut Workspace, subject: &str, action: Value) -> Outcome<Receipt> {
    let c = JournalCommand {
        expected_revision: w.revision,
        year: 2027,
        edition: 4,
        action: serde_json::from_value(action).unwrap(),
    };
    w.adjust_journal(subject, "member", c, 130)
}
fn init(d: Value, code: &str, gross: u64, tax: u32) -> (Workspace, String) {
    let mut w = founded(d);
    for c in source(code, gross) {
        w.apply(
            OWNER,
            serde_json::from_value(json!({"expectedRevision":w.revision,"change":c})).unwrap(),
        )
        .unwrap();
    }
    apply(&mut w, R, settings(tax)).unwrap();
    let id = w.instances[0].id.clone();
    (w, id)
}
pub(super) fn post(w: &mut Workspace, cmd: Value) -> i64 {
    let id = apply(w, OWNER, cmd).unwrap().revision;
    apply(w, R, decide(id)).unwrap();
    id
}
#[test]
fn missing_or_unbalanced_evidence_never_posts_and_closed_period_is_frozen() {
    let (mut w, id) = init(rules(), "USD", 1200, 0);
    let valid = prepare(&id, "order", 1, sale());
    for (key, value) in [
        ("/input/evidence", json!(" ")),
        ("/input/entry/gross", json!(1100)),
        ("/input/entry/currency", json!("EUR")),
        ("/input/entry/denominator", json!(0)),
        ("/input/entry/obligation", json!("")),
        ("/input/entry/periods", json!(13)),
        ("/input/instance", json!("foreign")),
        ("/input/version", json!(7)),
        ("/input/month", json!(0)),
        ("/input/center", json!("other")),
    ] {
        let mut v = valid.clone();
        *v.pointer_mut(key).unwrap() = value;
        println!(
            "journal refused {key} {:?}",
            apply(&mut w, OWNER, v).unwrap_err()
        );
        assert_eq!(w.revision, 8)
    }
    let close = json!({"kind":"close","month":1,"evidence":"approved"});
    apply(&mut w, OWNER, valid.clone()).unwrap();
    assert!(apply(&mut w, R, close.clone()).is_err());
    assert!(apply(&mut w, OWNER, decide(9)).is_err());
    assert_eq!(w.journals[0].trial_balance().unwrap().1, 0);
    let mut bad = w.clone();
    bad.journals[0].vouchers[0].lines[0].debit -= 1;
    assert!(matches!(
        apply(&mut bad, R, decide(9)),
        Err(Failure::Conflict("journal_unbalanced"))
    ));
    apply(&mut w, R, decide(9)).unwrap();
    assert!(apply(&mut w, R, decide(9)).is_err());
    assert!(apply(&mut w, OWNER, valid).is_err());
    assert!(apply(&mut w, OWNER, prepare(&id, "another", 1, sale())).is_err());
    assert!(apply(&mut w, R, close.clone()).is_err());
    let deliver = json!({"kind":"deliver","sale":9});
    assert!(apply(&mut w, OWNER, prepare(&id, "future", 2, deliver.clone())).is_err());
    post(&mut w, prepare(&id, "first", 1, deliver.clone()));
    assert!(apply(
        &mut w,
        OWNER,
        prepare(&id, "same-period", 1, deliver.clone())
    )
    .is_err());
    apply(&mut w, R, close).unwrap();
    assert!(matches!(
        apply(
            &mut w,
            OWNER,
            prepare(&id, "undo", 1, json!({"kind":"reverse","original":11}))
        ),
        Err(Failure::Conflict("journal_period"))
    ));
    let j = &w.journals[0];
    let d = j.schedule(9).unwrap();
    assert_eq!(
        (d.recognized, d.remaining, d.cash, d.receivable),
        (100, 1100, 1200, 0)
    );
    let (_, dr, cr) = j.trial_balance().unwrap();
    assert_eq!((dr, cr), (1300, 1300));
    println!("deferred {}", serde_json::to_string(&d).unwrap());
    for month in 2..=12 {
        post(
            &mut w,
            prepare(&id, &format!("month{month}"), month, deliver.clone()),
        );
    }
    let d = w.journals[0].schedule(9).unwrap();
    assert_eq!((d.recognized, d.remaining, d.cash), (1200, 0, 1200));
}
#[test]
fn half_up_foreign_discount_tax_partial_return_collections_bad_debt_and_reversal() {
    let (mut w, id) = init(rules(), "EUR", 111, 1000);
    let mut item = sale();
    for (k, v) in [
        ("gross", json!(111)),
        ("discount", json!(10)),
        ("currency", json!("EUR")),
        ("numerator", json!(3)),
        ("denominator", json!(2)),
        ("prepaid", json!(false)),
        ("periods", json!(3)),
    ] {
        item[k] = v
    }
    let root = post(&mut w, prepare(&id, "invoice", 1, item));
    assert_eq!(root, 9);
    let d = w.journals[0].schedule(root).unwrap();
    assert_eq!((d.net, d.tax, d.receivable, d.cash), (152, 15, 167, 0));
    let delivery = post(
        &mut w,
        prepare(&id, "work", 1, json!({"kind":"deliver","sale":9})),
    );
    assert_eq!(w.journals[0].schedule(root).unwrap().recognized, 51);
    post(
        &mut w,
        prepare(
            &id,
            "return",
            1,
            json!({"kind":"return","sale":9,"amount":20}),
        ),
    );
    post(
        &mut w,
        prepare(
            &id,
            "cash",
            1,
            json!({"kind":"collect","sale":9,"amount":100}),
        ),
    );
    let loss = post(
        &mut w,
        prepare(
            &id,
            "loss",
            1,
            json!({"kind":"badDebt","sale":9,"amount":45}),
        ),
    );
    let d = w.journals[0].schedule(root).unwrap();
    assert_eq!(
        (
            d.net,
            d.tax,
            d.returned,
            d.recognized,
            d.remaining,
            d.cash,
            d.receivable,
            d.bad_debt
        ),
        (152, 13, 20, 31, 101, 100, 0, 45)
    );
    println!("foreign adjustments {}", serde_json::to_string(&d).unwrap());
    for entry in [
        json!({"kind":"reverse","original":delivery}),
        json!({"kind":"badDebt","sale":9,"amount":1}),
        json!({"kind":"return","sale":9,"amount":32}),
    ] {
        assert!(apply(&mut w, OWNER, prepare(&id, "invalid", 1, entry)).is_err())
    }
    let reverse = json!({"kind":"reverse","original":loss});
    post(&mut w, prepare(&id, "undo", 1, reverse.clone()));
    assert!(apply(&mut w, OWNER, prepare(&id, "undo-again", 1, reverse)).is_err());
    let book = &w.journals[0];
    let d = book.schedule(root).unwrap();
    assert_eq!((d.receivable, d.bad_debt), (45, 0));
    let (_, dr, cr) = book.trial_balance().unwrap();
    assert_eq!(dr, cr);
    for v in &book.vouchers {
        assert!(accounting::journal_total(&v.lines).is_ok())
    }
    println!("journal reversals {}", serde_json::to_string(book).unwrap());
    assert_eq!(policy::journal_round(u64::MAX, u32::MAX, 1), None);
    assert_eq!(policy::delivery_amount(152, 3, 2), Some(50));
}
#[test]
fn third_review_separates_actors_and_rejections_are_auditable() {
    let mut d = rules();
    d["controls"]["rules"][0]["review"] = json!(true);
    let (mut w, id) = init(d, "USD", 1200, 0);
    apply(&mut w, OWNER, prepare(&id, "first", 1, sale())).unwrap();
    apply(&mut w, R, decide(9)).unwrap();
    assert!(apply(&mut w, R, decide(9)).is_err());
    assert_eq!(w.journals[0].trial_balance().unwrap().1, 0);
    let mut no = decide(9);
    no["accept"] = json!(false);
    apply(&mut w, THIRD, no).unwrap();
    assert!(w.journals[0].vouchers[0].rejected.is_some());
    let next = apply(&mut w, OWNER, prepare(&id, "fixed", 1, sale()))
        .unwrap()
        .revision;
    apply(&mut w, R, decide(next)).unwrap();
    apply(&mut w, THIRD, decide(next)).unwrap();
    assert_eq!(w.journals[0].trial_balance().unwrap().1, 1200)
}

#[test]
fn old_contract_keeps_its_chart_and_tax_on_later_delivery() {
    let (mut w, id) = init(rules(), "USD", 1200, 0);
    post(&mut w, prepare(&id, "order", 1, sale()));
    let mut new_chart = settings(800);
    new_chart["settings"]["currency"] = json!("EUR");
    assert!(apply(&mut w, R, new_chart.clone()).is_err());
    new_chart["settings"]["currency"] = json!("USD");
    new_chart["settings"]["revenue"] = json!("101");
    new_chart["settings"]["cash"] = json!("104");
    assert!(apply(&mut w, R, new_chart.clone()).is_err());
    new_chart["settings"]["revenue"] = json!("302");
    apply(&mut w, R, new_chart).unwrap();
    let delivery = prepare(&id, "delivered", 1, json!({"kind":"deliver","sale":9}));
    let mut wrong = delivery.clone();
    wrong["input"]["chart"] = json!(11);
    assert!(apply(&mut w, OWNER, wrong).is_err());
    post(&mut w, delivery);
    let book = &w.journals[0];
    assert_eq!(book.charts.len(), 2);
    assert_eq!(book.vouchers[1].lines[1].account, "301");
    assert_eq!(book.schedule(9).unwrap().tax, 0);
    assert_eq!(policy::refund_credits(100, 30), (30, 70, 0));
}

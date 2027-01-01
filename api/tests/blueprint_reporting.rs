use super::*;
use accounting_tests::{apply, decide, post, prepare, source};
use controls_tests::OWNER;
use governance_tests::{founded, R};

pub(crate) const ONE: &str = "80000000-0000-4000-8000-000000000003";
pub(crate) const TWO: &str = "80000000-0000-4000-8000-000000000010";
pub(crate) fn rules(counterparty: &str) -> Value {
    let mut d = accounting_tests::rules();
    let mut article = d["articles"][5].clone();
    for k in ["key", "action"] {
        article[k] = json!("consolidate")
    }
    d["articles"].as_array_mut().unwrap().push(article);
    let mut rule = d["controls"]["rules"][0].clone();
    rule["action"] = json!("consolidate");
    rule["grants"] = json!([{"key":"group","subject":OWNER,"role":"consult","objects":["2027",format!("2027:{counterparty}")],"amountMinor":0,"from":100,"until":4102444800u64,"delegate":false,"need":{"scope":"consolidate"}}]);
    d["controls"]["rules"].as_array_mut().unwrap().push(rule);
    d
}
pub(crate) fn command(revision: i64) -> Value {
    let plan = |name: &str, day: u32, amount: u64| json!({"name":name,"source":"receipts plan","flows":[{"day":1,"incoming":100,"outgoing":0},{"day":day,"incoming":0,"outgoing":amount}]});
    json!({"year":2027,"month":1,"edition":4,"expectedRevision":revision,"checklist":{"cutoff":"31 Jan","accruals":"supplier","depreciation":"no equipment","deferrals":"schedule","exchange":"single currency","reconciliation":"checked","taxRule":null,"unresolved":[]},"scenarios":[plan("base",4,130),plan("stress",2,200),plan("relief",6,90)]})
}
pub(crate) fn origin(id: &str, peer: &str, inbound: bool, amount: u64) -> Value {
    let mut entry = if inbound {
        let mut sale = settlement_tests::invoice();
        sale["periods"] = json!(1);
        sale
    } else {
        settlement_tests::expense("supplier")
    };
    entry["gross"] = json!(amount);
    let mut input = prepare(id, "internal", 1, entry);
    input["input"]["intercompany"] = json!({"counterparty":peer,"reference":"pair-private"});
    input
}
fn local(peer: &str, inbound: bool, amount: u64) -> Workspace {
    let mut w = founded(rules(peer));
    for c in source("USD", amount) {
        w.apply(
            OWNER,
            serde_json::from_value(json!({"expectedRevision":w.revision,"change":c})).unwrap(),
        )
        .unwrap();
    }
    apply(&mut w, R, settlement_tests::chart()).unwrap();
    let id = w.instances[0].id.clone();
    post(&mut w, origin(&id, peer, inbound, amount));
    if inbound {
        post(
            &mut w,
            prepare(&id, "delivery", 1, json!({"kind":"deliver","sale":9})),
        );
    }
    w
}

fn release(w: &mut Workspace, org: &str, c: Value) -> Outcome<Receipt> {
    w.publish_report(R, "member", org, serde_json::from_value(c).unwrap(), 150)
}
fn side<'a>(w: &'a Workspace, org: &'a str) -> ReportingSide<'a> {
    ReportingSide {
        org,
        who: OWNER,
        issuer: "trusted",
        role: "member",
        workspace: w,
    }
}
#[test]
fn closing_checks_and_dates_block_unresolved_and_preserve_month_one() {
    let mut w = local(ONE, false, 100);
    let valid = command(w.revision);
    for (pointer, new) in [
        ("/checklist/unresolved", json!(["unknown bank item"])),
        ("/checklist/depreciation", json!(" ")),
        ("/month", json!(13)),
        ("/scenarios/1/name", json!("base")),
        ("/scenarios/2/flows/1/day", json!(1)),
        ("/scenarios/2/flows/1/day", json!(91)),
        ("/scenarios/0/source", json!("")),
    ] {
        let mut bad = valid.clone();
        *bad.pointer_mut(pointer).unwrap() = new;
        assert!(release(&mut w, TWO, bad).is_err());
        assert!(w.reports.is_empty() && w.journals[0].closed.is_empty());
    }
    assert!(w
        .publish_report(
            OWNER,
            "admin",
            TWO,
            serde_json::from_value(valid.clone()).unwrap(),
            150
        )
        .is_err());
    release(&mut w, TWO, valid).unwrap();
    let report = w.reports[0].clone();
    assert_eq!(
        report.actual.assets,
        report.actual.liabilities + report.actual.equity
    );
    assert_eq!(report.actual.payable, 100);
    assert_eq!(report.actual.equity, -100);
    assert!(!report.tax_rule_known && report.filing_receipt.is_none());
    assert_eq!(report.stress[0].first_gap.as_deref(), Some("2027-02-04"));
    assert_eq!(report.stress[0].available_days, 3);
    assert_eq!(report.stress[0].shortfall, 30);
    assert_eq!(report.stress[1].first_gap.as_deref(), Some("2027-02-02"));
    assert_eq!(report.stress[1].shortfall, 100);
    assert_eq!(report.stress[2].first_gap, None);
    assert_eq!(report.stress[2].available_days, 90);
    println!("month one {}", serde_json::to_string(&report).unwrap());
    let id = w.instances[0].id.clone();
    let reversal = |month| {
        prepare(
            &id,
            "adjustment",
            month,
            json!({"kind":"reverse","original":9}),
        )
    };
    assert!(apply(&mut w, OWNER, reversal(1)).is_err());
    let next = apply(&mut w, OWNER, reversal(2)).unwrap().revision;
    assert!(apply(&mut w, OWNER, decide(next)).is_err());
    apply(&mut w, R, decide(next)).unwrap();
    let mut c = command(w.revision);
    c["month"] = json!(2);
    release(&mut w, TWO, c).unwrap();
    assert_eq!(w.reports[0], report);
    assert_eq!(w.reports[1].actual, Financials::default());
    assert!(w.reports[1].trace.iter().any(|l| l.voucher == next));
    println!(
        "month two {}",
        serde_json::to_string(&w.reports[1]).unwrap()
    );
}

#[test]
fn consolidation_requires_two_current_scopes_and_reciprocal_postings() {
    let mut a = local(TWO, true, 100);
    let mut b = local(ONE, false, 100);
    release(&mut a, ONE, command(12)).unwrap();
    let left = side(&a, ONE);
    assert!(left.combine(&side(&b, TWO), 2027, 1, 150).is_err());
    release(&mut b, TWO, command(10)).unwrap();
    let right = side(&b, TWO);
    for unauthorized in [
        ReportingSide {
            issuer: "other",
            ..right
        },
        ReportingSide { who: R, ..right },
        ReportingSide {
            role: "viewer",
            ..right
        },
        ReportingSide { org: ONE, ..right },
    ] {
        assert!(matches!(
            left.combine(&unauthorized, 2027, 1, 150),
            Err(Failure::Missing)
        ))
    }
    assert!(left.combine(&right, 2027, 1, 4102444800).is_err());
    for (peer, inbound, amount) in [(ONE, true, 100), (ONE, false, 101), (TWO, false, 100)] {
        let mut x = local(peer, inbound, amount);
        let rev = x.revision;
        if peer == ONE {
            release(&mut x, TWO, command(rev)).unwrap();
        }
        assert!(left.combine(&side(&x, TWO), 2027, 1, 150).is_err())
    }
    let mut unrelated = b.clone();
    unrelated.journals[0].vouchers[0]
        .input
        .intercompany
        .as_mut()
        .unwrap()
        .reference = "different".into();
    assert!(left.combine(&side(&unrelated, TWO), 2027, 1, 150).is_err());
    let before = serde_json::to_vec(&(&a, &b)).unwrap();
    let report = left.combine(&right, 2027, 1, 150).unwrap();
    assert_eq!(report.eliminated, 100);
    assert_eq!(report.eliminated_income, 100);
    assert_eq!(report.combined, Financials::default());
    assert_eq!(before, serde_json::to_vec(&(&a, &b)).unwrap());
    assert!(!serde_json::to_string(&report)
        .unwrap()
        .contains("pair-private"));
}

#[test]
fn monthly_cash_carries_forward_and_a_tax_reference_never_becomes_a_filing() {
    let mut w = founded(rules(TWO));
    for change in source("USD", 1200) {
        w.apply(
            OWNER,
            serde_json::from_value(json!({"expectedRevision":w.revision,"change":change})).unwrap(),
        )
        .unwrap();
    }
    let mut chart = settlement_tests::chart();
    chart["settings"]["jurisdiction"] = json!("Synthetic area");
    apply(&mut w, R, chart).unwrap();
    let id = w.instances[0].id.clone();
    post(&mut w, prepare(&id, "advance", 1, accounting_tests::sale()));
    for month in [1, 2] {
        post(
            &mut w,
            prepare(
                &id,
                &format!("delivered-{month}"),
                month,
                json!({"kind":"deliver","sale":9}),
            ),
        );
        let mut c = command(w.revision);
        c["month"] = json!(month);
        c["checklist"]["taxRule"] = json!("internal reference");
        release(&mut w, ONE, c).unwrap();
    }
    let (j, f) = (&w.reports[0], &w.reports[1]);
    assert_eq!(
        (j.actual.opening_cash, j.actual.movement, j.actual.cash),
        (0, 1200, 1200)
    );
    assert_eq!(
        (f.actual.opening_cash, f.actual.movement, f.actual.cash),
        (1200, 0, 1200)
    );
    assert_eq!(
        (f.actual.assets, f.actual.liabilities, f.actual.equity),
        (1200, 1000, 200)
    );
    assert!(f.tax_rule_known && f.filing_receipt.is_none());
    assert_eq!(f.jurisdiction.as_deref(), Some("Synthetic area"));
    assert_eq!(f.trace.len(), 6);
    assert!(f.stress.iter().all(|s| s.first_gap.is_none()));
    assert_eq!(f.stress[0].ending_cash, 1170);
    assert_eq!(policy::cash_step(9_007_199_254_740_991, 1, 0), None);
    println!("report cash {}", serde_json::to_string(&w.reports).unwrap());
}

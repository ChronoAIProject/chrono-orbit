use super::*;
use controls_tests::{matrix, OWNER};
use governance_tests::founded;
pub(crate) fn mandate() -> Value {
    let mut d = matrix();
    for name in ["key", "action"] {
        d["articles"][5][name] = json!("annual_plan");
    }
    let r = &mut d["controls"]["rules"][0];
    r["action"] = json!("annual_plan");
    r["separate"] = json!(false);
    r["perItem"] = json!(2000);
    r["total"] = json!(2000);
    r["grants"] = json!([{"key":"planner","subject":OWNER,"role":"handle","objects":["2027"],"amountMinor":2000,"from":100,"until":4102444800u64,"delegate":false,"need":{"scope":"annual_plan"}}]);
    d
}
pub(crate) fn plan() -> Value {
    let goal = |key: &str, parent: Option<&str>| json!({"key":key,"parent":parent,"result":"On-time deliveries","baseline":50,"target":80,"unit":"orders","due":"2027-12-31","owner":OWNER,"source":"carrier","readings":[]});
    let project = |key: &str, goal: &str, dept: &str, mandatory: bool, base: u32, rate: u32| json!({"key":key,"goal":goal,"department":dept,"costMinor":1000,"mandatory":mandatory,"reason":"protect deliveries","risk":1,"baseScore":base,"perUnit":rate,"milestone":"May pilot","stop":"below 20 deliveries"});
    let mut root = goal("speed", None);
    root["readings"] = json!([{"event":"shipment1","value":10,"department":"sales"},{"event":"shipment1","value":10,"department":"ops"},{"event":"shipment2","value":20,"department":"ops"}]);
    json!({"expectedRevision":4,"edition":4,"base":null,"plan":{"year":2027,"framework":"OKR","mission":"Delivery","customer":"retail","assumption":"high demand","evidence":"survey 01","gap":"staff","demand":10,"currency":"USD","capitalMinor":2000,"riskLimit":2,"goals":[root,goal("local",Some("speed"))],"projects":[project("safety","speed","risk",true,0,0),project("grow","local","sales",false,5,4),project("repair","speed","ops",false,20,0)]}})
}
pub(crate) fn capacity_seed(subject: &str, year: i32) -> mongodb::bson::Document {
    let mut d = mandate();
    d["controls"]["rules"][0]["grants"][0]["subject"] = json!(subject);
    d["controls"]["rules"][0]["grants"][0]["objects"] = json!([year.to_string()]);
    let mut w = founded(d);
    let mut c = plan();
    c["plan"]["demand"] = json!(120);
    c["plan"]["year"] = json!(year);
    for g in c["plan"]["goals"].as_array_mut().unwrap() {
        g["due"] = json!(format!("{year}-12-31"));
    }
    w.freeze_plan(subject, "admin", serde_json::from_value(c).unwrap(), 110)
        .unwrap();
    mongodb::bson::serialize_to_document(&w).unwrap()
}
fn save(w: &mut Workspace, v: Value) -> Outcome<Receipt> {
    w.freeze_plan(OWNER, "member", serde_json::from_value(v).unwrap(), 110)
}
#[test]
fn invalid_forecasts_and_missing_authority_do_not_freeze() {
    let mut w = founded(mandate());
    for (k, v) in [
        ("/plan/goals/0/parent", json!("local")),
        ("/plan/goals/1/parent", Value::Null),
        ("/plan/projects/1/goal", json!("speed")),
        ("/plan/goals/0/owner", json!("admin")),
        ("/plan/goals/0/due", json!("2027-02-29")),
        ("/plan/goals/0/readings/1/value", json!(99)),
        ("/plan/evidence", json!(" ")),
        ("/plan/projects/1/stop", json!("")),
        ("/plan/projects/2/key", json!("grow")),
        ("/plan/capitalMinor", json!(999)),
        ("/plan/projects/0/risk", json!(3)),
        ("/plan/capitalMinor", json!(2001)),
        ("/edition", json!(3)),
        ("/plan/year", json!(2028)),
        ("/plan/projects/0/costMinor", json!(9007199254740992u64)),
    ] {
        let mut p = plan();
        *p.pointer_mut(k).unwrap() = v;
        println!("strategy refusal {k} {:?}", save(&mut w, p).unwrap_err());
        assert_eq!(w.revision, 4);
        assert!(w.strategy.is_empty());
    }
    for (k, v) in [
        ("separate", true),
        ("review", true),
        ("lowImpact", false),
        ("reversible", false),
    ] {
        let mut d = mandate();
        d["controls"]["rules"][0][k] = json!(v);
        assert!(save(&mut founded(d), plan()).is_err())
    }
    let mut d = mandate();
    d["controls"]["rules"][0]["grants"][0]["need"]["scope"] = json!("orders");
    assert!(save(&mut founded(d), plan()).is_err());
    assert!(w
        .freeze_plan(
            OWNER,
            "admin",
            serde_json::from_value(plan()).unwrap(),
            4102444800
        )
        .is_err());
    assert_eq!(
        policy::demand_score(u32::MAX, u32::MAX, u32::MAX),
        u64::MAX - u32::MAX as u64
    );
}
#[test]
fn immutable_baseline_and_event_totals() {
    let mut w = founded(mandate());
    save(&mut w, plan()).unwrap();
    let old = w.strategy[0].clone();
    let eval = &old.evaluation;
    assert_eq!(eval.totals[0].observed, Some(30));
    assert_eq!(eval.totals[0].duplicate_reports, 1);
    assert_eq!(eval.totals[1].observed, None);
    assert_eq!(
        eval.allocations
            .iter()
            .map(|a| (a.key.as_str(), a.selected))
            .collect::<Vec<_>>(),
        [("safety", true), ("grow", true), ("repair", false)]
    );
    let mut p = plan();
    p["expectedRevision"] = json!(5);
    p["plan"]["demand"] = json!(1);
    p["plan"]["goals"][1]["target"] = json!(60);
    assert!(save(&mut w, p.clone()).is_err());
    p["base"] = json!(5);
    let mut bad = p.clone();
    bad["plan"]["projects"][0]["mandatory"] = json!(false);
    assert!(save(&mut w, bad).is_err());
    save(&mut w, p.clone()).unwrap();
    assert_eq!(w.strategy[0], old);
    let next = &w.strategy[1];
    assert_eq!(next.evaluation.allocations[1].key, "repair");
    assert_eq!(next.evaluation.allocations[2].allocated_minor, 0);
    assert_eq!(next.evaluation.affected_departments, ["ops", "sales"]);
    assert_eq!(next.baseline, 5);
    p["expectedRevision"] = json!(6);
    p["base"] = json!(6);
    p["plan"]["goals"][0]["target"] = json!(70);
    save(&mut w, p).unwrap();
    assert_eq!(w.strategy[2].baseline, 5);
    assert_eq!(w.strategy[2].parent, Some(6));
    assert_eq!(
        w.strategy[2].evaluation.affected_departments,
        ["ops", "risk", "sales"]
    );
}

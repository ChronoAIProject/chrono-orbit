use super::*;
use controls_tests::OWNER;
use governance_tests::{founded, R};
use strategy_tests::{mandate, plan};
pub(crate) fn mandates() -> Value {
    let mut doc = mandate();
    for name in ["improve", "correct"] {
        doc["articles"].as_array_mut().unwrap().push(json!({"key":name,"action":name,"level":"charter","text":"Synthetic improvement decisions","source":"test","owner":OWNER,"limit":"delegable","assembly":"council"}));
        let mut rule = doc["controls"]["rules"][0].clone();
        rule["action"] = json!(name);
        let mut grant = rule["grants"][0].clone();
        grant["key"] = json!("maker");
        grant["need"]["scope"] = json!(name);
        if name == "improve" {
            let mut second = grant.clone();
            second["subject"] = json!(R);
            second["key"] = json!("reader");
            second["role"] = json!("review");
            rule["grants"] = json!([grant, second]);
        } else {
            grant["objects"] = json!(["meeting-fix_one", "meeting-fix_two", "meeting-fix_more"]);
            rule["grants"] = json!([grant]);
        }
        doc["controls"]["rules"].as_array_mut().unwrap().push(rule);
    }
    doc
}
pub(crate) fn revenue_plan() -> Value {
    let mut p = plan();
    p["plan"]["goals"][0] = json!({"key":"speed","parent":null,"result":"Net order intake before refunds","baseline":500,"target":1000,"unit":"USD minor","owner":OWNER,"source":"checkout","due":"2027-12-31","readings":[]});
    p
}
pub(crate) fn correction_flow() -> Value {
    let mut g =
        serde_json::from_str::<Value>(include_str!("blueprint_flows.json")).unwrap()[9].clone();
    g["key"] = json!("correct");
    g["entry"] = json!("rule");
    let mut node = decision_tests::table_graph(json!([decision_tests::row("small", "permit")]))
        ["nodes"][0]
        .clone();
    node["action"]["table"]["action"] = json!("correct");
    node["action"]["allow"] = json!("begin");
    for edge in ["deny", "evidence", "escalate", "expired", "timeout"] {
        node["action"][edge] = json!("failure")
    }
    g["nodes"][0]["action"]["goal"] = json!("Test corrective process");
    g["nodes"].as_array_mut().unwrap().insert(0, node);
    g
}
pub(crate) fn sample(id: &str, start: u64, refund: u64) -> Value {
    let a = json!({"event":format!("{id}-a"),"at":start,"revenue":600,"refund":refund});
    json!({"start":start,"end":start+1,"evidence":format!("extract-{id}"),"events":[a,a,{"event":format!("{id}-b"),"at":start,"revenue":400,"refund":0}]})
}
pub(crate) fn order(key: &str, at: u64) -> Value {
    let (hypothesis, strategy) = if key == "fix_one" {
        ("Sizing is unclear", "Show dimensions")
    } else {
        (
            "Delivery expectations are unclear",
            "Confirm delivery estimates",
        )
    };
    json!({"key":key,"meeting":format!("meeting {key}"),"cause":"Orders returned","hypothesis":hypothesis,"strategy":strategy,"version":7,"due":at+80})
}
pub(crate) fn launch_cmd(at: u64) -> Value {
    json!({"year":2027,"edition":4,"expectedRevision":7,"action":{"kind":"launch","goal":"speed","plan":5,"rule":{"cadence":"weekly","minimum":2,"refundBps":500,"delaySeconds":1},"before":sample("before",at-5,120),"order":order("fix_one",at)}})
}
pub(crate) fn study_cmd(key: &str, rev: i64, start: u64, refund: u64, decision: &str) -> Value {
    json!({"year":2027,"edition":4,"expectedRevision":rev,"action":{"kind":"study","key":key,"after":sample(key,start,refund),"lesson":if refund>50{"Returns worsened"}else{"Refunds controlled"},"meeting":format!("review {key}"),"decision":decision}})
}
pub(crate) fn control_cmd(revision: i64, key: &str, run: &str) -> Value {
    json!({"edition":4,"expectedRevision":revision,"need":{"scope":"correct"},"action":{"kind":"process","action":"correct","grant":"maker","entries":[{"object":format!("meeting-{key}"),"amountMinor":0,"run":run}]}})
}
pub(in crate::blueprint) fn configured() -> Workspace {
    let mut w = founded(mandates());
    w.freeze_plan(
        OWNER,
        "admin",
        serde_json::from_value(revenue_plan()).unwrap(),
        110,
    )
    .unwrap();
    for action in [
        json!({"kind":"save","graph":correction_flow()}),
        json!({"kind":"publish","draft":6}),
    ] {
        w.apply(
            OWNER,
            serde_json::from_value(
                json!({"expectedRevision":w.revision,"change":{"kind":"flow","action":action}}),
            )
            .unwrap(),
        )
        .unwrap();
    }
    w
}
pub(in crate::blueprint) fn act(
    w: &mut Workspace,
    input: Value,
    actor: &str,
    at: u64,
) -> Outcome<Receipt> {
    w.improve(
        actor,
        if actor == OWNER { "admin" } else { "member" },
        serde_json::from_value(input).unwrap(),
        at,
        false,
    )
    .map(|x| x.0)
}
#[test]
fn no_order_on_partial_stale_or_duplicate_metrics() {
    let mut w = configured();
    for (pointer, value) in [
        ("/action/before/events", json!([])),
        ("/action/before/events/1/refund", json!(999)),
        ("/action/before/events/1/refund", json!(121)),
        ("/action/before/events/2/at", json!(196)),
        ("/action/before/evidence", json!(" ")),
        ("/action/rule/minimum", json!(3)),
        ("/action/rule/delaySeconds", json!(5)),
        ("/action/before", sample("good", 195, 50)),
        ("/action/plan", json!(3)),
        ("/action/goal", json!("local")),
        ("/action/order/due", json!(2010)),
        ("/action/order/cause", json!("")),
        ("/year", json!(2026)),
        ("/edition", json!(3)),
        ("/expectedRevision", json!(6)),
    ] {
        let mut n = launch_cmd(200);
        *n.pointer_mut(pointer).unwrap() = value;
        println!(
            "improvement rejection {pointer} {:?}",
            act(&mut w, n, OWNER, 200).unwrap_err()
        );
        assert_eq!(w.revision, 7);
        assert!(
            w.workflows.desk.agenda.is_empty()
                && w.workflows.runs.is_empty()
                && w.improvements.is_empty()
        );
    }
    assert!(!policy::refund_within(10001, 501, 500));
    assert!(policy::refund_within(u64::MAX, u64::MAX, 10000));
    assert!(!policy::refund_stable(1000, 40, 1000, 39));
    let mut n = launch_cmd(200);
    n["action"]["before"]["events"]
        .as_array_mut()
        .unwrap()
        .remove(1);
    act(&mut w.clone(), n, OWNER, 200).unwrap();
    act(&mut w, launch_cmd(200), OWNER, 200).unwrap();
    let c = &w.improvements[0];
    assert_eq!(
        (c.baseline.revenue, c.baseline.refund, c.baseline.duplicates),
        (1000, 120, 1)
    );
    assert!(c.baseline.met && !c.baseline.within);
    assert_eq!(
        w.workflows.desk.agenda[0]
            .assignment
            .as_ref()
            .unwrap()
            .subject,
        OWNER
    );
    assert!(act(&mut w, study_cmd("fix_one", 8, 205, 20, "adopt"), R, 208).is_err());
    assert!(w.fire_once(8, 280, 279).is_err());
    w.fire_once(8, 280, 280).unwrap();
    assert_eq!(w.workflows.desk.agenda[0].escalated_at, Some(280));
    assert!(w.fire_once(9, 280, 281).is_err());
    println!(
        "improvement overdue {}",
        serde_json::to_string(&w.workflows.desk.agenda[0]).unwrap()
    );
}

pub(in crate::blueprint) fn deliver(w: &mut Workspace, state: DispatchState) {
    let r = w.workflows.runs.last().unwrap();
    assert!(!w.send_allowed(r, 201));
    let input = control_cmd(w.revision, "fix_one", &r.id);
    w.control(
        OWNER,
        "admin",
        serde_json::from_value(input).unwrap(),
        DutyFacts {
            chart: None,
            staffing: None,
            present: true,
        },
        201,
    )
    .unwrap();
    let r = w.workflows.runs.last().unwrap();
    assert!(w.send_allowed(r, 202));
    w.record_guild(
        OWNER,
        true,
        DispatchReport {
            key: w.improvements[0].rounds[0].dispatch.clone(),
            state,
            ticket: "synthetic-1".into(),
            evidence: "execution record".into(),
        },
        202,
    )
    .unwrap();
}

#[test]
fn minutes_are_not_evidence_and_worse_refunds_prevent_adoption() {
    let mut w = configured();
    let mut before = launch_cmd(200);
    // This launch misses revenue. Refunds will stay below 5% but increase after the intervention.
    before["action"]["before"] = sample("below", 194, 10);
    before["action"]["before"]["events"][2]["revenue"] = json!(300);
    act(&mut w, before, OWNER, 200).unwrap();
    let mut rejected = w.clone();
    deliver(&mut rejected, DispatchState::Rejected);
    assert!(act(
        &mut rejected,
        study_cmd("fix_one", 10, 203, 0, "adopt"),
        R,
        207
    )
    .is_err());
    let revise = json!({"year":2027,"edition":4,"expectedRevision":10,"action":{"kind":"revise","previous":"fix_one","order":order("fix_two",210)}});
    act(&mut rejected, revise, OWNER, 210).unwrap();
    assert_eq!(rejected.improvements[0].rounds.len(), 2);
    let mut missing = w.clone();
    missing
        .record_guild(
            OWNER,
            true,
            DispatchReport {
                key: missing.improvements[0].rounds[0].dispatch.clone(),
                state: DispatchState::Completed,
                ticket: "no-control".into(),
                evidence: "unbound".into(),
            },
            202,
        )
        .unwrap();
    assert!(act(
        &mut missing,
        study_cmd("fix_one", 9, 203, 0, "adopt"),
        R,
        207
    )
    .is_err());
    deliver(&mut w, DispatchState::Completed);
    w.apply(OWNER,serde_json::from_value(json!({"expectedRevision":10,"change":{"kind":"flow","action":{"kind":"desk","request":{"kind":"close","key":"fix_one","meeting":"Minutes signed"}}}})).unwrap()).unwrap();
    let good = study_cmd("fix_one", 11, 204, 10, "adopt");
    for (path, value) in [
        ("/action/after/events", json!([])),
        ("/action/after/end", json!(206)),
        ("/action/after/events/2/event", json!("below-a")),
        ("/action/after/evidence", json!("extract-below")),
        ("/action/meeting", json!("meeting fix_one")),
        ("/action/after", sample("higher", 204, 20)),
        ("/action/after", sample("early", 202, 0)),
        ("/action/lesson", json!("")),
        ("/action/decision", json!("reopen")),
    ] {
        let mut invalid = good.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        println!(
            "improvement study rejection {path} {:?}",
            act(&mut w, invalid, R, 208).unwrap_err()
        );
        assert_eq!(w.revision, 11);
        assert!(w.improvements[0].rounds[0].outcome.is_none());
    }
    for mut branch in [w.clone(), w.clone()].into_iter().enumerate() {
        if branch.0 == 0 {
            branch.1.workflows.runs[0].reports[0].key = "another".into()
        } else {
            branch.1.workflows.runs[0].decisions[0].revoked_by = Some(OWNER.into())
        }
        assert!(act(&mut branch.1, good.clone(), R, 209).is_err());
    }
    let minutes = w.workflows.desk.agenda[0].follow_up.clone();
    for decision in ["continue", "withdraw", "adopt"] {
        let mut check = w.clone();
        act(
            &mut check,
            study_cmd("fix_one", 11, 204, 10, decision),
            R,
            209,
        )
        .unwrap();
        assert_eq!(check.workflows.desk.agenda[0].follow_up, minutes);
        let revise = json!({"year":2027,"edition":4,"expectedRevision":12,"action":{"kind":"revise","previous":"fix_one","order":order("fix_two",210)}});
        assert_eq!(
            act(&mut check, revise, OWNER, 210).is_ok(),
            decision == "continue"
        );
    }
}

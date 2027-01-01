use super::*;
const SELF: &str = "80000000-0000-4000-8000-000000000001";
fn apply(w: &mut Workspace, action: Value) -> Outcome<Receipt> {
    let mut r = Receipt {
        revision: w.revision + 1,
        version: w.revision + 1,
        instance: None,
    };
    let at = if action["request"]["kind"] == "close" {
        310
    } else {
        100
    };
    w.workflows
        .change("owner", serde_json::from_value(action).unwrap(), &mut r, at)?;
    w.revision = r.revision;
    Ok(r)
}
fn request(w: &mut Workspace, request: Value) -> Outcome<Receipt> {
    apply(w, json!({"kind":"desk","request":request}))
}
#[test]
fn review_is_bound_to_current_personal_scope_and_matching_decision() {
    use super::{
        governance_tests::{founded, R},
        improvement_tests::{correction_flow, mandates},
    };
    let mut charter = mandates();
    let rule = charter["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|v| v["action"] == "correct")
        .unwrap();
    let mut reviewer = rule["grants"][0].clone();
    reviewer["subject"] = json!(R);
    reviewer["key"] = json!("reviewer");
    reviewer["role"] = json!("review");
    reviewer["until"] = json!(300);
    reviewer["via"] = json!("lead");
    let mut lead = reviewer.clone();
    lead["subject"] = json!("80000000-0000-4000-8000-000000000088");
    lead["key"] = json!("lead");
    lead["delegate"] = json!(true);
    lead["until"] = json!(200);
    lead["via"] = Value::Null;
    lead["objects"] = json!(["meeting-fix_one"]);
    rule["grants"]
        .as_array_mut()
        .unwrap()
        .extend([lead, reviewer]);
    let mut w = founded(charter);
    let draft = apply(&mut w, json!({"kind":"save","graph":correction_flow()})).unwrap();
    let live = apply(&mut w, json!({"kind":"publish","draft":draft.revision})).unwrap();
    for key in ["fix_one", "fix_two"] {
        request(
            &mut w,
            json!({"kind":"propose","key":key,"meeting":"meeting","topic":"topic"}),
        )
        .unwrap();
        let mut job = resolve();
        job["key"] = json!(key);
        job["version"] = json!(live.revision);
        request(&mut w, job).unwrap();
        let run = w.workflows.runs.last().unwrap();
        w.controls.cases.push(serde_json::from_value(json!({"action":"correct","item":{"object":run.key,"amountMinor":99,"run":run.id},"stage":"awaitReview","steps":[]})).unwrap());
    }
    let view = |w: &Workspace, at, role: &str| {
        w.clone()
            .desk_snapshot("i".into(), "o".into(), R.into(), role.into(), at)
    };
    let ok = view(&w, 150, "member");
    assert_eq!(ok.inbox.len(), 1);
    assert_eq!(ok.inbox[0].key, "fix_one");
    assert!(ok.inbox[0].review.as_ref().unwrap().can_review);
    assert!(view(&w, 150, "viewer").inbox.is_empty());
    assert!(view(&w, 200, "member").inbox.is_empty());
    for field in [
        "run", "amount", "object", "role", "position", "limit", "binding",
    ] {
        let mut wrong = w.clone();
        let case = &mut wrong.controls.cases[0];
        let grants = &mut wrong.governance.editions[0]
            .charter
            .controls
            .as_mut()
            .unwrap()
            .rules
            .iter_mut()
            .find(|r| r.action == "correct")
            .unwrap()
            .grants;
        match field {
            "run" => case.item.run = None,
            "amount" => case.item.amount_minor += 1,
            "object" => case.item.object = "meeting-other".into(),
            "role" => grants[2].role = DutyRole::Consult,
            "position" => {
                for g in &mut grants[1..] {
                    g.need.position = Some("manager".into())
                }
            }
            "limit" => grants[1].amount_minor = 98,
            _ => wrong.workflows.runs[0].decisions[0].binding.object = "meeting-other".into(),
        }
        assert!(
            view(&wrong, 150, "member").inbox.is_empty(),
            "wrong {field}"
        );
    }
}

fn agenda() -> Workspace {
    let mut w = Workspace::default();
    let graph = &serde_json::from_str::<Value>(include_str!("blueprint_flows.json")).unwrap()[9];
    apply(&mut w, json!({"kind":"save","graph":graph})).unwrap();
    apply(&mut w, json!({"kind":"publish","draft":1})).unwrap();
    request(
        &mut w,
        json!({"kind":"propose","key":"launch","meeting":"kickoff","topic":"Synthetic proof"}),
    )
    .unwrap();
    w
}
fn resolve() -> Value {
    json!({"kind":"resolve","key":"launch","decision":"request independent review","subject":SELF,"due":250,"version":2,"input":{"amountMinor":99,"values":{"brief":"private text"}}})
}
fn close(meeting: &str) -> Value {
    json!({"kind":"close","key":"launch","meeting":meeting})
}
#[test]
fn meeting_requires_exact_work_and_actual_success_for_follow_up() {
    let mut w = agenda();
    for (key, value) in [
        ("subject", json!("nobody")),
        ("due", json!(100)),
        ("due", json!(701)),
    ] {
        let mut bad = resolve();
        bad[key] = value;
        assert!(request(&mut w, bad).is_err());
        assert!(w.workflows.runs.is_empty())
    }
    request(&mut w, resolve()).unwrap();
    assert!(request(&mut w, resolve()).is_err());
    assert_eq!(w.workflows.runs.len(), 1);
    assert!(request(&mut w, close("review")).is_err());
    assert_eq!(w.workflows.next_due(), Some(250));
    assert!(w.fire_once(4, 250, 249).is_err());
    w.fire_once(4, 250, 260).unwrap();
    assert!(w.fire_once(4, 250, 260).is_err());
    assert_eq!(w.workflows.next_due(), Some(700));
    let key = w.workflows.desk.agenda[0]
        .assignment
        .as_ref()
        .unwrap()
        .dispatch
        .clone();
    for (state, accepted) in [
        (DispatchState::Rejected, false),
        (DispatchState::Completed, true),
    ] {
        let mut branch = w.clone();
        let report = DispatchReport {
            key: key.clone(),
            ticket: "wrk_one".into(),
            state,
            evidence: "verified".into(),
        };
        branch.record_guild("owner", true, report, 300).unwrap();
        if accepted {
            for field in ["run", "trace", "activation", "version"] {
                let mut wrong = branch.clone();
                let row = &mut wrong.workflows.runs[0];
                match field {
                    "run" => row.key = "meeting-another".into(),
                    "trace" => row.trace.retain(|v| v.key.as_ref() != Some(&key)),
                    "activation" => {
                        row.trace
                            .iter_mut()
                            .find(|v| v.key.as_ref() == Some(&key))
                            .unwrap()
                            .activation += 1
                    }
                    _ => row.version += 1,
                }
                assert!(
                    request(&mut wrong, close("review")).is_err(),
                    "unrelated {field} closed agenda"
                );
            }
        }
        assert!(request(&mut branch, close("kickoff")).is_err());
        assert_eq!(request(&mut branch, close("review")).is_ok(), accepted);
        assert!(request(&mut branch, close("review")).is_err());
        if accepted {
            let a = &branch.workflows.desk.agenda[0];
            assert_eq!(a.escalated_at, Some(260));
            assert_eq!(a.follow_up.as_ref().unwrap().ticket, "wrk_one");
            assert_eq!(
                a.assignment.as_ref().unwrap().run,
                branch.workflows.runs[0].id
            );
            let snapshot = branch.clone().desk_snapshot(
                "issuer".into(),
                "org".into(),
                "owner".into(),
                "admin".into(),
                310,
            );
            let row = &snapshot.activities[0];
            assert_eq!(row.tickets, ["wrk_one"]);
            assert_eq!(row.entries[0].step, "begin");
            assert_eq!(row.entries[0].activation, 1);
            assert_ne!(row.activation, 1);
            println!("synthetic server report {:?}", a)
        }
    }
}
#[test]
fn published_layout_is_ordered_and_member_projection_excludes_admin_content() {
    let mut w = agenda();
    request(&mut w, resolve()).unwrap();
    let design = json!({"kind":"design","objective":"restricted","forecastMinor":99,"panels":["inbox","forecast","meetings"]});
    let mut invalid = design.clone();
    invalid["panels"] = json!(["board", "board"]);
    assert!(request(&mut w, invalid).is_err());
    request(&mut w, design.clone()).unwrap();
    let view = |w: &Workspace, role: &str, actor: &str| {
        w.clone().desk_snapshot(
            "issuer".into(),
            "org".into(),
            actor.into(),
            role.into(),
            100,
        )
    };
    assert!(view(&w, "admin", "owner").layout_version.is_none());
    request(&mut w, json!({"kind":"release","draft":5})).unwrap();
    assert!(request(&mut w, design).is_err());
    let current = view(&w, "admin", "owner");
    assert_eq!(
        current.panels,
        [Panel::Inbox, Panel::Forecast, Panel::Meetings]
    );
    assert_eq!(current.activities[0].estimate_minor, 5);
    assert_eq!(current.layout_version, Some(6));
    let member = view(&w, "member", SELF);
    assert_eq!(member.inbox.len(), 1);
    for v in [
        member,
        view(&w, "member", "other"),
        view(&w, "viewer", SELF),
    ] {
        if v.role == "viewer" || v.subject == "other" {
            assert!(v.inbox.is_empty())
        }
        assert!(v.activities.is_empty() && v.admin.is_none() && v.revision.is_none());
        let body = serde_json::to_string(&v).unwrap();
        for hidden in [
            "private text",
            "restricted",
            "request independent review",
            "meeting-launch",
        ] {
            assert!(!body.contains(hidden))
        }
        println!("redacted {body}")
    }
}

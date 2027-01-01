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
        w.clone()
            .desk_snapshot("issuer".into(), "org".into(), actor.into(), role.into())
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

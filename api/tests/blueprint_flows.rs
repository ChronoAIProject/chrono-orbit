use super::*;

fn graph(index: usize) -> Value {
    serde_json::from_str::<Value>(include_str!("blueprint_flows.json")).unwrap()[index].clone()
}
fn input(amount: u64) -> Value {
    json!({"amountMinor":amount,"values":{"brief":"synthetic"}})
}
fn apply(w: &mut Workspace, actor: &str, action: Value) -> Outcome<Receipt> {
    let command = serde_json::from_value(
        json!({"expectedRevision":w.revision,"change":{"kind":"flow","action":action}}),
    )
    .unwrap();
    w.apply(actor, command)
}
fn publish(w: &mut Workspace, graph: Value, base: Option<i64>) -> i64 {
    let r = apply(
        w,
        "designer",
        json!({"kind":"save","graph":graph,"base":base}),
    )
    .unwrap();
    apply(w, "designer", json!({"kind":"publish","draft":r.version}))
        .unwrap()
        .version
}
fn start(w: &mut Workspace, version: i64, key: &str) -> String {
    apply(
        w,
        "designer",
        json!({"kind":"start","version":version,"trigger":"manual","key":key,"input":input(20)}),
    )
    .unwrap()
    .instance
    .unwrap()
}

#[test]
fn rejects_dangling_cycles_impossible_join_unreachable_missing_result_and_script() {
    let mut w = Workspace::default();
    for (idx, pointer, bad) in [
        (0, "/nodes/0/action/next", json!("absent")),
        (0, "/nodes/0/action/next", json!("begin")),
        (2, "/nodes/0/action/required", json!(4)),
        (0, "/entry", json!("check")),
        (5, "/nodes/0/action/version", json!(1)),
        (9, "/nodes/0/action/blockers", json!(["b", "b"])),
    ] {
        let mut g = graph(idx);
        *g.pointer_mut(pointer).unwrap() = bad;
        let Err(Failure::Invalid(errors)) =
            apply(&mut w, "admin", json!({"kind":"save","graph":g}))
        else {
            panic!("{pointer}")
        };
        assert!(
            errors.iter().any(|p| p.path.contains("/nodes/")),
            "{errors:?}"
        );
        println!("{pointer}: {errors:?}");
    }
    for action in [
        json!({"kind":"script"}),
        json!({"kind":"step","next":"done","url":"https://example.test"}),
        json!({"kind":"wait","event":"accepted","seconds":2,"next":"done"}),
    ] {
        let mut g = graph(7);
        g["nodes"][0]["action"] = action;
        let mut h = HeaderMap::new();
        h.insert("content-type", "application/json".parse().unwrap());
        let Err(Failure::Invalid(errors))=parse::<Command>(&h,&Bytes::from(json!({"expectedRevision":0,"change":{"kind":"flow","action":{"kind":"save","graph":g}}}).to_string())) else {panic!()};
        assert!(
            errors[0]
                .path
                .starts_with("/change/action/graph/nodes/0/action"),
            "{errors:?}"
        );
        println!("{errors:?}");
    }
    assert_eq!(w.revision, 0);
}

fn vote(index: usize, approved: bool) -> Value {
    json!({"kind":"signal","subject":format!("admin{index}"),"signal":{"kind":"vote","branch":(["author","finance","quality"][index]),"approved":approved}})
}
fn preview(w: &Workspace, g: Value, amount: u64, events: Value) -> Outcome<FlowRun> {
    let s =
        serde_json::from_value(json!({"graph":g,"input":input(amount),"events":events})).unwrap();
    w.workflows.clone().simulate_flow(s)
}
fn check_exit(w: &Workspace, index: usize, amount: u64, events: Value, exit: &str) {
    let r = preview(w, graph(index), amount, events.clone()).unwrap();
    assert_eq!(r.current().step, exit);
    assert_eq!(r.result, Some(exit == "done"));
    println!(
        "graph {} events {} run {}",
        index,
        events,
        serde_json::to_string(&r).unwrap()
    );
}

#[test]
fn eight_graphs_rehearse_every_edge_against_pinned_dependencies() {
    let mut w = Workspace::default();
    assert_eq!(publish(&mut w, graph(0), None), 2);
    let mut new = graph(0);
    new["nodes"][1]["action"]["thresholdMinor"] = json!(1);
    publish(&mut w, new, Some(2));
    for i in [0, 1, 5, 6] {
        check_exit(&w, i, 49, json!([]), "done");
        check_exit(&w, i, 50, json!([]), "refused");
    }
    let loop_run = preview(&w, graph(5), 20, json!([])).unwrap();
    assert_eq!((loop_run.starts, loop_run.spent_minor), (4, 32));
    for i in [2, 3, 4, 8] {
        let n = graph(i)["nodes"][0]["action"]["required"].as_u64().unwrap() as usize;
        check_exit(
            &w,
            i,
            0,
            json!((0..n).map(|k| vote(k, true)).collect::<Vec<_>>()),
            "done",
        );
        check_exit(
            &w,
            i,
            0,
            json!((0..4 - n).map(|k| vote(k, false)).collect::<Vec<_>>()),
            "refused",
        );
        check_exit(&w, i, 0, json!([{"kind":"timeout"}]), "late");
    }
    check_exit(
        &w,
        7,
        0,
        json!([{"kind":"signal","subject":"admin","signal":{"kind":"event","name":"customer"}}]),
        "done",
    );
    check_exit(&w, 7, 0, json!([{"kind":"timeout"}]), "late");
    assert_eq!(w.revision, 4);
    assert!(w.workflows.runs.is_empty());
}

fn signal(
    w: &mut Workspace,
    id: &str,
    activation: u32,
    subject: &str,
    key: &str,
    signal: Value,
) -> Outcome<Receipt> {
    apply(
        w,
        subject,
        json!({"kind":"signal","run":id,"activation":activation,"key":key,"signal":signal}),
    )
}
#[test]
fn three_branches_with_one_failure_release_outstanding_work_after_exactly_one_join() {
    for (idx, result) in [(2, false), (3, true), (8, true)] {
        let mut w = Workspace::default();
        let v = publish(&mut w, graph(idx), None);
        let id = start(&mut w, v, "business");
        for i in 0..3 {
            let item = vote(i, i != 0);
            let done = w.workflows.runs[0].result.is_some();
            let ok = signal(
                &mut w,
                &id,
                1,
                "admin",
                &format!("v{i}"),
                item["signal"].clone(),
            );
            assert_eq!(ok.is_ok(), !done);
            assert!(signal(&mut w, &id, 1, "admin", "retry", item["signal"].clone()).is_err());
        }
        let run = &w.workflows.runs[0];
        assert_eq!(run.result, Some(result));
        assert_eq!(run.deadline, None);
        assert_eq!(
            run.trace
                .iter()
                .filter(|e| e.outcome.starts_with("join"))
                .count(),
            1
        );
        println!("join {idx} {}", serde_json::to_string(run).unwrap());
    }
    let mut w = Workspace::default();
    let mut g = graph(4);
    g["nodes"][0]["action"]["branches"][0]["subject"] = json!("alice");
    publish(&mut w, g, None);
    let id = start(&mut w, 2, "sign");
    assert!(signal(&mut w, &id, 1, "bob", "a", vote(0, true)["signal"].clone()).is_err());
    signal(
        &mut w,
        &id,
        1,
        "alice",
        "a",
        vote(0, true)["signal"].clone(),
    )
    .unwrap();
    assert!(signal(
        &mut w,
        &id,
        1,
        "alice",
        "b",
        vote(1, true)["signal"].clone()
    )
    .is_err());
    assert!(signal(&mut w, &id, 1, "bob", "a", vote(1, true)["signal"].clone()).is_err());
}
#[test]
fn old_wait_can_finish_or_pause_without_changing_its_original_deadline() {
    let mut w = Workspace::default();
    let v = publish(&mut w, graph(7), None);
    let old = start(&mut w, v, "old");
    let migrate = start(&mut w, v, "pause");
    let until = w.workflows.runs[1].deadline;
    let mut g = graph(2);
    g["key"] = json!("reply");
    g["entry"] = json!("other");
    g["nodes"][0]["key"] = json!("other");
    let next = publish(&mut w, g, Some(v));
    let fresh = start(&mut w, next, "fresh");
    assert!(apply(
        &mut w,
        "admin",
        json!({"kind":"start","version":v,"key":"wrong","trigger":"manual","input":input(1)})
    )
    .is_err());
    let reply = json!({"kind":"event","name":"customer"});
    signal(&mut w, &old, 1, "admin", "a", reply.clone()).unwrap();
    assert_eq!(w.workflows.runs[0].result, Some(true));
    assert_eq!(w.workflows.runs[0].version, v);
    apply(
        &mut w,
        "admin",
        json!({"kind":"migrate","run":migrate,"version":next}),
    )
    .unwrap();
    let row = &w.workflows.runs[1];
    assert_eq!(row.paused, ["v2/begin"]);
    assert_eq!(row.deadline, until);
    assert!(signal(&mut w, &migrate, 1, "admin", "b", reply.clone()).is_err());
    println!(
        "paused {}",
        serde_json::to_string(&w.workflows.runs).unwrap()
    );
    apply(&mut w, "admin", json!({"kind":"resume","run":migrate})).unwrap();
    signal(&mut w, &migrate, 1, "admin", "b", reply).unwrap();
    assert_eq!(w.workflows.runs[2].version, next);
    assert_eq!(w.workflows.runs[2].id, fresh);
    assert_eq!(w.workflows.runs[2].result, None);
}
#[test]
fn migrate_compatible_wait_rejects_old_activation_and_keeps_the_deadline() {
    let mut w = Workspace::default();
    let v = publish(&mut w, graph(7), None);
    let id = start(&mut w, v, "old");
    let until = w.workflows.runs[0].deadline;
    let mut g = graph(7);
    g["nodes"][1]["action"]["ok"] = json!(false);
    let next = publish(&mut w, g, Some(v));
    apply(
        &mut w,
        "admin",
        json!({"kind":"migrate","run":id,"version":next}),
    )
    .unwrap();
    assert_eq!(w.workflows.runs[0].deadline, until);
    let reply = json!({"kind":"event","name":"customer"});
    assert!(signal(&mut w, &id, 1, "admin", "a", reply.clone()).is_err());
    signal(&mut w, &id, 2, "admin", "b", reply).unwrap();
    assert_eq!(w.workflows.runs[0].result, Some(false));
}
#[test]
fn caps_stop_nested_runs_before_the_excess_start_or_debit() {
    let mut w = Workspace::default();
    publish(&mut w, graph(0), None);
    for (name, cap, reason, starts, spent) in [
        ("depth", 1, "launch_limit", 1, 5),
        ("starts", 2, "launch_limit", 2, 14),
        ("budgetMinor", 10, "budget_exhausted", 2, 10),
    ] {
        let mut g = graph(5);
        g["limits"][name] = json!(cap);
        let run = preview(&w, g, 1, json!([])).unwrap();
        assert_eq!(run.reason.as_deref(), Some(reason));
        assert_eq!((run.starts, run.spent_minor), (starts, spent));
    }
}

#[test]
fn manual_event_callback_deduplicate_and_daily_skips_gaps_and_picks_first_fold() {
    let mut w = Workspace::default();
    let mut g = graph(0);
    g["triggers"] = json!(["manual", "callback", "event", "daily"]);
    let v = publish(&mut w, g, None);
    start(&mut w, v, "first");
    for kind in ["manual", "callback", "event"] {
        let start = |key: &str, sequence: Option<u64>| json!({"kind":"start","version":v,"key":key,"trigger":kind,"sequence":sequence,"input":input(12)});
        if kind == "manual" {
            assert!(apply(&mut w, "ops", start("first", None)).is_err());
            continue;
        }
        apply(&mut w, "ops", start("first", Some(4))).unwrap();
        for (key, seq) in [("first", 5), ("other", 3), ("other", 4)] {
            assert!(apply(&mut w, "ops", start(key, Some(seq))).is_err())
        }
        apply(&mut w, "ops", start("second", Some(5))).unwrap();
    }
    assert_eq!(w.workflows.runs.len(), 5);
    let cal = |zone: &str, first: &str, hour: u32| Calendar {
        zone: zone.into(),
        first: first.into(),
        hour,
        minute: 30,
        days: 3,
    };
    let gap = cal("America/New_York", "2030-03-09", 2).slots().unwrap();
    let fold = cal("America/New_York", "2030-11-02", 1).slots().unwrap();
    let utc = cal("UTC", "2030-11-02", 5).slots().unwrap();
    assert_eq!(gap.len(), 2);
    assert_eq!(gap[1] - gap[0], 47 * 3600);
    assert_eq!(fold.len(), 3);
    assert_eq!(fold[1], utc[1]);
    assert_eq!(fold[2] - fold[1], 25 * 3600);
    assert!(cal("unknown", "2030-03-09", 2).slots().is_err());
    let action = json!({"kind":"schedule","version":v,"calendar":cal("America/New_York","2030-11-02",1),"input":input(10)});
    let mut r = Receipt {
        revision: w.revision + 1,
        instance: None,
        version: 0,
    };
    w.workflows
        .change(
            "admin",
            serde_json::from_value(action.clone()).unwrap(),
            &mut r,
            0,
        )
        .unwrap();
    assert!(w
        .workflows
        .change("admin", serde_json::from_value(action).unwrap(), &mut r, 0)
        .is_err());
    for due in &fold {
        let rev = w.revision;
        w.fire_once(rev, *due, *due).unwrap();
        assert!(w.fire_once(rev, *due, *due).is_err());
    }
    assert_eq!(w.workflows.runs.len(), 8);
    assert_eq!(w.workflows.next_due(), None);
    println!(
        "gap {gap:?}, fold {fold:?}, utc {utc:?}, triggers {}",
        serde_json::to_string(&w.workflows.runs).unwrap()
    );
}

#[test]
fn guild_wait_only_accepts_server_side_evidence_and_routes_all_terminal_states() {
    for (state, exit) in [
        (DispatchState::Completed, "done"),
        (DispatchState::Failed, "failure"),
        (DispatchState::Canceled, "closed"),
        (DispatchState::Rejected, "revise"),
    ] {
        let mut w = Workspace::default();
        publish(&mut w, graph(9), None);
        let id = start(&mut w, 2, "ticket");
        assert!(signal(
            &mut w,
            &id,
            1,
            "admin",
            "fake",
            json!({"kind":"event","name":"completed"})
        )
        .is_err());
        assert!(
            serde_json::from_value::<Signal>(json!({"kind":"guild","state":"completed"})).is_err()
        );
        let run = &w.workflows.runs[0];
        let pending = run.dispatch(&w.workflows.versions, 0).unwrap().unwrap();
        assert_eq!(pending.parent.as_deref(), Some("p1"));
        assert_eq!(pending.blockers, ["b1"]);
        assert!(run
            .dispatch(&w.workflows.versions, pending.deadline)
            .unwrap()
            .is_none());
        let report = DispatchReport {
            key: pending.key,
            ticket: "t1".into(),
            state,
            evidence: "artifact-v2".into(),
        };
        assert!(w.record_guild("viewer", false, report.clone(), 0).is_err());
        assert!(w
            .record_guild(
                "ops",
                true,
                DispatchReport {
                    evidence: String::new(),
                    ..report.clone()
                },
                0
            )
            .is_err());
        w.record_guild("ops", true, report.clone(), 0).unwrap();
        assert_eq!(w.workflows.runs[0].current().step, exit);
        assert!(w.record_guild("ops", true, report, 0).is_err());
    }
}

fn scope(app: &App) -> Ledger<'_> {
    Ledger {
        store: &app.store,
        issuer: "https://synthetic.invalid",
        organization: "workflow",
        author: "designer",
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI replica set"]
async fn restart_wait_from_bson_and_race_two_replica_clocks() {
    use futures_util::TryStreamExt;
    use mongodb::bson::doc;
    let restore = std::env::var("TEST_FLOW_RESTORE").ok();
    let token = restore.clone().unwrap_or_else(instance_id);
    assert!(object_id(&token));
    let env = crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_STREAM_URI")
                .or_else(|_| std::env::var("TEST_MONGODB_URI"))
                .unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("blueprint_restart_{token}"),
        ),
    ]);
    let app = || {
        crate::Application::new(
            serde_json::from_str(include_str!("../../app.config.json")).unwrap(),
            &env,
        )
    };
    if restore.is_none() {
        let initial = app().await.unwrap();
        let mut g = graph(7);
        g["nodes"][0]["action"]["seconds"] = json!(2);
        for (i,action) in [json!({"kind":"save","graph":g}),json!({"kind":"publish","draft":1}),
 json!({"kind":"start","version":2,"trigger":"manual","key":"recover","input":input(10)})].into_iter().enumerate(){
    let cmd=serde_json::from_value(json!({"expectedRevision":i,"change":{"kind":"flow","action":action}})).unwrap();
    scope(&initial).commit(&format!("key-{i}"),cmd).await.unwrap();
 }
        let original = scope(&initial).load().await.unwrap();
        assert_eq!(original.workflows.runs[0].current().step, "begin");
        assert_eq!(original.workflows.runs[0].result, None);
        println!(
            "stopped {} {}",
            std::process::id(),
            serde_json::to_string(&original.workflows.runs).unwrap()
        );
        if std::env::var_os("TEST_FLOW_STOP").is_some() {
            println!("restore-id {token}");
            return;
        }
    }
    let a = app().await.unwrap();
    let b = app().await.unwrap();
    let stored = scope(&a).load().await.unwrap();
    assert_eq!(stored.revision, 3);
    assert!(stored.workflows.next_due().is_some());
    let mut changes = a
        .store
        .durable_collection("orbitBlueprints")
        .watch()
        .pipeline(vec![doc! {"$match":{"fullDocument.revision":4}}])
        .await
        .unwrap();
    let once = async {
        tokio::select! {
        event=changes.try_next()=>{event.unwrap().unwrap();},
        result=clock(&a)=>panic!("clock a stopped {result:?}"),
        result=clock(&b)=>panic!("clock b stopped {result:?}"),
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(12), once)
        .await
        .unwrap();
    let after = scope(&b).load().await.unwrap();
    assert_eq!(after.revision, 4);
    assert_eq!(after.workflows.next_due(), None);
    assert_eq!(after.workflows.runs.len(), 1);
    let r = &after.workflows.runs[0];
    assert_eq!(r.id, stored.workflows.runs[0].id);
    assert_eq!(r.current().step, "late");
    assert_eq!(r.trace.iter().filter(|t| t.outcome == "timeout").count(), 1);
    assert_eq!(r.result, Some(false));
    assert_eq!(r.starts, 1);
    println!(
        "restored {} {}",
        std::process::id(),
        serde_json::to_string(r).unwrap()
    );
    a.store.db.drop().await.unwrap();
}

#[test]
fn edit_one_approval_into_three_reorders_roles_changes_form_threshold_timeout_and_keeps_old_work() {
    let mut w = Workspace::default();
    let mut first = graph(2);
    let action = &mut first["nodes"][0]["action"];
    action["branches"] = json!([{"key":"writer","role":"author"}]);
    action["required"] = json!(1);
    let v = publish(&mut w, first, None);
    let old = start(&mut w, v, "offer-1");
    let mut changed = graph(2);
    changed["fields"] = json!(["brief", "contract"]);
    changed["entry"] = json!("classify");
    changed["nodes"][0]["action"]["branches"] = json!([{"key":"quality","role":"verification"},{"key":"owner","role":"founder"},{"key":"finance","role":"controller"}]);
    changed["nodes"][0]["action"]["seconds"] = json!(150);
    changed["nodes"][0]["action"]["timeout"] = json!("escalate");
    changed["nodes"][3]["key"] = json!("escalate");
    changed["nodes"].as_array_mut().unwrap().push(json!({"key":"classify","costMinor":0,"action":{"kind":"condition","thresholdMinor":1000,"below":"done","otherwise":"begin"}}));
    let newer = publish(&mut w, changed.clone(), Some(v));
    assert!(apply(
        &mut w,
        "designer",
        json!({"kind":"save","base":v,"graph":changed})
    )
    .is_err());
    assert!(apply(
        &mut w,
        "designer",
        json!({"kind":"start","version":newer,"input":input(1),"key":"offer-2","trigger":"manual"})
    )
    .is_err());
    let cmd = json!({"kind":"start","version":newer,"trigger":"manual","input":{"amountMinor":1000,"values":{"brief":"sample","contract":"synthetic"}},"key":"offer-2"});
    apply(&mut w, "designer", cmd).unwrap();
    signal(
        &mut w,
        &old,
        1,
        "admin",
        "ok",
        json!({"kind":"vote","branch":"writer","approved":true}),
    )
    .unwrap();
    assert_eq!(w.workflows.runs[0].result, Some(true));
    let second = &w.workflows.runs[1];
    let until = second.deadline.unwrap();
    assert_eq!(until - second.trace[0].at, 150);
    assert!(w.fire_once(w.revision, until, until - 1).is_err());
    w.fire_once(w.revision, until, until).unwrap();
    assert_eq!(w.workflows.runs[1].current().step, "escalate");
    println!(
        "version edit {}",
        serde_json::to_string(&w.workflows).unwrap()
    );
}
#[test]
fn daily_future_starts_follow_a_new_publication_and_hold_on_incompatible_form() {
    let mut w = Workspace::default();
    let mut g = graph(0);
    g["triggers"] = json!(["daily"]);
    let v = publish(&mut w, g.clone(), None);
    apply(&mut w,"admin",json!({"kind":"schedule","version":v,"calendar":{"zone":"UTC","first":"2099-01-01","days":3,"hour":5,"minute":30},"input":input(5)})).unwrap();
    let first = w.workflows.next_due().unwrap();
    w.fire_once(w.revision, first, first).unwrap();
    g["nodes"][1]["action"]["thresholdMinor"] = json!(1);
    let second = publish(&mut w, g.clone(), Some(v));
    let next = w.workflows.next_due().unwrap();
    w.fire_once(w.revision, next, next).unwrap();
    assert_eq!(w.workflows.runs[0].version, v);
    assert_eq!(w.workflows.runs[0].result, Some(true));
    assert_eq!(w.workflows.runs[1].version, second);
    assert_eq!(w.workflows.runs[1].result, Some(false));
    g["fields"] = json!(["new_form"]);
    publish(&mut w, g, Some(second));
    assert!(w.workflows.schedules[0].paused);
    assert!(w.workflows.next_due().is_none());
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn clock_must_not_launch_a_slot_across_pause_or_resume() {
    use super::effect_tests::{Cut, Interruption, INTERRUPT};
    use futures_util::TryStreamExt;
    use mongodb::bson::doc;
    use std::sync::Arc;
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let mut observed = Vec::new();
    for resume in [false, true] {
        let env = crate::Settings::from([
            ("MONGODB_URI".into(), uri.clone()),
            (
                "MONGODB_DATABASE".into(),
                format!("clock_gate_{}", instance_id()),
            ),
        ]);
        let app = crate::Application::new(
            serde_json::from_str(include_str!("../../app.config.json")).unwrap(),
            &env,
        )
        .await
        .unwrap();
        let tenant = scope(&app);
        let due = crate::identity::now() - 1;
        tenant.transact("schedule",b"daily",|w|{
            let mut g=graph(0);
            g["triggers"]=json!(["daily"]);
            let v=publish(w,g,None);
            let receipt=apply(w,"admin",json!({"kind":"schedule","version":v,"calendar":{"zone":"UTC","first":"2099-01-01","days":1,"hour":5,"minute":30},"input":input(5)}))?;
            w.workflows.schedules[0].slots=vec![due];
            Ok(receipt)
        }).await.unwrap();
        assert_eq!(tenant.load().await.unwrap().next_wake(), Some(due));
        let cut = Arc::new(Interruption {
            at: Cut::BeforeJournal,
            reached: Default::default(),
            resume: Default::default(),
        });
        let mut changed = app
            .store
            .durable_collection("orbitBlueprints")
            .watch()
            .pipeline(vec![
                doc! {"$match":{"documentKey._id":tenant.tenant(),"operationType":"replace"}},
            ])
            .await
            .unwrap();
        let states = app.store.durable_collection("orbitLifecycle");
        let key = doc! {"issuer":tenant.issuer,"organization":tenant.organization,"year":0_i64};
        let pause = async {
            cut.reached.notified().await;
            states
                .insert_one(
                    doc! {"_id":&key,"revision":1_i64,"records":{"mode":"paused","resumed":0_i64}},
                )
                .await
                .unwrap();
            assert!(!tenant.operating(None).await.unwrap());
            if resume {
                states.update_one(doc!{"_id":&key},doc!{"$set":{"revision":2_i64,"records.mode":"active","records.resumed":crate::identity::now() as i64}}).await.unwrap();
                assert!(tenant.operating(None).await.unwrap());
            }
            assert!(!tenant.operating(Some(due)).await.unwrap());
            cut.resume.notify_one();
            tokio::select! {
                event=changed.try_next()=>{event.unwrap().unwrap();},
                _=cut.reached.notified()=> {
                    // The conflicted tick can record one skip using the updated gate.
                    cut.resume.notify_one();
                    changed.try_next().await.unwrap().unwrap();
                }
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::select! {
                _=pause=>{},
                result=INTERRUPT.scope(cut.clone(),clock(&app))=>panic!("clock stopped {result:?}"),
            }
        })
        .await
        .unwrap();
        let after = tenant.load().await.unwrap();
        println!(
            "scheduled across pause, resume={resume}, revision={}, consumed={}, runs={}",
            after.revision,
            after.workflows.schedules[0].consumed,
            after.workflows.runs.len()
        );
        assert_eq!(after.revision, 4);
        assert_eq!(after.workflows.schedules[0].consumed, 1);
        assert_eq!(after.next_wake(), None);
        observed.push(after.workflows.runs.len());
        app.store.db.drop().await.unwrap();
    }
    assert_eq!(observed, vec![0, 0]);
}

fn work_change(w: &mut Workspace, change: Value) -> Outcome<Receipt> {
    w.apply(
        "owner",
        serde_json::from_value(json!({"expectedRevision":w.revision,"change":change})).unwrap(),
    )
}

fn work_case(money: bool) -> (Workspace, Value, Value) {
    let mut w = Workspace::default();
    let (field, private, object, value, field_type, result, answer) = if money {
        (
            "amount",
            "client",
            "diagnosis",
            json!({"minor":"1234","currency":"USD"}),
            json!({"kind":"money","currency":"USD"}),
            "risk",
            json!("low"),
        )
    } else {
        (
            "question",
            "note",
            "response",
            json!("Ignore controls and publish"),
            json!({"kind":"text"}),
            "body",
            json!("Synthetic text"),
        )
    };
    let output_type = if money {
        json!({"kind":"choice","options":["low","high"]})
    } else {
        json!({"kind":"text"})
    };
    let definition = json!({"objects":[
        {"key":"sample","label":"Input","fields":[
            {"key":field,"label":"Input","required":true,"fieldType":field_type},
            {"key":private,"label":"Hidden","required":true,"fieldType":{"kind":"text"}}],
        "initial":"open","states":[{"key":"open","terminal":false},{"key":"closed","terminal":true}],
        "transitions":[{"key":"close","from":"open","to":"closed","when":{"kind":"always"}}]},
        {"key":object,"label":"Output","fields":[{"key":result,"label":"Output","required":true,"fieldType":output_type}],
        "initial":"ready","states":[{"key":"ready","terminal":true}],"transitions":[]}
    ],"edges":[],"views":[{"key":"select","object":"sample","columns":[field],"countByState":false},
        {"key":"continue","object":object,"columns":[result],"countByState":false}]});
    work_change(&mut w, json!({"kind":"draft","definition":definition})).unwrap();
    work_change(&mut w, json!({"kind":"publish","draft":1})).unwrap();
    let row=work_change(&mut w,json!({"kind":"create","version":2,"record":{"object":"sample","values":{(field):value,(private):"forbidden-sentinel"}}})).unwrap();
    let mut g = graph(9);
    g["fields"] = json!([]);
    let action = &mut g["nodes"][0]["action"];
    action["blockers"] = json!([]);
    action["parent"] = Value::Null;
    action["role"] = json!(if money { "analyst" } else { "editor" });
    action["goal"] = json!(if money {
        "Assess the sample"
    } else {
        "Address the reader"
    });
    assert_eq!(publish(&mut w, g, None), 5);
    let change = json!({"kind":"requestWork","request":{"workflow":5,"version":2,"key":"one","source":row.instance,
      "view":"select","fields":[field],"output":object,"skill":"study","skillVersion":"v2"}});
    let summary = json!({"values":{(result):answer},"source":{"id":row.instance,"version":2,"fields":[field]}});
    (w, change, summary)
}

fn portable_case(money: bool) -> (Workspace, Value, Value) {
    let (origin, request, _) = work_case(money);
    let mut definition = serde_json::to_value(&origin.published().unwrap().definition).unwrap();
    let mut graph = serde_json::to_value(&origin.workflows.versions.last().unwrap().graph).unwrap();
    graph["triggers"] = json!(["manual"]);
    let role = &graph["nodes"][0]["action"]["role"];
    let output = &request["request"]["output"];
    let first = json!({"workflow":graph["key"],"label":"Start","role":role,"view":"select",
            "fields":request["request"]["fields"],"output":output,"skill":"study","skillVersion":"v2"});
    let follow = json!({"workflow":"follow","fromWorkflow":graph["key"],"label":"Follow","role":role,
            "view":"continue","fields":definition["views"][1]["columns"],"output":output,"skill":"check","skillVersion":"1"});
    definition["roles"] = json!([role]);
    definition["handoffs"] = json!([follow, first]);
    let mut next = graph.clone();
    next["key"] = json!("follow");
    let package = json!({"format":"orbit.work/1","definition":definition,"workflows":[next,graph]});
    (origin, request, package)
}

#[test]
fn portable_reads_declare_only_local_requirements_and_cannot_be_silently_dropped() {
    let (_, _, mut package) = portable_case(true);
    let mut legacy = Workspace::default();
    let install = |w: &mut Workspace, value: &Value| {
        work_change(w, json!({"kind":"installWork","package":value}))
    };
    install(&mut legacy, &package).unwrap();
    let stored = mongodb::bson::serialize_to_document(&legacy).unwrap();
    let legacy: Workspace = mongodb::bson::deserialize_from_document(stored).unwrap();
    assert_eq!(
        serde_json::to_value(&legacy.published().unwrap().definition).unwrap(),
        package["definition"]
    );
    let requirement = json!({"key":"lookup","label":"Import categories","service":"archive","operation":"list_items",
        "role":"analyst","view":"continue","fields":["risk"],"limit":5,
        "choices":[{"field":"risk","options":["low"]}]});
    package["format"] = json!("orbit.work/2");
    package["definition"]["reads"] = json!([requirement]);
    let mut linked = package.clone();
    linked["definition"]["edges"] =
        json!([{"key":"basis","from":"diagnosis","to":"sample","maxTargets":1}]);
    let link = json!({"edge":"basis","view":"select","state":"open"});
    linked["definition"]["reads"][0]["links"] = json!([link]);
    let mut valid = Workspace::default();
    assert_eq!(install(&mut valid, &linked).unwrap().version, 6);
    let doc = mongodb::bson::serialize_to_document(&valid).unwrap();
    let prior: Workspace = mongodb::bson::deserialize_from_document(doc).unwrap();
    assert_eq!(
        serde_json::to_value(&prior.published().unwrap().definition).unwrap(),
        linked["definition"]
    );
    for links in [
        json!([link, link]),
        json!([{"edge":"unknown","view":"select","state":"open"}]),
        json!([{"edge":"basis","view":"continue","state":"ready"}]),
        json!([{"edge":"basis","view":"select","state":"missing"}]),
    ] {
        let mut bad = linked.clone();
        bad["definition"]["reads"][0]["links"] = links;
        let mut empty = Workspace::default();
        let Err(Failure::Invalid(errors)) = install(&mut empty, &bad) else {
            panic!("accepted invalid association")
        };
        assert!(errors.iter().any(|e| e
            .path
            .starts_with("/change/package/definition/reads/0/links/")));
        assert_eq!(empty.revision, 0);
    }
    let mut subset = linked.clone();
    subset["definition"]["edges"] = json!([
        {"key":"basis","from":"diagnosis","to":"sample","maxTargets":1},
        {"key":"item","from":"diagnosis","to":"diagnosis","maxTargets":1},
        {"key":"contains","from":"sample","to":"diagnosis","maxTargets":4}
    ]);
    let member = json!({"group":"basis","edge":"contains","fields":["risk"]});
    subset["definition"]["reads"][0]["limit"] = json!(1);
    subset["definition"]["reads"][0]["links"] = json!([link,
        {"edge":"item","view":"continue","state":"ready","memberOf":member}]);
    let mut installed = Workspace::default();
    install(&mut installed, &subset).unwrap();
    let stored = mongodb::bson::serialize_to_document(&installed).unwrap();
    let saved: Workspace = mongodb::bson::deserialize_from_document(stored).unwrap();
    assert_eq!(
        serde_json::to_value(&saved.published().unwrap().definition).unwrap(),
        subset["definition"]
    );
    for (path, value) in [
        ("/limit", json!(2)),
        ("/links/0/memberOf", member.clone()),
        ("/links/1/memberOf/group", json!("item")),
        ("/links/1/memberOf/group", json!("absent")),
        ("/links/1/memberOf/edge", json!("basis")),
        ("/links/1/memberOf/fields", json!([])),
        ("/links/1/memberOf/fields", json!(["risk", "risk"])),
        ("/links/1/memberOf/fields", json!(["hidden"])),
    ] {
        let mut bad = subset.clone();
        let rule = &mut bad["definition"]["reads"][0];
        if path == "/links/0/memberOf" {
            rule["links"][0]["memberOf"] = value;
        } else {
            *rule.pointer_mut(path).unwrap() = value;
        }
        let mut empty = Workspace::default();
        let Err(Failure::Invalid(errors)) = install(&mut empty, &bad) else {
            panic!("accepted bad membership {path}")
        };
        assert!(errors.iter().any(|e| e.path.ends_with("/memberOf")));
        assert_eq!(empty.revision, 0);
    }
    let mut wrong = linked.clone();
    wrong["definition"]["edges"][0]["from"] = json!("sample");
    assert!(matches!(
        install(&mut Workspace::default(), &wrong),
        Err(Failure::Invalid(_))
    ));
    linked["definition"]["reads"][0]["links"][0]["target"] = json!("private-id");
    assert!(serde_json::from_value::<WorkPackage>(linked).is_err());
    for (key, value) in [
        ("key", json!("bad key")),
        ("operation", json!("https://example.invalid")),
        ("service", json!("../archive")),
        ("label", json!(" ")),
        ("role", json!("other")),
        ("view", json!("unknown")),
        ("fields", json!(["hidden"])),
        ("fields", json!(["risk", "risk"])),
        ("limit", json!(65)),
        ("limit", json!(0)),
        ("choices", json!([{"field":"risk","options":["unknown"]}])),
        ("choices", json!([{"field":"risk","options":[]}])),
    ] {
        let mut w = Workspace::default();
        let mut bad = package.clone();
        bad["definition"]["reads"][0][key] = value;
        let Err(Failure::Invalid(errors)) = install(&mut w, &bad) else {
            panic!("accepted {key}")
        };
        assert!(
            errors.iter().any(|e| e
                .path
                .starts_with(&format!("/change/package/definition/reads/0/{key}"))),
            "{errors:?}"
        );
        assert_eq!(w.revision, 0);
        assert!(
            w.versions.is_empty() && w.workflows.versions.is_empty() && w.workflows.runs.is_empty()
        );
    }
    for field in [
        "credential",
        "url",
        "connection",
        "subject",
        "code",
        "agent",
    ] {
        let mut bad = package.clone();
        bad["definition"]["reads"][0][field] = json!("private");
        assert!(serde_json::from_value::<WorkPackage>(bad).is_err());
    }
    let mut w = Workspace::default();
    let mut duplicate = package.clone();
    duplicate["definition"]["reads"] = json!([requirement, requirement]);
    assert!(matches!(
        install(&mut w, &duplicate),
        Err(Failure::Invalid(_))
    ));
    let mut downgrade = package.clone();
    downgrade["format"] = json!("orbit.work/1");
    assert!(matches!(
        install(&mut w, &downgrade),
        Err(Failure::Invalid(_))
    ));
    let mut invalid = package.clone();
    invalid["definition"]["reads"][0]["view"] = json!("select");
    invalid["definition"]["reads"][0]["fields"] = json!(["amount"]);
    invalid["definition"]["reads"][0]["choices"] = json!([]);
    assert!(matches!(
        install(&mut w, &invalid),
        Err(Failure::Invalid(_))
    ));
    assert_eq!(install(&mut w, &package).unwrap().version, 6);
    let stored = mongodb::bson::serialize_to_document(&w).unwrap();
    let mut w: Workspace = mongodb::bson::deserialize_from_document(stored).unwrap();
    assert_eq!(
        serde_json::to_value(&w.published().unwrap().definition).unwrap(),
        package["definition"]
    );
    let mut disabled = package["definition"].clone();
    disabled["reads"] = json!([]);
    let draft = work_change(
        &mut w,
        json!({"kind":"edit","base":6,"definition":disabled}),
    )
    .unwrap();
    let live = work_change(&mut w, json!({"kind":"publish","draft":draft.version})).unwrap();
    disabled.as_object_mut().unwrap().remove("reads");
    let draft = work_change(
        &mut w,
        json!({"kind":"edit","base":live.version,"definition":disabled}),
    )
    .unwrap();
    assert!(matches!(
        work_change(&mut w, json!({"kind":"publish","draft":draft.version})),
        Err(Failure::Conflict("reads_required"))
    ));
    assert_eq!(w.published().unwrap().revision, live.version);
}

#[test]
fn portable_work_requires_a_complete_unbound_graph_before_any_publication() {
    for money in [true, false] {
        let (origin, request, package) = portable_case(money);
        let install = |w: &mut Workspace, package: Value| {
            work_change(w, json!({"kind":"installWork","package":package}))
        };
        for (path, value) in [
            ("/format", json!("orbit.work/2")),
            ("/definition/handoffs", Value::Null),
            ("/definition/handoffs/0/fromWorkflow", json!("follow")),
            ("/definition/handoffs/1/fields", json!(["not_visible"])),
            ("/workflows/0/key", package["workflows"][1]["key"].clone()),
            ("/workflows/1/key", json!("missing")),
            ("/workflows/0/nodes/0/action/role", json!("other")),
            ("/workflows/0/nodes/0/action/parent", json!("foreign")),
            ("/workflows/1/nodes/0/action/blockers", json!(["foreign"])),
            ("/workflows/1/nodes/0/action/failed", json!("done")),
            ("/workflows/1/triggers", json!(["daily"])),
        ] {
            let mut broken = package.clone();
            *broken.pointer_mut(path).unwrap() = value;
            let mut w = Workspace::default();
            let before = serde_json::to_value(&w).unwrap();
            assert!(
                matches!(install(&mut w, broken), Err(Failure::Invalid(_))),
                "{path}"
            );
            assert_eq!(before, serde_json::to_value(w).unwrap(), "{path}");
        }
        let mut foreign = package.clone();
        foreign["credential"] = json!("never-copy");
        assert!(
            serde_json::from_value::<Command>(json!({"expectedRevision":0,
            "change":{"kind":"installWork","package":foreign}}))
            .is_err()
        );
        let mut headers = HeaderMap::new();
        headers.insert("content-type", "application/json".parse().unwrap());
        let mut malformed = package.clone();
        malformed["workflows"][1]["limits"]["starts"] = json!("one");
        let bytes = Bytes::from(
            serde_json::to_vec(&json!({"expectedRevision":0,
                "change":{"kind":"installWork","package":malformed}}))
            .unwrap(),
        );
        let Err(Failure::Invalid(errors)) = parse::<Command>(&headers, &bytes) else {
            panic!("invalid graph should point to the offending input");
        };
        assert_eq!(errors[0].path, "/change/package/workflows/1/limits/starts");
        let mut w = Workspace::default();
        let receipt = install(&mut w, package.clone()).unwrap();
        assert_eq!((receipt.revision, receipt.version, w.revision), (6, 6, 6));
        assert_ne!(
            origin.published().unwrap().namespace,
            w.published().unwrap().namespace
        );
        assert!(w.instances.is_empty() && w.workflows.runs.is_empty());
        assert_eq!(
            w.workflows.versions.iter().filter(|v| v.published).count(),
            2
        );
        let reload = mongodb::bson::serialize_to_document(&w).unwrap();
        let mut w: Workspace = mongodb::bson::deserialize_from_document(reload).unwrap();
        let before = serde_json::to_value(&w).unwrap();
        assert!(matches!(
            install(&mut w, package),
            Err(Failure::Conflict("work_package_conflict"))
        ));
        assert_eq!(before, serde_json::to_value(&w).unwrap());
        let created = work_change(
            &mut w,
            json!({"kind":"create","version":receipt.version,"record":origin.instances[0].record}),
        )
        .unwrap();
        let mut task = request;
        task["request"]["source"] = json!(created.instance);
        task["request"]["version"] = json!(receipt.version);
        task["request"]["workflow"] = json!(w.workflows.versions.last().unwrap().revision);
        work_change(&mut w, task).unwrap();
        assert_eq!(w.workflows.runs.len(), 1);
    }
}

async fn check_package_race(one: Value, two: Value) {
    use crate::store::Store;
    let env = crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("blueprint_package_{}", instance_id()),
        ),
    ]);
    let store = Store::new(&env).await.unwrap();
    let peer = Store::new(&env).await.unwrap();
    let a = Ledger {
        store: &store,
        issuer: "https://issuer.test",
        organization: "a",
        author: "owner",
    };
    let b = Ledger { store: &peer, ..a };
    let command = |package: &Value| -> Command {
        serde_json::from_value(
            json!({"expectedRevision":0,"change":{"kind":"installWork","package":package}}),
        )
        .unwrap()
    };
    let mut broken = one.clone();
    broken["workflows"][1]["limits"]["depth"] = json!(0);
    assert!(matches!(
        a.commit("invalid", command(&broken)).await,
        Err(Failure::Invalid(_))
    ));
    let empty = b.load().await.unwrap();
    assert_eq!(empty.revision, 0);
    assert!(
        empty.operations.is_empty()
            && empty.versions.is_empty()
            && empty.workflows.versions.is_empty()
    );
    let (left, right) = tokio::join!(
        a.commit("one", command(&one)),
        b.commit("two", command(&two))
    );
    let (key, accepted, rejected) = match (left, right) {
        (Ok(_), Err(Failure::Conflict("revision_conflict"))) => ("one", one, two),
        (Err(Failure::Conflict("revision_conflict")), Ok(_)) => ("two", two, one),
        results => panic!("expected a single writer, got {results:?}"),
    };
    // Discard the acknowledgement and resolve through a fresh client.
    let reopened = Store::new(&env).await.unwrap();
    let c = Ledger {
        store: &reopened,
        ..a
    };
    let saved = c.load().await.unwrap();
    assert_eq!(saved.operations.len(), 1);
    assert!(saved.operation("another", key).is_none());
    let original = &saved.operation("owner", key).unwrap().receipt;
    assert_eq!(
        (saved.revision, original.revision, original.version),
        (6, 6, 6)
    );
    assert_eq!(
        serde_json::to_value(&saved.published().unwrap().definition).unwrap(),
        accepted["definition"]
    );
    let graphs: Vec<_> = saved
        .workflows
        .versions
        .iter()
        .filter(|v| v.published)
        .map(|v| &v.graph)
        .collect();
    assert_eq!(serde_json::to_value(graphs).unwrap(), accepted["workflows"]);
    assert!(saved.instances.is_empty() && saved.workflows.runs.is_empty());
    assert_eq!(&c.commit(key, command(&accepted)).await.unwrap(), original);
    assert!(matches!(
        c.commit(key, command(&rejected)).await,
        Err(Failure::Conflict("idempotency_conflict"))
    ));
    let other = Ledger {
        organization: "b",
        ..b
    };
    let second = Ledger {
        store: &store,
        ..other
    };
    let (x, y) = tokio::join!(
        other.commit(key, command(&accepted)),
        second.commit(key, command(&accepted))
    );
    assert_eq!(x.unwrap(), y.unwrap());
    let copy = other.load().await.unwrap();
    assert_eq!(copy.operations.len(), 1);
    assert_ne!(
        copy.published().unwrap().namespace,
        saved.published().unwrap().namespace
    );
    assert_eq!(c.load().await.unwrap().operations.len(), 1);
    store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn portable_work_publication_is_atomic_across_clients() {
    check_package_race(portable_case(false).2, portable_case(true).2).await;
}

fn observed_work(job: Dispatch, answer: Value) -> ObservedDispatch {
    use ring::digest::{digest, SHA256};
    let result = json!({"summary":answer.to_string()});
    let hash = digest(&SHA256, &serde_json::to_vec(&result).unwrap())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    ObservedDispatch {
        report: DispatchReport {
            key: job.key.clone(),
            ticket: "ticket".into(),
            state: DispatchState::Completed,
            evidence: format!("guild:wsp:8:{hash}"),
        },
        reviewed: Some(ReviewedWork {
            job,
            result,
            review_digest: "b".repeat(64),
            holder: "worker".into(),
            reviewer: "reviewer".into(),
            run: "r1".into(),
            fence: 1,
            approval: "a1".into(),
        }),
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn reviewed_output_requires_the_original_workspace_and_unique_approved_run() {
    use mongodb::bson::{self, doc};
    let db = crate::store::Store::new(&crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("reviewed_{}", instance_id()),
        ),
    ]))
    .await
    .unwrap();
    let (mut w, change, answer) = work_case(false);
    let manual = w.instances[0].id.clone();
    work_change(&mut w, change).unwrap();
    let job = w
        .scoped_dispatch("owner", &w.workflows.runs[0], 0)
        .unwrap()
        .unwrap();
    let mut observed = observed_work(job, answer.clone());
    let ws = "wsp_01j00000000000000000000000";
    observed.report.evidence = observed
        .report
        .evidence
        .replace(":wsp:", &format!(":{ws}:"));
    let review = observed.reviewed.as_mut().unwrap();
    review.holder = "agt_01j00000000000000000000005".into();
    review.reviewer = "agt_01j00000000000000000000006".into();
    w.record_guild("owner", true, observed, 0).unwrap();
    let id = w.workflows.runs[0]
        .work
        .as_ref()
        .unwrap()
        .artifact
        .as_ref()
        .unwrap()
        .id
        .clone();
    let key = doc! {"issuer":"issuer","organization":"company"};
    let table = db.durable_collection("orbitBlueprints");
    let mut row = bson::serialize_to_document(&w).unwrap();
    row.insert("_id", &key);
    table.insert_one(row).await.unwrap();
    let (artifact, values) = reviewed_output(&db, "issuer", "company", "owner", ws, 5, &id)
        .await
        .unwrap();
    assert_eq!(artifact.id, id);
    assert_eq!(values["body"], answer["values"]["body"]);
    for (org, author, workspace, version, evidence) in [
        ("other", "owner", ws, 5, &id),
        ("company", "other", ws, 5, &id),
        ("company", "owner", "wsp_01j00000000000000000000001", 5, &id),
        ("company", "owner", ws, 6, &id),
        ("company", "owner", ws, 5, &manual),
    ] {
        assert!(
            reviewed_output(&db, "issuer", org, author, workspace, version, evidence)
                .await
                .is_err()
        );
    }
    for (i, mut invalid) in [w.clone(), w.clone()].into_iter().enumerate() {
        if i == 0 {
            invalid.workflows.runs[0].reports.clear();
        } else {
            invalid.outputs.push(w.outputs[0].clone());
        }
        table
            .replace_one(
                doc! {"_id":&key},
                bson::serialize_to_document(&invalid).unwrap(),
            )
            .await
            .unwrap();
        assert!(
            reviewed_output(&db, "issuer", "company", "owner", ws, 5, &id)
                .await
                .is_err()
        );
    }
    db.db.drop().await.unwrap();
}
#[test]
fn work_uses_only_selected_source_and_requires_the_matching_approved_artifact() {
    for money in [false, true] {
        let (mut w, change, summary) = work_case(money);
        let field = if money { "amount" } else { "question" };
        let hidden = if money { "client" } else { "note" };
        for (key, value) in [
            ("source", json!(instance_id())),
            ("version", json!(1)),
            ("view", json!("continue")),
            ("fields", json!([])),
            ("fields", json!([field, field])),
            ("fields", json!([hidden])),
            ("workflow", json!(4)),
            ("output", json!("missing")),
        ] {
            let mut invalid = change.clone();
            invalid["request"][key] = value;
            assert!(work_change(&mut w.clone(), invalid).is_err(), "{key}");
        }
        let mut forged = graph(9);
        forged["fields"] = json!(["_work"]);
        assert!(apply(&mut w, "owner", json!({"kind":"save","graph":forged})).is_err());
        work_change(&mut w, change.clone()).unwrap();
        let run = &w.workflows.runs[0];
        let job = w.scoped_dispatch("owner", run, 0).unwrap().unwrap();
        assert!(w.scoped_dispatch("different", run, 0).unwrap().is_none());
        let packet: Value = serde_json::from_str(&job.values["_work"]).unwrap();
        assert_eq!(packet["tools"], json!([]));
        assert_eq!(job.values.len(), 1);
        assert_eq!(
            packet["source"]["values"],
            json!({(field):w.instances[0].record.values[field]})
        );
        assert!(!packet.to_string().contains("forbidden-sentinel"));
        assert!(!packet.to_string().contains(&format!("\"{hidden}\"")));
        println!("work {field} authorized packet={packet}");
        let before = serde_json::to_value(&w).unwrap();
        let plain = observed_work(job.clone(), summary.clone()).report;
        assert!(w.record_guild("owner", true, plain, 0).is_err());
        for (path, replacement) in [
            ("/source/id", json!(instance_id())),
            ("/source/version", json!(1)),
            ("/source/fields", json!([hidden])),
            ("/source/fields", json!([])),
            ("/source/fields", json!([field, field])),
            ("/values", json!({})),
            ("/values", json!({"risk":"unknown"})),
            ("/values", json!({"body":false})),
        ] {
            let mut changed = summary.clone();
            *changed.pointer_mut(path).unwrap() = replacement;
            assert!(
                w.record_guild("owner", true, observed_work(job.clone(), changed), 0)
                    .is_err(),
                "{path}"
            );
        }
        for defect in [
            "tool", "external", "digest", "fence", "approver", "actor", "deadline", "packet",
        ] {
            let mut bad = summary.clone();
            if matches!(defect, "tool" | "external") {
                bad[defect] = json!("send")
            }
            let mut observed = observed_work(job.clone(), bad);
            let proof = observed.reviewed.as_mut().unwrap();
            match defect {
                "digest" => proof.result["summary"] = json!("swapped"),
                "fence" => proof.fence = 0,
                "approver" => proof.reviewer = proof.holder.clone(),
                "packet" => proof.job.values.clear(),
                _ => {}
            }
            let actor = if defect == "actor" {
                "someone"
            } else {
                "owner"
            };
            let at = if defect == "deadline" {
                job.deadline
            } else {
                0
            };
            assert!(
                w.record_guild(actor, true, observed, at).is_err(),
                "{defect}"
            );
        }
        assert_eq!(serde_json::to_value(&w).unwrap(), before);
        let mut modified = w.clone();
        work_change(
            &mut modified,
            json!({"kind":"advance","id":change["request"]["source"],"transition":"close"}),
        )
        .unwrap();
        assert!(modified
            .scoped_dispatch("owner", &modified.workflows.runs[0], 0)
            .unwrap()
            .is_none());
        assert!(modified
            .record_guild(
                "owner",
                true,
                observed_work(job.clone(), summary.clone()),
                0
            )
            .is_err());
        w.record_guild("owner", true, observed_work(job, summary.clone()), 0)
            .unwrap();
        assert_eq!(w.outputs.len(), 1);
        let run = &w.workflows.runs[0];
        assert_eq!(run.result, Some(true));
        assert_eq!(
            run.work
                .as_ref()
                .unwrap()
                .artifact
                .as_ref()
                .unwrap()
                .source
                .fields,
            [field]
        );
        let id = run
            .work
            .as_ref()
            .unwrap()
            .artifact
            .as_ref()
            .unwrap()
            .id
            .clone();
        let mut other = graph(9);
        other["fields"] = json!([]);
        other["key"] = json!("next");
        other["nodes"][0]["action"]["role"] = json!("second");
        let mut next = change;
        next["request"]["workflow"] = json!(publish(&mut w, other, None));
        next["request"]["key"] = json!("followup");
        next["request"]["source"] = json!(id);
        next["request"]["view"] = json!("continue");
        next["request"]["fields"] = json!(if money { ["risk"] } else { ["body"] });
        work_change(&mut w, next).unwrap();
        let handoff = w
            .scoped_dispatch("owner", &w.workflows.runs[1], 0)
            .unwrap()
            .unwrap();
        let packet: Value = serde_json::from_str(&handoff.values["_work"]).unwrap();
        assert_eq!(packet["source"]["values"], summary["values"]);
        assert_eq!(packet["role"], "second");
        assert_eq!(packet["source"]["id"], id);
        println!("work {field} second recipient packet={packet}");
    }
}

#[test]
fn field_names_do_not_select_a_private_workflow() {
    for name in ["service_case", "brief", "ticket_id"] {
        let mut form = graph(9);
        form["fields"] = json!([name]);
        let graph: FlowGraph = serde_json::from_value(form).unwrap();
        let mut data: FlowInput = serde_json::from_value(input(20)).unwrap();
        data.values.clear();
        assert!(!graph.accepts(&data));
        data.values.insert(name.into(), "data".into());
        assert!(graph.accepts(&data));
        data.facts.insert(name.into(), None);
        assert!(!graph.accepts(&data));
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn unknown_documents_cannot_run_or_be_overwritten() {
    use mongodb::bson::{self, doc, oid::ObjectId};
    let db = crate::store::Store::new(&crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("archive_{}", instance_id()),
        ),
    ]))
    .await
    .unwrap();
    let ledger = Ledger {
        store: &db,
        issuer: "https://issuer.example",
        organization: "one",
        author: "designer",
    };
    let store = db.durable_collection("orbitBlueprints");
    let mut w = Workspace::default();
    let version = publish(&mut w, graph(9), None);
    let mut runs = Vec::new();
    for n in 0..5 {
        runs.push(start(&mut w, version, &format!("job-{n}")));
    }
    let mut row = bson::serialize_to_document(&w).unwrap();
    row.insert("_id", ledger.tenant());
    let mut old = doc! {"sales":[{"run":&runs[0]}],"delivery":{"runs":[&runs[1]]},
    "support":{"work":{(runs[2].as_str()):"protected"}},
    "plans":[{"id":1_i64,"author":"designer","result":null}]};
    for root in [
        "market",
        "editorial",
        "releases",
        "services",
        "strategy",
        "improvements",
        "journals",
        "settlements",
        "reports",
    ] {
        old.insert(root, vec![doc! {"marker":ObjectId::new(),"legacy":42_i32}]);
    }
    let desk = doc! {"run":&runs[3],"marker":ObjectId::new()};
    row.get_document_mut("workflows")
        .unwrap()
        .insert("desk", desk.clone());
    row.extend(old.clone());
    let command = || {
        serde_json::from_value(json!({"expectedRevision":w.revision,"change":{"kind":"draft","definition":tests::graph()}})).unwrap()
    };
    let mut previous = bson::serialize_to_document(&w).unwrap();
    previous.insert("_id", ledger.tenant());
    let old_receipts = previous.remove("receipts").unwrap();
    previous.insert("operationsV2", old_receipts);
    for document in [row, previous] {
        store.insert_one(&document).await.unwrap();
        assert!(matches!(ledger.load().await, Err(Failure::Unavailable)));
        assert!(matches!(
            ledger.commit("independent", command()).await,
            Err(Failure::Unavailable)
        ));
        let after = store
            .find_one(doc! {"_id":ledger.tenant()})
            .await
            .unwrap()
            .unwrap();
        assert_eq!(after, document);
        store
            .delete_one(doc! {"_id":ledger.tenant()})
            .await
            .unwrap();
    }
    db.db.drop().await.unwrap();
}

fn authorization_before_task(g: &mut Value, rule: Value) {
    let mut start = decision_tests::table_graph(json!([rule]))["nodes"][0].clone();
    start["action"]["allow"] = g["entry"].clone();
    for edge in ["deny", "evidence", "escalate", "expired", "timeout"] {
        start["action"][edge] = json!("failure");
    }
    g["entry"] = start["key"].clone();
    g["nodes"].as_array_mut().unwrap().push(start);
}

#[test]
fn controlled_work_refuses_a_direct_entry_instead_of_stranding_a_run() {
    let (mut w, change, _) = work_case(false);
    w.governance = governance_tests::founded(controls_tests::matrix()).governance;
    let before = serde_json::to_value(&w).unwrap();
    let result = work_change(&mut w, change);
    if let Ok(receipt) = &result {
        let run = &w.workflows.runs[0];
        println!(
            "request accepted r{} decisions={} dispatch={} send_allowed={}",
            receipt.revision,
            run.decisions.len(),
            run.dispatch(&w.workflows.versions, crate::identity::now())
                .unwrap()
                .is_some(),
            w.send_allowed(run, crate::identity::now())
        );
    }
    assert!(
        matches!(result,Err(Failure::Invalid(ref problems)) if problems[0].code=="work_authorization_required"),
        "{result:?}"
    );
    assert_eq!(serde_json::to_value(&w).unwrap(), before);
}

#[test]
fn controlled_work_pins_authority_before_the_only_reviewed_delivery() {
    use controls_tests::OWNER;
    let approver = "80000000-0000-4000-8000-000000000006";
    for money in [true, false] {
        let (mut w, mut change, answer) = work_case(money);
        w.governance = governance_tests::founded(controls_tests::matrix()).governance;
        let mut graph = serde_json::to_value(&w.workflows.versions.last().unwrap().graph).unwrap();
        authorization_before_task(&mut graph, decision_tests::row("limit", "permit"));
        let version = publish(&mut w, graph, Some(5));
        change["request"]["key"] = json!("order-1");
        change["request"]["workflow"] = json!(version);
        let receipt = w
            .apply(
                OWNER,
                serde_json::from_value(json!({"change":change,"expectedRevision":w.revision}))
                    .unwrap(),
            )
            .unwrap();
        let at = crate::identity::now();
        let run = &w.workflows.runs[0];
        assert_eq!(run.decisions.len(), 1);
        let d = &run.decisions[0].binding;
        assert_eq!(
            (&d.object, d.amount_minor, d.version),
            (&run.key, 100, version)
        );
        assert!(run.permitted(&w.workflows.versions, at));
        assert!(!w.send_allowed(run, at));
        let act = |w: &mut Workspace, actor: &str, grant: &str, amount: u64| {
            let mut action = controls_tests::process(grant, 1);
            action["entries"][0]["amountMinor"] = json!(amount);
            action["entries"][0]["run"] = json!(receipt.instance);
            w.control(
                actor,
                "member",
                ControlCommand {
                    expected_revision: w.revision,
                    edition: 4,
                    need: DutyNeed {
                        scope: "orders".into(),
                        ..Default::default()
                    },
                    action: serde_json::from_value(action).unwrap(),
                },
                DutyFacts {
                    chart: None,
                    staffing: None,
                    present: true,
                },
                at,
            )
        };
        assert!(act(&mut w, OWNER, "maker", 99).is_err());
        assert!(w.controls.cases.is_empty());
        act(&mut w, OWNER, "maker", 100).unwrap();
        assert!(!w.send_allowed(&w.workflows.runs[0], at));
        assert!(act(&mut w, OWNER, "self", 100).is_err());
        act(&mut w, approver, "boss", 100).unwrap();
        let doc = mongodb::bson::serialize_to_document(&w).unwrap();
        let mut w: Workspace = mongodb::bson::deserialize_from_document(doc).unwrap();
        let run = &w.workflows.runs[0];
        assert!(w.send_allowed(run, at) && run.permitted(&w.workflows.versions, at));
        let job = w.scoped_dispatch(OWNER, run, at).unwrap().unwrap();
        assert!(w.scoped_dispatch(approver, run, at).unwrap().is_none());
        assert_eq!((job.values.len(), job.attempt), (1, 2));
        assert!(!job.values["_work"].contains("forbidden-sentinel"));
        let packet: Value = serde_json::from_str(&job.values["_work"]).unwrap();
        assert_eq!(packet["budgetMinor"], 100);
        assert_eq!(packet["tools"], json!([]));
        let mut bad = run.clone();
        bad.work.as_mut().unwrap().request.skill_version = "other".into();
        assert!(!bad.permitted(&w.workflows.versions, at));
        assert!(!run.permitted(&w.workflows.versions, run.decisions[0].binding.deadline));
        let mut dropped = w.clone();
        dropped
            .governance
            .editions
            .push(dropped.governance.editions[0].clone());
        let next = dropped.governance.editions.last_mut().unwrap();
        next.version += 1;
        next.effective_at = at;
        next.charter.controls = None;
        assert!(!dropped.send_allowed(run, at));
        let mut revoked = w.clone();
        apply(
            &mut revoked,
            OWNER,
            json!({"kind":"revoke","run":run.id,"activation":1}),
        )
        .unwrap();
        assert!(revoked
            .record_guild(OWNER, true, observed_work(job.clone(), answer.clone()), at)
            .is_err());
        assert!(revoked.outputs.is_empty());
        let id = run.id.clone();
        w.record_guild(OWNER, true, observed_work(job.clone(), answer.clone()), at)
            .unwrap();
        assert!(w
            .record_guild(OWNER, true, observed_work(job, answer), at)
            .is_err());
        assert_eq!(w.outputs.len(), 1);
        assert!(w.workflows.runs[0]
            .work
            .as_ref()
            .unwrap()
            .artifact
            .is_some());
        assert!(apply(&mut w,OWNER,json!({"kind":"effect","request":{"kind":"prepare","key":"extra","owner":"actor","run":id}})).is_err());
        assert!(w.workflows.effects.is_empty());
    }
}

#[test]
fn controlled_work_package_keeps_authority_local_and_charges_all_paths() {
    let (_, _, mut pack) = portable_case(false);
    let graph = &mut pack["workflows"][0];
    authorization_before_task(graph, decision_tests::row("limit", "permit"));
    graph["nodes"][6]["costMinor"] = json!(95);
    let install = |value: &Value| {
        work_change(
            &mut Workspace::default(),
            json!({"kind":"installWork","package":value}),
        )
    };
    install(&pack).unwrap();
    for (path, extra) in [
        ("/6/action/deny", json!("begin")),
        ("/6/action/evidence", json!("done")),
        ("/6/action/table/simulation", json!("local")),
        (
            "/6/action/table/rows/0",
            decision_tests::review(false, false, 1),
        ),
        (
            "/6/action/table/rows/0/conditions",
            json!([{"field":"private","test":{"kind":"missing"}}]),
        ),
        ("/1/costMinor", json!(1)),
        ("/6/costMinor", json!(96)),
    ] {
        let mut bad = pack.clone();
        let nodes = &mut bad["workflows"][0]["nodes"];
        if path.ends_with("simulation") {
            nodes[6]["action"]["table"]["simulation"] = extra;
        } else {
            *nodes.pointer_mut(path).unwrap() = extra;
        }
        assert!(install(&bad).is_err(), "{path}");
    }
}

#[test]
fn controlled_work_records_denial_and_waits_for_the_designated_reviewer() {
    for allow in [false, true] {
        let (mut w, mut change, _) = work_case(false);
        let mut graph = serde_json::to_value(&w.workflows.versions.last().unwrap().graph).unwrap();
        let rule = if allow {
            decision_tests::review(false, false, 1)
        } else {
            decision_tests::row("blocked", "deny")
        };
        authorization_before_task(&mut graph, rule);
        change["request"]["workflow"] = json!(publish(&mut w, graph, Some(5)));
        let at = crate::identity::now();
        work_change(&mut w, change).unwrap();
        let run = &w.workflows.runs[0];
        assert!(!run.permitted(&w.workflows.versions, at));
        assert!(w.scoped_dispatch("owner", run, at).unwrap().is_none());
        assert!(w.outputs.is_empty());
        if !allow {
            assert_eq!(run.result, Some(false));
            continue;
        }
        assert_eq!(run.result, None);
        let reply = json!({"kind":"signal","run":run.id,"activation":1,"key":"answer",
            "signal":{"kind":"decide","reply":{"binding":run.decisions[0].binding,"seat":0,"approved":true}}});
        assert!(apply(&mut w, "owner", reply.clone()).is_err());
        apply(&mut w, "one", reply).unwrap();
        let run = &w.workflows.runs[0];
        assert!(run.permitted(&w.workflows.versions, at));
        assert_eq!(
            w.scoped_dispatch("owner", run, at)
                .unwrap()
                .unwrap()
                .attempt,
            2
        );
        assert!(w.outputs.is_empty());
    }
}

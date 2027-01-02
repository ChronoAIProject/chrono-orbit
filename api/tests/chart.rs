use super::*;
use futures_util::future::join;

pub(super) fn graph(n: usize) -> Value {
    let nodes = (0..n)
        .map(|i| json!({"id":format!("p{i}"),"kind":"unit","label":format!("Unit {i}"),"from":0}))
        .collect::<Vec<_>>();
    let edges = (1..n)
        .map(|i| edge(i, i - 1, "line", 0))
        .collect::<Vec<_>>();
    json!({"nodeKinds":["unit"],"relations":[{"kind":"line","acyclic":true,"maxOutgoing":1},{"kind":"project","acyclic":true,"maxOutgoing":1},{"kind":"help","acyclic":false}],"nodes":nodes,"edges":edges})
}

fn edge(source: usize, target: usize, kind: &str, from: i64) -> Value {
    json!({"id":format!("{kind}-{source}-{target}"),"kind":kind,"source":format!("p{source}"),"target":format!("p{target}"),"scope":"local","from":from})
}

fn command(revision: i64, change: Value) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":format!("44567890-1234-4234-8234-{revision:012}"),"expectedRevision":revision,"change":change})
}

pub(super) fn draft(revision: i64, chart: Value) -> Value {
    command(revision, json!({"kind":"draft","chart":chart}))
}
pub(super) fn publish(revision: i64, at: i64) -> Value {
    command(
        revision,
        json!({"kind":"publish","draft":revision,"effectiveAt":at}),
    )
}

pub(super) async fn setup(app: &App, h: &HeaderMap, org: &str) -> String {
    expect(
        app,
        M::PUT,
        &format!("{DIRECTORY}/{org}/bindings/{REQUEST}"),
        h,
        input(),
        200,
    )
    .await;
    format!("{DIRECTORY}/{org}/chart")
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn chart_rejects_only_simultaneous_cycles_and_keeps_original_schedule() {
    let server = authority(Default::default()).await;
    let db = format!("chart_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let other = replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    let path = setup(&app, &h, A).await;
    let when = now() as i64 + 3600;
    let delegated = || proxy(FOUNDER, "account:read");
    let solo = draft(0, graph(1));
    let (r1, r2) = join(
        expect(&app, M::PUT, &path, &h, solo.clone(), 200),
        expect(&other, M::PUT, &path, &delegated(), solo, 200),
    )
    .await;
    assert_eq!(r1, r2);
    expect(&app, M::PUT, &path, &h, draft(0, graph(2)), 409).await;
    expect(&app, M::PUT, &path, &delegated(), publish(1, 0), 200).await;
    let initial = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    assert_eq!(initial["version"], 2);
    for (extra, reason) in [
        (edge(0, 2, "line", when), "chart_cycle"),
        (edge(2, 0, "line", when), "chart_cardinality"),
        (edge(2, 9, "help", 0), "chart_reference"),
    ] {
        let mut bad = graph(3);
        bad["edges"].as_array_mut().unwrap().push(extra);
        let error = expect(&app, M::PUT, &path, &h, draft(2, bad), 422).await;
        assert_eq!(error["error"], reason);
        assert_eq!(error["path"], "/edges/2");
    }
    assert_eq!(
        expect(&app, M::GET, &path, &h, Value::Null, 200).await["revision"],
        2
    );
    let mut next = graph(5);
    next["edges"].as_array_mut().unwrap().extend([
        edge(4, 1, "project", when),
        edge(0, 1, "help", 0),
        edge(1, 0, "help", 0),
    ]);
    next["edges"][4]["until"] = json!(when + 1);
    expect(&app, M::PUT, &path, &h, draft(2, next), 200).await;
    expect(&app, M::PUT, &path, &h, publish(3, when - 7200), 409).await;
    expect(&other, M::PUT, &path, &h, publish(3, when), 200).await;
    for (t, version, n, e) in [(when - 1, 2, 1, 0), (when, 4, 5, 7), (when + 1, 4, 5, 6)] {
        let url = format!("{path}?at={t}");
        let current = expect(&app, M::GET, &url, &h, Value::Null, 200).await;
        assert_eq!(
            current,
            expect(&other, M::GET, &url, &delegated(), Value::Null, 200).await
        );
        assert_eq!(current["version"], version);
        assert_eq!(current["active"]["nodes"].as_array().unwrap().len(), n);
        assert_eq!(current["active"]["edges"].as_array().unwrap().len(), e);
    }
    let mut adjacent = graph(2);
    adjacent["edges"][0]["until"] = json!(when);
    adjacent["edges"]
        .as_array_mut()
        .unwrap()
        .push(edge(0, 1, "line", when));
    expect(&app, M::PUT, &path, &h, draft(4, adjacent), 200).await;
    expect(&app, M::PUT, &path, &h, draft(5, graph(128)), 200).await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn chart_is_local_and_rejects_peer_declarations_without_granting_access() {
    let server = authority(Default::default()).await;
    let db = format!("chart_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    let a = setup(&app, &h, A).await;
    let b = setup(&app, &h, B).await;
    for (path, peer) in [(&a, B), (&b, A)] {
        for declaration in [
            json!([]),
            json!([{"id":"joint","peer":peer,"scope":"review","from":0}]),
        ] {
            let mut invalid = graph(1);
            invalid["agreements"] = declaration;
            expect(&app, M::PUT, path, &h, draft(0, invalid), 400).await;
        }
        let n = if peer == B { 2 } else { 3 };
        expect(&app, M::PUT, path, &h, draft(0, graph(n)), 200).await;
        expect(&app, M::PUT, path, &h, publish(1, 0), 200).await;
    }
    for (path, n) in [(&a, 2), (&b, 3)] {
        let view = expect(&app, M::GET, path, &h, Value::Null, 200).await;
        assert_eq!(view["active"]["nodes"].as_array().unwrap().len(), n);
        assert!(view["active"].get("agreements").is_none());
    }
    let guest = login(&app, GUEST).await;
    expect(&app, M::GET, &a, &guest, Value::Null, 403).await;
    expect(&app, M::GET, &b, &guest, Value::Null, 404).await;
    expect(
        &app,
        M::GET,
        &a,
        &browser(&app, FOUNDER, None),
        Value::Null,
        401,
    )
    .await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn chart_renames_preserve_identity_scope_and_published_appointments() {
    let server = authority(Default::default()).await;
    let db = format!("chart_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let other = replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    let path = setup(&app, &h, A).await;
    for (method, name) in [("get", "getCompanyChart"), ("put", "updateCompanyChart")] {
        assert_eq!(
            discovered_path(&app, method, name)
                .await
                .replace("{organization}", A),
            path
        );
    }
    let write = async |cmd: Value, code| {
        let receipt = expect(&app, M::PUT, &path, &h, cmd.clone(), code).await;
        let actor = proxy(FOUNDER, "account:read");
        assert_eq!(
            receipt,
            expect(&other, M::PUT, &path, &actor, cmd, code).await
        );
        receipt
    };
    let read = async |at: i64| {
        let url = format!("{path}?at={at}");
        let view = expect(&app, M::GET, &url, &h, Value::Null, 200).await;
        let actor = proxy(FOUNDER, "account:read");
        assert_eq!(
            view,
            expect(&other, M::GET, &url, &actor, Value::Null, 200).await
        );
        println!("chart slice {at} {} {}", view["version"], view["active"]);
        view
    };
    let base = now() as i64 + 3600;
    let cut = base + 30;
    let mut solo = graph(1);
    solo["nodeKinds"] = json!(["owner"]);
    solo["nodes"][0]["kind"] = json!("owner");
    let levels = graph(5);
    let mut matrix = levels.clone();
    matrix["edges"]
        .as_array_mut()
        .unwrap()
        .push(edge(4, 1, "project", base + 10));
    let mut committee = matrix.clone();
    committee["nodeKinds"] = json!(["unit", "committee"]);
    committee["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"p5","kind":"committee","label":"Review","from":base+20,"until":cut+1}));
    let mut appointment = edge(4, 5, "help", base + 20);
    appointment["until"] = json!(cut + 1);
    committee["edges"].as_array_mut().unwrap().push(appointment);
    for (i, (chart, at)) in [
        (solo, 0),
        (levels, base),
        (matrix, base + 10),
        (committee.clone(), base + 20),
    ]
    .into_iter()
    .enumerate()
    {
        let rev = i as i64 * 2;
        write(draft(rev, chart), 200).await;
        write(publish(rev + 1, at), 200).await;
        let snapshot = read(if i == 0 { base - 1 } else { at }).await;
        assert_eq!(snapshot["version"], rev + 2);
        assert_eq!(
            snapshot["active"]["nodes"].as_array().unwrap().len(),
            [1, 5, 5, 6][i]
        );
        assert_eq!(
            snapshot["active"]["edges"].as_array().unwrap().len(),
            [0, 4, 5, 6][i]
        );
    }
    let prior = read(cut - 1).await;
    assert!(prior["active"]["edges"][5].get("label").is_none());
    let mut shared = committee;
    shared["nodes"][5]["label"] = json!("Transition committee");
    shared["edges"][5]["label"] = json!("Asset review");
    shared["nodeKinds"]
        .as_array_mut()
        .unwrap()
        .push(json!("shared"));
    shared["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"p6","kind":"shared","label":"Shared services","from":cut}));
    for i in [1, 3] {
        shared["edges"]
            .as_array_mut()
            .unwrap()
            .push(edge(i, 6, "help", cut));
    }
    let saved = write(draft(8, shared.clone()), 200).await;
    for invalid in ["", " name", "bad\nname"] {
        let mut wrong = shared.clone();
        wrong["edges"][5]["label"] = json!(invalid);
        assert_eq!(write(draft(9, wrong), 422).await["path"], "/edges/5");
    }
    let mut too_long = shared.clone();
    too_long["edges"][5]["until"] = json!(cut + 2);
    assert_eq!(write(draft(9, too_long), 422).await["path"], "/edges/5");
    let mut mismatch = shared.clone();
    mismatch["edges"][5]["label"] = json!("Other");
    write(draft(8, mismatch), 409).await;
    write(publish(9, cut), 200).await;
    assert_eq!(saved, write(draft(8, shared), 200).await);
    let before = read(cut - 1).await;
    assert_eq!(before["active"], prior["active"]);
    assert_eq!(before["version"], 8);
    let at = read(cut).await;
    assert_eq!(at["version"], 10);
    assert_eq!(at["active"]["nodes"][5]["label"], "Transition committee");
    assert_eq!(at["active"]["nodes"][6]["id"], "p6");
    let mut renamed = prior["active"]["edges"][5].clone();
    renamed["label"] = json!("Asset review");
    assert_eq!(at["active"]["edges"][5], renamed);
    let after = read(cut + 1).await;
    assert_eq!(after["version"], 10);
    let ended = &after["active"];
    assert_eq!(ended["nodes"].as_array().unwrap().len(), 6);
    assert!(ended["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|n| n["id"] != "p5"));
    let edges = ended["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 7);
    assert!(edges
        .iter()
        .all(|e| e["target"] != "p5" && e["source"] != "p5"));
    assert_eq!(edges.iter().filter(|e| e["target"] == "p6").count(), 2);
    assert_eq!(read(cut - 1).await, before);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn chart_display_name_cannot_supply_a_duty_scope_or_reuse_a_version() {
    use crate::blueprint::DutyNeed;
    let server = authority(Default::default()).await;
    let app = replica(&server, &format!("chart_{}", ObjectId::new())).await;
    let h = login(&app, FOUNDER).await;
    let path = setup(&app, &h, A).await;
    let mut chart = graph(2);
    for (rev, label) in [(0, "Review"), (2, "Payments")] {
        chart["edges"][0]["label"] = json!(label);
        for cmd in [draft(rev, chart.clone()), publish(rev + 1, 0)] {
            expect(&app, M::PUT, &path, &h, cmd, 200).await;
        }
        for (version, scope, present) in [
            (rev + 2, "local", true),
            (rev + 2, label, false),
            (rev, "local", false),
        ] {
            let need = DutyNeed {
                node: Some("p1".into()),
                edge: Some("line-1-0".into()),
                version: Some(version),
                scope: scope.into(),
                ..Default::default()
            };
            let (_, facts) = crate::companies::responsibility_context(
                &app,
                &proxy(FOUNDER, "account:read"),
                &M::GET,
                A,
                &need,
            )
            .await
            .unwrap();
            assert_eq!((facts.chart, facts.present), (Some(rev + 2), present));
        }
    }
    app.store.db.drop().await.unwrap();
}

use super::*;
use futures_util::future::join;

pub(super) fn graph(n: usize) -> Value {
    let nodes = (0..n)
        .map(|i| json!({"id":format!("p{i}"),"kind":"unit","label":format!("Unit {i}"),"from":0}))
        .collect::<Vec<_>>();
    let edges = (1..n)
        .map(|i| edge(i, i - 1, "line", 0))
        .collect::<Vec<_>>();
    json!({"nodeKinds":["unit"],"relations":[{"kind":"line","acyclic":true,"maxOutgoing":1},{"kind":"project","acyclic":true,"maxOutgoing":1},{"kind":"help","acyclic":false}],"nodes":nodes,"edges":edges,"agreements":[]})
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
async fn chart_agreement_needs_reciprocal_authorization_and_never_grants_access() {
    let server = authority(Default::default()).await;
    let db = format!("chart_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    let a = setup(&app, &h, A).await;
    let b = setup(&app, &h, B).await;
    let collab = |org: &str, scope: &str| {
        let mut chart = graph(1);
        chart["agreements"] = json!([{"id":"joint","peer":org,"scope":scope,"from":0}]);
        chart
    };
    for (rev, peer, scope, path, matched) in [
        (0, B, "review", &a, 0),
        (0, A, "other", &b, 0),
        (2, A, "review", &b, 1),
        (4, A, "other", &b, 0),
    ] {
        expect(&app, M::PUT, path, &h, draft(rev, collab(peer, scope)), 200).await;
        expect(&app, M::PUT, path, &h, publish(rev + 1, 0), 200).await;
        let view = expect(&app, M::GET, &a, &h, Value::Null, 200).await;
        assert_eq!(
            view["active"]["agreements"].as_array().unwrap().len(),
            matched
        );
        let guest = login(&app, GUEST).await;
        expect(&app, M::GET, &a, &guest, Value::Null, 403).await;
        expect(&app, M::GET, &b, &guest, Value::Null, 404).await;
    }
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

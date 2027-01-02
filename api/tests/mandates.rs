use super::*;

#[tokio::test]
async fn mandates_require_an_identity_on_both_catalogs() {
    let app = Application::new(defaults(), &settings()).await.unwrap();
    for (method, operation, suffix) in [
        ("get", "listCompanyMandates", "mandates"),
        ("get", "getCompanyMandate", "mandates/{mandate}"),
        ("put", "updateCompanyMandate", "mandates/{mandate}"),
        (
            "get",
            "getCompanyRepresentation",
            "representations/{target}/{mandate}",
        ),
    ] {
        let path = discovered_path(&app, method, operation).await;
        assert_eq!(path, format!("{DIRECTORY}/{{organization}}/{suffix}"));
        let path = path
            .replace("{organization}", A)
            .replace("{mandate}", REQUEST)
            .replace("{target}", B);
        let verb = if method == "put" { M::PUT } else { M::GET };
        expect(&app, verb, &path, &HeaderMap::new(), json!({}), 401).await;
    }
}

use departments::{PEER, WS};
use staffing::{approve, hire, onboard, trial, uuid, write};
const TARGET_WS: &str = "wsp_01j00000000000000000000001";

#[test]
fn every_mandate_read_gate_and_narrowing_boundary_matters() {
    for changed in 0..8 {
        for fields in 0..8 {
            let bits = |m: u8| (m & 1 != 0, m & 2 != 0, m & 4 != 0);
            for same in [true, false] {
                assert_eq!(
                    policy::mandate_delta(same, bits(changed), bits(fields)),
                    same && changed != 0 && changed & fields == changed
                );
            }
        }
    }
    for n in 0..32 {
        let b = |i| n & (1 << i) != 0;
        assert_eq!(
            policy::mandate_visible(!b(0), (10, 20), 10, b(1), b(2), b(3), b(4)),
            n == 31
        );
        assert_eq!(
            policy::mandate_appointment(b(0), b(1), b(2), b(3), b(4)),
            n == 31
        );
    }
    for at in [9, 20, 21] {
        assert!(!policy::mandate_visible(
            false,
            (10, 20),
            at,
            true,
            true,
            true,
            true
        ));
    }
    for old in 1..8 {
        for next in 0..8 {
            for end in [10, 12, 19, 20, 21] {
                let fields = |mask: i32, t| (mask & 1 != 0, mask & 2 != 0, mask & 4 != 0, t);
                assert_eq!(
                    policy::mandate_narrow(fields(old, 20), fields(next, end), 10, 12),
                    end > 12
                        && end <= 20
                        && next > 0
                        && old & next == next
                        && (end < 20 || old != next)
                );
            }
        }
    }
    assert!(!policy::mandate_change(1, 1, true, false, true));
    assert!(!policy::mandate_change(0, 0, false, true, false));
    assert!(!policy::mandate_change(1, 1, false, true, true));
    assert!(!policy::mandate_change(1, 0, false, false, true));
}

// Independent workspace for B. Create its chart, routing and version through
// the same public API used by an administrator. No shared employee directory.
async fn target(server: &MockServer, app: &App, h: &HeaderMap) -> MockServer {
    let routes = departments::roster_routes(Default::default())
        .route(
            "/v1/me",
            get(|| async {
                Json(json!({"person_present":true,"subject":FOUNDER,
            "memberships":[{"workspace_id":TARGET_WS,"role":"admin"}]}))
            }),
        )
        .route(
            "/v1/workspaces/{workspace}",
            get(|| async {
                Json(json!({"id":TARGET_WS,
            "owner":{"type":"organization","id":B},"state":"active"}))
            }),
        );
    let board = MockServer::start(routes).await;
    let mut owner = replica(server, app.store.db.name()).await;
    Arc::get_mut(&mut owner).unwrap().guild_origin = Some(board.url.clone());
    let chart = chart::setup(&owner, h, B).await;
    expect(
        &owner,
        M::PUT,
        &chart,
        h,
        chart::draft(0, departments::structure(false)),
        200,
    )
    .await;
    expect(&owner, M::PUT, &chart, h, chart::publish(1, 0), 200).await;
    let path = format!("{DIRECTORY}/{B}/workspaces/{TARGET_WS}/departments/p0");
    let result = expect(
        &owner,
        M::PUT,
        &path,
        h,
        departments::combined(REQUEST, 0, 2),
        200,
    )
    .await;
    assert_eq!(result["state"], "matched");
    let graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    let mut graph = graphs[9].clone();
    graph["nodes"][0]["action"]["role"] = json!("p0");
    graph["nodes"][0]["action"]["goal"] = json!("not-visible-in-mandate");
    let mut headers = h.clone();
    headers.insert("idempotency-key", "target-draft".parse().unwrap());
    expect(&owner,M::POST,&format!("{DIRECTORY}/{B}/blueprint"),&headers,
        json!({"expectedRevision":0,"change":{"kind":"flow","action":{"kind":"save","graph":graph}}}),200).await;
    board
}

fn grant_input(end: u64) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"expectedRevision":0,"requestId":REQUEST,
      "change":{"kind":"grant","grant":{"workflow":"article","step":"begin","version":1,
        "action":"draft","workspaceId":TARGET_WS,"from":1,
        "delegate":{"subject":GUEST,"organizationId":A,"workspaceId":WS,
        "appointmentId":uuid(3),"agentId":PEER,"scope":"change"}},
        "limit":{"role":true,"goal":true,"acceptance":false,"until":end}}})
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn mandates_cross_company_scope_lost_reply_suspension_and_revocation() {
    let state = Arc::new(Mutex::new(Authority {
        peer_member: true,
        ..Default::default()
    }));
    let (provider, _employees, app, other, h, p, _) = staffing::setup_with(state.clone()).await;
    let _board = target(&provider, &app, &h).await;
    let reader = login(&other, GUEST).await;
    let proxy_read = || proxy(GUEST, "account:read");
    let admin = || proxy(FOUNDER, "account:read");
    let list = format!("{DIRECTORY}/{B}/mandates");
    let path = format!("{list}/{REQUEST}");
    let assigned = format!("{DIRECTORY}/{A}/representations/{B}/{REQUEST}");
    let end = now() + 7200;
    let cmd = grant_input(end);
    let changes = async |app: &App, h: HeaderMap, payload: Value, status| {
        expect(app, M::PUT, &path, &h, payload, status).await
    };
    let read = async |app: &App, h: HeaderMap, status| {
        expect(app, M::GET, &assigned, &h, Value::Null, status).await
    };
    read(&other, proxy_read(), 404).await;
    for (ptr, value, code) in [
        ("/change/grant/delegate/subject", json!(FOUNDER), 400),
        ("/change/grant/version", json!(2), 409),
        ("/change/grant/workspaceId", json!(WS), 409),
        ("/change/grant/step", json!("done"), 409),
        ("/change/grant/workflow", json!("other"), 409),
        ("/change/limit/until", json!(now() - 1), 400),
        ("/change/grant/action", json!("service"), 400),
        (
            "/change/grant/delegate/agentId",
            json!("same-display-name"),
            400,
        ),
        ("/subject", json!(GUEST), 409),
    ] {
        let mut invalid = cmd.clone();
        *invalid.pointer_mut(ptr).unwrap() = value;
        changes(&app, admin(), invalid, code).await;
    }
    let mut extra = cmd.clone();
    extra["change"]["grant"]["admin"] = json!(true);
    changes(&app, h.clone(), extra, 400).await;
    assert_eq!(
        expect(&app, M::GET, &list, &h, Value::Null, 200).await["items"],
        json!([])
    );
    let (r1, r2) = tokio::join!(
        changes(&app, h.clone(), cmd.clone(), 200),
        changes(&other, admin(), cmd.clone(), 200)
    );
    assert_eq!(r1, r2);
    assert_eq!(r1["revision"], 1);
    let mut tampered = cmd.clone();
    tampered["change"]["grant"]["action"] = json!("publish");
    changes(&other, admin(), tampered, 409).await;
    let jti = proxy_read();
    read(&app, jti.clone(), 404).await;
    read(&other, jti, 401).await;
    for (i, operation) in [approve("change", 1), trial("change", PEER), hire(2, 50)]
        .into_iter()
        .enumerate()
    {
        write(&app, &h, &p, i as i64, operation, 200).await;
    }
    read(&app, reader.clone(), 404).await;
    write(&app, &h, &p, 3, onboard(3), 200).await;
    let first = read(&other, reader.clone(), 200).await;
    let second = read(&app, proxy_read(), 200).await;
    assert_eq!(first["mandate"], second["mandate"]);
    assert_eq!(first["target"], B);
    assert_eq!(first["mandate"]["grant"]["action"], "draft");
    assert!(first.get("publicationScope").is_none());
    for private in [FOUNDER, "not-visible-in-mandate", "history", "requestId"] {
        assert!(!first.to_string().contains(private));
    }
    // Admin of both organizations is not the representative.
    read(&other, h.clone(), 404).await;
    expect(&app, M::GET, &path, &reader, Value::Null, 404).await;
    changes(&app, proxy_read(), cmd.clone(), 404).await;
    state.lock().unwrap().peer_member = false;
    read(&other, reader.clone(), 404).await;
    state.lock().unwrap().peer_member = true;
    let narrow = json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":OTHER,"expectedRevision":1,
        "change":{"kind":"narrow","limit":{"role":true,"goal":false,"acceptance":false,"until":end-1}}});
    let mut broaden = narrow.clone();
    broaden["change"]["limit"]["acceptance"] = json!(true);
    changes(&app, h.clone(), broaden, 409).await;
    let mut extend = narrow.clone();
    extend["change"]["limit"]["until"] = json!(end + 1);
    changes(&app, admin(), extend, 409).await;
    let saved = changes(&other, admin(), narrow.clone(), 200).await;
    assert_eq!(saved["channel"], "service");
    assert_eq!(saved, changes(&app, h.clone(), narrow, 200).await);
    let terms = read(&other, proxy_read(), 200).await;
    assert_eq!(terms["mandate"]["revision"], 2);
    assert_eq!(terms["mandate"]["limit"]["goal"], false);
    let mut publish = cmd.clone();
    publish["requestId"] = json!(uuid(16));
    publish["change"]["grant"]["action"] = json!("publish");
    expect(
        &app,
        M::PUT,
        &format!("{list}/{}", uuid(16)),
        &h,
        publish,
        200,
    )
    .await;
    assert_eq!(
        expect(&app, M::GET, &list, &admin(), Value::Null, 200).await["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        expect(
            &app,
            M::GET,
            &format!("{DIRECTORY}/{A}/mandates"),
            &h,
            Value::Null,
            200
        )
        .await["items"],
        json!([])
    );
    let revoke = json!({"issuer":ISSUER,"subject":FOUNDER,"expectedRevision":2,"requestId":uuid(31),"change":{"kind":"revoke"}});
    let mut forged = revoke.clone();
    forged["change"]["grant"] = json!("another");
    changes(&app, h.clone(), forged, 400).await;
    // Stop the second membership read, revoke on another replica, then release it.
    let pause = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    {
        let mut s = state.lock().unwrap();
        s.skip_roles = 1;
        s.pause_role = Some(pause.clone());
    }
    let (_, retired) = tokio::join!(read(&app, reader.clone(), 404), async {
        tokio::time::timeout(std::time::Duration::from_secs(5), pause.0.notified())
            .await
            .unwrap();
        let result = changes(&other, admin(), revoke.clone(), 200).await;
        pause.1.notify_one();
        result
    });
    assert_eq!(retired["revision"], 3);
    assert_eq!(r1, changes(&other, admin(), cmd, 200).await);
    assert_eq!(retired, changes(&app, h.clone(), revoke, 200).await);
    read(&app, reader.clone(), 404).await;
    read(&other, proxy_read(), 404).await;
    let original = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(original["history"], json!([r1, saved, retired]));
    assert_eq!(
        original,
        expect(&other, M::GET, &path, &h, Value::Null, 200).await
    );
    let share = format!("{DIRECTORY}/{A}/representations/{B}/{}", uuid(16));
    let publish_view = expect(&app, M::GET, &share, &reader, Value::Null, 200).await;
    assert_eq!(publish_view["mandate"]["grant"]["action"], "publish");
    // Initial publication changes the entire company graph. Registration of
    // terms before a baseline exists does not qualify as a scoped release.
    assert_eq!(publish_view["publicationScope"], "blocked");
    write(
        &app,
        &h,
        &p,
        4,
        json!({"kind":"duty","order":{"kind":"suspend","agentId":PEER}}),
        200,
    )
    .await;
    expect(&other, M::GET, &share, &reader, Value::Null, 404).await;
    expect(&app, M::GET, &share, &proxy_read(), Value::Null, 404).await;
    let flow = expect(
        &app,
        M::GET,
        &format!("{DIRECTORY}/{B}/blueprint"),
        &h,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(flow["revision"], 1);
    assert_eq!(flow["workflows"]["versions"][0]["published"], false);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn publication_checks_the_entire_delta_from_the_last_release_without_disclosing_it() {
    let state = Arc::new(Mutex::new(Authority {
        peer_member: true,
        ..Default::default()
    }));
    let (provider, _employees, app, other, h, p, _) = staffing::setup_with(state.clone()).await;
    let _board = target(&provider, &app, &h).await;
    let reader = login(&other, GUEST).await;
    for (i, action) in [
        approve("change", 1),
        trial("change", PEER),
        hire(2, 50),
        onboard(3),
    ]
    .into_iter()
    .enumerate()
    {
        write(&app, &h, &p, i as i64, action, 200).await;
    }
    let root = format!("{DIRECTORY}/{B}/blueprint");
    let commit = async |base: i64, action: Value| {
        let mut headers = h.clone();
        headers.insert("idempotency-key", format!("change-{base}").parse().unwrap());
        expect(
            &app,
            M::POST,
            &root,
            &headers,
            json!({"expectedRevision":base,"change":{"kind":"flow","action":action}}),
            200,
        )
        .await
    };
    commit(1, json!({"kind":"publish","draft":1})).await;
    // Make the first publication a different baseline. The check must compare
    // against the latest release of this key, not an earlier version or draft.
    let mut next = expect(&app, M::GET, &root, &h, Value::Null, 200).await["workflows"]["versions"]
        [1]["graph"]
        .clone();
    next["limits"]["budgetMinor"] = json!(105);
    commit(2, json!({"kind":"save","base":2,"graph":next})).await;
    commit(3, json!({"kind":"publish","draft":3})).await;
    let baseline = expect(&app, M::GET, &root, &h, Value::Null, 200).await["workflows"]["versions"]
        [3]["graph"]
        .clone();
    let mut draft = baseline.clone();
    draft["nodes"][0]["action"]["goal"] = json!("private proposed goal");
    let mut revision = 4;
    let end = now() + 7200;
    for (pointer, value, status) in [
        ("/limits/budgetMinor", json!(110), "blocked"),
        ("/nodes/0/costMinor", json!(6), "blocked"),
        ("/nodes/1/costMinor", json!(1), "blocked"),
        ("/nodes/0/action/seconds", json!(800), "blocked"),
        (
            "/nodes/0/action/acceptance",
            json!("private criteria"),
            "blocked",
        ),
        ("/triggers", json!(["manual"]), "blocked"),
        (
            "/nodes/0/action/goal",
            baseline["nodes"][0]["action"]["goal"].clone(),
            "blocked",
        ),
        (
            "/nodes/0/action/goal",
            json!("private proposed goal"),
            "withinScope",
        ),
    ] {
        let mut graph = draft.clone();
        *graph.pointer_mut(pointer).unwrap() = value;
        commit(
            revision,
            json!({"kind":"save","base":revision,"graph":graph}),
        )
        .await;
        revision += 1;
        let id = uuid(revision + 100);
        let mut input = grant_input(end);
        input["requestId"] = json!(id);
        input["change"]["grant"]["version"] = json!(revision);
        input["change"]["grant"]["action"] = json!("publish");
        let grant = format!("{DIRECTORY}/{B}/mandates/{id}");
        let read = format!("{DIRECTORY}/{A}/representations/{B}/{id}");
        expect(&app, M::PUT, &grant, &h, input, 200).await;
        let before = expect(&app, M::GET, &root, &h, Value::Null, 200).await;
        for headers in [reader.clone(), proxy(GUEST, "account:read")] {
            let r = expect(&other, M::GET, &read, &headers, Value::Null, 200).await;
            assert_eq!(r["publicationScope"], status, "{pointer}");
            for internal in [
                "private",
                "not-visible-in-mandate",
                "budgetMinor",
                "graph",
                "blockers",
            ] {
                assert!(!r.to_string().contains(internal));
            }
        }
        if status == "withinScope" {
            let narrow = json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":OTHER,"expectedRevision":1,
                "change":{"kind":"narrow","limit":{"role":true,"goal":false,"acceptance":false,"until":end}}});
            expect(&app, M::PUT, &grant, &h, narrow, 200).await;
            let narrowed = expect(&other, M::GET, &read, &reader, Value::Null, 200).await;
            assert_eq!(narrowed["publicationScope"], "blocked");
            assert_eq!(narrowed["mandate"]["revision"], 2);
        }
        assert_eq!(
            before,
            expect(&other, M::GET, &root, &h, Value::Null, 200).await
        );
    }
    // A different replica advances the target while live membership is being
    // confirmed. The previous revision may no longer be presented as current.
    let read = format!(
        "{DIRECTORY}/{A}/representations/{B}/{}",
        uuid(revision + 100)
    );
    let pause = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    {
        let mut s = state.lock().unwrap();
        s.skip_roles = 1;
        s.pause_role = Some(pause.clone());
    }
    tokio::join!(
        expect(&other, M::GET, &read, &reader, Value::Null, 404),
        async {
            tokio::time::timeout(std::time::Duration::from_secs(5), pause.0.notified())
                .await
                .unwrap();
            commit(revision, json!({"kind":"publish","draft":revision})).await;
            pause.1.notify_one();
        }
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn mandates_page_current_terms_and_preserve_first_channel() {
    let provider = authority(Default::default()).await;
    let app = replica(&provider, &format!("mandate_page_{}", ObjectId::new())).await;
    let h = login(&app, FOUNDER).await;
    let _board = target(&provider, &app, &h).await;
    let list = format!("{DIRECTORY}/{B}/mandates");
    let end = now() + 7200;
    for n in (1..=21).rev() {
        let id = uuid(n);
        let mut cmd = grant_input(end);
        cmd["requestId"] = json!(id);
        let path = format!("{list}/{id}");
        let saved = expect(&app, M::PUT, &path, &h, cmd.clone(), 200).await;
        assert_eq!(saved["channel"], "browser");
        if n == 1 {
            let second = proxy(FOUNDER, "account:read");
            assert_eq!(saved, expect(&app, M::PUT, &path, &second, cmd, 200).await);
            for rev in 1..=4 {
                let change = if rev == 4 {
                    json!({"kind":"revoke"})
                } else {
                    json!({"kind":"narrow","limit":{"role":true,"goal":false,"acceptance":false,"until":end-rev}})
                };
                let edit = json!({"issuer":ISSUER,"subject":FOUNDER,"expectedRevision":rev,"requestId":uuid(30+rev as i64),"change":change});
                expect(&app, M::PUT, &path, &h, edit, 200).await;
            }
            let full = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
            assert_eq!(full["history"].as_array().unwrap().len(), 5);
        }
    }
    let first = expect(&app, M::GET, &list, &h, Value::Null, 200).await;
    let rows = first["items"].as_array().unwrap();
    assert_eq!(rows.len(), 20);
    assert_eq!(rows[0]["revision"], 5);
    assert_eq!(rows[0]["limit"]["until"], end - 3);
    assert_eq!(rows[0]["revoked"], true);
    assert_eq!(rows[0]["grant"]["delegate"]["subject"], GUEST);
    assert!(rows.iter().all(|r| r.get("history").is_none()));
    for (n, row) in rows.iter().enumerate() {
        assert_eq!(row["mandateId"], uuid(n as i64 + 1));
    }
    assert_eq!(first["next"], uuid(20));
    let more = format!("{list}?after={}", uuid(20));
    let last = expect(
        &app,
        M::GET,
        &more,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(last["items"].as_array().unwrap().len(), 1);
    assert_eq!(last["items"][0]["mandateId"], uuid(21));
    assert_eq!(last["next"], Value::Null);
    for suffix in ["?after=another", "?after=", "?organization=other"] {
        expect(
            &app,
            M::GET,
            &format!("{list}{suffix}"),
            &h,
            Value::Null,
            400,
        )
        .await;
    }
    app.store.db.drop().await.unwrap();
}

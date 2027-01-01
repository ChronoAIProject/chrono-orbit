use super::departments::{PEER, THIRD, WS};
use super::staffing::{approve, cmd, hire, onboard, setup, trial, uuid, write};
use super::*;
use chrono::{DateTime, Utc};

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_exit_racing_resume_never_restores_a_departed_worker() {
    let (_n, _g, app, other, h, p, _) = setup().await;
    let second = login(&other, FOUNDER).await;
    pair(&app, &h, &p).await;
    write(
        &app,
        &h,
        &p,
        7,
        order(json!({"kind":"suspend","agentId":PEER})),
        200,
    )
    .await;
    let exit = order(json!({"kind":"exit","agentId":PEER,"items":[]}));
    let resume = order(json!({"kind":"resume","agentId":PEER}));
    let mut old = cmd(8, resume.clone());
    old["requestId"] = json!(uuid(96));
    let (left, right) = futures_util::future::join(
        call(&app, M::PUT, &p, h.clone(), cmd(8, exit.clone())),
        call(&other, M::PUT, &p, second.clone(), old.clone()),
    )
    .await;
    let mut codes = [left.0.as_u16(), right.0.as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    let revision = if right.0 == StatusCode::OK {
        write(&app, &h, &p, 9, exit, 200).await;
        assert_eq!(expect(&other, M::PUT, &p, &second, old, 200).await, right.2);
        10
    } else {
        expect(&other, M::PUT, &p, &second, old, 409).await;
        9
    };
    write(&app, &h, &p, revision, resume, 409).await;
    let view = expect(&other, M::GET, &p, &second, Value::Null, 200).await;
    assert_eq!(view["revision"], revision);
    assert_eq!(view["duty"]["departed"], json!([PEER]));
    assert!(view["appointments"][0]["until"].is_number());
    assert!(view["appointments"][1]["until"].is_null());
    assert_eq!(view["duty"]["cases"].as_array().unwrap().len(), 1);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_stop_requires_personal_exit_and_reconciles_an_uncertain_patch() {
    let (_n, _g, app, other, h, p, shared) = setup().await;
    let second = login(&other, FOUNDER).await;
    pair(&app, &h, &p).await;
    let stop =
        |n: i64, r: i64| order(json!({"kind":"stopOffers","case":uuid(n),"guildRevision":r}));
    write(
        &app,
        &h,
        &p,
        7,
        order(json!({"kind":"transfer","appointment":uuid(6),"items":[]})),
        200,
    )
    .await;
    write(&app, &h, &p, 8, stop(8, 4), 409).await;
    write(
        &app,
        &h,
        &p,
        8,
        order(json!({"kind":"suspend","agentId":PEER})),
        200,
    )
    .await;
    let exit = order(json!({"kind":"exit","agentId":PEER,"items":[]}));
    let resume = order(json!({"kind":"resume","agentId":PEER}));
    write(&app, &h, &p, 9, exit, 200).await;
    let mut stale = cmd(9, resume.clone());
    stale["requestId"] = json!(uuid(400));
    expect(&other, M::PUT, &p, &second, stale, 409).await;
    write(&app, &h, &p, 10, resume, 409).await;
    let audit = format!("{p}/handover?case={}", uuid(10));
    let status = expect(&app, M::GET, &audit, &h, Value::Null, 200).await;
    assert_eq!(status["guildRevision"], 4);
    assert_eq!(status["activeRuns"], 1);
    assert!(status["unresolved"]
        .as_array()
        .unwrap()
        .contains(&json!("runInventory")));
    write(
        &app,
        &proxy(FOUNDER, "account:read"),
        &p,
        10,
        stop(10, 4),
        403,
    )
    .await;
    write(&app, &h, &p, 10, stop(10, 3), 409).await;
    assert_eq!(shared.lock().unwrap().stops, 0);
    shared.lock().unwrap().lose_readback = true;
    write(&app, &h, &p, 10, stop(10, 4), 503).await;
    let result = write(&other, &second, &p, 10, stop(10, 4), 200).await;
    assert_eq!(result["revision"], 11);
    assert_eq!(shared.lock().unwrap().stops, 1);
    let status = expect(&app, M::GET, &audit, &h, Value::Null, 200).await;
    assert_eq!(status["guildDisabled"], true);
    assert_eq!(status["activeRuns"], 1);
    assert!(status["unresolved"]
        .as_array()
        .unwrap()
        .contains(&json!("run")));
    write(
        &app,
        &proxy(FOUNDER, "account:read"),
        &p,
        10,
        stop(10, 4),
        403,
    )
    .await;
    {
        let mut state = shared.lock().unwrap();
        state.off = false;
        state.agent_rev = 6;
    }
    write(&app, &h, &p, 10, stop(10, 4), 409).await;
    assert_eq!(shared.lock().unwrap().stops, 1);
    app.store.db.drop().await.unwrap();
}

fn order(v: Value) -> Value {
    json!({"kind":"duty","order":v})
}
fn local(delta: i64) -> String {
    DateTime::<Utc>::from_timestamp(now() as i64 + delta, 0)
        .unwrap()
        .format("%Y-%m-%dT%H:%M")
        .to_string()
}
fn shift(appointment: i64, zone: &str, start: &str, end: &str) -> Value {
    order(
        json!({"kind":"shift","appointment":uuid(appointment),"zone":zone,"start":start,"end":end}),
    )
}
async fn pair(app: &App, h: &HeaderMap, p: &str) {
    for (i, c) in [
        approve("desk", 2),
        trial("desk", PEER),
        hire(2, 50),
        onboard(3),
        trial("desk", THIRD),
        hire(5, 50),
        onboard(6),
    ]
    .into_iter()
    .enumerate()
    {
        write(app, h, p, i as i64, c, 200).await;
    }
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_interprets_midnight_gaps_and_folds_in_the_company_zone() {
    let (_n, _g, app, _other, h, p, _) = setup().await;
    pair(&app, &h, &p).await;
    let zone = "America/New_York";
    write(
        &app,
        &h,
        &p,
        7,
        shift(3, zone, "2030-03-10T02:30", "2030-03-10T04:00"),
        422,
    )
    .await;
    write(
        &app,
        &h,
        &p,
        7,
        shift(3, zone, "2030-03-09T23:30", "2030-03-10T03:30"),
        200,
    )
    .await;
    write(
        &app,
        &h,
        &p,
        8,
        shift(6, "Europe/Paris", "2030-11-03T01:30", "2030-11-03T02:30"),
        409,
    )
    .await;
    write(
        &app,
        &h,
        &p,
        8,
        shift(6, zone, "2030-11-03T01:30", "2030-11-03T02:30"),
        200,
    )
    .await;
    let v = expect(&app, M::GET, &p, &h, Value::Null, 200).await;
    for (i, hours) in [3, 2].into_iter().enumerate() {
        let slot = &v["duty"]["slots"][i];
        assert_eq!(
            slot["until"].as_i64().unwrap() - slot["from"].as_i64().unwrap(),
            hours * 3600
        );
    }
    let waiting = expect(
        &app,
        M::GET,
        &format!("{p}/route?position=desk&scope=desk"),
        &h,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(waiting["state"], "waiting");
    assert_eq!(waiting["handler"], "organizationAdmin");
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_leave_suspension_and_exit_close_new_actions_without_changing_authors() {
    let (_n, _g, app, other, h, p, _) = setup().await;
    let second = login(&other, FOUNDER).await;
    pair(&app, &h, &p).await;
    let route = format!("{p}/route?position=desk&scope=desk");
    write(
        &app,
        &h,
        &p,
        7,
        shift(3, "UTC", &local(-3600), &local(3600)),
        200,
    )
    .await;
    let leave = |from, until| {
        order(
            json!({"kind":"leave","appointment":uuid(3),"delegate":uuid(6),"start":local(from),"end":local(until)}),
        )
    };
    write(&app, &h, &p, 8, leave(-3000, -2000), 200).await;
    assert_eq!(
        expect(&app, M::GET, &route, &h, Value::Null, 200).await["agents"],
        json!([PEER])
    );
    write(&app, &h, &p, 9, leave(-1200, 1200), 200).await;
    write(&app, &h, &p, 10, leave(-900, 900), 409).await;
    assert_eq!(
        expect(&app, M::GET, &route, &h, Value::Null, 200).await["agents"],
        json!([THIRD])
    );
    write(
        &app,
        &h,
        &p,
        10,
        order(json!({"kind":"suspend","agentId":THIRD})),
        200,
    )
    .await;
    assert_eq!(
        expect(&app, M::GET, &route, &h, Value::Null, 200).await["agents"],
        json!([])
    );
    let key = format!("{DIRECTORY}/{A}/workspaces/{WS}/agents/{THIRD}/key");
    let preflight = json!({"issuer":ISSUER,"subject":FOUNDER,"revision":0,"serviceId":REQUEST,"endpointId":OTHER,"costMinor":1});
    let refused = expect(&app, M::POST, &format!("{key}/check"), &h, preflight, 403).await;
    assert_eq!(refused["error"], "staffing_access_revoked");
    write(
        &app,
        &h,
        &p,
        11,
        order(json!({"kind":"resume","agentId":THIRD})),
        200,
    )
    .await;
    let exit = order(
        json!({"kind":"exit","agentId":THIRD,"items":[{"category":"asset","reference":"laptop-2"},{"category":"asset","reference":"laptop-3"}]}),
    );
    let receipt = write(&app, &h, &p, 12, exit.clone(), 200).await;
    assert_eq!(write(&other, &second, &p, 12, exit, 200).await, receipt);
    write(
        &app,
        &h,
        &p,
        13,
        order(json!({"kind":"resume","agentId":THIRD})),
        409,
    )
    .await;
    assert_eq!(
        expect(&app, M::GET, &route, &h, Value::Null, 200).await["agents"],
        json!([])
    );
    let audit = format!("{p}/handover?case={}", uuid(13));
    let pending = expect(&app, M::GET, &audit, &h, Value::Null, 200).await;
    assert_eq!(pending["guildDisabled"], false);
    assert_eq!(pending["state"], "pending");
    let assign = order(json!({"kind":"assign","case":uuid(13),"item":0,"recipient":FOUNDER}));
    write(&app, &h, &p, 13, assign, 200).await;
    let accept =
        order(json!({"kind":"accept","case":uuid(13),"item":0,"evidence":"signed-receipt"}));
    write(
        &app,
        &proxy(FOUNDER, "account:read"),
        &p,
        14,
        accept.clone(),
        403,
    )
    .await;
    let first = write(&app, &h, &p, 14, accept.clone(), 200).await;
    assert_eq!(
        write(&other, &second, &p, 14, accept.clone(), 200).await,
        first
    );
    write(&app, &h, &p, 15, accept, 409).await;
    let result = expect(&app, M::GET, &p, &h, Value::Null, 200).await;
    let entries = result["duty"]["cases"][0]["items"].as_array().unwrap();
    assert_eq!(entries.len(), 9);
    assert_eq!(entries[0]["owner"], FOUNDER);
    assert_eq!(entries[0]["evidence"], "signed-receipt");
    assert!(entries[1..]
        .iter()
        .all(|i| i["owner"].is_null() && i["handler"] == FOUNDER));
    assert_eq!(
        result["history"][12]["input"],
        cmd(
            12,
            order(
                json!({"kind":"exit","agentId":THIRD,"items":[{"category":"asset","reference":"laptop-2"},{"category":"asset","reference":"laptop-3"}]})
            )
        )
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_transfer_releases_only_one_appointment() {
    let (_n, _g, app, _other, h, p, _) = setup().await;
    for (i, c) in [
        approve("a", 1),
        approve("b", 1),
        trial("a", PEER),
        trial("b", PEER),
        hire(3, 50),
        hire(4, 50),
        onboard(5),
        onboard(6),
        order(json!({"kind":"transfer","appointment":uuid(5),"items":[]})),
    ]
    .into_iter()
    .enumerate()
    {
        write(&app, &h, &p, i as i64, c, 200).await;
    }
    for (pos, agents) in [("a", json!([])), ("b", json!([PEER]))] {
        let v = expect(
            &app,
            M::GET,
            &format!("{p}/route?position={pos}&scope={pos}"),
            &h,
            Value::Null,
            200,
        )
        .await;
        assert_eq!(v["agents"], agents);
    }
    app.store.db.drop().await.unwrap();
}

fn with_service(position: &str, endpoint: &str) -> Value {
    let mut job = approve(position, 1);
    job["position"]["services"] = json!([{"serviceId":REQUEST,"endpointId":endpoint}]);
    job
}

fn employee_key() -> String {
    format!("{DIRECTORY}/{A}/workspaces/{WS}/agents/{PEER}/key")
}

fn sync(revision: i64) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"revision":revision})
}

async fn hire_desk(app: &App, h: &HeaderMap, p: &str) {
    for (i, change) in [
        with_service("desk", employee_keys::ENDPOINT),
        trial("desk", PEER),
        hire(2, 50),
    ]
    .into_iter()
    .enumerate()
    {
        write(app, h, p, i as i64, change, 200).await;
    }
}

async fn late_assignment(link: bool) {
    let auth = Arc::new(Mutex::new(Authority::default()));
    let (_n, _g, app, other, h, p, state) = super::staffing::setup_with(auth.clone()).await;
    let h2 = login(&other, FOUNDER).await;
    hire_desk(&app, &h, &p).await;
    let key = employee_key();
    let assign = employee_keys::assignment();
    let (url, input, cut) = if link {
        expect(&app, M::PUT, &key, &h, assign, 200).await;
        (
            format!("{key}/guild"),
            sync(1),
            order(json!({"kind":"transfer","appointment":uuid(3),"items":[]})),
        )
    } else {
        (
            key.clone(),
            assign,
            order(json!({"kind":"suspend","agentId":PEER})),
        )
    };
    let gate = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    auth.lock().unwrap().employee.pause_scope = Some(gate.clone());
    let late = call(&app, M::PUT, &url, h.clone(), input);
    tokio::pin!(late);
    tokio::select! {
        _=gate.0.notified()=>{},
        result=&mut late=>panic!("Did not reach the operation read: {result:?}"),
    }
    write(&other, &h2, &p, 3, cut, 200).await;
    gate.1.notify_one();
    let (code, _, body) = late.await;
    let saved = expect(&other, M::GET, &key, &h2, Value::Null, 200).await;
    let writes = state.lock().unwrap().key_writes;
    app.store.db.drop().await.unwrap();
    assert_eq!(
        (code.as_u16(), saved["revision"].as_i64().unwrap(), writes),
        (403, i64::from(link), 0),
        "{body}"
    );
    assert_eq!(body["error"], "staffing_access_revoked");
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_suspend_while_reading_operations_blocks_registration() {
    late_assignment(false).await;
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_transfer_while_reading_operations_blocks_guild_attach() {
    late_assignment(true).await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_suspend_during_final_role_read_invalidates_route() {
    let auth = Arc::new(Mutex::new(Authority::default()));
    let (_n, _g, app, other, h, p, _state) = super::staffing::setup_with(auth.clone()).await;
    let h2 = login(&other, FOUNDER).await;
    pair(&app, &h, &p).await;
    let gate = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    {
        let mut s = auth.lock().unwrap();
        // Company binding and Guild workspace both check membership before the final read.
        s.skip_roles = 2;
        s.pause_role = Some(gate.clone());
    }
    let url = format!("{p}/route?position=desk&scope=desk");
    let late = call(&app, M::GET, &url, h.clone(), Value::Null);
    tokio::pin!(late);
    tokio::select! {
        _=gate.0.notified()=>{},
        result=&mut late=>panic!("No final authorization read: {result:?}"),
    }
    write(
        &other,
        &h2,
        &p,
        7,
        order(json!({"kind":"suspend","agentId":PEER})),
        200,
    )
    .await;
    gate.1.notify_one();
    let (code, _, body) = late.await;
    let fresh = expect(&other, M::GET, &url, &h2, Value::Null, 200).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(fresh["agents"], json!([THIRD]));
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
}

// A synthetic works report isolates Orbit's duty decision. It does not establish
// that an endpoint-restricted provider key can authenticate to a live Guild.
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_endpoint_check_preserves_the_other_appointment_and_allows_cleanup() {
    let auth = Arc::new(Mutex::new(Authority::default()));
    auth.lock().unwrap().employee.second_endpoint = true;
    let (_n, _g, app, other, h, p, state) = super::staffing::setup_with(auth.clone()).await;
    let h2 = login(&other, FOUNDER).await;
    let ep = employee_keys::ENDPOINT;
    for (i, change) in [
        with_service("a", ep),
        with_service("b", OTHER),
        trial("a", PEER),
        trial("b", PEER),
        hire(3, 50),
        hire(4, 50),
    ]
    .into_iter()
    .enumerate()
    {
        write(&app, &h, &p, i as i64, change, 200).await;
    }
    let key = employee_key();
    let mut assign = employee_keys::assignment();
    assign["change"]["grant"]["access"][0]["endpointIds"] = json!([ep, OTHER]);
    let original = expect(&app, M::PUT, &key, &h, assign.clone(), 200).await;
    let guild = format!("{key}/guild");
    let check = format!("{key}/check");
    let verify = |endpoint: &str, status| {
        expect(
            &other,
            M::POST,
            &check,
            &h2,
            json!({"issuer":ISSUER,"subject":FOUNDER,"serviceId":REQUEST,"endpointId":endpoint,"revision":1,"costMinor":1}),
            status,
        )
    };
    expect(&app, M::PUT, &guild, &h, sync(1), 200).await;
    verify(ep, 403).await;
    write(&app, &h, &p, 6, onboard(5), 200).await;
    write(&app, &h, &p, 7, onboard(6), 200).await;
    verify(ep, 200).await;
    verify(OTHER, 200).await;
    write(
        &app,
        &h,
        &p,
        8,
        order(json!({"kind":"transfer","appointment":uuid(5),"items":[]})),
        200,
    )
    .await;
    verify(ep, 403).await;
    verify(OTHER, 200).await;
    let gate = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    auth.lock().unwrap().employee.pause_scope = Some(gate.clone());
    let late = verify(OTHER, 409);
    tokio::pin!(late);
    tokio::select! {
        _=gate.0.notified()=>{},
        result=&mut late=>panic!("No operation read: {result}"),
    }
    write(
        &app,
        &h,
        &p,
        9,
        order(json!({"kind":"suspend","agentId":PEER})),
        200,
    )
    .await;
    gate.1.notify_one();
    late.await;
    verify(OTHER, 403).await;
    write(
        &app,
        &h,
        &p,
        10,
        order(json!({"kind":"resume","agentId":PEER})),
        200,
    )
    .await;
    verify(ep, 403).await;
    verify(OTHER, 200).await;
    write(
        &app,
        &h,
        &p,
        11,
        order(json!({"kind":"exit","agentId":PEER,"items":[]})),
        200,
    )
    .await;
    verify(OTHER, 403).await;
    assert_eq!(
        expect(&other, M::GET, &key, &h2, Value::Null, 200).await["receipt"],
        original
    );
    assert_eq!(
        expect(&other, M::PUT, &key, &h2, assign.clone(), 200).await,
        original
    );
    auth.lock().unwrap().revoked = true;
    expect(&app, M::GET, &key, &h, Value::Null, 404).await;
    expect(&app, M::PUT, &key, &h, assign, 404).await;
    auth.lock().unwrap().revoked = false;
    expect(&app, M::PUT, &guild, &h, sync(1), 403).await;
    let revoke = json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":C,"expectedRevision":1,"change":{"kind":"revoke"}});
    expect(&app, M::PUT, &key, &h, revoke, 200).await;
    let removed = expect(&app, M::PUT, &guild, &h, sync(2), 200).await;
    assert_eq!(removed["removalConfirmed"], true);
    assert_eq!(state.lock().unwrap().key_writes, 1);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn duty_registration_cannot_commit_after_the_checked_appointment_changes() {
    late_write(false).await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn duty_no_attach_intent_when_the_checked_appointment_changes() {
    late_write(true).await;
}

async fn late_write(link: bool) {
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let (_n, _g, app, other, h, p, state) =
        super::staffing::setup_at(Default::default(), uri).await;
    let h2 = login(&other, FOUNDER).await;
    hire_desk(&app, &h, &p).await;
    let key = employee_key();
    let gate = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let guild = format!("{key}/guild");
    let (url, input) = if link {
        expect(&app, M::PUT, &key, &h, employee_keys::assignment(), 200).await;
        (&guild, sync(1))
    } else {
        (&key, employee_keys::assignment())
    };
    let late = crate::duty_policy::AFTER_KEY_DUTY
        .scope(gate.clone(), call(&app, M::PUT, url, h.clone(), input));
    tokio::pin!(late);
    tokio::select! {
        _=gate.0.notified()=>{},
        result=&mut late=>panic!("No staffing read: {result:?}"),
    }
    write(
        &other,
        &h2,
        &p,
        3,
        order(json!({"kind":"suspend","agentId":PEER})),
        200,
    )
    .await;
    gate.1.notify_one();
    let (code, _, body) = late.await;
    let saved = expect(&other, M::GET, &key, &h2, Value::Null, 200).await;
    let writes = state.lock().unwrap().key_writes;
    assert_eq!(
        (code.as_u16(), saved["revision"].as_i64().unwrap(), writes),
        (409, i64::from(link), 0),
        "{body}"
    );
    if link {
        // No dispatched or pending marker survived the failed claim.
        write(
            &other,
            &h2,
            &p,
            4,
            order(json!({"kind":"resume","agentId":PEER})),
            200,
        )
        .await;
        expect(&other, M::PUT, &guild, &h2, sync(1), 200).await;
        expect(&app, M::PUT, &guild, &h, sync(1), 200).await;
        assert_eq!(state.lock().unwrap().key_writes, 1);
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn duty_lost_commit_reply_recovers_the_receipt_but_never_reissues_the_attach() {
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let (_n, _g, app, other, h, p, state) =
        super::staffing::setup_at(Default::default(), uri).await;
    let h2 = login(&other, FOUNDER).await;
    hire_desk(&app, &h, &p).await;
    let key = employee_key();
    let guild = format!("{key}/guild");
    let input = employee_keys::assignment();
    let loss = &crate::duty_policy::LOSE_KEY_COMMIT_REPLY;
    let receipt = loss
        .scope((), expect(&app, M::PUT, &key, &h, input.clone(), 200))
        .await;
    assert_eq!(receipt["revision"], 1);
    assert_eq!(expect(&other, M::PUT, &key, &h2, input, 200).await, receipt);
    let unknown = loss
        .scope((), expect(&app, M::PUT, &guild, &h, sync(1), 200))
        .await;
    assert_eq!(unknown["state"], "unconfirmed");
    assert_eq!(
        expect(&other, M::PUT, &guild, &h2, sync(1), 200).await,
        unknown
    );
    assert_eq!(
        expect(&other, M::GET, &key, &h2, Value::Null, 200).await,
        unknown
    );
    assert_eq!(state.lock().unwrap().key_writes, 0);
    assert_eq!(
        expect(&other, M::GET, &p, &h2, Value::Null, 200).await["revision"],
        3
    );
    app.store.db.drop().await.unwrap();
}

fn guild_id(prefix: &str, n: i64) -> String {
    format!("{prefix}_{n:026}")
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_audit_attributes_department_claims_and_open_asks_to_the_current_agent_only() {
    let auth = Arc::new(Mutex::new(Authority::default()));
    let (_n, _g, app, _, h, p, state) = super::staffing::setup_with(auth.clone()).await;
    pair(&app, &h, &p).await;
    write(
        &app,
        &h,
        &p,
        7,
        order(json!({"kind":"exit","agentId":PEER,"items":[]})),
        200,
    )
    .await;
    let discovered = discovered_path(&app, "get", "getCompanyHandover")
        .await
        .replace("{organization}", A)
        .replace("{workspace}", WS);
    assert_eq!(discovered, format!("{p}/handover"));
    let audit = format!("{discovered}?case={}", uuid(8));
    expect(&app, M::GET, &audit, &HeaderMap::new(), Value::Null, 401).await;
    expect(&app, M::GET, &audit.replace(A, B), &h, Value::Null, 404).await;
    let work = |n| guild_id("wrk", n);
    let run = |n| guild_id("run", n);
    let ask = |n| guild_id("ask", n);
    let me = json!({"id":PEER,"type":"agent"});
    let department = json!({"id":departments::DEPT,"type":"department"});
    {
        let mut s = state.lock().unwrap();
        s.involved = vec![
            json!({"id":work(1),"workspace_id":WS,"status":"working","assignee":department,"run_id":run(1),"fence":2}),
            json!({"id":work(2),"workspace_id":WS,"status":"working","assignee":department,"run_id":run(2),"fence":3}),
            json!({"id":work(3),"workspace_id":WS,"status":"queued","assignee":me}),
            json!({"id":work(4),"workspace_id":WS,"status":"completed","assignee":me}),
            json!({"id":work(5),"workspace_id":WS,"status":"waiting","assignee":department,"paused_run_id":run(5),"fence":1}),
            json!({"id":work(6),"workspace_id":WS,"status":"queued","assignee":department}),
            json!({"id":work(7),"workspace_id":WS,"status":"in_review","assignee":{"type":"agent","id":THIRD}}),
        ];
        for (n, fence, who, status) in [
            (1, 2, PEER, "active"),
            (2, 3, THIRD, "active"),
            (5, 1, PEER, "paused"),
        ] {
            s.runs.insert(run(n),json!({"id":run(n),"work_item_id":work(n),"holder":{"type":"agent","id":who},"fence":fence,"state":status}));
        }
        let question = json!({"id":ask(1),"work_item_id":work(3),"to":me,"state":"open","body":{"kind":"question","text":"private text"}});
        let review = json!({"id":ask(2),"work_item_id":work(7),"to":me,"state":"open","body":{"kind":"review"}});
        s.asks = vec![question, review];
        s.coordinator =
            vec![json!({"id":ask(3),"to":me,"state":"open","body":{"kind":"question"}})];
    }
    expect(
        &app,
        M::GET,
        &audit,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        403,
    )
    .await;
    let view = expect(&app, M::GET, &audit, &h, Value::Null, 200).await;
    assert_eq!(view["runs"], json!([run(1)]), "{view}");
    assert_eq!(view["openWork"], json!([work(1), work(3), work(5)]));
    assert_eq!(view["openAsks"], json!([ask(1), ask(2), ask(3)]));
    assert!(!view["unresolved"]
        .as_array()
        .unwrap()
        .contains(&json!("runInventory")));
    assert!(!view.to_string().contains("private text"));
    for reason in ["run", "work", "openAsks", "externalVerification"] {
        assert!(view["unresolved"]
            .as_array()
            .unwrap()
            .contains(&json!(reason)));
    }
    for (key, value) in [
        ("fence", json!(1)),
        ("work_item_id", json!(work(2))),
        ("state", json!("submitted")),
        ("id", json!(run(2))),
        ("holder", json!({"id":PEER,"type":"unknown"})),
    ] {
        let old = state.lock().unwrap().runs.get_mut(&run(1)).unwrap()[key].take();
        state.lock().unwrap().runs.get_mut(&run(1)).unwrap()[key] = value;
        expect(&app, M::GET, &audit, &h, Value::Null, 503).await;
        state.lock().unwrap().runs.get_mut(&run(1)).unwrap()[key] = old;
    }
    for (key, value) in [
        ("state", json!("answered")),
        ("to", json!({"type":"agent","id":THIRD})),
        ("to", json!({"type":"member","id":PEER})),
        ("id", json!(ask(1))),
        ("work_item_id", Value::Null),
        ("work_item_id", json!(work(99))),
        ("work_item_id", json!(work(4))),
    ] {
        let old = state.lock().unwrap().asks[1][key].take();
        state.lock().unwrap().asks[1][key] = value;
        expect(&app, M::GET, &audit, &h, Value::Null, 503).await;
        state.lock().unwrap().asks[1][key] = old;
    }
    state.lock().unwrap().asks_down = true;
    expect(&app, M::GET, &audit, &h, Value::Null, 503).await;
    {
        let mut s = state.lock().unwrap();
        s.asks_down = false;
        s.coordinator.clear();
        s.asks.clear();
    }
    let readback = expect(&app, M::GET, &audit, &h, Value::Null, 200).await;
    assert_eq!(readback["openAsks"], json!([]));
    assert_eq!(readback["revision"], view["revision"]);
    let gate = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    {
        let mut s = auth.lock().unwrap();
        s.skip_roles = 1;
        s.pause_role = Some(gate.clone());
    }
    let late = call(&app, M::GET, &audit, h.clone(), Value::Null);
    tokio::pin!(late);
    tokio::select! {
        _=gate.0.notified()=>{},
        result=&mut late=>panic!("No final role read: {result:?}"),
    }
    auth.lock().unwrap().revoked = true;
    gate.1.notify_one();
    let (status, _, body) = late.await;
    app.store.db.drop().await.unwrap();
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.get("openAsks").is_none());
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn duty_schedules_separate_historical_slots_and_current_direct_targets() {
    let (_n, _g, app, other, h, p, state) = setup().await;
    let h2 = login(&other, FOUNDER).await;
    let (start, end) = (local(-1200), local(1200));
    let leave = json!({
        "kind":"leave","appointment":uuid(8),"delegate":uuid(6),"start":start,"end":end
    });
    for (i, c) in [
        approve("a", 2),
        approve("b", 1),
        trial("a", PEER),
        trial("b", PEER),
        trial("a", THIRD),
        hire(3, 50),
        hire(4, 50),
        hire(5, 50),
        onboard(6),
        onboard(7),
        onboard(8),
        shift(6, "UTC", &start, &end),
        shift(7, "UTC", &start, &end),
        order(leave),
        order(json!({"kind":"cancel","slot":uuid(12)})),
        order(json!({"kind":"transfer","appointment":uuid(6),"items":[]})),
    ]
    .into_iter()
    .enumerate()
    {
        write(&app, &h, &p, i as i64, c, 200).await;
    }
    let agent = json!({"type":"agent","id":PEER});
    let department = json!({"type":"department","id":departments::DEPT});
    let schedule = |n, assignee: &Value| {
        json!({
            "id":guild_id("trg",n),"revision":n,"enabled":true,
            "source":{"type":"schedule","cron":"0 9 * * *","time_zone":"UTC"},
            "template":{"title":"Private","goal":"Private","assignee":assignee}
        })
    };
    let mut disabled = schedule(2, &agent);
    disabled["enabled"] = json!(false);
    let mut event = schedule(3, &agent);
    event["source"] = json!({"type":"webhook"});
    let mut leader = schedule(4, &department);
    leader["template"]["review"] = json!({"type":"leader"});
    let mut review = schedule(5, &json!({"type":"agent","id":THIRD}));
    review["template"]["review"] = json!({"type":"reviewer","reviewer":agent});
    state.lock().unwrap().triggers = vec![
        schedule(1, &agent),
        disabled,
        event,
        leader,
        review,
        schedule(6, &Value::Null),
    ];
    let transfer = format!("{p}/handover?case={}", uuid(16));
    let view = expect(&app, M::GET, &transfer, &h, Value::Null, 200).await;
    let direct = json!([{"id":guild_id("trg",1),"revision":1,"role":"assignee"},{"id":guild_id("trg",5),"revision":5,"role":"reviewer"}]);
    assert_eq!(view.get("guildSchedules"), Some(&Value::Null), "{view}");
    assert_eq!(state.lock().unwrap().trigger_reads, 0);
    assert!(!view["unresolved"]
        .as_array()
        .unwrap()
        .contains(&json!("scheduleUnknown")));
    assert_eq!(view["scheduleSlots"], json!([uuid(12), uuid(14)]));
    assert!(!view["unresolved"]
        .as_array()
        .unwrap()
        .contains(&json!("schedule")));
    assert!(!view.to_string().contains("Private"));
    assert_eq!(
        expect(
            &app,
            M::GET,
            &format!("{p}/route?position=b&scope=b"),
            &h,
            Value::Null,
            200
        )
        .await["agents"],
        json!([PEER])
    );
    write(
        &app,
        &h,
        &p,
        16,
        order(json!({"kind":"exit","agentId":PEER,"items":[]})),
        200,
    )
    .await;
    let exit = format!("{p}/handover?case={}", uuid(17));
    let known = expect(&other, M::GET, &exit, &h2, Value::Null, 200).await;
    assert_eq!(known["guildSchedules"], direct);
    assert_eq!(state.lock().unwrap().trigger_reads, 2);
    assert!(!known.to_string().contains("Private"));
    assert_eq!(
        known["scheduleSlots"],
        json!([uuid(12), uuid(13), uuid(14)])
    );
    assert!(known["unresolved"]
        .as_array()
        .unwrap()
        .contains(&json!("schedule")));
    for mode in 0..5 {
        {
            let mut data = state.lock().unwrap();
            data.trigger_denied = mode == 0;
            data.cursor_stuck = mode == 1;
            let mut last = schedule(6, &Value::Null);
            match mode {
                2 => last["source"]["type"] = json!("unknown"),
                3 => last["template"]["assignee"] = json!({"type":"agent","id":"not-an-id"}),
                4 => last["id"] = json!(guild_id("trg", 1)),
                _ => (),
            }
            data.triggers[5] = last;
        }
        let partial = expect(&app, M::GET, &exit, &h, Value::Null, 200).await;
        assert_eq!(partial.get("guildSchedules"), Some(&Value::Null));
        assert!(partial["unresolved"]
            .as_array()
            .unwrap()
            .contains(&json!("scheduleUnknown")));
        for field in [
            "revision",
            "guildKeys",
            "openWork",
            "openAsks",
            "scheduleSlots",
            "runs",
        ] {
            assert_eq!(partial[field], known[field]);
        }
    }
    state.lock().unwrap().triggers.clear();
    let done = expect(&app, M::GET, &exit, &h, Value::Null, 200).await;
    assert_eq!(done["guildSchedules"], json!([]));
    assert_eq!(done["scheduleSlots"], known["scheduleSlots"]);
    assert!(!done["unresolved"]
        .as_array()
        .unwrap()
        .contains(&json!("schedule")));
    let book = expect(&other, M::GET, &p, &h2, Value::Null, 200).await;
    assert_eq!(book["revision"], 17);
    assert_eq!(book["duty"]["slots"][0]["cancelled"], true);
    app.store.db.drop().await.unwrap();
}

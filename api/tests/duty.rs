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

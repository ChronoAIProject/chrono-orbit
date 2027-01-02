use super::departments::{self as dept, FOURTH, LEAD, PEER, THIRD, WS};
use super::*;
use futures_util::future::join;

pub(super) async fn setup() -> (
    MockServer,
    MockServer,
    App,
    App,
    HeaderMap,
    String,
    Arc<Mutex<dept::State>>,
) {
    setup_with(Default::default()).await
}
pub(super) async fn setup_with(
    auth: Arc<Mutex<Authority>>,
) -> (
    MockServer,
    MockServer,
    App,
    App,
    HeaderMap,
    String,
    Arc<Mutex<dept::State>>,
) {
    setup_at(auth, std::env::var("TEST_MONGODB_URI").unwrap()).await
}

pub(super) async fn setup_at(
    auth: Arc<Mutex<Authority>>,
    uri: String,
) -> (
    MockServer,
    MockServer,
    App,
    App,
    HeaderMap,
    String,
    Arc<Mutex<dept::State>>,
) {
    let authority = authority(auth).await;
    let state = Arc::new(Mutex::new(dept::State::default()));
    let guild = dept::guild(state.clone()).await;
    let db = format!("staffing_test_{}", ObjectId::new());
    let mut app = replica_at(&authority, &db, uri.clone()).await;
    let mut other = replica_at(&authority, &db, uri).await;
    for instance in [&mut app, &mut other] {
        Arc::get_mut(instance).unwrap().guild_origin = Some(guild.url.clone());
    }
    let h = login(&app, FOUNDER).await;
    let path = publish_department(&app, &h).await;
    (authority, guild, app, other, h, path, state)
}
pub(super) async fn publish_department(app: &App, h: &HeaderMap) -> String {
    let chart = chart::setup(app, h, A).await;
    expect(
        app,
        M::PUT,
        &chart,
        h,
        chart::draft(0, dept::structure(false)),
        200,
    )
    .await;
    expect(app, M::PUT, &chart, h, chart::publish(1, 0), 200).await;
    let base = format!("{DIRECTORY}/{A}/workspaces/{WS}");
    expect(
        app,
        M::PUT,
        &format!("{base}/departments/p0"),
        h,
        dept::combined(REQUEST, 0, 2),
        200,
    )
    .await;
    format!("{base}/staffing")
}
pub(super) fn duty_need(position: &str, agent: &str) -> Value {
    json!({"scope":position,"position":position,"workspace":WS,"agent":agent,"node":"p0","version":2})
}
pub(super) fn uuid(n: i64) -> String {
    format!("92222222-1234-4234-8234-{n:012}")
}
pub(super) fn cmd(old: i64, change: Value) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":uuid(old+1),"expectedRevision":old,"change":change})
}
pub(super) fn approve(id: &str, seats: i64) -> Value {
    json!({"kind":"approve","position":{"id":id,"node":"p0","version":2,"title":"Review samples","need":"Second desk","seats":seats,"budgetMinor":500,
 "scope":id,"qualification":"Qualified reviewer","excludes":[],"skills":[{"name":"review","version":"1"}],"services":[],
 "assessmentWorkflow":5}})
}
pub(super) fn trial(id: &str, agent: &str) -> Value {
    json!({"kind":"trial","position":id,"agentId":agent,"evidence":ObjectId::new().to_hex(),"validUntil":now()+86400})
}
pub(super) fn hire(trial: i64, share: i64) -> Value {
    json!({"kind":"hire","trial":uuid(trial),"share":share,"costMinor":200})
}
pub(super) fn onboard(n: i64) -> Value {
    json!({"kind":"onboard","appointment":uuid(n)})
}
// Synthetic inputs at the boundary of the reviewed work ledger. The tests for
// actual workflow projection, result verification and dispatch are separate.
async fn supply_decision(app: &App, change: &Value, verdict: &str, version: i64) {
    use mongodb::bson::{self, doc};
    let evidence = change["evidence"].as_str().unwrap();
    let source = json!({"id":"source","version":2,"fields":["data"]});
    let artifact = json!({"id":evidence,"source":source,"holder":"agt_01j00000000000000000000005",
        "reviewer":"agt_01j00000000000000000000006","run":"run-1","fence":1,"approval":"approved-1"});
    let job = json!({"workflow":5,"key":evidence,"version":2,"source":"source","view":"form","fields":["data"],
        "output":"finding","skill":"assess","skillVersion":"v1"});
    let run = json!({"id":evidence,"flow":"review","version":5,"author":FOUNDER,"trigger":"manual","key":evidence,
        "input":{"amountMinor":0,"values":{}},"stack":[],"activation":2,"starts":1,"spentMinor":0,"result":true,
        "votes":[],"trace":[],"paused":[],"reports":[{"key":evidence,"ticket":"ticket","state":"completed",
            "evidence":format!("guild:{WS}:3:{}","a".repeat(64))}],
        "work":{"request":job,"sourceRevision":1,"artifact":artifact}});
    let output = json!({"id":evidence,"record":{"object":"finding","links":[],"values":{
        "workspace_id":WS,"agent_id":change["agentId"],"position":change["position"],"chart_version":version.to_string(),
        "valid_until":change["validUntil"].to_string(),"decision":verdict,"basis":"Independent work review"}}});
    let blueprints = app.store.durable_collection("orbitBlueprints");
    let id = doc! {"issuer":ISSUER,"organization":A};
    blueprints
        .update_one(
            doc! {"_id":&id},
            doc! {"$setOnInsert":{"revision":0_i64,"versions":[],"receipts":[],"instances":[],
            "workflows":{"runs":[],"versions":[],"schedules":[]}}},
        )
        .upsert(true)
        .await
        .unwrap();
    blueprints
        .update_one(
            doc! {"_id":&id},
            doc! {"$push":{"workflows.runs":bson::serialize_to_document(&run).unwrap(),
            "outputs":bson::serialize_to_document(&output).unwrap()}},
        )
        .await
        .unwrap();
}

pub(super) async fn write(
    app: &App,
    h: &HeaderMap,
    path: &str,
    old: i64,
    change: Value,
    status: u16,
) -> Value {
    if change["kind"] == "trial" && status == 200 {
        let record=app.store.durable_collection("companyStaffing").find_one(
            mongodb::bson::doc! {"_id.issuer":ISSUER,"_id.organizationId":A,"_id.workspaceId":WS}
        ).await.unwrap().unwrap();
        let chart = record
            .get_array("positions")
            .unwrap()
            .iter()
            .filter_map(|p| p.as_document()?.get_document("job").ok())
            .find(|job| job.get_str("id").unwrap() == change["position"].as_str().unwrap())
            .unwrap()
            .get_i64("version")
            .unwrap();
        supply_decision(app, &change, "approve", chart).await;
    }
    expect(app, M::PUT, path, h, cmd(old, change), status).await
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn staffing_last_place_has_one_receipt_across_replicas_and_no_trial_privilege() {
    let (_n, _g, app, other, h, p, state) = setup().await;
    let second = login(&other, FOUNDER).await;
    let route = format!("{p}/route?position=ops&scope=ops");
    let delegated = proxy(FOUNDER, "account:read");
    write(&app, &delegated, &p, 0, approve("ops", 1), 403).await;
    expect(&app, M::GET, &p, &delegated, Value::Null, 401).await;
    write(&app, &h, &p, 0, approve("ops", 0), 200).await;
    let mut obsolete = trial("ops", PEER);
    obsolete["answers"] = json!([42, 13]);
    write(&app, &h, &p, 1, obsolete, 422).await;
    write(
        &app,
        &h,
        &p,
        1,
        json!({"kind":"performance","order":{"kind":"credit"}}),
        422,
    )
    .await;
    let mut bad = trial("ops", PEER);
    write(&app, &h, &p, 1, bad.clone(), 404).await;
    bad["score"] = json!(100);
    write(&app, &h, &p, 1, bad, 422).await;
    let wrong = trial("ops", PEER);
    supply_decision(&app, &wrong, "approve", 22).await;
    write(&app, &h, &p, 1, wrong, 409).await;
    let denied = trial("ops", PEER);
    supply_decision(&app, &denied, "reject", 2).await;
    let mut other_worker = denied.clone();
    other_worker["agentId"] = json!(THIRD);
    write(&app, &h, &p, 1, other_worker, 409).await;
    let mut later = denied.clone();
    later["validUntil"] = json!(now() + 172800);
    write(&app, &h, &p, 1, later, 409).await;
    let recorded = expect(
        &app,
        M::PUT,
        &p,
        &proxy(FOUNDER, "account:read"),
        cmd(1, denied.clone()),
        200,
    )
    .await;
    assert!(recorded.get("score").is_none());
    write(&app, &h, &p, 2, denied, 409).await;
    write(&app, &h, &p, 2, hire(2, 50), 409).await;
    let mut expired = trial("ops", PEER);
    expired["validUntil"] = json!(now() - 1);
    write(&app, &h, &p, 2, expired, 422).await;
    write(&app, &h, &p, 2, trial("ops", PEER), 200).await;
    write(&app, &h, &p, 3, hire(3, 50), 409).await;
    write(
        &app,
        &h,
        &p,
        3,
        json!({"kind":"resize","position":"ops","seats":1}),
        200,
    )
    .await;
    write(&app, &h, &p, 4, trial("ops", THIRD), 200).await;
    assert_eq!(
        expect(&app, M::GET, &route, &h, Value::Null, 200).await["agents"],
        json!([])
    );
    let first = cmd(5, hire(3, 60));
    let mut next = cmd(5, hire(5, 40));
    next["requestId"] = json!(uuid(81));
    let (a, b) = join(
        call(&app, M::PUT, &p, h.clone(), first.clone()),
        call(&other, M::PUT, &p, second, next.clone()),
    )
    .await;
    let mut status = [a.0.as_u16(), b.0.as_u16()];
    status.sort();
    assert_eq!(status, [200, 409]);
    let (winner, receipt, loser) = if a.0 == StatusCode::OK {
        (first, a.2, next)
    } else {
        (next, b.2, first)
    };
    assert_eq!(
        expect(&app, M::PUT, &p, &h, winner.clone(), 200).await,
        receipt
    );
    let mut different = winner.clone();
    different["change"]["share"] = json!(2);
    expect(&app, M::PUT, &p, &h, different, 409).await;
    write(&app, &h, &p, 6, loser["change"].clone(), 409).await;
    assert_eq!(
        expect(&app, M::GET, &route, &h, Value::Null, 200).await["agents"],
        json!([])
    );
    write(
        &app,
        &h,
        &p,
        6,
        json!({"kind":"onboard","appointment":winner["requestId"]}),
        200,
    )
    .await;
    let eligible = expect(&app, M::GET, &route, &h, Value::Null, 200).await;
    let id = if winner["change"]["trial"] == uuid(3) {
        PEER
    } else {
        THIRD
    };
    assert_eq!(eligible["agents"], json!([id]));
    expect(
        &app,
        M::GET,
        &format!("{p}/route?position=ops&scope=other"),
        &h,
        Value::Null,
        403,
    )
    .await;
    state.lock().unwrap().offline = true;
    expect(&app, M::GET, &route, &h, Value::Null, 409).await;
    state.lock().unwrap().offline = false;
    write(
        &app,
        &h,
        &p,
        7,
        json!({"kind":"retire","position":"ops"}),
        200,
    )
    .await;
    let view = expect(
        &app,
        M::GET,
        &p,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(view["appointments"][0]["agentId"], id);
    assert!(view["appointments"][0]["until"].is_i64());
    assert_eq!(view["appointments"].as_array().unwrap().len(), 1);
    assert_eq!(view["trials"].as_array().unwrap().len(), 3);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn staffing_separates_concurrent_roles_load_and_required_services() {
    let (_n, _g, app, _other, h, p, _) = setup().await;
    let mut exclusive = approve("approve", 1);
    exclusive["position"]["excludes"] = json!(["write"]);
    let mut service = approve("vendor", 1);
    service["position"]["services"] = json!([{"serviceId":REQUEST,"endpointId":OTHER}]);
    let mut skill = approve("special", 1);
    skill["position"]["skills"][0]["version"] = json!("2");
    for (i, change) in [
        approve("write", 2),
        exclusive,
        approve("read", 1),
        service,
        skill,
        trial("write", PEER),
        trial("write", THIRD),
        trial("approve", PEER),
        trial("read", PEER),
        trial("vendor", FOURTH),
        trial("special", FOURTH),
        hire(6, 60),
        hire(7, 40),
    ]
    .into_iter()
    .enumerate()
    {
        write(&app, &h, &p, i as i64, change, 200).await;
    }
    write(&app, &h, &p, 13, hire(8, 10), 409).await;
    write(&app, &h, &p, 13, hire(9, 41), 409).await;
    for (i, change) in [
        hire(9, 40),
        hire(10, 50),
        hire(11, 50),
        onboard(12),
        onboard(13),
        onboard(14),
    ]
    .into_iter()
    .enumerate()
    {
        write(&app, &h, &p, i as i64 + 13, change, 200).await;
    }
    write(&app, &h, &p, 19, onboard(15), 409).await;
    write(&app, &h, &p, 19, onboard(16), 409).await;
    let route = |pos: &str| format!("{p}/route?position={pos}&scope={pos}");
    for (pos, expected) in [
        ("write", json!([PEER, THIRD])),
        ("read", json!([PEER])),
        ("vendor", json!([])),
        ("special", json!([])),
    ] {
        assert_eq!(
            expect(&app, M::GET, &route(pos), &h, Value::Null, 200).await["agents"],
            expected
        );
    }
    write(&app, &h, &p, 19, trial("read", LEAD), 200).await;
    write(&app, &h, &p, 20, hire(20, 10), 409).await;
    let dept = p.trim_end_matches("/staffing");
    expect(
        &app,
        M::GET,
        &format!("{dept}/departments/p0/target?version=2"),
        &h,
        Value::Null,
        409,
    )
    .await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn controls_match_live_chart_roster_and_duty_without_inheriting_admin_fallback() {
    use crate::blueprint::DutyNeed;
    use crate::companies::responsibility_context as check;
    let permissions = Arc::new(Mutex::new(Authority::default()));
    let (_n, _g, app, other, h, p, _) = setup_with(permissions.clone()).await;
    let mut edge = DutyNeed {
        node: Some("p1".into()),
        edge: Some("line-1-0".into()),
        version: Some(2),
        scope: "local".into(),
        ..Default::default()
    };
    let delegated = proxy(FOUNDER, "account:read");
    let (_, observed) = check(&app, &delegated, &M::GET, A, &edge).await.unwrap();
    assert!(observed.present);
    assert_eq!(observed.chart, Some(2));
    assert_eq!(observed.staffing, None);
    assert!(check(&app, &delegated, &M::GET, A, &edge).await.is_err());
    edge.scope = "other".into();
    assert!(!check(&app, &h, &M::GET, A, &edge).await.unwrap().1.present);
    edge.scope = "local".into();
    edge.node = Some("p2".into());
    assert!(!check(&app, &h, &M::GET, A, &edge).await.unwrap().1.present);
    for (i, c) in [
        approve("ops", 1),
        trial("ops", PEER),
        hire(2, 50),
        onboard(3),
    ]
    .into_iter()
    .enumerate()
    {
        write(&app, &h, &p, i as i64, c, 200).await;
    }
    let need = DutyNeed {
        workspace: Some(WS.into()),
        position: Some("ops".into()),
        agent: Some(PEER.into()),
        scope: "ops".into(),
        node: Some("p0".into()),
        version: Some(2),
        edge: None,
    };
    let (_, live) = check(&app, &h, &M::POST, A, &need).await.unwrap();
    assert!(live.present);
    assert_eq!((live.chart, live.staffing), (Some(2), Some(4)));
    for bad in [
        DutyNeed {
            version: Some(1),
            ..need.clone()
        },
        DutyNeed {
            agent: Some(THIRD.into()),
            ..need.clone()
        },
        DutyNeed {
            node: Some("p1".into()),
            ..need.clone()
        },
    ] {
        assert!(!check(&app, &h, &M::GET, A, &bad).await.unwrap().1.present);
    }
    assert!(
        check(&app, &proxy(FOUNDER, "account:read"), &M::GET, A, &need)
            .await
            .is_err()
    );
    let second = login(&other, FOUNDER).await;
    write(
        &other,
        &second,
        &p,
        4,
        json!({"kind":"duty","order":{"kind":"suspend","agentId":PEER}}),
        200,
    )
    .await;
    let (_, stopped) = check(&app, &h, &M::POST, A, &need).await.unwrap();
    assert!(!stopped.present);
    assert_eq!(stopped.staffing, Some(5));
    permissions.lock().unwrap().revoked = true;
    assert!(check(&app, &h, &M::POST, A, &need).await.is_err());
    app.store.db.drop().await.unwrap();
}

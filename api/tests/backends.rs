use super::departments::{PEER, THIRD, WS};
use super::staffing::uuid;
use super::*;
const START: &str = "rtm_01j00000000000000000000001";
const END: &str = "rtm_01j00000000000000000000002";
const RUN: &str = "run_01j00000000000000000000001";
const WORK: &str = "wrk_01j00000000000000000000001";
#[derive(Default)]
struct RuntimeState {
    moved: bool,
    posts: usize,
    offline: bool,
    scope_missing: bool,
    unresolved: bool,
    running: bool,
    self_called: bool,
    stale: bool,
    expand: bool,
    bad_run: bool,
    first_success: bool,
    reported: bool,
    backlog: Option<Value>,
}
type S = Arc<Mutex<RuntimeState>>;
async fn guild(shared: S) -> MockServer {
    let state = shared.clone();
    let connections = shared.clone();
    let history = shared.clone();
    let runs = shared.clone();
    let completed = shared.clone();
    let request = shared;
    let agents = get(move |Path((_, id)): Path<(String, String)>| {
        let s = state.lock().unwrap();
        let target = id == THIRD;
        let on_target = target || s.moved;
        let data = json!({
            "id":id,"owner":{"type":"workspace"},"access":"owner","runtime_id":if on_target{END}else{START},
            "external_id":if target{"witness"}else{"lasting"}, "state":"active",
            "revision":if !target&&(s.stale||s.moved){5}else{4},"enabled":true,"takes_work":true,
            "skills":[],"calls_by_itself":s.self_called,"active_runs":i32::from(s.running&&!target),
            "may_start":{"allowed":!s.offline,"obstacles":[]}
        });
        async move { Json(data) }
    });
    let listing = get(move || {
        let s = connections.lock().unwrap();
        let items=[START,END].map(|id| {
            let mut scopes=vec!["agents_manage"];
            if id!=END || !s.scope_missing { scopes.push("work_perform"); }
            if id==END && s.expand { scopes.push("workspace_read"); }
            json!({"runtime_id":id,"workspace_id":WS,"scopes":scopes,"revision":1,"delivery_state":"healthy"})
        });
        async move { Json(json!({"items":items})) }
    });
    let witness = get(move || {
        let s = runs.lock().unwrap();
        let data = json!({
            "id":RUN,"runtime_id":END,"holder":{"type":"agent","id":THIRD},"work_item_id":WORK,
            "state":"submitted","usage":{"spend_micros":if s.reported{45}else{0}},
            "spend_source":if s.reported{"reporter"}else{"unknown"},"result":{"summary":"pass"},
            "fence":if s.bad_run{2}else{1}
        });
        async move { Json(data) }
    });
    let work = get(move |q: axum::extract::Query<HashMap<String, String>>| {
        assert_eq!(q["involves_id"], PEER);
        let s = history.lock().unwrap();
        let items = if s.moved && s.unresolved {
            vec![]
        } else {
            vec![s.backlog.clone().unwrap_or_else(|| json!({
                "id":WORK,"workspace_id":WS,"status":"completed","fence":1,"revision":7,"resources":[],"attempts":1
            }))]
        };
        async move { Json(json!({"items":items})) }
    });
    let move_once = post(move |h: HeaderMap, Json(b): Json<Value>| {
        assert!(h.contains_key("idempotency-key"));
        assert_eq!(b, json!({"runtime_id":END,"external_id":"lasting"}));
        let mut s = request.lock().unwrap();
        s.posts += 1;
        s.moved = true;
        async move { StatusCode::SERVICE_UNAVAILABLE }
    });
    let base=Router::new()
        .route("/v1/me",get(||async{Json(json!({
            "person_present":true,"subject":FOUNDER,"memberships":[{"workspace_id":WS,"role":"owner"}]
        }))}))
        .route("/v1/workspaces/{ws}",get(||async{Json(json!({"id":WS,"owner":{"type":"organization","id":A},"state":"active"}))}))
        .route("/v1/workspaces/{ws}/agents/{agent}",agents)
        .route("/v1/workspaces/{ws}/runtimes",listing)
        .route("/v1/runtimes/{id}",get(|Path(id):Path<String>|async move{Json(json!({
            "id":id,"visibility":"public","revision":3,"state":"active"
        }))}))
        .route("/v1/workspaces/{ws}/runs/{run}",witness)
        .route("/v1/workspaces/{ws}/work-items/{item}",get(move || {
            let first=completed.lock().unwrap().first_success;
            async move { Json(json!({
                "id":WORK,"workspace_id":WS,"status":"completed","revision":if first{3}else{7},
                "result":{"summary":"pass"},"fence":1,"resources":[],"attempts":if first{0}else{1}
            })) }
        }))
        .route("/v1/workspaces/{ws}/work-items",work)
        .route("/v1/workspaces/{ws}/work-items/{item}/history",get(||async{Json(json!({
            "items":[{"sequence":"0000000000000000003"}]
        }))}))
        .route("/v1/workspaces/{ws}/agents/{id}/move",move_once);
    MockServer::start(base).await
}
fn edit(n: i64, v: Value) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"expectedRevision":n,"requestId":uuid(n+1),"change":v})
}
fn register() -> Value {
    json!({"kind":"register","runtimeId":END,"witnessId":THIRD,"runId":RUN,"protocol":"guildNative","profileVersion":1,"required":[]})
}
fn confirm(n: i64) -> Value {
    edit(
        n,
        json!({"kind":"move","registration":uuid(n),"sourceRevision":4}),
    )
}
async fn setup() -> (MockServer, MockServer, App, App, HeaderMap, S, String) {
    let server = authority(Default::default()).await;
    let state = S::default();
    let ext = guild(state.clone()).await;
    let db = format!("backend_test_{}", ObjectId::new());
    let mut app = replica(&server, &db).await;
    let mut other = replica(&server, &db).await;
    for a in [&mut app, &mut other] {
        Arc::get_mut(a).unwrap().guild_origin = Some(ext.url.clone());
    }
    let h = login(&app, FOUNDER).await;
    chart::setup(&app, &h, A).await;
    super::memory::profile(&app, PEER).await;
    (
        server,
        ext,
        app,
        other,
        h,
        state,
        format!("{DIRECTORY}/{A}/workspaces/{WS}/agents/{PEER}/backend"),
    )
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_reject_missing_authority_support_and_connection_before_any_move() {
    let (_n, _g, app, _other, h, state, path) = setup().await;
    let p = proxy(FOUNDER, "account:read");
    expect(&app, M::PUT, &path, &p, edit(0, register()), 403).await;
    let mut a = register();
    a["required"] = json!(["model", "tools"]);
    let row = expect(&app, M::PUT, &path, &h, edit(0, a), 200).await;
    assert_eq!(row["registration"]["capabilities"]["model"], "unknown");
    assert_eq!(row["registration"]["state"], "blocked");
    assert_eq!(row["registration"]["capabilities"]["cost"], "unknown");
    assert!(row["registration"]["spendMicros"].is_null());
    expect(&app, M::PUT, &path, &h, confirm(1), 409).await;
    state.lock().unwrap().scope_missing = true;
    expect(&app, M::PUT, &path, &h, edit(1, register()), 409).await;
    state.lock().unwrap().scope_missing = false;
    state.lock().unwrap().self_called = true;
    expect(&app, M::PUT, &path, &h, edit(1, register()), 409).await;
    state.lock().unwrap().self_called = false;
    let row = expect(&app, M::PUT, &path, &h, edit(1, register()), 200).await;
    assert_eq!(row["registration"]["state"], "ready");
    state.lock().unwrap().offline = true;
    expect(&app, M::PUT, &path, &h, confirm(2), 409).await;
    state.lock().unwrap().offline = false;
    state.lock().unwrap().running = true;
    expect(&app, M::PUT, &path, &h, confirm(2), 409).await;
    state.lock().unwrap().running = false;
    state.lock().unwrap().stale = true;
    expect(&app, M::PUT, &path, &h, confirm(2), 409).await;
    assert_eq!(state.lock().unwrap().posts, 0);
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_uncertain_move_fences_new_dispatch_and_reconciles_without_resending() {
    let (_n, _g, app, other, h, state, path) = setup().await;
    let h2 = login(&other, FOUNDER).await;
    expect(&app, M::PUT, &path, &h, edit(0, register()), 200).await;
    state.lock().unwrap().unresolved = true;
    let one = confirm(1);
    let mut two = one.clone();
    two["requestId"] = json!(OTHER);
    let (l, r) = futures_util::future::join(
        call(&app, M::PUT, &path, h.clone(), one.clone()),
        call(&other, M::PUT, &path, h2.clone(), two.clone()),
    )
    .await;
    let mut codes = [l.0.as_u16(), r.0.as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    let winner = if l.0.is_success() { one } else { two };
    let frozen = expect(
        &app,
        M::GET,
        &path,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(frozen["pending"]["requestId"], winner["requestId"]);
    assert_eq!(state.lock().unwrap().posts, 1);
    assert!(companies::backends::dispatchable(&app, ISSUER, A, WS, PEER)
        .await
        .is_err());
    expect(&other, M::PUT, &path, &h2, winner.clone(), 200).await;
    assert_eq!(state.lock().unwrap().posts, 1);
    state.lock().unwrap().unresolved = false;
    let final_view = expect(&other, M::PUT, &path, &h2, winner.clone(), 200).await;
    assert!(final_view["pending"].is_null());
    assert_eq!(final_view["moves"][0]["after"]["runtimeId"], END);
    assert_eq!(final_view["moves"][0]["after"]["revision"], 5);
    assert_eq!(state.lock().unwrap().posts, 1);
    assert!(companies::backends::dispatchable(&app, ISSUER, A, WS, PEER)
        .await
        .is_ok());
    assert_eq!(
        expect(&app, M::PUT, &path, &h, winner, 200).await,
        final_view
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_show_adapter_limits_without_a_native_registration_or_cost_substitution() {
    let (_n, _g, app, _o, h, state, path) = setup().await;
    let v = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    let proxy_view = expect(
        &app,
        M::GET,
        &path,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(v, proxy_view);
    assert_eq!(v["revision"], 0);
    assert!(v["registration"].is_null());
    let gaps = &v["unavailable"];
    assert_eq!(gaps["nyxBot"]["blocker"], "organizationConsent");
    assert_eq!(gaps["cma"]["blocker"], "workspaceShare");
    assert_eq!(gaps["heca"]["blocker"], "taskBridge");
    assert!(gaps["heca"]["contractRevision"].is_null());
    assert!(gaps.get("guildNative").is_none());
    state.lock().unwrap().reported = true;
    for (n, (protocol, missing)) in [
        ("nyxBot", "organizationExecution"),
        ("cma", "responsesCancel"),
        ("heca", "taskRecovery"),
    ]
    .into_iter()
    .enumerate()
    {
        let constraint = &gaps[protocol];
        assert!(constraint["requirements"]
            .as_array()
            .unwrap()
            .contains(&json!(missing)));
        let mut req = register();
        req["protocol"] = json!(protocol);
        req["required"] = json!(["cost", "recovery"]);
        let report = expect(&app, M::PUT, &path, &h, edit(n as i64, req), 200).await;
        let plan = &report["registration"];
        assert_eq!(plan["state"], "blocked");
        assert_eq!(
            plan["blockers"],
            json!(["cost", "recovery", constraint["blocker"]])
        );
        assert_eq!(plan["capabilities"]["cost"], "unknown");
        assert!(plan["spendMicros"].is_null());
        assert!(plan["spendSource"].is_null());
    }
    assert_eq!(state.lock().unwrap().posts, 0);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_pending_fences_the_entire_open_claim_even_if_only_the_leader_moves() {
    let (_n, _g, app, _o, h, _, _) = super::staffing::setup().await;
    let target = format!("{DIRECTORY}/{A}/workspaces/{WS}/departments/p0/target?version=2");
    expect(&app, M::GET, &target, &h, Value::Null, 200).await;
    let rows = app.store.durable_collection("employeeBackends");
    for who in [super::departments::LEAD, PEER] {
        let id = doc! {"issuer":ISSUER,"organizationId":A,"workspaceId":WS,"agentId":who};
        rows.insert_one(doc! {"_id":&id,"pending":{"requestId":OTHER}})
            .await
            .unwrap();
        let result = expect(&app, M::GET, &target, &h, Value::Null, 409).await;
        assert_eq!(result["error"], "backend_pending");
        rows.delete_one(doc! {"_id":id}).await.unwrap();
    }
    expect(&app, M::GET, &target, &h, Value::Null, 200).await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_never_promote_a_native_receipt_to_an_adapter_or_personal_grant() {
    let (_n, _g, app, _o, h, state, path) = setup().await;
    for (n, (protocol, reason)) in [
        ("nyxBot", "organizationConsent"),
        ("cma", "workspaceShare"),
        ("heca", "taskBridge"),
        ("self", "irreversible"),
        ("managed", "protocol"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut req = register();
        req["protocol"] = json!(protocol);
        let result = expect(&app, M::PUT, &path, &h, edit(n as i64, req), 200).await;
        assert_eq!(result["registration"]["state"], "blocked");
        assert_eq!(result["registration"]["blockers"], json!([reason]));
        expect(&app, M::PUT, &path, &h, confirm(n as i64 + 1), 409).await;
    }
    assert_eq!(state.lock().unwrap().posts, 0);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_require_a_matching_witness_and_an_unclaimed_queue_without_resources() {
    let (_n, _g, app, _, h, state, path) = setup().await;
    let mut req = register();
    req["required"] = json!(["cost"]);
    state.lock().unwrap().expand = true;
    expect(&app, M::PUT, &path, &h, edit(0, req.clone()), 409).await;
    state.lock().unwrap().expand = false;
    state.lock().unwrap().bad_run = true;
    expect(&app, M::PUT, &path, &h, edit(0, req.clone()), 409).await;
    state.lock().unwrap().bad_run = false;
    state.lock().unwrap().reported = true;
    let item = json!({"id":"wrk_01j00000000000000000000002","workspace_id":WS,
        "status":"queued","attempts":0,"resources":[],"revision":1});
    for (n, changes) in [
        json!({"status":"in_review","fence":1,"attempts":1}),
        json!({"fence":1}),
        json!({"resources":[{"name":"private"}]}),
        json!({"status":"completed","run_id":RUN}),
        json!({"status":"waiting"}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = item.clone();
        row.as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        state.lock().unwrap().backlog = Some(row);
        let ledger = expect(&app, M::PUT, &path, &h, edit(n as i64, req.clone()), 200).await;
        assert_eq!(
            ledger["registration"]["blockers"],
            json!(["externalEffects"])
        );
        expect(&app, M::PUT, &path, &h, confirm(n as i64 + 1), 409).await;
    }
    assert_eq!(state.lock().unwrap().posts, 0);
    state.lock().unwrap().backlog = Some(item);
    let ready = expect(&app, M::PUT, &path, &h, edit(5, req), 200).await;
    assert_eq!(ready["registration"]["state"], "ready");
    assert_eq!(ready["registration"]["spendMicros"], 45);
    assert_eq!(ready["registration"]["capabilities"]["cost"], "observed");
    expect(&app, M::PUT, &path, &h, edit(5, register()), 409).await;
    let result = expect(&app, M::PUT, &path, &h, confirm(6), 200).await;
    assert_eq!(result["moves"][0]["work"], ready["registration"]["work"]);
    assert_eq!(state.lock().unwrap().posts, 1);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_accept_first_success_at_zero_attempts_but_still_require_the_matching_fence() {
    let (_n, _g, app, _o, h, state, path) = setup().await;
    state.lock().unwrap().first_success = true;
    state.lock().unwrap().bad_run = true;
    expect(&app, M::PUT, &path, &h, edit(0, register()), 409).await;
    state.lock().unwrap().bad_run = false;
    let (code, _, row) = call(&app, M::PUT, &path, h, edit(0, register())).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(code, StatusCode::OK, "{row}");
    assert_eq!(row["registration"]["state"], "ready");
    assert_eq!(row["registration"]["evidenceWorkId"], WORK);
    assert_eq!(state.lock().unwrap().posts, 0);
}

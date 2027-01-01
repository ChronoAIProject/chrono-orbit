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
    credentials: Option<Value>,
    moved_reads: usize,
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
    event: Option<Value>,
    quick: bool,
    second_page: bool,
    execution: Option<(Value, Value, Value)>,
}
type S = Arc<Mutex<RuntimeState>>;
async fn guild(shared: S) -> MockServer {
    let state = shared.clone();
    let connections = shared.clone();
    let history = shared.clone();
    let runs = shared.clone();
    let completed = shared.clone();
    let events = shared.clone();
    let changes = shared.clone();
    let request = shared;
    let agents = get(move |Path((_, id)): Path<(String, String)>| {
        let mut s = state.lock().unwrap();
        let target = id == THIRD;
        if !target && s.moved {
            s.moved_reads += 1;
        }
        let on_target = target || s.moved;
        let mut data = json!({
            "id":id,"owner":{"type":"workspace"},"access":"owner","runtime_id":if on_target{END}else{START},
            "external_id":if target{"witness"}else{"lasting"}, "state":"active",
            "revision":if !target&&(s.stale||s.moved){5}else{4},"enabled":true,"takes_work":true,
            "skills":[],"calls_by_itself":s.self_called,"active_runs":i32::from(!target && (s.running || (s.quick && s.moved && s.execution.as_ref().is_some_and(|(w,_,_)|w["status"]=="working")))),
            "may_start":{"allowed":!s.offline,"obstacles":[]}
        });
        if let Some(fields) = s.credentials.as_ref().filter(|_| !target) {
            data.as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
        }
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
    let witness = get(move |Path((_, id)): Path<(String, String)>| {
        let s = runs.lock().unwrap();
        let data = json!({
            "id":RUN,"runtime_id":END,"holder":{"type":"agent","id":THIRD},"work_item_id":WORK,
            "state":"submitted","usage":{"spend_micros":if s.reported{45}else{0}},
            "spend_source":if s.reported{"reporter"}else{"unknown"},"result":{"summary":"pass"},
            "fence":if s.bad_run{2}else{1}
        });
        let data = if id == JOB || id == NEXT {
            s.execution.clone().unwrap_or_else(finished).1
        } else {
            data
        };
        async move { Json(data) }
    });
    let work = get(move |q: axum::extract::Query<HashMap<String, String>>| {
        assert_eq!(q["involves_id"], PEER);
        let s = history.lock().unwrap();
        let items = if s.moved && s.quick {
            vec![s.execution.clone().unwrap().0]
        } else if s.moved && s.unresolved {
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
        .route("/v1/workspaces/{ws}/events",get(move |q: axum::extract::Query<HashMap<String, String>>|{
            assert_eq!(q["agent_id"], PEER);
            assert_eq!(q["type"],"agent.updated");
            assert_eq!(q["order"],"newest");
            let state=events.lock().unwrap();
            let event=state.event.clone().unwrap_or_else(moved_event);
            let page=if state.second_page && !q.contains_key("before") {
                json!({"items":[],"through":"0000000000000000101","more":true})
            } else {
                if state.second_page {assert_eq!(q["before"],"0000000000000000101");}
                json!({"items":[event],"through":"0000000000000000018","more":false})
            };
            async move{Json(page)}
        }))
        .route("/v1/workspaces/{ws}/work-items/{item}",get(move |Path((_,id)):Path<(String,String)>| {
            let s=completed.lock().unwrap();
            let first=s.first_success;
            let item=if id==TICKET {s.execution.clone().unwrap_or_else(finished).0} else {json!({
                "id":WORK,"workspace_id":WS,"status":"completed","revision":if first{3}else{7},
                "result":{"summary":"pass"},"fence":1,"resources":[],"attempts":if first{0}else{1}
            })};
            async move {Json(item)}
        }))
        .route("/v1/workspaces/{ws}/work-items",work)
        .route("/v1/workspaces/{ws}/work-items/{item}/history",get(move |Path((_,id)):Path<(String,String)>|{
            let s=changes.lock().unwrap();
            let history=if id==TICKET && (!s.quick||s.moved) {s.execution.clone().unwrap_or_else(finished).2}
                else {json!({"items":[{"sequence":"0000000000000000003"}]})};
            async move {Json(history)}
        }))
        .route("/v1/workspaces/{ws}/agents/{id}/move",move_once);
    MockServer::start(base.merge(departments::roster_routes(Default::default()))).await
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
    setup_with(Default::default()).await
}
async fn setup_with(
    auth: Arc<Mutex<Authority>>,
) -> (MockServer, MockServer, App, App, HeaderMap, S, String) {
    let server = authority(auth).await;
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
async fn backends_block_unsynced_local_key_even_when_guild_has_no_binding() {
    let (_n, _g, app, other, h, s, p) = setup().await;
    let key = p.replace("/backend", "/key");
    let h2 = login(&other, FOUNDER).await;
    let receipt = expect(
        &other,
        M::PUT,
        &key,
        &h2,
        super::employee_keys::assignment(),
        200,
    )
    .await;
    let seen = expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    let (code, _, _) = call(&app, M::PUT, &p, h, confirm(1)).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(receipt["revision"], 1);
    assert_eq!(
        (
            seen["registration"]["state"].as_str(),
            code.as_u16(),
            s.lock().unwrap().posts
        ),
        (Some("blocked"), 409, 0)
    );
    assert_eq!(seen["registration"]["blockers"], json!(["credentials"]));
    assert!(!seen
        .to_string()
        .contains(receipt["keyId"].as_str().unwrap()));
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn controls_separate_the_maker_across_posts_sessions_and_a_confirmed_backend_move() {
    use crate::blueprint::controls_tests::process;
    use staffing::{approve, duty_need, hire, onboard, trial, write};
    let auth = Authority {
        peer_member: true,
        ..Default::default()
    };
    let (_n, _g, app, other, h, s, backend) = setup_with(Arc::new(Mutex::new(auth))).await;
    let second = login(&other, FOUNDER).await;
    let member = login(&other, GUEST).await;
    let p = staffing::publish_department(&app, &h).await;
    // The native move contract does not migrate skills or credentials.
    let position = |id| {
        let mut job = approve(id, 1);
        job["position"]["skills"] = json!([]);
        job
    };
    for (i, change) in [
        position("desk"),
        trial("desk", PEER),
        hire(2, 50),
        onboard(3),
        position("check"),
        trial("check", THIRD),
        hire(6, 50),
        onboard(7),
    ]
    .into_iter()
    .enumerate()
    {
        write(&app, &h, &p, i as i64, change, 200).await;
    }
    let desk = duty_need("desk", PEER);
    let check = duty_need("check", THIRD);
    let mut draft = duty_matrix();
    let grants = draft["controls"]["rules"][0]["grants"]
        .as_array_mut()
        .unwrap();
    grants[0]["need"] = desk.clone();
    grants[1]["need"] = check.clone();
    let mut same = grants[1].clone();
    same["key"] = json!("same");
    same["need"] = desk.clone();
    grants.push(same);
    // The member may only consult or be informed on order-1. Order-2 is a positive control.
    grants[2]["objects"] = json!(["order-2"]);
    for g in &mut grants[4..=5] {
        g["subject"] = json!(GUEST);
        g["objects"] = json!(["order-1"]);
    }
    let path = publish_duties(&app, &h, &member, draft).await;
    let command = |rev, need: &Value, action: Value| json!({"expectedRevision":rev,"edition":4,"need":need,"action":action});
    let personal = json!({"scope":"orders"});
    for (key, headers) in [
        ("help", member.clone()),
        ("cc", proxy(GUEST, "account:read")),
    ] {
        duty_post(
            &other,
            &path,
            headers,
            key,
            command(4, &personal, process(key, 1)),
            403,
        )
        .await;
    }
    let mut batch = process("maker", 1);
    batch["entries"]
        .as_array_mut()
        .unwrap()
        .push(process("maker", 2)["entries"][0].clone());
    duty_post(
        &app,
        &path,
        h.clone(),
        "maker",
        command(4, &desk, batch),
        200,
    )
    .await;
    let before = expect(&other, M::GET, &path, &member, Value::Null, 200).await;
    assert_eq!(
        before["next"],
        json!([{"action":"order","object":"order-2","grant":"boss"}])
    );
    let first = &before["book"]["cases"][0];
    assert_eq!(first["stage"], "awaitApproval");
    assert_eq!(
        first["steps"][0]["facts"],
        json!({"chart":2,"staffing":8,"present":true})
    );
    assert_eq!(first["steps"][0]["actor"], FOUNDER);

    let same = command(5, &desk, process("same", 1));
    let changed = command(5, &check, process("self", 1));
    let denied = duty_post(
        &other,
        &path,
        proxy(FOUNDER, "account:read"),
        "personal-required",
        changed.clone(),
        403,
    )
    .await;
    assert_eq!(denied["error"], "guild_person_required");
    for (name, request) in [
        ("session", same.clone()),
        ("different-post", changed.clone()),
    ] {
        let result = duty_post(&other, &path, second.clone(), name, request, 409).await;
        assert_eq!(result["error"], "duty_conflict");
    }

    // A lost move reply freezes the employee until read-back proves the new binding.
    let plan = expect(&app, M::PUT, &backend, &h, edit(0, register()), 200).await;
    assert_eq!(
        plan["registration"]["state"], "ready",
        "{}",
        plan["registration"]["blockers"]
    );
    s.lock().unwrap().unresolved = true;
    let pending = expect(&app, M::PUT, &backend, &h, confirm(1), 200).await;
    assert_eq!(pending["pending"]["requestId"], uuid(2));
    let blocked = duty_post(&other, &path, second.clone(), "pending", same.clone(), 409).await;
    assert_eq!(blocked["error"], "backend_pending");
    s.lock().unwrap().unresolved = false;
    let moved = expect(&other, M::PUT, &backend, &second, confirm(1), 200).await;
    assert!(moved["pending"].is_null());
    let source = &moved["moves"][0]["before"]["source"];
    let target = &moved["moves"][0]["after"];
    assert_eq!(source["agentId"], PEER);
    assert_eq!(target["agentId"], PEER);
    assert_eq!(source["externalId"], "lasting");
    assert_eq!(target["externalId"], source["externalId"]);
    assert_eq!(source["runtimeId"], START);
    assert_eq!(target["runtimeId"], END);
    assert_eq!(
        (source["revision"].as_i64(), target["revision"].as_i64()),
        (Some(4), Some(5))
    );
    assert_eq!(s.lock().unwrap().posts, 1);
    println!("duty move {source} -> {target}");
    for (name, request) in [("moved", same), ("moved-different-post", changed)] {
        let result = duty_post(&other, &path, second.clone(), name, request, 409).await;
        assert_eq!(result["error"], "duty_conflict");
    }
    let peer = || proxy(GUEST, "account:read");
    for (key, headers) in [("help", peer()), ("cc", member.clone())] {
        let request = command(5, &personal, process(key, 1));
        duty_post(
            &app,
            &path,
            headers,
            &format!("approve-{key}"),
            request,
            403,
        )
        .await;
    }
    assert_eq!(
        expect(&app, M::GET, &path, &peer(), Value::Null, 200).await,
        before
    );
    duty_post(
        &app,
        &path,
        peer(),
        "independent",
        command(5, &personal, process("boss", 2)),
        200,
    )
    .await;
    let after = expect(&other, M::GET, &path, &member, Value::Null, 200).await;
    assert_eq!(after["revision"], 6);
    let cases = &after["book"]["cases"];
    assert_eq!(cases[0], *first);
    assert_eq!(cases[1]["stage"], "authorized");
    assert_eq!(cases[1]["steps"][1]["actor"], GUEST);
    println!("duty cases {cases}");
    app.store.db.drop().await.unwrap();
}

fn revoke() -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":C,"expectedRevision":1,"change":{"kind":"revoke"}})
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_recheck_local_delivery_and_both_guild_key_lists_before_move() {
    let (_n, _g, app, other, h, s, p) = setup().await;
    let key = p.replace("/backend", "/key");
    let h2 = login(&other, FOUNDER).await;
    let ready = expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    let receipt = expect(
        &other,
        M::PUT,
        &key,
        &h2,
        super::employee_keys::assignment(),
        200,
    )
    .await;
    let (status, _, _) = call(&app, M::PUT, &p, h.clone(), confirm(1)).await;
    if status != StatusCode::CONFLICT {
        app.store.db.drop().await.unwrap();
    }
    assert_eq!(status, StatusCode::CONFLICT);
    expect(&other, M::PUT, &key, &h2, revoke(), 200).await;
    // A concurrent removal can still be waiting for its read-back after revocation.
    let pending = doc! {"revision":2_i64,"keyId":receipt["keyId"].as_str().unwrap(),"remove":true};
    let rows = app.store.employee_keys().await.unwrap();
    let id = doc! {"issuer":ISSUER,"organizationId":A,"workspaceId":WS,"agentId":PEER};
    assert_eq!(
        rows.update_one(
            doc! {"_id":&id},
            doc! {"$set":{"pending":&pending},"$push":{"dispatched":&pending}}
        )
        .await
        .unwrap()
        .modified_count,
        1
    );
    expect(&app, M::PUT, &p, &h, confirm(1), 409).await;
    let local = expect(&other, M::GET, &key, &h2, Value::Null, 200).await;
    assert_eq!(local["removalConfirmed"], true);
    for field in [
        json!({"key_ids":[OTHER]}),
        json!({"keys":[{"id":OTHER,"state":"unused"}]}),
    ] {
        s.lock().unwrap().credentials = Some(field);
        expect(&app, M::PUT, &p, &h, confirm(1), 409).await;
    }
    assert_eq!(s.lock().unwrap().posts, 0);
    assert_eq!(
        expect(&other, M::GET, &p, &h2, Value::Null, 200).await,
        ready
    );
    s.lock().unwrap().credentials = None;
    let done = expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(done["moves"][0]["before"], ready["registration"]);
    assert_eq!(s.lock().unwrap().posts, 1);
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_a_late_assignment_keeps_the_intent_until_read_only_recovery() {
    let auth = Arc::new(Mutex::new(Authority::default()));
    let (_n, _g, app, other, h, s, p) = setup_with(auth.clone()).await;
    let h2 = login(&other, FOUNDER).await;
    let key = p.replace("/backend", "/key");
    let ready = expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    let pause = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    auth.lock().unwrap().employee.pause_scope = Some(pause.clone());
    // A different replica already passed provisioning but has not committed the grant yet.
    let assign = expect(
        &other,
        M::PUT,
        &key,
        &h2,
        super::employee_keys::assignment(),
        200,
    );
    let movement = async {
        pause.0.notified().await;
        s.lock().unwrap().unresolved = true;
        let held = expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
        pause.1.notify_one();
        held
    };
    let (receipt, held) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(assign, movement)
    })
    .await
    .unwrap();
    s.lock().unwrap().unresolved = false;
    let previous_reads = s.lock().unwrap().moved_reads;
    let again = expect(&other, M::PUT, &p, &h2, confirm(1), 200).await;
    let checked = s.lock().unwrap().moved_reads > previous_reads;
    let read = expect(
        &app,
        M::GET,
        &p,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    let fenced = companies::backends::dispatchable(&app, ISSUER, A, WS, PEER)
        .await
        .is_err();
    let kept = expect(&other, M::GET, &key, &h2, Value::Null, 200).await;
    expect(&other, M::PUT, &key, &h2, revoke(), 200).await;
    let done = expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
    let same = expect(&other, M::PUT, &p, &h2, confirm(1), 200).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(held["pending"], confirm(1));
    assert!(
        checked,
        "the original command must still read the moved employee"
    );
    assert_eq!(kept["receipt"], receipt);
    assert!(
        fenced && again == held && read == held,
        "reconciliation incorrectly released the hold at revision {}",
        again["revision"]
    );
    assert_eq!(done, same);
    assert!(done["pending"].is_null());
    assert_eq!(done["moves"][0]["before"], ready["registration"]);
    assert_eq!(done["moves"][0]["command"], confirm(1));
    assert_eq!(s.lock().unwrap().posts, 1);
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_new_credentials_do_not_hide_old_receipts_or_prevent_verifying_existing_work() {
    let (_n, _g, app, other, h, s, p) = setup().await;
    let h2 = login(&other, FOUNDER).await;
    let key = p.replace("/backend", "/key");
    expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    let moved = expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
    let receipt = expect(
        &other,
        M::PUT,
        &key,
        &h2,
        super::employee_keys::assignment(),
        200,
    )
    .await;
    s.lock().unwrap().credentials = Some(json!({"key_ids":[receipt["keyId"]]}));
    let same = expect(&other, M::PUT, &p, &h2, confirm(1), 200).await;
    let seen = expect(&other, M::PUT, &p, &h2, verify(3), 200).await;
    let read = expect(
        &app,
        M::GET,
        &p,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    app.store.db.drop().await.unwrap();
    assert_eq!(moved, same);
    assert_eq!(read, seen);
    assert_eq!(read["moves"], moved["moves"]);
    assert_eq!(read["checks"][0]["runId"], JOB);
    assert!(!read
        .to_string()
        .contains(receipt["keyId"].as_str().unwrap()));
    assert_eq!(s.lock().unwrap().posts, 1);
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

const TICKET: &str = "wrk_01j00000000000000000000025";
const NEXT: &str = "run_01j00000000000000000000026";
const JOB: &str = "run_01j00000000000000000000025";
fn moved_event() -> Value {
    json!({"type":"agent.updated","workspaceid":WS,"sequence":"0000000000000000018",
      "data":{"id":PEER,"revision":5,"runtime_id":END,"external_id":"lasting","state":"active",
              "fields":["runtime_id","external_id"]}})
}
fn finished() -> (Value, Value, Value) {
    let result = json!({"summary":"internal text","output":{"values":{"sum":42,"category":"ok"}}});
    let work = json!({"id":TICKET,"workspace_id":WS,"revision":8,"status":"completed","resources":[],"fence":2,
        "attempts":0,"result":result,"expected_values":[{"name":"sum","type":"number","required":true},
        {"name":"category","type":"choice","choices":["ok","retry"]}]});
    let owner = json!({"type":"agent","id":PEER});
    let run = json!({"id":JOB,"holder":owner,"runtime_id":END,"work_item_id":TICKET,"state":"submitted",
        "fence":2,"result":result,"usage":{"input_tokens":51,"output_tokens":4,"spend_micros":0},"spend_source":"unknown"});
    let history = json!({"items":[
      {"sequence":"0000000000000000003","change":{"type":"created"}},
      {"sequence":"0000000000000000019","change":{"type":"moved","cause":"claim","from":"queued","to":"working"},"run_id":JOB,"actor":owner},
      {"sequence":"0000000000000000020","change":{"type":"moved","cause":"submit_for_review","from":"working","to":"in_review"},"run_id":JOB,"actor":owner},
      {"sequence":"0000000000000000021","change":{"type":"moved","cause":"approve","from":"in_review","to":"completed"}}]});
    (work, run, history)
}
fn verify(n: i64) -> Value {
    edit(
        n,
        json!({"kind":"verifyWork","movement":uuid(2),"workId":TICKET}),
    )
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_verify_an_existing_ticket_after_move_without_dispatching_or_disclosing_output() {
    let (_n, _g, app, other, h, s, p) = setup().await;
    let command = verify(3);
    expect(&app, M::PUT, &p, &h, verify(0), 409).await;
    expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
    let used = proxy(FOUNDER, "account:read");
    expect(&app, M::PUT, &p, &used, command.clone(), 403).await;
    let seen = expect(&app, M::PUT, &p, &h, command.clone(), 200).await;
    let check = &seen["checks"][0];
    assert_eq!(check["runId"], JOB);
    assert_eq!(check["claimSequence"], "0000000000000000019");
    assert_eq!(check["moveSequence"], "0000000000000000018");
    assert_eq!(check["status"], "completed");
    assert_eq!(check["checkedFields"], 2);
    assert_eq!(check["inputTokens"], 51);
    assert_eq!(check["fence"], 2);
    assert!(check["spendMicros"].is_null());
    assert!(!check.to_string().contains("internal text"));
    assert!(!check.to_string().contains("category"));
    expect(&other, M::GET, &p, &used, Value::Null, 401).await;
    assert_eq!(
        expect(
            &other,
            M::GET,
            &p,
            &proxy(FOUNDER, "account:read"),
            Value::Null,
            200
        )
        .await,
        seen
    );
    let h2 = login(&other, FOUNDER).await;
    s.lock().unwrap().event = Some(Value::Null);
    assert_eq!(
        expect(&other, M::PUT, &p, &h2, command.clone(), 200).await,
        seen
    );
    let mut changed = command;
    changed["change"]["workId"] = json!(WORK);
    expect(&app, M::PUT, &p, &h, changed, 409).await;
    assert_eq!(s.lock().unwrap().posts, 1);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_do_not_attribute_old_claims_or_wrong_values_to_the_new_employee() {
    let (_n, _g, app, other, h, s, p) = setup().await;
    expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
    let command = verify(3);
    for (key, val) in [
        ("/workspaceid", json!("foreign")),
        ("/sequence", json!("0000000000000000019")),
        ("/data/revision", json!(4)),
        ("/data/external_id", json!("other")),
        ("/data/runtime_id", json!(START)),
        ("/data/fields", json!(["model"])),
        ("/data/id", json!(THIRD)),
    ] {
        let mut event = moved_event();
        *event.pointer_mut(key).unwrap() = val;
        s.lock().unwrap().event = Some(event);
        expect(&app, M::PUT, &p, &h, command.clone(), 409).await;
    }
    s.lock().unwrap().event = None;
    for (key, val) in [
        ("/fence", json!(1)),
        ("/work_item_id", json!(WORK)),
        ("/holder/id", json!(THIRD)),
        ("/state", json!("revoked")),
        ("/runtime_id", json!(START)),
        ("/result/summary", json!("wrong")),
    ] {
        let mut f = finished();
        *f.1.pointer_mut(key).unwrap() = val;
        s.lock().unwrap().execution = Some(f);
        expect(&app, M::PUT, &p, &h, command.clone(), 409).await;
    }
    for fields in [
        json!({"sum":"42"}),
        json!({"sum":42,"category":"other"}),
        json!({}),
    ] {
        let mut f = finished();
        f.1["result"]["output"]["values"] = fields.clone();
        f.0["result"]["output"]["values"] = fields;
        s.lock().unwrap().execution = Some(f);
        expect(&app, M::PUT, &p, &h, command.clone(), 409).await;
    }
    let mut f = finished();
    f.2["items"][2]["run_id"] = json!(RUN);
    s.lock().unwrap().execution = Some(f);
    expect(&app, M::PUT, &p, &h, command.clone(), 409).await;
    // A missing event, including a retention gap, cannot prove event order.
    s.lock().unwrap().event = Some(Value::Null);
    expect(&app, M::PUT, &p, &h, command, 503).await;
    let row = expect(
        &other,
        M::GET,
        &p,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(row["checks"], json!([]));
    assert_eq!(row["revision"], 3);
    assert_eq!(s.lock().unwrap().posts, 1);
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_follow_empty_event_slice_and_distinguish_progress_review_and_returned_values() {
    let (_n, _g, app, other, h, s, p) = setup().await;
    expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
    s.lock().unwrap().second_page = true;
    let (mut item, mut run, mut history) = finished();
    item["revision"] = json!(6);
    item["status"] = json!("working");
    item["run_id"] = json!(JOB);
    item["result"] = Value::Null;
    run["state"] = json!("active");
    run["result"] = Value::Null;
    run["progress"] = json!({"percent":61,"message":"private"});
    history["items"].as_array_mut().unwrap().truncate(2);
    s.lock().unwrap().execution = Some((item, run, history));
    let one = expect(&app, M::PUT, &p, &h, verify(3), 200).await;
    let first = &one["checks"][0];
    assert_eq!(first["status"], "working");
    assert_eq!(first["progress"], 61);
    assert!(first["checkedFields"].is_null() && first["submissionSequence"].is_null());
    assert!(!one.to_string().contains("private"));
    let (mut item, run, mut history) = finished();
    item["revision"] = json!(7);
    item["status"] = json!("in_review");
    history["items"].as_array_mut().unwrap().truncate(3);
    s.lock().unwrap().execution = Some((item, run, history));
    let two = expect(&app, M::PUT, &p, &h, verify(4), 200).await;
    assert_eq!(two["checks"][1]["status"], "in_review");
    // Text-only core workers have no expected_values. Never label this a value check.
    let (mut item, mut run, mut history) = finished();
    item["expected_values"] = json!([]);
    item["result"] = json!({"summary":"private"});
    run["result"] = item["result"].clone();
    run["spend_source"] = json!("reporter");
    run["usage"]["spend_micros"] = json!(17);
    history["items"].as_array_mut().unwrap().truncate(3);
    history["items"][2]["change"] =
        json!({"type":"moved","from":"working","cause":"submit","to":"completed"});
    s.lock().unwrap().execution = Some((item, run, history));
    let alt = login(&other, FOUNDER).await;
    let mut concurrent = verify(5);
    concurrent["requestId"] = json!(OTHER);
    let (x, y) = futures_util::future::join(
        call(&app, M::PUT, &p, h.clone(), verify(5)),
        call(&other, M::PUT, &p, alt, concurrent),
    )
    .await;
    let mut statuses = [x.0.as_u16(), y.0.as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 409]);
    let done = expect(&app, M::GET, &p, &h, Value::Null, 200).await;
    assert_eq!(done["checks"].as_array().unwrap().len(), 3);
    assert_eq!(&done["checks"][0], first);
    assert_eq!(done["checks"][2]["checkedFields"], 0);
    assert_eq!(done["checks"][2]["spendMicros"], 17);
    assert_eq!(done["checks"][2]["status"], "completed");
    assert!(!done.to_string().contains("private"));
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_recover_queued_work_completed_immediately_after_a_lost_move_response() {
    let (_n, _g, app, other, h, s, p) = setup().await;
    let h2 = login(&other, FOUNDER).await;
    let (mut item, mut run, history) = finished();
    item["revision"] = json!(4);
    item["expected_values"] = json!([]);
    item["fence"] = json!(1);
    run["fence"] = json!(1);
    {
        let mut state = s.lock().unwrap();
        state.quick = true;
        state.backlog = Some(
            json!({"id":TICKET,"workspace_id":WS,"status":"queued","resources":[],"attempts":0,"revision":1}),
        );
        let mut old = run.clone();
        old["runtime_id"] = json!(START);
        state.execution = Some((item.clone(), old, history.clone()));
    }
    let ready = expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    assert_eq!(ready["registration"]["state"], "ready");
    let cmd = confirm(1);
    let frozen = expect(&app, M::PUT, &p, &h, cmd.clone(), 200).await;
    assert!(frozen["pending"].is_object());
    let mut broken = history.clone();
    broken["items"][0]["sequence"] = json!("0000000000000000002");
    let mut late = history.clone();
    late["items"][1]["sequence"] = json!("0000000000000000017");
    for changes in [broken, late] {
        s.lock().unwrap().execution = Some((item.clone(), run.clone(), changes));
        let view = expect(&other, M::PUT, &p, &h2, cmd.clone(), 200).await;
        assert_eq!(view, frozen);
        assert!(companies::backends::dispatchable(&app, ISSUER, A, WS, PEER)
            .await
            .is_err());
    }
    s.lock().unwrap().execution = Some((item, run, history));
    let restored = expect(&other, M::PUT, &p, &h2, cmd.clone(), 200).await;
    let moved = &restored["moves"][0];
    let repeat = expect(&app, M::PUT, &p, &h, cmd, 200).await;
    // A completed arrival in the move receipt is already observed, before the first explicit check.
    s.lock().unwrap().execution = Some(paused());
    expect(&app, M::PUT, &p, &h, verify(3), 409).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(s.lock().unwrap().posts, 1);
    assert_eq!(repeat, restored);
    assert!(restored["pending"].is_null());
    assert_eq!(moved["before"]["work"], ready["registration"]["work"]);
    assert_eq!(moved["work"][0]["arrival"]["runId"], JOB);
    assert_eq!(
        moved["work"][0]["arrival"]["moveSequence"],
        "0000000000000000018"
    );
    assert_eq!(
        moved["work"][0]["arrival"]["claimSequence"],
        "0000000000000000019"
    );
    assert_eq!(
        moved["work"][0]["arrival"]["submissionSequence"],
        "0000000000000000020"
    );
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_recover_post_move_first_claim_only_and_keep_old_pending_actions_blocked() {
    for running in [true, false] {
        let (_n, _g, app, _other, h, s, p) = setup().await;
        let (mut item, mut run, mut history) = finished();
        item["expected_values"] = json!([]);
        item["fence"] = json!(1);
        run["fence"] = json!(1);
        let status = if running { "working" } else { "in_review" };
        item["status"] = json!(status);
        if running {
            item["revision"] = json!(2);
            item["run_id"] = json!(JOB);
            item["result"] = Value::Null;
            run["state"] = json!("active");
            run["result"] = Value::Null;
            history["items"].as_array_mut().unwrap().truncate(2);
        } else {
            item["revision"] = json!(3);
            history["items"].as_array_mut().unwrap().truncate(3);
        }
        // An existing claim before move has no external-effects clearance.
        s.lock().unwrap().backlog = Some(item.clone());
        let rejected = expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
        assert_eq!(
            rejected["registration"]["blockers"],
            json!(["externalEffects"])
        );
        expect(&app, M::PUT, &p, &h, confirm(1), 409).await;
        let mut wrong = run.clone();
        wrong["fence"] = json!(2);
        {
            let mut state = s.lock().unwrap();
            state.quick = true;
            state.backlog = Some(
                json!({"id":TICKET,"workspace_id":WS,"status":"queued","resources":[],"attempts":0,"revision":1}),
            );
            state.execution = Some((item.clone(), wrong, history.clone()));
        }
        expect(&app, M::PUT, &p, &h, edit(1, register()), 200).await;
        let pending = expect(&app, M::PUT, &p, &h, confirm(2), 200).await;
        assert!(pending["pending"].is_object());
        s.lock().unwrap().execution = Some((item, run, history));
        let after = expect(&app, M::PUT, &p, &h, confirm(2), 200).await;
        assert_eq!(s.lock().unwrap().posts, 1);
        app.store.db.drop().await.unwrap();
        assert!(after["pending"].is_null());
        assert_eq!(after["moves"][0]["work"][0]["arrival"]["status"], status);
    }
}

fn paused() -> (Value, Value, Value) {
    let (mut item, mut run, mut history) = finished();
    item["status"] = json!("waiting");
    item["result"] = Value::Null;
    item["paused_run_id"] = json!(JOB);
    item["waiting_for"] = json!({"type":"authorization","reason":"protected reason","url":"https://example.invalid/private"});
    run["state"] = json!("paused");
    run["result"] = Value::Null;
    history["items"].as_array_mut().unwrap().truncate(3);
    history["items"][2]["change"] =
        json!({"type":"moved","from":"working","cause":"pause","to":"waiting"});
    (item, run, history)
}

fn rework() -> (Value, Value, Value) {
    let (mut item, run, mut history) = finished();
    item["status"] = json!("queued");
    history["items"][3]["change"] =
        json!({"type":"moved","from":"in_review","cause":"request_changes","to":"queued"});
    (item, run, history)
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_track_authorization_and_rework_without_reviving_a_finished_run() {
    for waiting in [true, false] {
        let (_n, _g, app, other, h, s, p) = setup().await;
        let h2 = login(&other, FOUNDER).await;
        expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
        expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
        let stopped = if waiting { paused() } else { rework() };
        s.lock().unwrap().execution = Some(stopped.clone());
        let (status, _, first) = call(&app, M::PUT, &p, h.clone(), verify(3)).await;
        if !status.is_success() {
            app.store.db.drop().await.unwrap();
        }
        assert_eq!(status, StatusCode::OK, "{} {first}", stopped.0["status"]);
        let old = &first["checks"][0];
        assert_eq!(old["status"], stopped.0["status"]);
        assert_eq!(
            old["interruptionSequence"],
            if waiting {
                "0000000000000000020"
            } else {
                "0000000000000000021"
            }
        );
        assert_eq!(old["submissionSequence"].is_null(), waiting);
        assert_eq!(old["checkedFields"].is_null(), waiting);
        assert!(!first.to_string().contains("protected reason"));
        assert!(!first.to_string().contains("private"));
        assert!(!first.to_string().contains("internal text"));

        // A new result can belong only to another claim after the pause or review.
        let (mut item, mut run, mut history) = finished();
        let mut steps = stopped.2["items"].as_array().unwrap().clone();
        if waiting {
            steps.push(json!({"sequence":"0000000000000000021","change":{"type":"moved","from":"waiting","cause":"resume","to":"queued"}}));
        }
        for (index, step) in history["items"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .skip(1)
            .enumerate()
        {
            step["sequence"] = json!(format!("{:019}", index + 22));
            if step["run_id"] == JOB {
                step["run_id"] = json!(NEXT);
            }
            steps.push(step.clone());
        }
        history["items"] = json!(steps);
        item["revision"] = json!(12);
        run["id"] = json!(NEXT);
        // Transport still reports the last fence despite the later claim.
        s.lock().unwrap().execution = Some((item.clone(), run.clone(), history.clone()));
        expect(&other, M::PUT, &p, &h2, verify(4), 409).await;
        item["fence"] = json!(3);
        run["fence"] = json!(3);
        let mut altered = history.clone();
        if waiting {
            let mut no_resume = history.clone();
            no_resume["items"].as_array_mut().unwrap().remove(3);
            s.lock().unwrap().execution = Some((item.clone(), run.clone(), no_resume));
            expect(&other, M::PUT, &p, &h2, verify(4), 409).await;
        }
        altered["items"]
            .as_array_mut()
            .unwrap()
            .remove(if waiting { 2 } else { 3 });
        s.lock().unwrap().execution = Some((item.clone(), run.clone(), altered));
        expect(&other, M::PUT, &p, &h2, verify(4), 409).await;
        s.lock().unwrap().execution = Some((item, run, history));
        let after = expect(&other, M::PUT, &p, &h2, verify(4), 200).await;
        // Delivery of an older snapshot is not a new return to the queue.
        s.lock().unwrap().execution = Some(stopped);
        let (stale, _, _) = call(&app, M::PUT, &p, h.clone(), verify(5)).await;
        let replay = expect(&app, M::PUT, &p, &h, verify(3), 200).await;
        app.store.db.drop().await.unwrap();
        assert_eq!(stale, StatusCode::CONFLICT);
        assert_eq!(replay, after);
        assert_eq!(after["checks"].as_array().unwrap().len(), 2);
        assert_eq!(&after["checks"][0], old);
        assert_eq!(after["checks"][1]["status"], "completed");
        assert_eq!(after["checks"][1]["runId"], NEXT);
        assert_eq!(after["checks"][1]["fence"], 3);
        assert!(after["checks"][1]["interruptionSequence"].is_null());
        assert_eq!(s.lock().unwrap().posts, 1);
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn backends_reject_other_waits_stale_runs_and_queues_without_reviewer_evidence() {
    let (_n, _g, app, _, h, s, p) = setup().await;
    expect(&app, M::PUT, &p, &h, edit(0, register()), 200).await;
    expect(&app, M::PUT, &p, &h, confirm(1), 200).await;
    for (target, name, value) in [
        (0, "paused_run_id", json!(RUN)),
        (0, "waiting_for", json!({"type":"decision"})),
        (0, "run_id", json!(JOB)),
        (1, "state", json!("active")),
        (2, "run_id", json!(RUN)),
        (2, "sequence", json!("0000000000000000017")),
    ] {
        let mut data = paused();
        match target {
            0 => data.0[name] = value,
            1 => data.1[name] = value,
            _ => data.2["items"][2][name] = value,
        }
        s.lock().unwrap().execution = Some(data);
        expect(&app, M::PUT, &p, &h, verify(3), 409).await;
    }
    for cause in ["reassign", "resume", "restart", "release"] {
        let mut data = rework();
        data.2["items"][3]["change"]["cause"] = json!(cause);
        s.lock().unwrap().execution = Some(data);
        expect(&app, M::PUT, &p, &h, verify(3), 409).await;
    }
    let final_view = expect(&app, M::GET, &p, &h, Value::Null, 200).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(final_view["checks"], json!([]));
    assert_eq!(s.lock().unwrap().posts, 1);
}

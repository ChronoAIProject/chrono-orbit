use super::*;
pub(super) const WS: &str = "wsp_01j00000000000000000000000";
pub(super) const DEPT: &str = "dep_01j00000000000000000000000";
pub(super) const LEAD: &str = "agt_01j00000000000000000000001";
pub(super) const PEER: &str = "agt_01j00000000000000000000002";
#[derive(Default)]
pub(super) struct State {
    rows: HashMap<String, Value>,
    posts: usize,
    patches: usize,
    paused: bool,
    pub(super) offline: bool,
    pub(super) off: bool,
    pub(super) agent_rev: i64,
    pub(super) stops: usize,
    pub(super) key_writes: usize,
    key: Option<String>,
    pub(super) involved: Vec<Value>,
    pub(super) runs: HashMap<String, Value>,
    pub(super) asks: Vec<Value>,
    pub(super) coordinator: Vec<Value>,
    pub(super) asks_down: bool,
    pub(super) triggers: Vec<Value>,
    pub(super) trigger_reads: usize,
    pub(super) trigger_denied: bool,
    pub(super) cursor_stuck: bool,
    pub(super) lose_readback: bool,
    drop_first: bool,
    writes: Vec<(String, Value)>,
}
type Params = axum::extract::Query<HashMap<String, String>>;
type Shared = Arc<Mutex<State>>;
const SECOND: &str = "dep_01j00000000000000000000001";
pub(super) const THIRD: &str = "agt_01j00000000000000000000003";
pub(super) const FOURTH: &str = "agt_01j00000000000000000000004";

fn agents(list: &Shared, params: Params) -> Value {
    assert_eq!(params["may_start_for"], "new");
    let s = list.lock().unwrap();
    let list = [LEAD, PEER, THIRD, FOURTH].map(|id| {
        json!({
          "id":id,"state":"active","enabled":true,"takes_work":!s.paused,
          "may_start":{"allowed":true,"obstacles":if s.offline{vec!["offline"]}else{vec![]}}
        })
    });
    json!({"items":list})
}

fn post_department(list: &Shared, h: &HeaderMap, mut row: Value) -> StatusCode {
    assert!(h.contains_key("idempotency-key"));
    assert!(row["external_id"].as_str().unwrap().starts_with("orbit-"));
    let mut b = list.lock().unwrap();
    b.writes
        .push((h["idempotency-key"].to_str().unwrap().into(), row.clone()));
    if std::mem::take(&mut b.drop_first) {
        return StatusCode::SERVICE_UNAVAILABLE;
    }
    assert_eq!(row["leader"]["type"], "agent");
    assert_eq!(row["routing"], "open");
    row["state"] = json!("active");
    row["revision"] = json!(1);
    let id = if b.posts == 0 { DEPT } else { SECOND };
    row["id"] = json!(id);
    assert!(b.rows.insert(id.to_string(), row).is_none());
    b.posts += 1;
    StatusCode::SERVICE_UNAVAILABLE
}

fn patch_department(list: &Shared, id: &str, h: &HeaderMap, body: Value) -> Value {
    let mut b = list.lock().unwrap();
    b.patches += 1;
    let row = b.rows.get_mut(id).unwrap();
    assert_eq!(h["if-match"], format!("\"{}\"", row["revision"]));
    assert!(h.contains_key("idempotency-key"));
    assert!(body.get("external_id").is_none());
    row["revision"] = json!(row["revision"].as_i64().unwrap() + 1);
    for (k, v) in body.as_object().unwrap() {
        row[k] = v.clone();
    }
    row.clone()
}

fn work_items(list: &Shared, q: Params) -> Value {
    if q.contains_key("involves_id") {
        let s = list.lock().unwrap();
        return json!({"items":s.involved});
    }
    if let Some(agent) = q.get("assignee_id") {
        let s = list.lock().unwrap();
        return json!({"items":s.involved.iter().filter(|v| v["assignee"]["id"]==agent.as_str()).collect::<Vec<_>>()});
    }
    if q["department_id"] == SECOND {
        return json!({"items":[]});
    }
    let archived = list.lock().unwrap().rows[DEPT]["state"] == "archived";
    if q.contains_key("cursor") {
        assert_eq!(q["cursor"], "more+/=&");
        let mut items = vec![
            json!({"id":"wrk_01j00000000000000000000002","workspace_id":WS,"department_id":DEPT,"status":"queued"}),
        ];
        if !archived {
            items.push(json!({"id":"wrk_01j00000000000000000000003","workspace_id":WS,"department_id":DEPT,"status":"queued"}))
        }
        return json!({"items":items});
    }
    json!({"next_cursor":"more+/=&","items":[
  {"id":"wrk_01j00000000000000000000001","workspace_id":WS,"department_id":DEPT,"status":"working","run_id":"run_1"}]})
}

pub(super) async fn guild(state: Shared) -> MockServer {
    let runs = state.clone();
    let asks = state.clone();
    let schedules = state.clone();
    let routes = Router::new()
        .route(
            "/v1/workspaces/{workspace}/triggers",
            get(move |Path(ws): Path<String>, q: Params| {
                assert_eq!(ws, WS);
                assert_eq!(q["limit"], "200");
                let mut data = schedules.lock().unwrap();
                data.trigger_reads += 1;
                let rows = &data.triggers;
                let (status, body) = if let Some(cursor) = q.get("cursor") {
                    assert_eq!(cursor, "triggers+/=&");
                    if data.trigger_denied {
                        (StatusCode::FORBIDDEN, json!({}))
                    } else if data.cursor_stuck {
                        (StatusCode::OK, json!({"items":[],"next_cursor":cursor}))
                    } else {
                        (StatusCode::OK, json!({"items":&rows[1..]}))
                    }
                } else if rows.len() > 1 {
                    (
                        StatusCode::OK,
                        json!({"items":&rows[..1],"next_cursor":"triggers+/=&"}),
                    )
                } else {
                    (StatusCode::OK, json!({"items":rows}))
                };
                async move { (status, Json(body)) }
            }),
        )
        .route(
            "/v1/workspaces/{workspace}/runs/{run}",
            get(move |Path((ws, id)): Path<(String, String)>| {
                assert_eq!(ws, WS);
                let run = runs.lock().unwrap().runs[&id].clone();
                async move { Json(run) }
            }),
        )
        .route(
            "/v1/workspaces/{workspace}/asks",
            get(move |Path(ws): Path<String>, q: Params| {
                assert_eq!(ws, WS);
                assert_eq!(q["state"], "open");
                assert!([PEER, THIRD].contains(&q["to_id"].as_str()));
                let data = asks.lock().unwrap();
                let coordinator = q.get("to_coordinator").is_some_and(|v| v == "true");
                let rows = if coordinator {
                    &data.coordinator
                } else {
                    &data.asks
                };
                let status = if coordinator && data.asks_down {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::OK
                };
                let body = if let Some(cursor) = q.get("cursor") {
                    assert_eq!(cursor, "next+/=&");
                    json!({"items":&rows[1..]})
                } else if rows.len() > 1 {
                    json!({"items":&rows[..1],"next_cursor":"next+/=&"})
                } else {
                    json!({"items":rows})
                };
                async move { (status, Json(body)) }
            }),
        );
    with_work(state, routes).await
}

pub(super) fn roster_routes(state: Shared) -> Router {
    let list = state.clone();
    let post = state.clone();
    let one = state.clone();
    let staff = state.clone();
    let departments = get(move |q: Params| {
        let items = list
            .lock()
            .unwrap()
            .rows
            .values()
            .filter(|r| r["external_id"] == q["external_id"])
            .cloned()
            .collect::<Vec<_>>();
        async move { Json(json!({"items":items})) }
    })
    .post(move |h: HeaderMap, Json(row): Json<Value>| {
        let result = post_department(&post, &h, row);
        async move { result }
    });
    let detail = get(move |Path((_, id)): Path<(String, String)>| {
        let row = one.lock().unwrap().rows[&id].clone();
        async move { Json(row) }
    })
    .patch(
        move |Path((_, id)): Path<(String, String)>, h: HeaderMap, Json(body): Json<Value>| {
            let result = patch_department(&state, &id, &h, body);
            async move { Json(result) }
        },
    );
    Router::new()
        .route(
            "/v1/workspaces/{workspace}/agents",
            get(move |q: Params| {
                let items = agents(&staff, q);
                async move { Json(items) }
            }),
        )
        .route("/v1/workspaces/{workspace}/departments", departments)
        .route("/v1/workspaces/{workspace}/departments/{id}", detail)
}

async fn with_work(state: Shared, routes: Router) -> MockServer {
    let attach = state.clone();
    let detach = state.clone();
    let observe = state.clone();
    let stop = state.clone();
    let work = state.clone();
    let me = get(|| async {
        Json(
            json!({"person_present":true,"subject":FOUNDER,"memberships":[{"workspace_id":WS,"role":"owner"}]}),
        )
    });
    let workspace = get(|| async {
        Json(json!({"id":WS,"owner":{"type":"organization","id":A},"state":"active"}))
    });
    let moved = get(|| async {
        Json(
            json!({"id":"wrk_01j00000000000000000000003","workspace_id":WS,"department_id":SECOND,"status":"queued"}),
        )
    });
    let work = get(move |q: Params| {
        let items = work_items(&work, q);
        async move { Json(items) }
    });
    let router = routes
        .route("/v1/me", me)
        .route("/v1/workspaces/{workspace}", workspace)
        .merge(roster_routes(state))
        .route("/v1/workspaces/{workspace}/agents/{id}/keys/{key}", axum::routing::put(move |Path((ws,id,key)):Path<(String,String,String)>| {
            assert_eq!((ws.as_str(),id.as_str()),(WS,PEER));
            let mut s=attach.lock().unwrap();
            s.key_writes+=1;
            assert!(s.key.replace(key).is_none());
            async {StatusCode::OK}
        }).delete(move |Path((ws,id,key)):Path<(String,String,String)>|{
            assert_eq!((ws.as_str(),id.as_str()),(WS,PEER));
            assert_eq!(detach.lock().unwrap().key.take(),Some(key));
            async {StatusCode::NO_CONTENT}
        }))
        .route("/v1/workspaces/{workspace}/agents/{id}",get(move |Path((_,id)):Path<(String,String)>| {
           let mut s=observe.lock().unwrap();
           let unavailable=s.off && std::mem::take(&mut s.lose_readback);
           let rev=if id==PEER{s.agent_rev.max(4)}else{4};
           let enabled=id!=PEER || !s.off;
           let keys:Vec<_>=s.key.iter().filter(|_|id==PEER).cloned().collect();
           async move{ (if unavailable{StatusCode::SERVICE_UNAVAILABLE}else{StatusCode::OK},
             Json(json!({"id":id,"owner":{"type":"workspace"},"enabled":enabled,"state":"active","revision":rev,
              "key_ids":keys,"keys":keys.iter().map(|k|json!({"id":k,"state":"works"})).collect::<Vec<_>>(),
              "active_runs":1,"skills":[{"name":"review","version":"1"}]}))) }
        }).patch(move|Path((ws,id)):Path<(String,String)>,h:HeaderMap,Json(body):Json<Value>| {
          assert_eq!(ws,WS);
          assert_eq!(id,PEER);
          assert_eq!(h["If-Match"],"\"4\"");
          assert!(h["Idempotency-Key"].to_str().unwrap().contains(&super::staffing::uuid(11)));
          assert_eq!(body,json!({"enabled":false}));
          let mut s=stop.lock().unwrap();
          assert!(!s.off);
          s.off=true;
          s.agent_rev=5;
          s.stops+=1;
          async move{(StatusCode::SERVICE_UNAVAILABLE,Json(json!({})))}
        }))
        .route("/v1/workspaces/{workspace}/work-items", work)
        .route(
            "/v1/workspaces/{workspace}/work-items/wrk_01j00000000000000000000003",
            moved,
        );
    MockServer::start(router).await
}

pub(super) fn mapping(key: &str, expected: i64, version: i64) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":key,"expectedRevision":expected,"version":version,
    "mapping":{"leaderRelation":"line","memberRelation":"team","routing":"open","parties":[{"node":"p1","id":LEAD},{"node":"p2","id":PEER}]}})
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn departments_read_back_lost_creation_detect_independent_changes_and_archive() {
    let server = authority(Default::default()).await;
    let state = Arc::new(Mutex::new(State::default()));
    let external = guild(state.clone()).await;
    let db = format!("department_test_{}", ObjectId::new());
    let mut app = replica(&server, &db).await;
    Arc::get_mut(&mut app).unwrap().guild_origin = Some(external.url.clone());
    let h = login(&app, FOUNDER).await;
    let chart = chart::setup(&app, &h, A).await;
    let mut design = chart::graph(3);
    design["relations"][1]["kind"] = json!("team");
    design["edges"][1]["kind"] = json!("team");
    design["edges"][1]["target"] = json!("p0");
    expect(&app, M::PUT, &chart, &h, chart::draft(0, design), 200).await;
    expect(&app, M::PUT, &chart, &h, chart::publish(1, 0), 200).await;
    let path = format!("{DIRECTORY}/{A}/workspaces/{WS}/departments/p0");
    let target = format!("{path}/target?version=2");
    let plan = mapping(REQUEST, 0, 2);
    expect(
        &app,
        M::PUT,
        &path,
        &proxy(FOUNDER, "account:read"),
        plan.clone(),
        403,
    )
    .await;
    let mut bad = plan.clone();
    bad["mapping"]["routing"] = json!("nested");
    expect(&app, M::PUT, &path, &h, bad, 422).await;
    assert_eq!(state.lock().unwrap().posts, 0);
    let saved = expect(&app, M::PUT, &path, &h, plan.clone(), 200).await;
    assert_eq!(saved["state"], "matched");
    assert_eq!(expect(&app, M::PUT, &path, &h, plan, 200).await, saved);
    assert_eq!(state.lock().unwrap().posts, 1);
    let ready = expect(&app, M::GET, &target, &h, Value::Null, 200).await;
    assert_eq!(ready["departmentId"], DEPT);
    state.lock().unwrap().paused = true;
    expect(&app, M::GET, &target, &h, Value::Null, 409).await;
    {
        let mut b = state.lock().unwrap();
        b.paused = false;
        let row = b.rows.get_mut(DEPT).unwrap();
        row["revision"] = json!(2);
        row["members"] = json!([{"type":"agent","id":LEAD}]);
    }
    expect(&app, M::GET, &target, &h, Value::Null, 409).await;
    let drift = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    assert_eq!(drift["state"], "diverged");
    expect(&app, M::PUT, &path, &h, mapping(OTHER, 1, 2), 409).await;
    assert_eq!(state.lock().unwrap().patches, 0);
    expect(&app, M::PUT, &path, &h, mapping(OTHER, 2, 2), 200).await;
    assert_eq!(
        expect(&app, M::GET, &target, &h, Value::Null, 200).await["revision"],
        3
    );
    let mut lone = chart::graph(1);
    lone["nodes"][0]["id"] = json!("remaining");
    expect(&app, M::PUT, &chart, &h, chart::draft(2, lone), 200).await;
    expect(&app, M::PUT, &chart, &h, chart::publish(3, 0), 200).await;
    expect(&app, M::GET, &target, &h, Value::Null, 409).await;
    let mut retire = mapping(OUTSIDE, 3, 4);
    retire["mapping"] = Value::Null;
    let archived = expect(&app, M::PUT, &path, &h, retire, 200).await;
    assert_eq!(archived["state"], "archived");
    assert_eq!(archived["work"].as_array().unwrap().len(), 3);
    assert_eq!(archived["work"][0]["decision"], "continue");
    assert_eq!(archived["work"][1]["decision"], "wait");
    assert_eq!(archived["work"][2]["decision"], "reassigned");
    assert_eq!(
        expect(&app, M::GET, &path, &h, Value::Null, 200).await,
        archived
    );

    assert_eq!(state.lock().unwrap().posts, 1);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn departments_recover_same_bytes_change_lead_and_forbid_solo_dispatch() {
    let server = authority(Default::default()).await;
    let state = Arc::new(Mutex::new(State {
        drop_first: true,
        ..Default::default()
    }));
    let external = guild(state.clone()).await;
    let db = format!("department_test_{}", ObjectId::new());
    let mut app = replica(&server, &db).await;
    Arc::get_mut(&mut app).unwrap().guild_origin = Some(external.url.clone());
    let h = login(&app, FOUNDER).await;
    let chart = chart::setup(&app, &h, A).await;
    let mut graph = chart::graph(3);
    graph["relations"][1]["kind"] = json!("team");
    graph["edges"][1]["kind"] = json!("team");
    graph["edges"][1]["target"] = json!("p0");
    expect(
        &app,
        M::PUT,
        &chart,
        &h,
        chart::draft(0, graph.clone()),
        200,
    )
    .await;
    expect(&app, M::PUT, &chart, &h, chart::publish(1, 0), 200).await;
    let path = format!("{DIRECTORY}/{A}/workspaces/{WS}/departments/p0");
    let target = format!("{path}/target?version=2");
    let plan = mapping(REQUEST, 0, 2);
    let mut bad = plan.clone();
    bad.as_object_mut().unwrap().remove("mapping");
    expect(&app, M::PUT, &path, &h, bad, 400).await;
    expect(&app, M::PUT, &path, &h, plan.clone(), 503).await;
    expect(&app, M::GET, &target, &h, Value::Null, 409).await;
    let mut changed = plan.clone();
    changed["mapping"]["routing"] = json!("leader");
    expect(&app, M::PUT, &path, &h, changed, 409).await;
    expect(&app, M::PUT, &path, &h, mapping(OTHER, 0, 2), 409).await;
    let saved = expect(&app, M::PUT, &path, &h, plan, 200).await;
    assert_eq!(saved["state"], "matched");
    {
        let mut s = state.lock().unwrap();
        assert_eq!(s.writes.len(), 2);
        assert_eq!(s.writes[0], s.writes[1]);
        s.offline = true;
    }
    expect(&app, M::GET, &target, &h, Value::Null, 409).await;
    state.lock().unwrap().offline = false;
    graph["nodes"][0]["label"] = json!("Renamed");
    graph["edges"][0]["kind"] = json!("team");
    graph["edges"][1]["kind"] = json!("line");
    expect(
        &app,
        M::PUT,
        &chart,
        &h,
        chart::draft(2, graph.clone()),
        200,
    )
    .await;
    expect(&app, M::PUT, &chart, &h, chart::publish(3, 0), 200).await;
    let mut transfer = mapping(OTHER, 1, 4);
    transfer["mapping"]["routing"] = json!("leader");
    let updated = expect(&app, M::PUT, &path, &h, transfer, 200).await;
    assert_eq!(updated["departmentId"], saved["departmentId"]);
    assert_eq!(updated["name"], "Renamed");
    assert_eq!(updated["routing"], "leader");
    assert_eq!(updated["leader"]["id"], PEER);
    assert_eq!(updated["revision"], 2);
    assert_eq!(updated["ready"], true);
    graph["edges"].as_array_mut().unwrap().remove(0);
    expect(&app, M::PUT, &chart, &h, chart::draft(4, graph), 200).await;
    expect(&app, M::PUT, &chart, &h, chart::publish(5, 0), 200).await;
    let mut solo = mapping(OUTSIDE, 2, 6);
    solo["mapping"]["parties"].as_array_mut().unwrap().remove(0);
    let mut missing = solo.clone();
    missing["mapping"]["memberRelation"] = json!("unknown");
    expect(&app, M::PUT, &path, &h, missing, 422).await;
    let updated = expect(&app, M::PUT, &path, &h, solo, 200).await;
    assert_eq!(updated["ready"], false);
    expect(
        &app,
        M::GET,
        &format!("{path}/target?version=6"),
        &h,
        Value::Null,
        409,
    )
    .await;
    assert_eq!(state.lock().unwrap().posts, 1);
    app.store.db.drop().await.unwrap();
}

pub(super) fn structure(split: bool) -> Value {
    let mut graph = chart::graph(if split { 6 } else { 5 });
    graph["relations"][1]["kind"] = json!("team");
    for (i, e) in graph["edges"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        e["target"] = json!(if split && i >= 2 { "p5" } else { "p0" });
        e["kind"] = json!(if i == 0 || split && i == 2 {
            "line"
        } else {
            "team"
        });
    }
    if split {
        graph["edges"].as_array_mut().unwrap().pop();
    }
    graph
}
pub(super) fn combined(key: &str, expected: i64, version: i64) -> Value {
    let mut cmd = mapping(key, expected, version);
    let members = cmd["mapping"]["parties"].as_array_mut().unwrap();
    members.push(json!({"node":"p3","id":THIRD}));
    members.push(json!({"node":"p4","id":FOURTH}));
    cmd
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn departments_split_and_merge_without_reusing_a_name_as_identity() {
    let server = authority(Default::default()).await;
    let state = Arc::new(Mutex::new(State::default()));
    let external = guild(state.clone()).await;
    let db = format!("department_test_{}", ObjectId::new());
    let mut app = replica(&server, &db).await;
    Arc::get_mut(&mut app).unwrap().guild_origin = Some(external.url.clone());
    let h = login(&app, FOUNDER).await;
    let chart = chart::setup(&app, &h, A).await;
    let base = format!("{DIRECTORY}/{A}/workspaces/{WS}/departments");
    let left = format!("{base}/p0");
    let right = format!("{base}/p5");
    expect(
        &app,
        M::PUT,
        &chart,
        &h,
        chart::draft(0, structure(false)),
        200,
    )
    .await;
    expect(&app, M::PUT, &chart, &h, chart::publish(1, 0), 200).await;
    let mut wrong = combined(REQUEST, 0, 2);
    wrong["mapping"]["parties"][2]["id"] = json!(LEAD);
    expect(&app, M::PUT, &left, &h, wrong, 422).await;
    let before = expect(&app, M::PUT, &left, &h, combined(REQUEST, 0, 2), 200).await;
    assert_eq!(before["departmentId"], DEPT);
    assert_eq!(before["members"].as_array().unwrap().len(), 3);
    let mut split = structure(true);
    split["nodes"][5]["label"] = split["nodes"][0]["label"].clone();
    expect(&app, M::PUT, &chart, &h, chart::draft(2, split), 200).await;
    expect(&app, M::PUT, &chart, &h, chart::publish(3, 0), 200).await;
    expect(
        &app,
        M::GET,
        &format!("{left}/target?version=4"),
        &h,
        Value::Null,
        409,
    )
    .await;
    let left_view = expect(&app, M::PUT, &left, &h, mapping(OTHER, 1, 4), 200).await;
    assert_eq!(left_view["departmentId"], DEPT);
    assert_eq!(left_view["members"], json!([{"id":PEER,"type":"agent"}]));
    let mut other = mapping(REQUEST, 0, 4);
    other["mapping"]["parties"] = json!([{"node":"p3","id":THIRD},{"node":"p4","id":FOURTH}]);
    let right_view = expect(&app, M::PUT, &right, &h, other.clone(), 200).await;
    assert_eq!(right_view["departmentId"], SECOND);
    assert_eq!(left_view["name"], right_view["name"]);
    assert_ne!(left_view["externalId"], right_view["externalId"]);
    assert_eq!(right_view["members"], json!([{"id":FOURTH,"type":"agent"}]));
    assert_eq!(
        expect(&app, M::PUT, &right, &h, other, 200).await,
        right_view
    );
    expect(
        &app,
        M::PUT,
        &chart,
        &h,
        chart::draft(4, structure(false)),
        200,
    )
    .await;
    expect(&app, M::PUT, &chart, &h, chart::publish(5, 0), 200).await;
    expect(
        &app,
        M::GET,
        &format!("{right}/target?version=4"),
        &h,
        Value::Null,
        409,
    )
    .await;
    let mut archive = mapping(OTHER, 1, 6);
    archive["mapping"] = Value::Null;
    let closed = expect(&app, M::PUT, &right, &h, archive, 200).await;
    assert_eq!(closed["state"], "archived");
    let merged = expect(&app, M::PUT, &left, &h, combined(OUTSIDE, 2, 6), 200).await;
    assert_eq!(merged["departmentId"], DEPT);
    assert_eq!(merged["revision"], 3);
    assert_eq!(merged["members"], before["members"]);
    assert_eq!(merged["ready"], true);
    assert_eq!(state.lock().unwrap().posts, 2);
    app.store.db.drop().await.unwrap();
}
pub(super) async fn board_with_work(work: Router) -> MockServer {
    with_work(Default::default(), work).await
}

pub(super) async fn assign(app: &App, h: &HeaderMap) {
    let chart = chart::setup(app, h, A).await;
    let mut design = chart::graph(3);
    design["relations"][1]["kind"] = json!("team");
    design["edges"][1]["kind"] = json!("team");
    design["edges"][1]["target"] = json!("p0");
    expect(app, M::PUT, &chart, h, chart::draft(0, design), 200).await;
    expect(app, M::PUT, &chart, h, chart::publish(1, 0), 200).await;
    let path = format!("{DIRECTORY}/{A}/workspaces/{WS}/departments/p0");
    let r = expect(app, M::PUT, &path, h, mapping(REQUEST, 0, 2), 200).await;
    assert_eq!(r["state"], "matched");
}

use super::*;
use crate::dispatch_policy as rules;

#[test]
fn assignment_needs_a_live_node_and_verified_run() {
    use crate::departments_policy::send_current;
    assert!(send_current(2, 2, true, true, 1, 1, true));
    assert!(!send_current(0, 0, true, true, 1, 1, true));
    assert!(!send_current(2, 4, true, true, 1, 1, true));
    assert!(!send_current(2, 2, false, true, 1, 1, true));
    assert!(!send_current(2, 2, true, false, 1, 1, true));
    assert!(!send_current(2, 2, true, true, 0, 0, true));
    assert!(!send_current(2, 2, true, true, 1, 2, true));
    assert!(!send_current(2, 2, true, true, 1, 1, false));
    for n in 0..64 {
        let b = |i| n & (1 << i) != 0;
        assert_eq!(
            rules::completed(b(0), b(1), b(2), b(3), b(4), b(5)),
            n == 63
        );
        assert_eq!(
            rules::linked(b(0), b(1), b(2), b(3), b(4), b(5), (23, 12)),
            n == 63
        );
    }
    assert!(!rules::linked(true, true, true, true, true, true, (7, 8)));
    assert!(rules::may_start(true, true, true, 13));
    assert!(!rules::may_start(true, true, false, 13));
    assert!(!rules::may_start(false, true, true, 13));
    assert!(!rules::may_send(true, true, true, 10, 10, 1, 1));
    assert!(!rules::may_send(true, false, true, 9, 10, 1, 1));
    assert!(!rules::may_send(true, true, true, 9, 10, 0, 1));
    assert!(rules::may_send(true, true, true, 9, 10, 1, 1));
    assert!(rules::may_replay(1, 604792));
    assert!(!rules::may_replay(1, 604793));
    assert!(!rules::may_replay(1, 0));
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn no_public_dispatch_status_or_ticket_and_no_anonymous_receipt() {
    let state = Arc::new(Mutex::new(Authority::default()));
    let server = authority(state).await;
    let db = format!("dispatch_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let admin = login(&app, FOUNDER).await;
    let path = format!("{DIRECTORY}/{A}/dispatches");
    expect(&app, M::GET, &path, &HeaderMap::new(), Value::Null, 401).await;
    expect(&app, M::GET, &path, &admin, Value::Null, 404).await;
    expect(
        &app,
        M::PUT,
        &format!("{DIRECTORY}/{A}/bindings/{REQUEST}"),
        &admin,
        input(),
        200,
    )
    .await;
    let original = expect(&app, M::GET, &path, &admin, Value::Null, 200).await;
    assert_eq!(original["pending"], json!([]));
    assert_eq!(original["tickets"], json!([]));
    assert_eq!(
        original,
        expect(
            &app,
            M::GET,
            &path,
            &proxy(FOUNDER, "account:read"),
            Value::Null,
            200
        )
        .await
    );
    let op = json!({"issuer":ISSUER,"subject":FOUNDER,"key":"flow-unknown-1","chartVersion":1,"workspaceId":"wsp_01j00000000000000000000000","action":"create"});
    let mut fake = op.clone();
    fake["state"] = json!("completed");
    fake["ticket"] = json!("made-up");
    expect(&app, M::PUT, &path, &admin, fake, 400).await;
    expect(
        &app,
        M::PUT,
        &path,
        &proxy(FOUNDER, "account:read"),
        op.clone(),
        403,
    )
    .await;
    expect(&app, M::PUT, &path, &admin, op, 404).await;
    assert_eq!(
        original,
        expect(&app, M::GET, &path, &admin, Value::Null, 200).await
    );
    app.store.db.drop().await.unwrap();
}

const WS: &str = "wsp_01j00000000000000000000000";
const ITEM: &str = "wrk_01j00000000000000000000009";
const PARENT: &str = "wrk_01j00000000000000000000007";
const BLOCKER: &str = "wrk_01j00000000000000000000008";

#[derive(Default, Clone)]
struct Journal {
    history: Vec<Value>,
    runs: Vec<Value>,
    asks: Vec<Value>,
}

#[derive(Default)]
struct Evidence {
    post: Vec<(String, Vec<u8>)>,
    starts: usize,
    acknowledge: bool,
    on_read: Option<(
        tokio::sync::oneshot::Sender<()>,
        tokio::sync::oneshot::Receiver<()>,
    )>,
    item: Value,
    journal: Option<Journal>,
    parent: Option<&'static str>,
    blockers: Vec<&'static str>,
    review: Option<&'static str>,
    gap: bool,
}

fn board(state: Arc<Mutex<Evidence>>) -> Router {
    let base = "/v1/workspaces/{workspace}/work-items";
    let one = format!("{base}/{ITEM}");
    let save = state.clone();
    let read = state.clone();
    let start = state.clone();
    let history = state.clone();
    let runs = state.clone();
    Router::new()
    .route(base,axum::routing::post(move |h:HeaderMap, bytes:axum::body::Bytes|async move{
        let mut s=save.lock().unwrap();
        let mut item:Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(item["assignee"]["type"],"department");
        assert_eq!(item["start"],false);
        assert_eq!(item["review"]["type"],"leader");
        assert_eq!(item["blocked_by"],json!(s.blockers));
        assert_eq!(item.get("parent_id"),s.parent.map(Value::from).as_ref());
        s.post.push((h["idempotency-key"].to_str().unwrap().into(),bytes.to_vec()));
        if s.parent.is_some_and(|p| s.blockers.contains(&p)){
            return (StatusCode::CONFLICT,Json(json!({"code":"dependency_cycle"})));
        }
        if s.item.is_null(){
            item["id"]=json!(ITEM);
            item["workspace_id"]=json!(WS);
            item["revision"]=json!(1);
            item["revisions_requested"]=json!(0);
            item["status"]=json!("backlog");
            s.item=item;
            if s.acknowledge { return (StatusCode::CREATED,Json(s.item.clone())); }
            return (StatusCode::SERVICE_UNAVAILABLE,Json(Value::Null));
        }
        assert_eq!(s.post[0],s.post[1]);
        (StatusCode::CREATED, Json(s.item.clone()))
    }))
    .route(&one,get(move||async move{
        let (item, gate) = {
            let mut s = read.lock().unwrap();
            (s.item.clone(), s.on_read.take())
        };
        if let Some((reading, release)) = gate {
            reading.send(()).unwrap();
            release.await.unwrap();
        }
        Json(item)
    }))
    .route(&format!("{one}/start"),axum::routing::post(move|h:HeaderMap,bytes:axum::body::Bytes|async move{
        assert!(bytes.is_empty());
        assert_eq!(h["if-match"],"\"1\"");
        let mut s=start.lock().unwrap();
        assert_eq!(h["idempotency-key"],format!("start-{}",s.post[0].0));
        s.starts+=1;
        s.item["revision"]=json!(2);
        s.item["status"]=json!("queued");
        if s.acknowledge { return StatusCode::OK; }
        StatusCode::SERVICE_UNAVAILABLE
    }))
    .route(&format!("{one}/history"),get(move ||async move{
        let s=history.lock().unwrap();
        if let Some(j)=&s.journal {return Json(json!({"items":j.history}))}
        let states=["backlog","queued","working","in_review","completed"];
        let mut items=vec![json!({"sequence":"0000000000000000001","change":{"type":"created"}})];
        for (i,pair) in states.windows(2).enumerate(){
            if s.item["status"]==pair[0]{break}
            if s.gap && i==1 {continue}
            let cause=["start","claim","submit_for_review","approve"][i];
            items.push(json!({"sequence":format!("{:019}",i+2),"run_id":(i==1 || i==2).then_some("run_1"),"change":{"type":"moved","from":pair[0],"cause":cause,"to":pair[1]}}));
        }
        items.reverse();
        Json(json!({"items":items}))
    }))
    .route(&format!("{one}/runs"),get(move ||async move{
        let s=runs.lock().unwrap();
        if let Some(j)=&s.journal {return Json(json!({"items":j.runs}))}
        let items=if s.item["status"]=="completed"{vec![json!({"work_item_id":ITEM,"id":"run_1","holder":{"id":"worker","type":"agent"},"usage":{"input_tokens":87,"output_tokens":37,"spend_micros":0},"spend_source":"unknown","fence":1,"state":"submitted","result":s.item["result"]})]}else{vec![]};
        Json(json!({"items":items}))
    }))
    .route("/v1/workspaces/{workspace}/asks",get(move |axum::extract::Query(query):axum::extract::Query<HashMap<String,String>>|async move{
        assert_eq!(query["state"],"answered");
        assert_eq!(query["work_item_id"],ITEM);
        if let Some(j)=&state.lock().unwrap().journal {return Json(json!({"items":j.asks}))}
        let items=state.lock().unwrap().review.map(|by|json!({"id":"ask_1","work_item_id":ITEM,"state":"answered",
        "body":{"kind":"review","round":1,"run_id":"run_1"},"answer":{"kind":"review","verdict":"approve"},
        "answered_by":{"id":by,"type":"member"},"answered_at":"2026-12-01T12:00:00Z"})).into_iter().collect::<Vec<_>>();
        Json(json!({"items":items}))
    }))
}

async fn publish(app: &App, h: &HeaderMap, parent: Option<&str>, blockers: &[&str]) {
    departments::assign(app, h).await;
    let root = format!("{DIRECTORY}/{A}/blueprint");
    let graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    let mut graph = graphs[9].clone();
    let node = &mut graph["nodes"][0]["action"];
    node["role"] = json!("p0");
    node["parent"] = json!(parent);
    node["blockers"] = json!(blockers);
    node["completed"] = json!("customer");
    graph["nodes"].as_array_mut().unwrap().push(json!({
        "key":"customer","costMinor":0,
        "action":{"kind":"wait","event":"customer","seconds":600,"next":"done","timeout":"late"}
    }));
    let actions = [
        json!({"kind":"save","graph":graph}),
        json!({"kind":"publish","draft":1}),
        json!({"kind":"start","trigger":"manual","key":"article","input":{"amountMinor":1,"values":{"brief":"synthetic"}},"version":2}),
    ];
    for (i, action) in actions.into_iter().enumerate() {
        let mut headers = h.clone();
        headers.insert("idempotency-key", format!("dispatch-{i}").parse().unwrap());
        expect(
            app,
            M::POST,
            &root,
            &headers,
            json!({"expectedRevision":i,"change":{"kind":"flow","action":action}}),
            200,
        )
        .await;
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn lost_guild_responses_use_one_key_and_require_intact_independent_review() {
    let permissions = Arc::new(Mutex::new(Authority::default()));
    let server = authority(permissions.clone()).await;
    let state = Arc::new(Mutex::new(Evidence::default()));
    let external = departments::board_with_work(board(state.clone())).await;
    let db = format!("dispatch_{}", ObjectId::new());
    let mut app = replica(&server, &db).await;
    Arc::get_mut(&mut app).unwrap().guild_origin = Some(external.url.clone());
    let h = login(&app, FOUNDER).await;
    publish(&app, &h, None, &[]).await;
    let root = format!("{DIRECTORY}/{A}/blueprint");
    let path = discovered_path(&app, "put", "syncCompanyDispatch")
        .await
        .replace("{organization}", A);
    let delegated = || proxy(FOUNDER, "account:read");
    let q = expect(&app, M::GET, &path, &delegated(), Value::Null, 200).await;
    let mut op = json!({"issuer":ISSUER,"subject":FOUNDER,"key":q["pending"][0]["key"],"chartVersion":2,"workspaceId":WS,"action":"create"});
    expect(&app, M::PUT, &path, &h, op.clone(), 503).await;
    let q = expect(&app, M::GET, &path, &delegated(), Value::Null, 200).await;
    assert_eq!(q["tickets"][0]["status"], "unconfirmed");
    assert!(q["tickets"][0]["observedAt"].is_null());
    let mut changed = op.clone();
    changed["chartVersion"] = json!(3);
    expect(&app, M::PUT, &path, &h, changed, 409).await;
    let saved = expect(&app, M::PUT, &path, &h, op.clone(), 200).await;
    assert_eq!(saved["ticket"], ITEM);
    assert_eq!(saved["status"], "backlog");
    assert!(saved["observedAt"].is_u64());
    assert_eq!(saved["run"], q["pending"][0]["run"]);
    assert_eq!(saved["step"], "begin");
    assert_eq!(saved["attempt"], 1);
    assert_eq!(saved["assignee"]["type"], "department");
    assert_eq!(saved["blockedBy"], json!([]));
    op["action"] = json!("start");
    // Hold the Guild read until the original tenant loses the right to start.
    let staffing = app.store.durable_collection("companyStaffing");
    let tenant = doc! {"issuer":ISSUER,"organizationId":A,"workspaceId":WS};
    for (loss, expected, reason) in [
        ("revoked", 404, "not_found"),
        ("suspended", 409, "staffing_not_ready"),
        ("departed", 409, "staffing_not_ready"),
        ("unavailable", 503, "organization_unavailable"),
    ] {
        let (reading, reached) = tokio::sync::oneshot::channel();
        let (resume, release) = tokio::sync::oneshot::channel();
        state.lock().unwrap().on_read = Some((reading, release));
        let change = async {
            reached.await.unwrap();
            match loss {
                "revoked" => permissions.lock().unwrap().revoked = true,
                "unavailable" => permissions.lock().unwrap().unavailable = true,
                field => {
                    staffing
                        .insert_one(doc! {"_id":&tenant,"duty":{(field):[departments::PEER]}})
                        .await
                        .unwrap();
                }
            }
            resume.send(()).unwrap();
        };
        let request = call(&app, M::PUT, &path, h.clone(), op.clone());
        let ((status, _, error), ()) =
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                tokio::join!(request, change)
            })
            .await
            .unwrap();
        assert_eq!(
            state.lock().unwrap().starts,
            0,
            "{loss} during Guild read, got {status} {error}"
        );
        println!("Guild read {loss}: {status}, starts=0");
        assert_eq!(status.as_u16(), expected, "{loss} {error}");
        assert_eq!(error["error"], reason);
        permissions.lock().unwrap().revoked = false;
        permissions.lock().unwrap().unavailable = false;
        staffing.delete_one(doc! {"_id":&tenant}).await.unwrap();
    }
    expect(&app, M::PUT, &path, &h, op.clone(), 503).await;
    let queued = expect(&app, M::PUT, &path, &h, op.clone(), 200).await;
    assert_eq!(queued["status"], "queued");
    op["action"] = json!("reconcile");
    {
        let mut s = state.lock().unwrap();
        assert_eq!(s.post.len(), 2);
        assert_eq!(s.starts, 1);
        s.item["status"] = json!("completed");
        s.item["revision"] = json!(5);
        s.item["fence"] = json!(1);
        s.item["result"] = json!({"summary":"reviewed"});
    }
    for (who, gap) in [(None, false), (Some("worker"), false), (Some("lead"), true)] {
        {
            let mut s = state.lock().unwrap();
            s.review = who;
            s.gap = gap;
        }
        expect(&app, M::PUT, &path, &h, op.clone(), 503).await;
        assert_eq!(
            expect(&app, M::GET, &root, &h, Value::Null, 200).await["revision"],
            3
        );
    }
    state.lock().unwrap().gap = false;
    let done = expect(&app, M::PUT, &path, &h, op.clone(), 200).await;
    assert_eq!(done["approval"], "ask_1");
    assert_eq!(
        done["movements"],
        json!(["backlog", "queued", "working", "in_review", "completed"])
    );
    assert_eq!(done["runs"], json!(["run_1"]));
    assert_eq!(done["receipt"]["revision"], 4);
    assert_eq!(done, expect(&app, M::PUT, &path, &h, op, 200).await);
    let q = expect(&app, M::GET, &path, &delegated(), Value::Null, 200).await;
    assert_eq!(q["pending"], json!([]));
    assert_eq!(q["tickets"], json!([done]));
    let readback = discovered_path(&app, "get", "getCompanyDispatchDelivery")
        .await
        .replace("{organization}", A)
        .replace("{key}", done["key"].as_str().unwrap());
    expect(&app, M::GET, &readback, &delegated(), Value::Null, 403).await;
    expect(&app, M::GET, &readback, &HeaderMap::new(), Value::Null, 401).await;
    // Guild still accepts the original grant while the Orbit membership is gone.
    let (reading, reached) = tokio::sync::oneshot::channel();
    let (resume, release) = tokio::sync::oneshot::channel();
    state.lock().unwrap().on_read = Some((reading, release));
    let revoked = async {
        reached.await.unwrap();
        permissions.lock().unwrap().revoked = true;
        resume.send(()).unwrap();
    };
    let read = expect(&app, M::GET, &readback, &h, Value::Null, 404);
    let (hidden, ()) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(read, revoked)
    })
    .await
    .unwrap();
    assert_eq!(hidden, json!({"error":"not_found"}));
    permissions.lock().unwrap().revoked = false;
    let result = expect(&app, M::GET, &readback, &h, Value::Null, 200).await;
    assert_eq!(result["ticket"], ITEM);
    assert_eq!(result["resultDigest"], done["resultDigest"]);
    assert_eq!(result["submissions"][0]["summary"], "reviewed");
    assert_eq!(result["submissions"][0]["holder"], "worker");
    assert_eq!(result["submissions"][0]["inputTokens"], 87);
    assert_eq!(result["submissions"][0]["outputTokens"], 37);
    assert_eq!(result["submissions"][0]["reviewer"], "lead");
    assert_eq!(result["submissions"][0]["verdict"], "approve");
    assert!(result["submissions"][0]["spendMicros"].is_null());
    permissions.lock().unwrap().peer_admin = true;
    operations::reviewed_batch(&app, &h, &done).await;
    permissions.lock().unwrap().peer_admin = false;
    let endpoint = format!("{path}/{}/test-channel", done["key"].as_str().unwrap());
    let mut trial = json!({"issuer":ISSUER,"subject":FOUNDER,"action":"prepare","target":{"period":202701,
        "ticket":ITEM,"serviceId":REQUEST,"approval":"ask_1","resultDigest":result["resultDigest"]}});
    let empty = expect(&app, M::GET, &endpoint, &delegated(), Value::Null, 200).await;
    assert_eq!(empty["count"], 0);
    assert!(empty["target"].is_null());
    expect(&app, M::PUT, &endpoint, &delegated(), trial.clone(), 403).await;
    expect(&app, M::PUT, &endpoint, &h, trial.clone(), 409).await;
    let budget = format!("{DIRECTORY}/{A}/budget");
    for (key, cmd) in [
        (
            "month",
            json!({"kind":"open","currency":"CNY","limits":{"company":100,"project":100,"department":100,"employee":100,"root":100}}),
        ),
        (
            "hold",
            json!({"kind":"reserve","scope":{"employee":"worker","department":done["departmentId"],"project":"brief","root":ITEM},"amount":10}),
        ),
    ] {
        expect(
            &app,
            M::POST,
            &budget,
            &h,
            json!({"issuer":ISSUER,"subject":FOUNDER,
             "entry":{"key":key,"period":202701,"command":cmd}}),
            200,
        )
        .await;
    }
    let mut substituted = trial.clone();
    substituted["target"]["resultDigest"] = json!("substitute");
    expect(&app, M::PUT, &endpoint, &h, substituted, 409).await;
    let mut foreign = trial.clone();
    foreign["target"]["serviceId"] = json!(OTHER);
    expect(&app, M::PUT, &endpoint, &h, foreign, 403).await;
    permissions.lock().unwrap().on_inventory = Some(InventoryChange::Revoke);
    expect(&app, M::PUT, &endpoint, &h, trial.clone(), 403).await;
    permissions.lock().unwrap().revoked = false;
    assert_eq!(
        expect(&app, M::GET, &endpoint, &delegated(), Value::Null, 200).await,
        empty
    );
    let prepared = expect(&app, M::PUT, &endpoint, &h, trial.clone(), 200).await;
    assert_eq!(prepared["count"], 0);
    assert_eq!(prepared["target"], trial["target"]);
    assert_eq!(prepared["simulation"], true);
    trial["action"] = json!("deliver");
    permissions.lock().unwrap().on_inventory = Some(InventoryChange::Restrict);
    expect(&app, M::PUT, &endpoint, &h, trial.clone(), 403).await;
    assert_eq!(
        expect(&app, M::GET, &endpoint, &delegated(), Value::Null, 200).await,
        prepared
    );
    permissions.lock().unwrap().service_scope = None;
    permissions.lock().unwrap().suspended_service = true;
    assert_eq!(
        expect(&app, M::PUT, &endpoint, &h, trial.clone(), 403).await["error"],
        "test_channel_denied"
    );
    assert_eq!(
        expect(&app, M::GET, &endpoint, &delegated(), Value::Null, 200).await,
        prepared
    );
    let mut redirected = trial.clone();
    redirected["target"]["serviceId"] = json!(employee_keys::SECOND);
    expect(&app, M::PUT, &endpoint, &h, redirected, 409).await;
    permissions.lock().unwrap().suspended_service = false;
    let mut second = replica(&server, &db).await;
    Arc::get_mut(&mut second).unwrap().guild_origin = Some(external.url.clone());
    let other = login(&second, FOUNDER).await;
    let (one, two) = tokio::join!(
        expect(&app, M::PUT, &endpoint, &h, trial.clone(), 200),
        expect(&second, M::PUT, &endpoint, &other, trial.clone(), 200)
    );
    assert_eq!(one, two);
    assert_eq!(one["count"], 1);
    assert!(one["postedAt"].is_i64());
    assert_eq!(
        one,
        expect(&app, M::GET, &endpoint, &delegated(), Value::Null, 200).await
    );
    assert_eq!(one, expect(&app, M::PUT, &endpoint, &h, trial, 200).await);
    assert!(one.get("summary").is_none());
    let posts = app.store.dispatches().await.unwrap();
    assert_eq!(
        posts
            .count_documents(doc! {"trial.post":{"$exists":true}})
            .await
            .unwrap(),
        1
    );
    let post = posts
        .find_one(doc! {"trial.post.summary":"reviewed","trial.post.run":"run_1"})
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        post.get_document("trial")
            .unwrap()
            .get_document("post")
            .unwrap()
            .get_i64("budgetRevision")
            .unwrap(),
        2
    );
    assert_eq!(
        expect(
            &app,
            M::GET,
            &format!("{budget}?period=202701"),
            &h,
            Value::Null,
            200
        )
        .await["revision"],
        2
    );
    state.lock().unwrap().item["result"]["summary"] = json!("substituted");
    expect(&app, M::GET, &readback, &h, Value::Null, 409).await;
    assert_eq!(state.lock().unwrap().starts, 1);
    assert_eq!(expect(&app, M::GET, &path, &h, Value::Null, 200).await, q);
    app.store.db.drop().await.unwrap();
}

struct Case {
    auth: Arc<Mutex<Authority>>,
    app: App,
    peer: App,
    h: HeaderMap,
    path: String,
    op: Value,
    state: Arc<Mutex<Evidence>>,
    _identity: MockServer,
    _guild: MockServer,
}

impl Case {
    async fn prepared(
        parent: Option<&'static str>,
        blockers: Vec<&'static str>,
        uri: String,
    ) -> Self {
        let auth = Arc::new(Mutex::new(Authority::default()));
        let identity = authority(auth.clone()).await;
        let state = Arc::new(Mutex::new(Evidence {
            parent,
            blockers: blockers.clone(),
            ..Default::default()
        }));
        let guild = departments::board_with_work(board(state.clone())).await;
        let db = format!("dispatch_{}", ObjectId::new());
        let mut app = replica_at(&identity, &db, uri.clone()).await;
        let mut peer = replica_at(&identity, &db, uri).await;
        for node in [&mut app, &mut peer] {
            Arc::get_mut(node).unwrap().guild_origin = Some(guild.url.clone());
        }
        let h = login(&app, FOUNDER).await;
        publish(&app, &h, parent, &blockers).await;
        let path = discovered_path(&app, "put", "syncCompanyDispatch")
            .await
            .replace("{organization}", A);
        let pending = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
        let op = json!({"issuer":ISSUER,"subject":FOUNDER,"key":pending["pending"][0]["key"],
                            "chartVersion":2,"workspaceId":WS,"action":"create"});
        Self {
            auth,
            app,
            peer,
            h,
            path,
            op,
            state,
            _identity: identity,
            _guild: guild,
        }
    }

    async fn queued(parent: Option<&'static str>, blockers: Vec<&'static str>) -> Self {
        Self::queued_at(parent, blockers, std::env::var("TEST_MONGODB_URI").unwrap()).await
    }

    async fn queued_at(
        parent: Option<&'static str>,
        blockers: Vec<&'static str>,
        uri: String,
    ) -> Self {
        let mut c = Self::prepared(parent, blockers.clone(), uri).await;
        for action in ["create", "start"] {
            c.op["action"] = json!(action);
            c.sync(&c.app, 503).await;
            let ticket = c.sync(&c.peer, 200).await;
            assert_eq!(ticket["ticket"], ITEM);
            assert_eq!(ticket["blockedBy"], json!(blockers));
        }
        c.op["action"] = json!("reconcile");
        c
    }

    async fn sync(&self, app: &App, status: u16) -> Value {
        expect(app, M::PUT, &self.path, &self.h, self.op.clone(), status).await
    }

    async fn flow(&self, revision: u64) -> Value {
        let root = format!("{DIRECTORY}/{A}/blueprint");
        let book = expect(&self.peer, M::GET, &root, &self.h, Value::Null, 200).await;
        assert_eq!(book["revision"], revision);
        book["workflows"]["runs"][0].clone()
    }

    async fn finish(self) {
        {
            let s = self.state.lock().unwrap();
            assert_eq!((s.post.len(), s.starts), (2, 1));
            assert_eq!(s.post[0], s.post[1]);
            println!(
                "dispatch mapping key={} fixed ticket={ITEM} starts={}",
                self.op["key"], s.starts
            );
        }
        self.app.store.db.drop().await.unwrap();
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LastChange {
    Trial,
    Hired,
    Unverified,
    Expired,
    Suspended,
    Departed,
    OtherPosition,
    Chart,
    Mapping,
    Unavailable,
    Revoked,
}

impl Case {
    fn sent(&self) -> (usize, usize) {
        let s = self.state.lock().unwrap();
        (s.post.len(), s.starts)
    }

    async fn read_as_admin(&self, path: &str) -> Value {
        expect(&self.app, M::GET, path, &self.h, Value::Null, 200).await
    }

    async fn route(&self, path: &str, position: &str, eligible: bool) {
        let url = format!("{path}/route?position={position}&scope={position}");
        let route = self.read_as_admin(&url).await;
        println!("scoped route {route}");
        assert_eq!(
            route["agents"],
            if eligible {
                json!([departments::PEER])
            } else {
                json!([])
            }
        );
        assert_eq!(route["state"], if eligible { "ready" } else { "waiting" });
    }

    async fn reorganize(&self) {
        let chart = format!("{DIRECTORY}/{A}/chart");
        expect(
            &self.peer,
            M::PUT,
            &chart,
            &self.h,
            chart::draft(2, departments::structure(true)),
            200,
        )
        .await;
        expect(
            &self.peer,
            M::PUT,
            &chart,
            &self.h,
            chart::publish(3, 0),
            200,
        )
        .await;
    }

    // One worker, two independently mapped departments. The workflow still
    // addresses p0, while the employee's scoped appointment belongs to p5.
    async fn second_department(&mut self, path: &str) {
        self.reorganize().await;
        let base = path.strip_suffix("/staffing").unwrap();
        let mut second = departments::mapping(REQUEST, 0, 4);
        second["mapping"]["parties"] =
            json!([{"node":"p3","id":departments::THIRD},{"node":"p4","id":departments::PEER}]);
        for (node, cmd) in [("p0", departments::mapping(OTHER, 1, 4)), ("p5", second)] {
            let view = expect(
                &self.peer,
                M::PUT,
                &format!("{base}/departments/{node}"),
                &self.h,
                cmd,
                200,
            )
            .await;
            assert_eq!(view["ready"], true);
        }
        self.op["chartVersion"] = json!(4);
    }

    async fn onboard_side(&self, path: &str) {
        let mut job = staffing::approve("side", 1);
        job["position"]["node"] = json!("p5");
        job["position"]["version"] = json!(4);
        for (n, change) in [
            job,
            staffing::trial("side", departments::PEER),
            staffing::hire(2, 50),
            staffing::onboard(3),
        ]
        .into_iter()
        .enumerate()
        {
            staffing::write(&self.peer, &self.h, path, n as i64, change, 200).await;
        }
        let b = self.read_as_admin(path).await;
        assert_eq!(b["appointments"][0]["trial"], b["trials"][0]["id"]);
        assert_eq!(b["appointments"][0]["agentId"], departments::PEER);
        assert_eq!(b["trials"][0]["agentId"], departments::PEER);
        assert_eq!(b["trials"][0]["evidence"], "assessment-2027");
        assert_eq!(b["trials"][0]["score"], 2);
        self.route(path, "side", true).await;
    }
}

async fn last_change(c: &Case, path: &str, change: LastChange) {
    use staffing::{approve, hire, onboard, trial, write};
    use LastChange::*;
    match change {
        Chart => {
            c.reorganize().await;
            let view = c
                .read_as_admin(&format!("{DIRECTORY}/{A}/workspaces/{WS}/departments/p0"))
                .await;
            assert_eq!(view["version"], 4);
            assert_eq!(view["mappedVersion"], 2);
            assert_eq!(view["ready"], false);
        }
        Mapping => {
            let department = format!("{DIRECTORY}/{A}/workspaces/{WS}/departments/p0");
            let mut mapping = departments::mapping(OTHER, 1, 2);
            mapping["mapping"]["parties"][1]["id"] = json!(departments::THIRD);
            let saved = expect(&c.peer, M::PUT, &department, &c.h, mapping, 200).await;
            let view = c.read_as_admin(&department).await;
            assert_eq!(view, saved);
            println!("remapped before release {view}");
            assert_eq!(view["revision"], 2);
            assert_eq!(view["version"], 2);
            assert_eq!(view["members"][0]["id"], departments::THIRD);
        }
        Suspended | Departed => {
            let mut order = json!({"kind":"suspend","agentId":departments::PEER});
            if change == Departed {
                order = json!({"kind":"exit","agentId":departments::PEER,"items":[]})
            }
            write(
                &c.peer,
                &c.h,
                path,
                4,
                json!({"kind":"duty","order":order}),
                200,
            )
            .await;
            c.route(path, "side", false).await;
        }
        OtherPosition => c.onboard_side(path).await,
        Revoked => c.auth.lock().unwrap().revoked = true,
        Unavailable => c.auth.lock().unwrap().unavailable = true,
        Trial | Hired | Unverified | Expired => {
            let mut desk = approve("desk", 1);
            if change == Unverified {
                desk["position"]["skills"][0]["version"] = json!("unverified");
            }
            write(&c.peer, &c.h, path, 0, desk, 200).await;
            let mut exam = trial("desk", departments::PEER);
            let expiry = now() + 3;
            if change == Expired {
                exam["validUntil"] = json!(expiry);
            }
            assert_eq!(write(&c.peer, &c.h, path, 1, exam, 200).await["score"], 2);
            if change != Trial {
                write(&c.peer, &c.h, path, 2, hire(2, 50), 200).await;
            }
            if change == Unverified {
                assert_eq!(
                    write(&c.peer, &c.h, path, 3, onboard(3), 409).await["error"],
                    "staffing_not_ready"
                );
            }
            if change == Expired {
                write(&c.peer, &c.h, path, 3, onboard(3), 200).await;
                c.route(path, "desk", true).await;
                let deadline = std::time::UNIX_EPOCH + std::time::Duration::from_secs(expiry);
                tokio::time::sleep(
                    deadline
                        .duration_since(std::time::SystemTime::now())
                        .unwrap_or_default(),
                )
                .await;
                assert!(now() >= expiry);
            }
            c.route(path, "desk", false).await;
        }
    }
}

async fn dispatch_after_change(start: bool, change: LastChange) -> (u16, usize, usize) {
    use LastChange::*;
    let mut c = Case::prepared(None, vec![], std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let path = format!("{DIRECTORY}/{A}/workspaces/{WS}/staffing");
    if matches!(change, Suspended | Departed | OtherPosition) {
        c.second_department(&path).await;
        if change != OtherPosition {
            c.onboard_side(&path).await;
        }
    }
    if start {
        c.sync(&c.app, 503).await;
        assert_eq!(c.sync(&c.peer, 200).await["status"], "backlog");
        c.op["action"] = json!("start");
    }
    if change == OtherPosition {
        c.state.lock().unwrap().acknowledge = true;
    }
    let initial = c.sent();
    let before = c.read_as_admin(&path).await;
    let gate = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    {
        let mut auth = c.auth.lock().unwrap();
        auth.skip_roles = if start { 3 } else { 5 };
        auth.pause_role = Some(gate.clone());
    }
    println!("begin {change:?} {}", c.op["action"]);
    let late = call(&c.app, M::PUT, &c.path, c.h.clone(), c.op.clone());
    tokio::pin!(late);
    tokio::select! {
        _ = gate.0.notified() => (),
        result = &mut late => panic!("Missing dispatch membership check: {result:?}"),
    }
    println!(
        "blocked {change:?} {} input={} before={} sent={initial:?}",
        c.path, c.op, before
    );
    last_change(&c, &path, change).await;
    if !matches!(change, Revoked | Unavailable) {
        let after = c.read_as_admin(&path).await;
        println!("committed before release {after}");
        assert_eq!(
            after,
            expect(
                &c.peer,
                M::GET,
                &path,
                &proxy(FOUNDER, "account:read"),
                Value::Null,
                200
            )
            .await
        );
    }
    assert_eq!(c.sent(), initial);
    println!("release {change:?} {}", c.op["action"]);
    let at = std::time::Instant::now();
    gate.1.notify_one();
    let (status, _, body) = late.await;
    let elapsed = at.elapsed();
    let (posts, starts) = c.sent();
    let observed = (status.as_u16(), posts - initial.0, starts - initial.1);
    println!(
        "after release {change:?} {} {observed:?} elapsed={elapsed:?} {body}",
        c.op["action"]
    );
    if change == OtherPosition {
        assert_eq!(body["status"], if start { "queued" } else { "backlog" });
        assert_eq!(body["departmentId"], departments::DEPT);
    } else {
        let (expected, err) = match change {
            Revoked => (404, "not_found"),
            Unavailable => (503, "organization_unavailable"),
            Chart => (409, "department_conflict"),
            Mapping => (409, "dispatch_changed"),
            _ => (409, "staffing_not_ready"),
        };
        // The fresh request must agree with a late one. A pre-existing backlog
        // remains readable without issuing another start.
        let next = c.sync(&c.peer, expected).await;
        assert_eq!(next["error"], err);
        if change == Mapping {
            // The late request sees the new local mapping. A fresh request
            // mismatches the department revision frozen in the original intent.
            assert_eq!(body["error"], "department_conflict");
        } else {
            assert_eq!(body, next);
        }
        if start && starts == 0 && !matches!(change, Revoked | Unavailable) {
            let mut reconcile = c.op.clone();
            reconcile["action"] = json!("reconcile");
            let old = expect(&c.peer, M::PUT, &c.path, &c.h, reconcile, 200).await;
            assert_eq!(old["ticket"], ITEM);
            assert_eq!(old["status"], "backlog");
        }
        assert_eq!(c.sent(), (posts, starts));
    }
    c.app.store.db.drop().await.unwrap();
    observed
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn department_dispatch_cannot_offer_work_to_a_new_trial_roster() {
    use LastChange::*;
    let mut failures = vec![];
    for change in [
        Trial,
        Hired,
        Unverified,
        Expired,
        Suspended,
        Departed,
        Chart,
        Mapping,
        Revoked,
        Unavailable,
        OtherPosition,
    ] {
        for start in [false, true] {
            let observed = dispatch_after_change(start, change).await;
            let expected = match change {
                OtherPosition if start => (200, 0, 1),
                OtherPosition => (200, 1, 0),
                Revoked => (404, 0, 0),
                Unavailable => (503, 0, 0),
                _ => (409, 0, 0),
            };
            if expected != observed {
                failures.push((change, start, observed));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn department_dispatch_after_a_lost_start_is_read_only_for_a_new_trial() {
    use staffing::{approve, trial, write};
    let mut c = Case::prepared(None, vec![], std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let path = format!("{DIRECTORY}/{A}/workspaces/{WS}/staffing");
    c.second_department(&path).await;
    c.onboard_side(&path).await;
    c.sync(&c.app, 503).await;
    assert_eq!(c.sync(&c.peer, 200).await["ticket"], ITEM);
    c.op["action"] = json!("start");
    c.sync(&c.app, 503).await;
    assert_eq!(c.sent(), (2, 1));
    let mut job = approve("desk", 1);
    job["position"]["version"] = json!(4);
    job["position"]["services"] =
        json!([{"serviceId":REQUEST,"endpointId":employee_keys::ENDPOINT}]);
    write(&c.peer, &c.h, &path, 4, job, 200).await;
    write(
        &c.peer,
        &c.h,
        &path,
        5,
        trial("desk", departments::PEER),
        200,
    )
    .await;
    c.route(&path, "side", true).await;
    c.route(&path, "desk", false).await;
    let base = path.strip_suffix("/staffing").unwrap();
    let key = format!("{base}/agents/{}/key", departments::PEER);
    let check = json!({"issuer":ISSUER,"subject":FOUNDER,"revision":0,
        "serviceId":REQUEST,"endpointId":employee_keys::ENDPOINT,"costMinor":1});
    for headers in [c.h.clone(), proxy(FOUNDER, "account:read")] {
        let denied = expect(
            &c.app,
            M::POST,
            &format!("{key}/check"),
            &headers,
            check.clone(),
            403,
        )
        .await;
        assert_eq!(denied["error"], "staffing_access_revoked");
    }
    let denied = expect(
        &c.peer,
        M::PUT,
        &key,
        &c.h,
        employee_keys::assignment(),
        403,
    )
    .await;
    assert_eq!(denied["error"], "staffing_access_revoked");
    assert_eq!(c.read_as_admin(&key).await["revision"], 0);
    c.op["action"] = json!("reconcile");
    let recovered = c.sync(&c.peer, 200).await;
    assert_eq!(recovered["status"], "queued");
    assert_eq!(recovered["ticket"], ITEM);
    let delegated = proxy(FOUNDER, "account:read");
    let view = expect(&c.app, M::GET, &c.path, &delegated, Value::Null, 200).await;
    assert_eq!(view["tickets"], json!([recovered]));
    expect(
        &c.peer,
        M::PUT,
        &c.path,
        &proxy(FOUNDER, "account:read"),
        c.op.clone(),
        403,
    )
    .await;
    println!(
        "trial restricted {denied}, recovered {recovered} sent={:?}",
        c.sent()
    );
    c.finish().await;
}

#[test]
fn only_a_live_nonempty_month_can_take_a_trial_guard() {
    for n in [i64::MIN, -1, 0, i64::MAX] {
        assert_eq!(rules::trial_guard_revision(true, n), None);
    }
    for n in [1, 2, i64::MAX - 1] {
        assert_eq!(rules::trial_guard_revision(false, n), None);
        assert_eq!(rules::trial_guard_revision(true, n), Some(n + 1));
    }
}

async fn compete(c: &Case, path: &str, cmd: &Value) -> Value {
    let gate = &rules::AFTER_TRIAL_BOOK;
    // Both requests have the same prepared target and the same original
    // month. Even the writer losing the conflict must return that receipt.
    let wait = || Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let (left, right) = (wait(), wait());
    let first = gate.scope(
        left.clone(),
        call(&c.app, M::PUT, path, c.h.clone(), cmd.clone()),
    );
    let second = gate.scope(
        right.clone(),
        call(&c.peer, M::PUT, path, c.h.clone(), cmd.clone()),
    );
    let release = async {
        tokio::join!(left.0.notified(), right.0.notified());
        left.1.notify_one();
        right.1.notify_one();
    };
    let (a, b, ()) = tokio::time::timeout(Duration::from_secs(15), async {
        tokio::join!(first, second, release)
    })
    .await
    .unwrap();
    println!("same-slot race {} {} / {} {}", a.0, a.2, b.0, b.2);
    assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK));
    assert_eq!(a.2, b.2);
    a.2
}

async fn late_trial(pause: bool, snapshot: bool) {
    let uri = if snapshot {
        std::env::var("TEST_MONGODB_STREAM_URI").or_else(|_| std::env::var("TEST_MONGODB_URI"))
    } else {
        std::env::var("TEST_MONGODB_URI")
    }
    .unwrap();
    let c = Case::queued_at(None, vec![], uri).await;
    let mut j = Journal::queued();
    j.submit("worker", "reviewed", "approve", "");
    j.install(&c);
    let done = c.sync(&c.app, 200).await;
    let template = discovered_path(&c.app, "put", "updateCompanyTestChannel").await;
    assert_eq!(
        template,
        discovered_path(&c.peer, "get", "getCompanyTestChannel").await
    );
    let path = template
        .replace("{organization}", A)
        .replace("{key}", done["key"].as_str().unwrap());
    let budget = format!("{DIRECTORY}/{A}/budget");
    let monthly = format!("{budget}?period=202701");
    let post_entry = async |key: &str, command: Value| {
        let request = json!({"issuer":ISSUER,"subject":FOUNDER,"entry":{"period":202701,"key":key,"command":command}});
        expect(&c.peer, M::POST, &budget, &c.h, request, 200).await
    };
    let close = |reservation: &str| json!({"kind":"settle","reservation":reservation,"amount":0});
    let month = || expect(&c.peer, M::GET, &monthly, &c.h, Value::Null, 200);
    let readback = async || {
        expect(
            &c.peer,
            M::GET,
            &path,
            &proxy(FOUNDER, "account:read"),
            Value::Null,
            200,
        )
        .await
    };
    let open = json!({"kind":"open","currency":"CNY","limits":{"company":100,"project":100,"department":100,"employee":100,"root":100}});
    let hold = json!({"kind":"reserve","scope":{"employee":"worker","department":done["departmentId"],"project":"brief","root":ITEM},"amount":10});
    post_entry("month", open).await;
    post_entry("hold", hold.clone()).await;
    let mut cmd = json!({"issuer":ISSUER,"subject":FOUNDER,"action":"prepare","target":{"period":202701,
        "ticket":ITEM,"serviceId":REQUEST,"approval":done["approval"],"resultDigest":done["resultDigest"]}});
    let prepared = expect(&c.app, M::PUT, &path, &c.h, cmd.clone(), 200).await;
    assert_eq!(prepared["count"], 0);
    assert_eq!(prepared["target"], cmd["target"]);
    cmd["action"] = json!("deliver");
    expect(
        &c.peer,
        M::PUT,
        &path,
        &proxy(FOUNDER, "account:read"),
        cmd.clone(),
        403,
    )
    .await;
    expect(&c.peer, M::GET, &path, &HeaderMap::new(), Value::Null, 401).await;
    let gates = c.peer.store.durable_collection("orbitLifecycle");
    let id = doc! {"issuer":ISSUER,"organization":A,"year":0_i64};

    let paused = doc! {"_id":&id,"revision":1_i64,"records":{"mode":"paused","resumed":0_i64}};
    let gate = if snapshot {
        &rules::AFTER_TRIAL_BOOK
    } else {
        &rules::BEFORE_TRIAL_WRITE
    };
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let (before, (code, _, body)) = {
        let late = gate.scope(
            race.clone(),
            call(&c.app, M::PUT, &path, c.h.clone(), cmd.clone()),
        );
        tokio::pin!(late);
        tokio::select! {
            _ = race.0.notified()=>{},
            result = &mut late=>panic!("deliver ended before write {result:?}"),
        }
        if pause {
            gates.insert_one(paused.clone()).await.unwrap();
        } else {
            let receipt = post_entry("close", close("hold")).await;
            assert_eq!(receipt["revision"], 3);
        }
        let before = month().await;
        race.1.notify_one();
        (before, late.await)
    };
    let book = month().await;
    let read = readback().await;
    let posts = c
        .app
        .store
        .dispatches()
        .await
        .unwrap()
        .count_documents(doc! {"trial.post":{"$exists":true}})
        .await
        .unwrap();
    println!("snapshot={snapshot} paused={pause} budget={} prepared={prepared} late={code} {body} proxy={read} stored_posts={posts}",book["revision"]);
    assert_eq!(code, StatusCode::CONFLICT);
    let reason = match (snapshot, pause) {
        (false, false) => "test_channel_budget",
        (false, true) => "company_paused",
        (true, false) => "dispatch_changed",
        (true, true) => "lifecycle_changed",
    };
    assert_eq!(body["error"], reason);
    assert_eq!(read, prepared);
    assert_eq!(posts, 0);
    assert_eq!(book["revision"], if pause { 2 } else { 3 });
    assert_eq!(book, before);
    assert_eq!(
        gates.find_one(doc! {"_id":&id}).await.unwrap(),
        pause.then_some(paused)
    );
    // The original preparation is still pinned. Restore funding or resume,
    // then explicitly deliver once. Neither state change posts by itself.
    if pause {
        gates
            .update_one(
                doc! {"_id":&id},
                doc! {"$set":{"records.mode":"active","revision":2_i64}},
            )
            .await
            .unwrap();
    } else {
        post_entry("new-hold", hold).await;
    }
    assert_eq!(
        expect(&c.app, M::GET, &path, &c.h, Value::Null, 200).await,
        prepared
    );
    let mut funded = month().await;
    let operating = gates.find_one(doc! {"_id":&id}).await.unwrap();
    let posted = if snapshot {
        compete(&c, &path, &cmd).await
    } else {
        // Usage changes the accounting revision, but never closes the hold.
        // A post must record the version actually checked at the write.
        let deliver = gate.scope(
            race.clone(),
            expect(&c.app, M::PUT, &path, &c.h, cmd.clone(), 200),
        );
        tokio::pin!(deliver);
        tokio::select! {
            _ = race.0.notified()=>{},
            result = &mut deliver=>panic!("deliver ended before usage {result:?}"),
        }
        let active = if pause { "hold" } else { "new-hold" };
        let usage = post_entry(
            "meter",
            json!({"kind":"usage","reservation":active,"unit":"token","quantity":1}),
        )
        .await;
        assert_eq!(usage["revision"], funded["revision"].as_i64().unwrap() + 1);
        funded = month().await;
        race.1.notify_one();
        deliver.await
    };
    assert_eq!(posted["count"], 1);
    assert_eq!(funded, month().await);
    assert_eq!(operating, gates.find_one(doc! {"_id":&id}).await.unwrap());
    let slot = c
        .peer
        .store
        .dispatches()
        .await
        .unwrap()
        .find_one(doc! {"trial.post.summary":"reviewed","trial.post.run":run_id(1)})
        .await
        .unwrap()
        .unwrap();
    let post = slot
        .get_document("trial")
        .unwrap()
        .get_document("post")
        .unwrap();
    assert_eq!(post.get_i64("budgetRevision").unwrap(), funded["revision"]);
    // Even if the acknowledgement is lost, subsequent suspension or settlement
    // must not hide the completed post or make the slot writable again.
    if pause {
        gates
            .update_one(
                doc! {"_id":&id},
                doc! {"$set":{"records.mode":"paused","revision":3_i64}},
            )
            .await
            .unwrap();
    } else {
        post_entry("new-close", close("new-hold")).await;
    }
    assert_eq!(
        posted,
        expect(&c.peer, M::PUT, &path, &c.h, cmd.clone(), 200).await
    );
    assert_eq!(posted, readback().await);
    cmd["target"]["period"] = json!(202702);
    expect(&c.app, M::PUT, &path, &c.h, cmd, 409).await;
    println!(
        "same-key replay after closure={posted} original budgetRevision={}",
        funded["revision"]
    );
    c.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn late_trial_after_settlement() {
    late_trial(false, false).await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn late_trial_after_first_pause() {
    late_trial(true, false).await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn late_trial_settled_after_transaction_read() {
    late_trial(false, true).await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn late_trial_paused_after_transaction_read() {
    late_trial(true, true).await;
}

fn run_id(n: u64) -> String {
    format!("run_{n:026}")
}

impl Journal {
    fn queued() -> Self {
        Self {
            history: vec![
                json!({"sequence":"0000000000000000001","change":{"type":"created"}}),
                json!({"sequence":"0000000000000000003","change":{"type":"moved","from":"backlog","cause":"start","to":"queued"}}),
            ],
            ..Default::default()
        }
    }

    fn step(&mut self, cause: &str, to: &str, run: Option<u64>) {
        let from = &self.history.last().unwrap()["change"]["to"];
        self.history
            .push(json!({"sequence":format!("{:019}",self.history.len()*2+1),
            "run_id":run.map(run_id),"change":{"type":"moved","from":from,"cause":cause,"to":to}}));
    }

    fn claim(&mut self, worker: &str, state: &str) -> u64 {
        let n = self.runs.len() as u64 + 1;
        self.step("claim", "working", Some(n));
        self.runs.push(
            json!({"id":run_id(n),"work_item_id":ITEM,"fence":n,"state":state,
            "holder":{"type":"agent","id":worker},"usage":{},"accepts_guidance":false,
            "started_at":"2026-12-01T12:00:00Z"}),
        );
        n
    }

    fn submit(&mut self, worker: &str, summary: &str, verdict: &str, feedback: &str) {
        let n = self.claim(worker, "submitted");
        self.runs.last_mut().unwrap()["result"] = json!({"summary":summary});
        self.step("submit_for_review", "in_review", Some(n));
        let round = self.asks.len() + 1;
        self.asks.push(json!({"id":format!("ask_{round:026}"),"work_item_id":ITEM,"state":"answered",
            "body":{"kind":"review","round":round,"run_id":run_id(n)},
            "answer":{"kind":"review","verdict":verdict,"feedback":feedback},
            "answered_by":{"type":"member","id":"independent"},"answered_at":"2026-12-01T12:00:10Z"}));
        self.step(
            verdict,
            if verdict == "approve" {
                "completed"
            } else {
                "queued"
            },
            None,
        );
    }

    fn install(&self, c: &Case) {
        let mut s = c.state.lock().unwrap();
        s.item["revision"] = json!(self.history.len());
        s.item["status"] = self.history.last().unwrap()["change"]["to"].clone();
        s.item["fence"] = self.runs.last().map_or(Value::Null, |r| r["fence"].clone());
        s.item["result"] = self
            .runs
            .iter()
            .rev()
            .find(|r| r["state"] == "submitted")
            .map_or(Value::Null, |r| r["result"].clone());
        s.item["revisions_requested"] = json!(self
            .asks
            .iter()
            .filter(|a| a["answer"]["verdict"] == "request_changes")
            .count());
        s.item["waiting_for"] = Value::Null;
        s.item["run_id"] = if s.item["status"] == "working" {
            self.runs.last().unwrap()["id"].clone()
        } else {
            Value::Null
        };
        s.journal = Some(self.clone());
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn rework_needs_the_first_review_before_advancing_the_flow() {
    let c = Case::queued(Some(PARENT), vec![BLOCKER]).await;
    let mut j = Journal::queued();
    j.submit(
        "author",
        "first draft",
        "request_changes",
        "supply evidence",
    );
    j.submit("successor", "second draft", "approve", "");
    j.install(&c);
    c.state
        .lock()
        .unwrap()
        .journal
        .as_mut()
        .unwrap()
        .asks
        .remove(0);
    c.sync(&c.app, 503).await;
    assert_eq!(c.flow(3).await["reports"], json!([]));
    for defect in [
        "self_review",
        "missing_feedback",
        "duplicate",
        "round",
        "review_count",
        "gap",
        "not_submitted",
        "skipped_review",
        "orphan_review",
        "claim_swapped",
    ] {
        let mut copy = j.clone();
        match defect {
            "self_review" => copy.asks[0]["answered_by"] = copy.runs[1]["holder"].clone(),
            "missing_feedback" => copy.asks[0]["answer"]["feedback"] = json!(" "),
            "duplicate" => copy.asks.push(copy.asks[0].clone()),
            "round" => copy.asks[1]["body"]["round"] = json!(1),
            "gap" => copy.runs[0]["fence"] = json!(2),
            "not_submitted" => copy.runs[1]["state"] = json!("expired"),
            "review_count" => (),
            "orphan_review" => {
                let mut extra = copy.asks[0].clone();
                extra["body"]["run_id"] = json!(run_id(3));
                copy.asks.push(extra);
            }
            "claim_swapped" => copy.history[2]["run_id"] = json!(run_id(2)),
            "skipped_review" => {
                copy.history.truncate(copy.history.len() - 2);
                copy.step("submit", "completed", Some(2));
            }
            _ => unreachable!(),
        }
        copy.install(&c);
        if defect == "review_count" {
            c.state.lock().unwrap().item["revisions_requested"] = json!(0);
        }
        let error = c.sync(&c.peer, 503).await;
        assert_eq!(error["error"], "dispatch_unconfirmed");
        println!("dispatch refused {defect}: {error}");
    }
    assert_eq!(c.flow(3).await["reports"], json!([]));
    c.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn an_old_approval_cannot_stand_in_for_the_latest_claim() {
    let c = Case::queued(None, vec![]).await;
    let mut j = Journal::queued();
    j.submit("author", "first draft", "approve", "");
    j.install(&c);
    c.state.lock().unwrap().item["fence"] = json!(2);
    c.sync(&c.app, 503).await;
    assert_eq!(c.flow(3).await["reports"], json!([]));
    c.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn one_edit_can_have_two_fields_at_the_same_guild_sequence() {
    let c = Case::queued(Some(PARENT), vec![]).await;
    let mut j = Journal::queued();
    j.install(&c);
    for (field, before, after) in [
        ("priority", json!("normal"), json!("high")),
        ("labels", json!([]), json!(["article"])),
    ] {
        j.history.push(json!({"sequence":"0000000000000000004",
            "change":{"type":"edited","field":field,"before":before,"after":after}}));
    }
    {
        let mut s = c.state.lock().unwrap();
        s.item["revision"] = json!(3);
        s.item["priority"] = json!("high");
        s.item["labels"] = json!(["article"]);
        s.journal = Some(j);
    }
    let queued = c.sync(&c.app, 200).await;
    assert_eq!(queued["movements"], json!(["backlog", "queued"]));
    println!("dispatch accepted two edited fields in sequence 4: {queued}");
    {
        let mut s = c.state.lock().unwrap();
        let journal = s.journal.as_mut().unwrap();
        journal.history.push(journal.history[2].clone());
    }
    c.sync(&c.peer, 503).await;
    assert_eq!(c.flow(3).await["reports"], json!([]));
    c.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn parent_is_not_a_blocker_and_a_guild_cycle_refusal_never_starts_work() {
    let c = Case::prepared(
        Some(PARENT),
        vec![PARENT],
        std::env::var("TEST_MONGODB_URI").unwrap(),
    )
    .await;
    let conflict = c.sync(&c.app, 409).await;
    assert_eq!(conflict["error"], "guild_rejected");
    let q = expect(&c.peer, M::GET, &c.path, &c.h, Value::Null, 200).await;
    assert!(q["tickets"][0]["ticket"].is_null());
    assert_eq!(q["pending"][0]["key"], c.op["key"]);
    assert_eq!(c.flow(3).await["reports"], json!([]));
    assert_eq!(c.state.lock().unwrap().starts, 0);
    println!("dispatch cycle refusal {conflict} starts=0");
    c.app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn waiting_and_unsuccessful_exits_follow_the_published_branch() {
    for (cause, status, exit) in [
        ("permanent_failure", "failed", "failure"),
        ("reject", "rejected", "revise"),
        ("cancel", "canceled", "closed"),
    ] {
        let c = Case::queued(None, vec![BLOCKER]).await;
        let mut j = Journal::queued();
        if cause == "permanent_failure" {
            j.claim("author", "failed");
        } else {
            if cause == "cancel" {
                j.claim("author", "submitted");
                j.runs[0]["result"] = json!({"summary":"not reviewed"});
                j.step("submit_for_review", "in_review", Some(1));
                j.install(&c);
                let reviewing = c.sync(&c.app, 200).await;
                assert_eq!(reviewing["status"], "in_review");
                assert!(reviewing["receipt"].is_null());
                j.step("no_reviewer", "waiting", None);
            } else {
                j.step("unclaimed", "waiting", None);
            }
            j.install(&c);
            c.state.lock().unwrap().item["waiting_for"] =
                json!({"type":"decision","ask_id":"ask_00000000000000000000000001"});
            let wait = c.sync(&c.peer, 200).await;
            assert_eq!(wait["waitingFor"], "decision");
            assert!(wait["receipt"].is_null());
            assert_eq!(c.flow(3).await["reports"], json!([]));
            println!("dispatch decision wait {wait}");
        }
        j.step(cause, status, (cause == "permanent_failure").then_some(1));
        j.install(&c);
        let done = c.sync(&c.app, 200).await;
        assert_eq!(done["status"], status);
        assert!(done["approval"].is_null() && done["resultDigest"].is_null());
        let flow = c.flow(4).await;
        assert_eq!(flow["reports"][0]["state"], status);
        assert_eq!(flow["stack"][0]["step"], exit);
        assert_eq!(flow["result"], false);
        assert_eq!(done, c.sync(&c.peer, 200).await);
        println!("dispatch exit {status} -> {exit} {done}");
        c.finish().await;
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn catch_up_across_pause_handoff_expiry_and_two_reviews_exactly_once() {
    let c = Case::queued(None, vec![]).await;
    let mut j = Journal::queued();
    j.claim("writer", "active");
    j.install(&c);
    let working = c.sync(&c.app, 200).await;
    assert_eq!(working["status"], "working");
    assert_eq!(working["runs"], json!([run_id(1)]));
    j.runs[0]["state"] = json!("paused");
    j.step("pause", "waiting", Some(1));
    j.install(&c);
    c.state.lock().unwrap().item["waiting_for"] =
        json!({"type":"asks","ask_ids":["ask_00000000000000000000000008"]});
    let paused = c.sync(&c.peer, 200).await;
    println!("dispatch working {working}\ndispatch paused {paused}");
    assert_eq!(paused["waitingFor"], "asks");
    assert!(paused["receipt"].is_null());
    j.step("resume", "queued", None);
    j.claim("writer", "handed_off");
    j.runs[1]["note"] = json!("attachments supplied");
    j.step("hand_off", "queued", Some(2));
    j.claim("absent", "expired");
    j.step("lease_expired", "queued", Some(3));
    j.submit(
        "author",
        "first draft",
        "request_changes",
        "supply evidence",
    );
    j.submit("successor", "second draft", "approve", "");
    j.install(&c);
    {
        // A missing claim and expiry form a closed loop, so status continuity alone cannot see it.
        let mut s = c.state.lock().unwrap();
        let history = &mut s.journal.as_mut().unwrap().history;
        history.retain(|e| e["run_id"] != run_id(3));
    }
    c.sync(&c.app, 503).await;
    assert_eq!(c.flow(3).await["reports"], json!([]));
    let delegated = || proxy(FOUNDER, "account:read");
    let cached = expect(&c.peer, M::GET, &c.path, &delegated(), Value::Null, 200).await;
    assert_eq!(cached["tickets"], json!([paused]));
    j.install(&c);
    {
        let mut s = c.state.lock().unwrap();
        let journal = s.journal.as_mut().unwrap();
        journal.runs.reverse();
        journal.asks.reverse();
    }
    let (done, second) = tokio::join!(c.sync(&c.app, 200), c.sync(&c.peer, 200));
    assert_eq!(done, second);
    assert_eq!(done, c.sync(&c.app, 200).await);
    assert_eq!(
        done["runs"],
        json!([run_id(1), run_id(2), run_id(3), run_id(4), run_id(5)])
    );
    assert_eq!(done["receipt"]["revision"], 4);
    let flow = c.flow(4).await;
    assert_eq!(flow["reports"].as_array().unwrap().len(), 1);
    assert_eq!(flow["reports"][0]["ticket"], ITEM);
    assert_eq!(flow["stack"][0]["step"], "customer");
    assert!(flow["result"].is_null());
    let queue = expect(&c.peer, M::GET, &c.path, &delegated(), Value::Null, 200).await;
    assert_eq!(queue["tickets"], json!([done]));
    assert_eq!(
        queue,
        expect(&c.app, M::GET, &c.path, &c.h, Value::Null, 200).await
    );
    let path = format!("{}/{}/delivery", c.path, c.op["key"].as_str().unwrap());
    let delivery = expect(&c.app, M::GET, &path, &c.h, Value::Null, 200).await;
    let versions = delivery["submissions"].as_array().unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0]["summary"], "first draft");
    assert_eq!(versions[0]["feedback"], "supply evidence");
    assert_eq!(versions[0]["fence"], 4);
    assert_eq!(versions[1]["summary"], "second draft");
    assert_eq!(versions[1]["verdict"], "approve");
    assert_eq!(versions[1]["fence"], 5);
    println!(
        "dispatch original {}\ndispatch catch-up {done}\nworkflow {flow}\ndelivery {delivery}",
        json!({"history":j.history,"runs":j.runs,"asks":j.asks})
    );
    // The same checks apply after a receipt exists. Do not replace missing history with cached output.
    j.asks.remove(0);
    j.install(&c);
    expect(&c.peer, M::GET, &path, &c.h, Value::Null, 503).await;
    assert_eq!(
        queue,
        expect(&c.peer, M::GET, &c.path, &delegated(), Value::Null, 200).await
    );
    c.finish().await;
}

#[test]
fn reporting_distinguishes_missing_cost_from_a_confirmed_zero_and_requires_ordered_reviews() {
    assert!(rules::history_entry(5, 5, true, true));
    assert!(!rules::history_entry(5, 5, false, true));
    assert!(!rules::history_entry(5, 5, true, false));
    assert!(!rules::history_entry(5, 4, true, true));
    assert!(rules::claimed_run(1, 2, 1, true, true, false, true));
    assert!(!rules::claimed_run(1, 2, 1, true, true, true, true));
    assert!(rules::claimed_run(2, 2, 2, true, true, true, true));
    assert!(!rules::claimed_run(2, 2, 1, true, true, true, true));
    assert!(!rules::claimed_run(1, 1, 1, false, true, false, false));
    assert!(rules::review_round(0, 1, 1, false));
    assert!(rules::review_round(1, 2, 1, true));
    assert!(!rules::review_round(1, 2, 2, true));
    assert!(!rules::review_round(1, 1, 1, true));
    assert!(!rules::review_round(u64::MAX, 0, u64::MAX, true));
    assert_eq!(rules::reported_micros(false, Some(0)), None);
    assert_eq!(rules::reported_micros(true, None), None);
    assert_eq!(rules::reported_micros(true, Some(0)), Some(0));
    assert_eq!(
        rules::reported_micros(true, Some(9_007_199_254_740_992)),
        None
    );
    assert!(rules::reviewed_version(
        0, 1, true, true, false, false, true
    ));
    assert!(rules::reviewed_version(1, 2, true, true, true, true, false));
    for (previous, unique, independent, last, approved, returned) in [
        (2, true, true, true, true, false),
        (1, false, true, true, true, false),
        (1, true, false, true, true, false),
        (1, true, true, false, true, false),
        (1, true, true, true, false, true),
        (1, true, true, true, true, true),
    ] {
        assert!(!rules::reviewed_version(
            previous,
            2,
            unique,
            independent,
            last,
            approved,
            returned
        ));
    }
    for mask in 0..32 {
        let b = |i| mask & (1 << i) != 0;
        assert_eq!(
            rules::delivery_match(b(0), b(1), b(2), b(3), b(4)),
            mask == 31
        );
    }
}

// The existing Guild fixture drops both create and start replies. No real model,
// channel or employee is invoked. Both applications share only this test's DB.
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn reviewed_work_uses_the_captured_projection_and_the_verified_guild_result() {
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let mut c = Case::prepared(None, vec![], uri).await;
    let root = discovered_path(&c.app, "post", "commitOrbitBlueprint")
        .await
        .replace("{organization}", A);
    let mut schema = crate::blueprint::tests::graph();
    schema["objects"][0]["fields"][1] =
        json!({"key":"note","label":"Private","required":false,"fieldType":{"kind":"text"}});
    schema["objects"].as_array_mut().unwrap().push(json!({
        "key":"reply","label":"Reply","initial":"ready","states":[{"key":"ready","terminal":true}],
        "transitions":[],"fields":[
            {"key":"body","label":"Text","required":true,"fieldType":{"kind":"text"}},
            {"key":"reason","label":"Reason","required":true,"fieldType":{"kind":"text"}}
        ]
    }));
    schema["views"].as_array_mut().unwrap().push(json!({
        "object":"reply","key":"handoff","columns":["body"],"countByState":false
    }));
    let mut g =
        serde_json::from_str::<Value>(include_str!("blueprint_flows.json")).unwrap()[9].clone();
    g["key"] = json!("compose");
    g["fields"] = json!([]);
    let node = &mut g["nodes"][0]["action"];
    node["parent"] = Value::Null;
    node["blockers"] = json!([]);
    node["role"] = json!("p0");
    let commit = async |rev: i64, change: Value, status: u16| {
        let mut out = vec![];
        for (app, mut h) in [
            (&c.app, c.h.clone()),
            (&c.peer, proxy(FOUNDER, "account:read")),
        ] {
            h.insert("idempotency-key", format!("work-{rev}").parse().unwrap());
            out.push(
                expect(
                    app,
                    M::POST,
                    &root,
                    &h,
                    json!({"expectedRevision":rev,"change":change}),
                    status,
                )
                .await,
            );
        }
        assert_eq!(out[0], out[1]);
        out.remove(0)
    };
    commit(3, json!({"kind":"draft","definition":schema}), 200).await;
    commit(4, json!({"kind":"publish","draft":4}), 200).await;
    let source=commit(5,json!({"kind":"create","version":5,"record":{"object":"brief","values":{"title":"How to begin?","note":"Unselected test field"}}}),200).await;
    commit(
        6,
        json!({"kind":"flow","action":{"kind":"save","graph":g}}),
        200,
    )
    .await;
    commit(
        7,
        json!({"kind":"flow","action":{"kind":"publish","draft":7}}),
        200,
    )
    .await;
    let mut change = json!({"kind":"requestWork","request":{"workflow":8,"version":5,"key":"first","source":source["instance"],"fields":["note"],"view":"pipeline","output":"reply","skill":"writing","skillVersion":"v1"}});
    commit(8, change.clone(), 422).await;
    change["request"]["fields"] = json!(["title"]);
    let start = commit(8, change.clone(), 200).await;
    let list = async |app: &App, h: &HeaderMap| {
        expect(app, M::GET, &c.path, h, Value::Null, 200).await["pending"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["run"] == start["instance"])
            .unwrap()
            .clone()
    };
    let job = list(&c.app, &c.h).await;
    assert_eq!(job, list(&c.peer, &proxy(FOUNDER, "account:read")).await);
    c.op["key"] = job["key"].clone();
    for action in ["create", "start"] {
        c.op["action"] = json!(action);
        c.sync(&c.app, 503).await;
        c.sync(&c.peer, 200).await;
    }
    c.op["action"] = json!("reconcile");
    {
        let s = c.state.lock().unwrap();
        assert_eq!(s.item["input"]["fields"], job["values"]);
        assert!(!s.item.to_string().contains("Unselected test field"));
        let packet: Value =
            serde_json::from_str(s.item["input"]["fields"]["_work"].as_str().unwrap()).unwrap();
        assert_eq!(packet["source"]["values"], json!({"title":"How to begin?"}));
        assert_eq!(packet["tools"], json!([]));
        println!("synthetic Guild backlog packet {packet}");
    }
    let answer = json!({"values":{"body":"Only this approved line","reason":"Not for next assignment"},
        "source":{"id":source["instance"],"version":5,"fields":["title"]}});
    let snapshot = async || expect(&c.peer, M::GET, &root, &c.h, Value::Null, 200).await;
    let before = snapshot().await;
    let mut j = Journal::queued();
    j.submit("writer", "no structured answer", "approve", "");
    j.install(&c);
    assert_eq!(c.sync(&c.peer, 409).await["error"], "work_invalid_result");
    assert_eq!(snapshot().await, before);
    // Substitute a separate synthetic Guild history for the negative case above.
    let mut j = Journal::queued();
    j.submit(
        "writer",
        "retired draft",
        "request_changes",
        "supply evidence",
    );
    j.submit("reviser", &answer.to_string(), "approve", "");
    j.runs[1]["usage"] = json!({"input_tokens":105,"output_tokens":41});
    j.install(&c);
    // Interrupt only the final dispatch view write after the blueprint was
    // committed. An unchanged summary must not mask a substituted review.
    let db = &c.app.store.db;
    db.run_command(
        mongodb::bson::doc! {"collMod":"companyDispatches","validator":{"view.receipt":null}},
    )
    .await
    .unwrap();
    assert_eq!(c.sync(&c.app, 503).await["error"], "database_unavailable");
    let adopted = snapshot().await;
    assert_eq!(adopted["revision"], 10);
    let committed = &adopted["workflows"]["runs"][1]["work"]["artifact"];
    assert_eq!(committed["approval"], j.asks[1]["id"]);
    db.run_command(mongodb::bson::doc! {"collMod":"companyDispatches","validator":{}})
        .await
        .unwrap();
    for field in ["approval", "holder", "reviewer", "prior"] {
        let mut changed = j.clone();
        match field {
            "approval" => changed.asks[1]["id"] = json!("ask_00000000000000000000000009"),
            "holder" => changed.runs[1]["holder"]["id"] = json!("other-writer"),
            "prior" => changed.runs[0]["result"]["summary"] = json!("replaced draft"),
            _ => changed.asks[1]["answered_by"]["id"] = json!("other-reviewer"),
        }
        changed.install(&c);
        let (status, _, reply) = call(&c.peer, M::PUT, &c.path, c.h.clone(), c.op.clone()).await;
        println!(
            "interrupted adoption {} changed {field} HTTP {} approval={} error={}",
            committed["approval"], status, reply["approval"], reply["error"]
        );
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(reply["error"], "idempotency_conflict");
        assert_eq!(snapshot().await, adopted);
    }
    // Usage may be reported after approval. It cannot change the accepted work.
    j.runs[1]["usage"]["output_tokens"] = json!(42);
    j.install(&c);
    let saved = c.sync(&c.peer, 200).await;
    assert_eq!(saved["approval"], committed["approval"]);
    assert_eq!(saved["workReviewDigest"].as_str().unwrap().len(), 64);
    assert_eq!(saved, c.sync(&c.app, 200).await);
    let after = snapshot().await;
    assert_eq!(after["revision"], 10);
    assert!(!after.to_string().contains("Only this approved line"));
    let r = &after["workflows"]["runs"][1];
    assert_eq!(r["result"], true);
    let artifact = &r["work"]["artifact"];
    assert_eq!(artifact["holder"], "reviser");
    assert_eq!(artifact["reviewer"], "independent");
    assert_eq!(artifact["fence"], 2);
    assert_eq!(artifact["source"], answer["source"]);
    println!("adopted {artifact} receipt {saved}");
    let path = format!("{}/{}/delivery", c.path, job["key"].as_str().unwrap());
    expect(
        &c.peer,
        M::GET,
        &path,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        403,
    )
    .await;
    let mut changed = j.clone();
    changed.runs[1]["holder"]["id"] = json!("substituted-writer");
    changed.install(&c);
    let (status, _, read) = call(&c.peer, M::GET, &path, c.h.clone(), Value::Null).await;
    println!(
        "stored holder={} changed delivery HTTP {} holder={}",
        artifact["holder"], status, read["submissions"][1]["holder"]
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(read["error"], "dispatch_changed");
    j.install(&c);
    let delivery = expect(&c.app, M::GET, &path, &c.h, Value::Null, 200).await;
    assert_eq!(delivery["submissions"][1]["outputTokens"], 42);
    assert_eq!(delivery["submissions"][1]["summary"], answer.to_string());
    assert_eq!(delivery["submissions"][1]["spendMicros"], Value::Null);
    change["request"]["source"] = artifact["id"].clone();
    change["request"]["key"] = json!("second");
    change["request"]["view"] = json!("handoff");
    change["request"]["fields"] = json!(["reason"]);
    commit(10, change.clone(), 422).await;
    change["request"]["fields"] = json!(["body"]);
    let next = commit(10, change, 200).await;
    let pending = expect(&c.peer, M::GET, &c.path, &c.h, Value::Null, 200).await;
    let row = pending["pending"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["run"] == next["instance"])
        .unwrap();
    let packet: Value = serde_json::from_str(row["values"]["_work"].as_str().unwrap()).unwrap();
    assert_eq!(packet["source"]["id"], artifact["id"]);
    assert_eq!(
        packet["source"]["values"],
        json!({"body":"Only this approved line"})
    );
    assert!(!row.to_string().contains("Not for next assignment"));
    println!("second projected packet {packet}");
    c.finish().await;
}

use super::*;
use crate::dispatch_policy as rules;

#[test]
fn assignment_needs_a_live_node_and_verified_run() {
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

#[derive(Default)]
struct Evidence {
    post: Vec<(String, Vec<u8>)>,
    starts: usize,
    on_read: Option<(
        tokio::sync::oneshot::Sender<()>,
        tokio::sync::oneshot::Receiver<()>,
    )>,
    item: Value,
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
        assert_eq!(item["blocked_by"],json!([]));
        assert!(item.get("parent_id").is_none());
        s.post.push((h["idempotency-key"].to_str().unwrap().into(),bytes.to_vec()));
        if s.item.is_null(){
            item["id"]=json!(ITEM);
            item["workspace_id"]=json!(WS);
            item["revision"]=json!(1);
            item["status"]=json!("backlog");
            s.item=item;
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
        StatusCode::SERVICE_UNAVAILABLE
    }))
    .route(&format!("{one}/history"),get(move ||async move{
        let s=history.lock().unwrap();
        let states=["backlog","queued","working","in_review","completed"];
        let mut items=vec![json!({"sequence":"0000000000000000001","change":{"type":"created"}})];
        for (i,pair) in states.windows(2).enumerate(){
            if s.item["status"]==pair[0]{break}
            if s.gap && i==1 {continue}
            items.push(json!({"sequence":format!("{:019}",i+2),"change":{"type":"moved","from":pair[0],"to":pair[1]}}));
        }
        items.reverse();
        Json(json!({"items":items}))
    }))
    .route(&format!("{one}/runs"),get(move ||async move{
        let s=runs.lock().unwrap();
        let items=if s.item["status"]=="completed"{vec![json!({"work_item_id":ITEM,"id":"run_1","holder":{"id":"worker","type":"agent"},"usage":{"input_tokens":87,"output_tokens":37,"spend_micros":0},"spend_source":"unknown","fence":1,"state":"submitted","result":s.item["result"]})]}else{vec![]};
        Json(json!({"items":items}))
    }))
    .route("/v1/workspaces/{workspace}/asks",get(move |axum::extract::Query(query):axum::extract::Query<HashMap<String,String>>|async move{
        assert_eq!(query["state"],"answered");
        assert_eq!(query["work_item_id"],ITEM);
        let items=state.lock().unwrap().review.map(|by|json!({"id":"ask_1","work_item_id":ITEM,"state":"answered",
        "body":{"kind":"review","round":1,"run_id":"run_1"},"answer":{"kind":"review","verdict":"approve"},
        "answered_by":{"id":by,"type":"member"},"answered_at":"2026-12-01T12:00:00Z"})).into_iter().collect::<Vec<_>>();
        Json(json!({"items":items}))
    }))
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
    departments::assign(&app, &h).await;
    let root = format!("{DIRECTORY}/{A}/blueprint");
    let path = discovered_path(&app, "put", "syncCompanyDispatch")
        .await
        .replace("{organization}", A);
    let graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    let mut graph = graphs[9].clone();
    let node = &mut graph["nodes"][0]["action"];
    node["role"] = json!("p0");
    node["parent"] = Value::Null;
    node["blockers"] = json!([]);
    let actions = [
        json!({"kind":"save","graph":graph}),
        json!({"kind":"publish","draft":1}),
        json!({"kind":"start","trigger":"manual","key":"article","input":{"amountMinor":1,"values":{"brief":"synthetic"}},"version":2}),
    ];
    for (i, action) in actions.into_iter().enumerate() {
        let mut headers = h.clone();
        headers.insert("idempotency-key", format!("dispatch-{i}").parse().unwrap());
        expect(
            &app,
            M::POST,
            &root,
            &headers,
            json!({"expectedRevision":i,"change":{"kind":"flow","action":action}}),
            200,
        )
        .await;
    }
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

#[test]
fn reporting_distinguishes_missing_cost_from_a_confirmed_zero_and_requires_ordered_reviews() {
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

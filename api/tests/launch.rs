use super::*;
use futures_util::future::join_all;

const WORKSPACE: &str = "wsp_01j00000000000000000000000";
#[derive(Default)]
struct Board {
    requests: usize,
    absent: bool,
    wrong: bool,
    partial: bool,
    lost: bool,
    hidden: bool,
    foreign: bool,
    stopped: bool,
    create_count: usize,
    workspace: Option<Value>,
}

async fn board(state: Arc<Mutex<Board>>) -> MockServer {
    let counter = state.clone();
    let caller = state.clone();
    let directory = state.clone();
    let post_state = state.clone();
    MockServer::start(Router::new()
        .route("/v1/me",get(move |h:HeaderMap|{
            let caller=caller.clone();
            async move {
                assert_eq!(h["authorization"],format!("Bearer {}",grant(ISSUER,FOUNDER)));
                let lock=caller.lock().unwrap();
                Json(json!({"subject":if lock.wrong {GUEST}else{FOUNDER},"person_present":!lock.absent,"memberships":[]}))
            }
        }))
        .route("/v1/me/workspaces",get(move ||{
            let directory=directory.clone();
            async move{
                let lock=directory.lock().unwrap();
                let places=lock.workspace.iter().filter(|_| !lock.hidden).collect::<Vec<_>>();
                Json(json!({"subject":FOUNDER,"workspaces":places,"partial":lock.partial}))
            }
        }))
        .route("/v1/workspaces",post(move|h:HeaderMap,Json(body):Json<Value>|{
            let state=post_state.clone();
            async move {
                assert_eq!(h["authorization"],format!("Bearer {}",grant(ISSUER,FOUNDER)));
                assert_eq!(body["owner"],json!({"type":"organization","id":A}));
                assert_eq!(h["idempotency-key"],body["external_id"].as_str().unwrap());
                assert_eq!(body["name"],"Northwind");
                let mut b=state.lock().unwrap();
                b.create_count+=1;
                let mut created=body;
                created["id"]=json!(WORKSPACE);
                created["role"]=json!("owner");
                created["entered"]=json!(true);
                created["state"]=json!("active");
                assert!(b.workspace.replace(created.clone()).is_none());
                if b.lost {StatusCode::SERVICE_UNAVAILABLE.into_response()}
                else{(StatusCode::CREATED,Json(created)).into_response()}
            }
        }))
        .route("/v1/workspaces/{workspace}",get(move|Path(id):Path<String>|{
            let state=state.clone();
            async move {
                assert_eq!(id,WORKSPACE);
                let lock=state.lock().unwrap();
                let mut row=lock.workspace.clone().unwrap();
                if lock.foreign {row["owner"]=json!({"type":"person","id":FOUNDER});}
                if lock.stopped {row["stopped"]=json!({});}
                Json(row)
            }
        }))
        .layer(axum::middleware::from_fn(move |req: axum::extract::Request, next: axum::middleware::Next| {
            counter.lock().unwrap().requests += 1;
            async move { next.run(req).await }
        }))
    ).await
}

fn command() -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":REQUEST,"blueprintVersion":2,"period":202701,"budgetRevision":1})
}

async fn prepare(app: &App, founder: &HeaderMap) {
    expect(
        app,
        M::PUT,
        &format!("{DIRECTORY}/{A}/bindings/{REQUEST}"),
        founder,
        input(),
        200,
    )
    .await;
    let object = |name: &str| doc! {"key":name,"label":name,"initial":"waiting","fields":[],"transitions":[{"key":"run","from":"waiting","to":"done","when":{"kind":"always"}}]};
    let definition = doc! {"objects":[object("position"),object("review")],"edges":[],"views":[]};
    app.store.durable_collection("orbitBlueprints").insert_one(doc!{
        "_id":{"issuer":ISSUER,"organization":A},"revision":2_i64,"receipts":[],
        "versions":[{"revision":1_i64,"draft":null,"source":"manual","namespace":"stable","definition":&definition},
            {"revision":2_i64,"draft":1_i64,"source":"published","namespace":"stable","definition":&definition}]
    }).await.unwrap();
    app.store.durable_collection("companyBudgets").insert_one(doc!{
        "_id":{"issuer":ISSUER,"organizationId":A,"period":202701_i64},"revision":1_i64,
        "receipts":[{"revision":1_i64,"entry":{"period":202701_i64,"command":{"kind":"open","currency":"USD","limits":{"company":9000_i64}}},"balance":{"available":9000_i64}}]
    }).await.unwrap();
}

async fn node(server: &MockServer, db: &str, board: &MockServer) -> App {
    let mut app = replica(server, db).await;
    Arc::get_mut(&mut app).unwrap().guild_origin = Some(board.url.clone());
    app
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn launch_requires_the_current_person_and_recovers_lost_workspace_by_owner() {
    let server = authority(Default::default()).await;
    let state = Arc::new(Mutex::new(Board::default()));
    let guild = board(state.clone()).await;
    let db = format!("launch_test_{}", ObjectId::new());
    let app = node(&server, &db, &guild).await;
    let founder = login(&app, FOUNDER).await;
    let path = format!("{DIRECTORY}/{A}/launch");
    let confirm = format!("{path}/confirm");
    prepare(&app, &founder).await;
    let mut invalid = command();
    invalid["blueprintVersion"] = json!(1);
    expect(&app, M::PUT, &path, &founder, invalid, 409).await;
    let saved = expect(
        &app,
        M::PUT,
        &path,
        &proxy(FOUNDER, "account:read"),
        command(),
        200,
    )
    .await;
    assert_eq!(saved["state"], "draft");
    assert!(saved.get("guildBody").is_none());
    expect(
        &app,
        M::PUT,
        &confirm,
        &proxy(FOUNDER, "account:read"),
        command(),
        403,
    )
    .await;
    let expired = browser(&app, FOUNDER, None);
    expect(&app, M::PUT, &confirm, &expired, command(), 401).await;
    assert_eq!(state.lock().unwrap().requests, 0);
    state.lock().unwrap().absent = true;
    let absent = expect(&app, M::PUT, &confirm, &founder, command(), 200).await;
    assert_eq!(absent["state"], "awaitingAuthorization");
    state.lock().unwrap().absent = false;
    state.lock().unwrap().wrong = true;
    assert_eq!(
        expect(&app, M::PUT, &confirm, &founder, command(), 200).await["state"],
        "awaitingAuthorization"
    );
    state.lock().unwrap().wrong = false;
    state.lock().unwrap().partial = true;
    assert_eq!(
        expect(&app, M::PUT, &confirm, &founder, command(), 200).await["state"],
        "pendingVerification"
    );
    assert_eq!(state.lock().unwrap().create_count, 0);
    state.lock().unwrap().partial = false;
    state.lock().unwrap().lost = true;
    let sent = expect(&app, M::PUT, &confirm, &founder, command(), 200).await;
    assert_eq!(sent["state"], "pendingVerification");
    assert_eq!(sent["sent"], true);
    drop(app);
    let resumed = node(&server, &db, &guild).await;
    for failure in 0..3 {
        {
            let mut b = state.lock().unwrap();
            b.hidden = failure == 0;
            b.foreign = failure == 1;
            b.stopped = failure == 2;
        }
        let unknown = expect(&resumed, M::PUT, &confirm, &founder, command(), 200).await;
        assert_eq!(unknown["state"], "pendingVerification");
        assert_eq!(unknown["instances"], json!([]));
    }
    state.lock().unwrap().stopped = false;
    let ready = expect(&resumed, M::PUT, &confirm, &founder, command(), 200).await;
    assert_eq!(ready["state"], "ready");
    assert_eq!(ready["workspaceId"], WORKSPACE);
    assert_eq!(ready["instances"].as_array().unwrap().len(), 2);
    assert!(ready.get("firstTask").is_none());
    assert!(ready["instances"]
        .as_array()
        .unwrap()
        .iter()
        .all(|row| row["workspaceId"] == WORKSPACE));
    assert_eq!(state.lock().unwrap().create_count, 1);
    assert_eq!(
        ready,
        expect(
            &resumed,
            M::GET,
            &path,
            &proxy(FOUNDER, "account:read"),
            Value::Null,
            200
        )
        .await
    );
    resumed.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn launch_never_treats_an_unverified_generated_plan_as_a_manual_publication() {
    let server = authority(Default::default()).await;
    let state = Arc::new(Mutex::new(Board::default()));
    let guild = board(state.clone()).await;
    let db = format!("launch_test_{}", ObjectId::new());
    let app = node(&server, &db, &guild).await;
    let founder = login(&app, FOUNDER).await;
    prepare(&app, &founder).await;
    let versions = app.store.durable_collection("orbitBlueprints");
    // A published #17 version can have a valid graph but no usable cost or resource evidence.
    versions
        .update_one(
            doc! {},
            doc! {"$set":{"versions.1.plan":{
            "request":{"goal":{"maxMinor":null,"qualification":false}},
            "outline":{"services":["unverified"]}}}},
        )
        .await
        .unwrap();
    let path = format!("{DIRECTORY}/{A}/launch");
    for headers in [&founder, &proxy(FOUNDER, "account:read")] {
        let blocked = expect(&app, M::PUT, &path, headers, command(), 409).await;
        assert_eq!(blocked["error"], "launch_resources_unverified");
    }
    assert_eq!(
        expect(&app, M::GET, &path, &founder, Value::Null, 200).await,
        Value::Null
    );
    assert_eq!(state.lock().unwrap().requests, 0);
    // A manual publication with no plan metadata uses the original contract.
    versions
        .update_one(doc! {}, doc! {"$set":{"versions.1.plan":null}})
        .await
        .unwrap();
    expect(&app, M::PUT, &path, &founder, command(), 200).await;
    // A draft frozen by a previous version must also check the publication before confirming.
    versions
        .update_one(doc! {}, doc! {"$set":{"versions.1.plan":{"requestId":7}}})
        .await
        .unwrap();
    let confirm = format!("{path}/confirm");
    expect(&app, M::PUT, &confirm, &founder, command(), 409).await;
    assert_eq!(state.lock().unwrap().requests, 0);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn launch_twenty_two_replica_submissions_keep_one_binding_workspace_and_resource_set() {
    let server = authority(Default::default()).await;
    let state = Arc::new(Mutex::new(Board::default()));
    let guild = board(state.clone()).await;
    let db = format!("launch_test_{}", ObjectId::new());
    let apps = [
        node(&server, &db, &guild).await,
        node(&server, &db, &guild).await,
    ];
    let founder = login(&apps[0], FOUNDER).await;
    prepare(&apps[0], &founder).await;
    let path = format!("{DIRECTORY}/{A}/launch");
    let confirm = format!("{path}/confirm");
    let drafts =
        join_all((0..20).map(|i| expect(&apps[i % 2], M::PUT, &path, &founder, command(), 200)))
            .await;
    assert!(drafts.iter().all(|r| r == &drafts[0]));
    let mut changed = command();
    changed["period"] = json!(202702);
    expect(&apps[0], M::PUT, &path, &founder, changed, 409).await;
    let replies =
        join_all((0..20).map(|i| expect(&apps[i % 2], M::PUT, &confirm, &founder, command(), 200)))
            .await;
    assert!(replies.iter().all(|r| r["input"] == command()));
    assert_eq!(state.lock().unwrap().create_count, 1);
    let receipts =
        join_all((0..20).map(|i| expect(&apps[i % 2], M::GET, &path, &founder, Value::Null, 200)))
            .await;
    assert!(receipts.iter().all(|r| r == &receipts[0]));
    let ready = &receipts[0];
    assert_eq!(ready["state"], "ready");
    expect(
        &apps[1],
        M::PUT,
        &confirm,
        &proxy(FOUNDER, "account:read"),
        command(),
        403,
    )
    .await;
    assert_eq!(
        expect(
            &apps[1],
            M::GET,
            &path,
            &proxy(FOUNDER, "account:read"),
            Value::Null,
            200
        )
        .await,
        *ready
    );
    assert_eq!(ready["instances"].as_array().unwrap().len(), 2);
    for coll in [
        "companyBindings",
        "companyLaunches",
        "companyBudgets",
        "orbitBlueprints",
    ] {
        assert_eq!(
            apps[0]
                .store
                .durable_collection(coll)
                .count_documents(doc! {})
                .await
                .unwrap(),
            1
        );
    }
    expect(
        &apps[1],
        M::PUT,
        &format!("{path}/cancel"),
        &founder,
        command(),
        409,
    )
    .await;
    apps[0].store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn launch_cancellation_preserves_the_bound_company_and_its_budget() {
    let server = authority(Default::default()).await;
    let db = format!("launch_test_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let founder = login(&app, FOUNDER).await;
    prepare(&app, &founder).await;
    let path = format!("{DIRECTORY}/{A}/launch");
    expect(&app, M::PUT, &path, &founder, command(), 200).await;
    let confirm = format!("{path}/confirm");
    let missing = expect(&app, M::PUT, &confirm, &founder, command(), 200).await;
    assert_eq!(missing["state"], "pendingVerification");
    let cancelled = expect(
        &app,
        M::PUT,
        &format!("{path}/cancel"),
        &founder,
        command(),
        200,
    )
    .await;
    assert_eq!(cancelled["state"], "cancelled");
    assert_eq!(
        cancelled,
        expect(&app, M::PUT, &confirm, &founder, command(), 200).await
    );
    for coll in ["companyBindings", "companyBudgets", "orbitBlueprints"] {
        assert_eq!(
            app.store
                .durable_collection(coll)
                .count_documents(doc! {})
                .await
                .unwrap(),
            1
        );
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn launch_recovers_pre_send_crash_with_original_bytes_and_reconciles_installed_resources() {
    let server = authority(Default::default()).await;
    let state = Arc::new(Mutex::new(Board::default()));
    let guild = board(state.clone()).await;
    let db = format!("launch_test_{}", ObjectId::new());
    let app = node(&server, &db, &guild).await;
    let founder = login(&app, FOUNDER).await;
    prepare(&app, &founder).await;
    let path = format!("{DIRECTORY}/{A}/launch");
    let confirm = format!("{path}/confirm");
    expect(&app, M::PUT, &path, &founder, command(), 200).await;
    let collection = app.store.durable_collection("companyLaunches");
    let saved = collection.find_one(doc! {}).await.unwrap().unwrap();
    let expected = saved.get_str("guildBody").unwrap().to_owned();
    let filter = doc! {"_id":saved.get_document("_id").unwrap()};
    // A crashed writer committed its intent before transmitting the request.
    collection.update_one(filter.clone(),doc!{"$set":{"sent":true,"state":"pendingVerification","revision":2_i64},
        "$push":{"steps":{"stage":"workspaceIntent","state":"pendingVerification","at":now() as i64-20}}}).await.unwrap();
    let other = node(&server, &db, &guild).await;
    let ready = expect(&other, M::PUT, &confirm, &founder, command(), 200).await;
    assert_eq!(ready["state"], "ready");
    let installed = collection.find_one(filter.clone()).await.unwrap().unwrap();
    assert_eq!(installed.get_str("guildBody").unwrap(), expected);
    // Reconstruct the exact last committed step before the final visibility change.
    collection
        .update_one(
            filter,
            doc! {"$pop":{"steps":1},"$inc":{"revision":-1_i64},"$set":{"state":"accepted"}},
        )
        .await
        .unwrap();
    let recovered = expect(&app, M::PUT, &confirm, &founder, command(), 200).await;
    assert_eq!(ready["instances"], recovered["instances"]);
    assert!(recovered.get("firstTask").is_none());
    assert_eq!(state.lock().unwrap().create_count, 1);
    app.store.db.drop().await.unwrap();
}

#[test]
fn launch_does_not_replay_outside_the_guild_window() {
    use crate::launch_policy::can_recover;
    assert!(!can_recover(0, 100, 108));
    assert!(!can_recover(0, 100, 95));
    assert!(can_recover(0, 100, 109));
    assert!(!can_recover(0, 100, 604792));
    assert!(!can_recover(0, 100, 604800));
}

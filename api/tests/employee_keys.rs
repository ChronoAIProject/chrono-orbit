use super::*;
use crate::key_policy as keys;

pub(super) const SECOND: &str = "55555555-1234-4222-8333-111111111111";
const FIRST_KEY: &str = "11111111-1234-4222-8333-111111111111";
const SECOND_KEY: &str = "22222222-1234-4222-8333-111111111111";
const ROTATED: &str = "33333333-1234-4222-8333-111111111111";
pub(super) const ENDPOINT: &str = "44444444-1234-4222-8333-111111111111";

#[derive(Default)]
pub(super) struct Fixture {
    staffed: bool,
    all: bool,
    broad_actions: bool,
    pub(super) second_endpoint: bool,
    pause: Option<Arc<(tokio::sync::Notify, tokio::sync::Notify)>>,
    pub(super) pause_scope: Option<Arc<(tokio::sync::Notify, tokio::sync::Notify)>>,
    reject: bool,
    personal: bool,
    disabled: bool,
    denied: bool,
    pub(super) terminated: bool,
    pub(super) foreign: bool,
    no_person: bool,
    guild_unavailable: bool,
    revoke_on_read: bool,
    send_count: usize,
    removed_count: usize,
    works: bool,
    refused: bool,
    other_identity: bool,
    active: HashMap<String, String>,
}

pub(super) fn routes(state: Arc<Mutex<Authority>>) -> Router {
    let metadata = state.clone();
    let operations = state.clone();
    let me = state.clone();
    let workspace = state.clone();
    let employee = state.clone();
    Router::new().route("/api/v1/api-keys/{key}",get(move |Path(key):Path<String>| {
        let metadata=metadata.clone();
        async move{
            let lock=metadata.lock().unwrap();
            let f=&lock.employee;
            let source=if f.personal{json!({"type":"personal"})}else{
                json!({"type":"org","org_id":A,"org_name":"test","role":"admin","allowed":true,"avatar_url":null})
            };
            let service=if key==SECOND_KEY {SECOND}else{REQUEST};
            Json(json!({"id":key,"purpose":"general","is_active":!f.disabled,
                "credential_source":source, "name":"sensitive-name-must-not-leave-nyxid",
                "description":null,"key_prefix":"prefix-must-not-escape","scopes":"proxy",
                "allow_all_services":f.all,"allowed_service_ids":[service],"allow_auto_connected_services":false,
                "allow_all_nodes":false,"allowed_node_ids":[],"allowed_services":[],"allowed_nodes":[],
                "created_at":"then","updated_at":null,"state_version":1,"scheduled_write_enabled":false,
                "rotation_predecessor_id":(key==ROTATED).then_some(FIRST_KEY)}))
        }
    }))
    .route("/api/v1/api-keys/{key}/operations",get(move |Path(key):Path<String>|{
        let operations=operations.clone();
        async move{
            let pause=operations.lock().unwrap().employee.pause_scope.take();
            if let Some(pair)=pause {
                pair.0.notify_one();
                pair.1.notified().await;
            }
            let lock=operations.lock().unwrap();
            let allowed=!lock.employee.denied;
            let broad=lock.employee.broad_actions;
            let service=if key==SECOND_KEY {SECOND}else{REQUEST};
            let mut endpoints=vec![ENDPOINT];
            if lock.employee.second_endpoint { endpoints.push(OTHER); }
            let operations=endpoints.iter().map(|id|json!({"changes_existing":false,
                "endpoint_id":id,"method":"GET","path":if *id==ENDPOINT{"/hello"}else{"/other"},
                "read_only":true,"summary":null})).collect::<Vec<_>>();
            Json(json!([{"all_operations":broad,"allows_explicit_rules":false,"service_id":service,
                "endpoint_ids":if allowed {endpoints}else{vec![]},"revision":3,"rules":[],"inputs":{},
                "service_name":"same","service_slug":"same","operations":operations}]))
        }
    }))
    .route("/v1/me",get(move |h:HeaderMap|{
        let me=me.clone();
        async move{
            assert_eq!(h["authorization"],format!("Bearer {}",grant(ISSUER,FOUNDER)));
            let lock=me.lock().unwrap();
            if lock.employee.guild_unavailable {return StatusCode::SERVICE_UNAVAILABLE.into_response();}
            let person=!lock.employee.no_person;
            Json(json!({"subject":FOUNDER,"person_present":person,"memberships":[{"workspace_id":WORKSPACE,"role":"admin"}]})).into_response()
        }
    }))
    .route("/v1/workspaces/{workspace}",get(move |Path(id):Path<String>|{
        let workspace=workspace.clone();
        async move{
            let org=if workspace.lock().unwrap().employee.foreign {B}else{A};
            Json(json!({"id":id,"owner":{"type":"organization","id":org},"state":"active"}))
        }
    }))
    .route("/v1/workspaces/{workspace}/agents/{agent}",get(move |Path((_,id)):Path<(String,String)>|{
        let employee=employee.clone();
        async move{
            let mut lock=employee.lock().unwrap();
            if lock.employee.revoke_on_read { lock.revoked=true; }
            let f=&lock.employee;
            let key=f.active.get(&id);
            let status=if f.refused {"refused"}else if f.works {"works"}else{"unused"};
            let mut row = json!({"id":id,"state":"active","enabled":!f.terminated,"owner":{"type":"workspace"}});
            if f.staffed {
                row["revision"] = json!(4);
                row["skills"] = json!([{"name":"review","version":"1"}]);
            }
            if let Some(key)=key {
                row["key_ids"]=json!([key]);
                row["keys"]=json!([{"id":key,"state":status}]);
                if f.other_identity {
                    row["key_ids"]=json!([key,SECOND_KEY]);
                    row["keys"]=json!([{"id":key,"state":status},{"id":SECOND_KEY,"state":"works"}]);
                }
            }
            Json(row)
        }
    }))
    .route("/v1/workspaces/{workspace}/agents/{agent}/keys/{key}",axum::routing::put({
        let links=state.clone();
        move |Path((ws,agent,key)):Path<(String,String,String)>,body:axum::body::Bytes| async move{
            assert_eq!(ws,WORKSPACE);
            assert!(body.is_empty());
            let pause=links.lock().unwrap().employee.pause.clone();
            if let Some(pair)=pause {
                pair.0.notify_one();
                pair.1.notified().await;
            }
            let mut lock=links.lock().unwrap();
            lock.employee.send_count+=1;
            if lock.employee.reject { return StatusCode::FORBIDDEN; }
            lock.employee.active.insert(agent,key);
            // Simulate an acknowledged mutation with a lost reply.
            StatusCode::SERVICE_UNAVAILABLE
        }
    }).delete(move |Path((ws,agent,key)):Path<(String,String,String)>,body:axum::body::Bytes|async move{
        assert_eq!(ws,WORKSPACE);
        assert!(body.is_empty());
        let mut lock=state.lock().unwrap();
        assert_eq!(lock.employee.active.remove(&agent),Some(key));
        lock.employee.removed_count+=1;
        StatusCode::NO_CONTENT
    }))
}

fn target(agent: &str) -> String {
    format!("{DIRECTORY}/{A}/workspaces/{WORKSPACE}/agents/{agent}/key")
}
fn update(key: &str, service: &str, request: &str, revision: i64) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":request,"expectedRevision":revision,
        "change":{"kind":"assign","grant":{"keyId":key,"access":[{"serviceId":service,"endpointIds":[ENDPOINT]}],
            "validUntil":now()+3600,"maxCostMinor":100}}})
}
pub(super) fn assignment() -> Value {
    update(FIRST_KEY, REQUEST, REQUEST, 0)
}
fn sync(revision: i64) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"revision":revision})
}
fn check(service: &str, revision: i64, amount: i64) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"serviceId":service,"endpointId":ENDPOINT,"revision":revision,"costMinor":amount})
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn employee_key_identity_matrix_rotation_and_revocation() {
    let state = Arc::new(Mutex::new(Authority::default()));
    let server = authority(state.clone()).await;
    let db = format!("employee_test_{}", ObjectId::new());
    let mut app = replica(&server, &db).await;
    let mut other = replica(&server, &db).await;
    Arc::get_mut(&mut app).unwrap().guild_origin = Some(server.url.clone());
    Arc::get_mut(&mut other).unwrap().guild_origin = Some(server.url.clone());
    let founder = login(&app, FOUNDER).await;
    let guest = login(&other, GUEST).await;
    let delegated = || proxy(FOUNDER, "account:read");
    let path = target(AGENT);
    let colleague = target(COLLEAGUE);
    let guild = format!("{path}/guild");
    let gate = format!("{path}/check");
    let input1 = assignment();
    expect(&app, M::PUT, &path, &founder, input1.clone(), 404).await;
    expect(
        &app,
        M::PUT,
        &format!("{DIRECTORY}/{A}/bindings/{REQUEST}"),
        &founder,
        input(),
        200,
    )
    .await;
    expect(&app, M::PUT, &path, &guest, input1.clone(), 403).await;
    expect(
        &app,
        M::PUT,
        &path,
        &proxy(A, "account:read"),
        input1.clone(),
        403,
    )
    .await;
    let mut invalid = input1.clone();
    invalid["change"]["grant"]["access"] = json!([]);
    expect(&app, M::PUT, &path, &founder, invalid, 400).await;
    let mut secret = input1.clone();
    secret["change"]["grant"]["keyId"] = json!("forbidden-raw-value");
    expect(&app, M::PUT, &path, &founder, secret, 400).await;
    state.lock().unwrap().employee.all = true;
    expect(&app, M::PUT, &path, &founder, input1.clone(), 403).await;
    state.lock().unwrap().employee.all = false;
    state.lock().unwrap().employee.personal = true;
    expect(&app, M::PUT, &path, &founder, input1.clone(), 403).await;
    state.lock().unwrap().employee.personal = false;
    state.lock().unwrap().employee.broad_actions = true;
    expect(&app, M::PUT, &path, &founder, input1.clone(), 403).await;
    state.lock().unwrap().employee.broad_actions = false;
    let mut invalid_body = input1.clone();
    invalid_body["change"]["kind"] = json!("must-not-echo");
    let error = expect(&app, M::PUT, &path, &founder, invalid_body, 400).await;
    assert_eq!(error, json!({"error":"invalid_employee_key"}));
    state.lock().unwrap().on_inventory = Some(InventoryChange::Restrict);
    expect(&app, M::PUT, &path, &founder, input1.clone(), 404).await;
    state.lock().unwrap().service_scope = None;
    let storage = app.store.employee_keys().await.unwrap();
    assert_eq!(storage.count_documents(doc! {}).await.unwrap(), 0);
    let service_actor = delegated();
    let (one, two) = tokio::join!(
        expect(&app, M::PUT, &path, &founder, input1.clone(), 200),
        expect(&other, M::PUT, &path, &service_actor, input1.clone(), 200)
    );
    assert_eq!(one, two);
    assert_eq!(one["revision"], 1);
    state.lock().unwrap().on_inventory = Some(InventoryChange::Restrict);
    let frozen = expect(&app, M::PUT, &guild, &founder, sync(1), 200).await;
    assert_eq!(frozen["state"], "ineligible");
    assert_eq!(frozen["receipt"], one);
    assert_eq!(state.lock().unwrap().employee.send_count, 0);
    state.lock().unwrap().service_scope = None;
    expect(&app, M::PUT, &colleague, &founder, input1.clone(), 409).await;
    let mut changed = input1.clone();
    changed["change"]["grant"]["maxCostMinor"] = json!(150);
    expect(&other, M::PUT, &path, &founder, changed, 409).await;
    expect(&app, M::PUT, &guild, &delegated(), sync(1), 403).await;
    state.lock().unwrap().employee.no_person = true;
    expect(&app, M::PUT, &guild, &founder, sync(1), 403).await;
    state.lock().unwrap().employee.no_person = false;
    state.lock().unwrap().employee.foreign = true;
    expect(&app, M::PUT, &guild, &founder, sync(1), 404).await;
    state.lock().unwrap().employee.foreign = false;
    assert_eq!(state.lock().unwrap().employee.send_count, 0);
    let (left, right) = tokio::join!(
        expect(&app, M::PUT, &guild, &founder, sync(1), 200),
        expect(&other, M::PUT, &guild, &founder, sync(1), 200)
    );
    for result in [left, right] {
        assert!(result["state"] == "unused" || result["state"] == "unconfirmed");
    }
    assert_eq!(state.lock().unwrap().employee.send_count, 1);
    // A working identity on another key does not establish this business key's identity.
    state.lock().unwrap().employee.other_identity = true;
    let blocked = expect(&app, M::POST, &gate, &founder, check(REQUEST, 1, 1), 403).await;
    assert_eq!(blocked["error"], "employee_key_identity_unverified");
    let delegated_check = expect(
        &app,
        M::POST,
        &gate,
        &delegated(),
        check(REQUEST, 1, 1),
        403,
    )
    .await;
    assert_eq!(delegated_check["error"], "guild_person_required");
    state.lock().unwrap().employee.other_identity = false;
    state.lock().unwrap().employee.refused = true;
    let denied = expect(&app, M::GET, &path, &founder, Value::Null, 200).await;
    assert_eq!(denied["state"], "refused");
    state.lock().unwrap().employee.refused = false;
    state.lock().unwrap().employee.works = true;
    expect(
        &other,
        M::PUT,
        &colleague,
        &delegated(),
        update(SECOND_KEY, SECOND, OTHER, 0),
        200,
    )
    .await;
    expect(
        &app,
        M::PUT,
        &format!("{colleague}/guild"),
        &founder,
        sync(1),
        200,
    )
    .await;
    for (employee, selected, expected) in [
        (&path, REQUEST, 200),
        (&path, SECOND, 403),
        (&colleague, REQUEST, 403),
        (&colleague, SECOND, 200),
    ] {
        let result = expect(
            &app,
            M::POST,
            &format!("{employee}/check"),
            &founder,
            check(selected, 1, 100),
            expected,
        )
        .await;
        assert!(!result.to_string().contains("must-not"));
    }
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 1, 101), 403).await;
    state.lock().unwrap().employee.denied = true;
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 1, 1), 403).await;
    state.lock().unwrap().employee.denied = false;
    state.lock().unwrap().employee.disabled = true;
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 1, 1), 403).await;
    state.lock().unwrap().employee.disabled = false;
    state.lock().unwrap().employee.terminated = true;
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 1, 1), 403).await;
    state.lock().unwrap().employee.terminated = false;
    state.lock().unwrap().employee.guild_unavailable = true;
    let unknown = expect(&app, M::GET, &path, &founder, Value::Null, 200).await;
    assert_eq!(unknown["state"], "unconfirmed");
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 1, 1), 503).await;
    state.lock().unwrap().employee.guild_unavailable = false;
    state.lock().unwrap().employee.no_person = true;
    let local = expect(&app, M::GET, &path, &founder, Value::Null, 200).await;
    assert_eq!(local["state"], "requiresPerson");
    assert_eq!(local["revision"], 1);
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 1, 1), 403).await;
    state.lock().unwrap().employee.no_person = false;
    state.lock().unwrap().employee.revoke_on_read = true;
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 1, 1), 404).await;
    state.lock().unwrap().employee.revoke_on_read = false;
    state.lock().unwrap().revoked = false;
    let rotate = update(ROTATED, REQUEST, OTHER, 1);
    expect(&app, M::PUT, &path, &founder, rotate, 200).await;
    expect(&other, M::POST, &gate, &founder, check(REQUEST, 1, 1), 409).await;
    expect(&app, M::PUT, &guild, &founder, sync(2), 200).await;
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 2, 1), 200).await;
    let revoke = json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":C,"expectedRevision":2,"change":{"kind":"revoke"}});
    expect(&other, M::PUT, &path, &delegated(), revoke, 200).await;
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 2, 1), 409).await;
    expect(&app, M::POST, &gate, &founder, check(REQUEST, 3, 1), 403).await;
    let removed = expect(&app, M::PUT, &guild, &founder, sync(3), 200).await;
    assert_eq!(removed["removalConfirmed"], true);
    assert_eq!(state.lock().unwrap().employee.removed_count, 2);
    assert_eq!(
        one,
        expect(&app, M::PUT, &path, &founder, input1, 200).await
    );
    let raw = storage
        .find_one(doc! {"_id.agentId":AGENT})
        .await
        .unwrap()
        .unwrap()
        .to_string();
    for forbidden in [
        "must-not",
        "forbidden-raw-value",
        "Bearer ",
        "refresh_token",
        "cookie",
    ] {
        assert!(!raw.contains(forbidden));
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn verified_service_access_only_hands_off_reserved_obligations() {
    use departments::PEER;
    use staffing::{approve, duty_need, hire, onboard, trial, write};
    let state = Arc::new(Mutex::new(Authority {
        peer_member: true,
        employee: Fixture {
            staffed: true,
            ..Default::default()
        },
        ..Default::default()
    }));
    let server = authority(state.clone()).await;
    let guild = MockServer::start(
        routes(state.clone()).merge(departments::roster_routes(Default::default())),
    )
    .await;
    let db = format!("handoff_test_{}", ObjectId::new());
    let mut app = replica(&server, &db).await;
    let mut other = replica(&server, &db).await;
    for instance in [&mut app, &mut other] {
        Arc::get_mut(instance).unwrap().guild_origin = Some(guild.url.clone());
    }
    let h = login(&app, FOUNDER).await;
    let reviewer = login(&other, GUEST).await;
    let p = staffing::publish_department(&app, &h).await;
    let mut job = approve("desk", 1);
    job["position"]["services"] = json!([{"serviceId":REQUEST,"endpointId":ENDPOINT}]);
    for (i, change) in [job, trial("desk", PEER), hire(2, 50)]
        .into_iter()
        .enumerate()
    {
        write(&app, &h, &p, i as i64, change, 200).await;
    }
    let key = target(PEER);
    expect(&app, M::PUT, &key, &h, assignment(), 200).await;
    let unused = expect(&app, M::PUT, &format!("{key}/guild"), &h, sync(1), 200).await;
    assert_eq!(unused["state"], "unused");
    let waiting = write(&app, &h, &p, 3, onboard(3), 409).await;
    assert_eq!(waiting["error"], "staffing_not_ready");
    state.lock().unwrap().employee.works = true;
    write(&app, &h, &p, 3, onboard(3), 200).await;
    let checked = expect(
        &other,
        M::POST,
        &format!("{key}/check"),
        &h,
        check(REQUEST, 1, 10),
        200,
    )
    .await;
    assert_eq!(checked["state"], "verified");
    assert_eq!(checked["agentId"], PEER);
    assert_eq!(state.lock().unwrap().employee.send_count, 1);
    println!(
        "service check {} {} {waiting} -> {}",
        checked["agentId"], unused["state"], checked["state"]
    );

    // Identical low-impact ceilings, ordinary service access and employee. No professional mandate.
    let need = duty_need("desk", PEER);
    let mut draft = duty_matrix();
    let mut rule = draft["controls"]["rules"][0].clone();
    rule["separate"] = json!(false);
    rule["grants"][0]["need"] = need.clone();
    draft["controls"]["rules"] = json!([rule]);
    let reserved = [
        ("sign", "signature", "signed"),
        ("exam", "medical", "examined"),
        ("ship", "delivery", "delivered"),
    ];
    for (name, obligation, _) in reserved {
        if name != "sign" {
            let mut article = draft["articles"][5].clone();
            article["key"] = json!(name);
            article["action"] = json!(name);
            draft["articles"].as_array_mut().unwrap().push(article);
        }
        rule["action"] = json!(name);
        rule["obligation"] = json!(obligation);
        draft["controls"]["rules"]
            .as_array_mut()
            .unwrap()
            .push(rule.clone());
    }
    let path = publish_duties(&app, &h, &reviewer, draft).await;
    let command = |rev: usize, name: &str, grant: &str, selector: &Value| {
        let mut action = crate::blueprint::controls_tests::process(grant, 1);
        action["action"] = json!(name);
        json!({"expectedRevision":rev,"edition":4,"need":selector,"action":action})
    };
    for (i, (name, _, claim)) in reserved.into_iter().enumerate() {
        let apply = command(4 + i, name, "maker", &need);
        let mut asserted = apply.clone();
        asserted["action"]["entries"][0][claim] = json!(true);
        let invalid = duty_post(&app, &path, h.clone(), claim, asserted.clone(), 422).await;
        assert_eq!(invalid["problems"][0]["code"], "invalid_schema");
        let delegated = proxy(FOUNDER, "account:read");
        assert_eq!(
            invalid,
            duty_post(&other, &path, delegated, claim, asserted, 422).await
        );
        duty_post(
            &other,
            &path,
            proxy(A, "account:read"),
            &format!("org-{name}"),
            apply.clone(),
            403,
        )
        .await;
        duty_post(&app, &path, h.clone(), name, apply, 200).await;
        let approve = command(5 + i, name, "boss", &json!({"scope":"orders"}));
        let result = duty_post(
            &other,
            &path,
            proxy(GUEST, "account:read"),
            &format!("approve-{name}"),
            approve,
            409,
        )
        .await;
        assert_eq!(result["error"], "case_closed");
    }
    duty_post(
        &app,
        &path,
        h.clone(),
        "ordinary",
        command(7, "order", "maker", &need),
        200,
    )
    .await;
    let saved = expect(&other, M::GET, &path, &reviewer, Value::Null, 200).await;
    let delegated = proxy(GUEST, "account:read");
    assert_eq!(
        saved,
        expect(&app, M::GET, &path, &delegated, Value::Null, 200).await
    );
    assert_eq!(saved["revision"], 8);
    assert_eq!(saved["next"], json!([]));
    let cases = saved["book"]["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 4);
    for (i, case) in cases.iter().enumerate() {
        assert_eq!(case["action"], if i < 3 { reserved[i].0 } else { "order" });
        assert_eq!(case["stage"], if i < 3 { "handoff" } else { "authorized" });
        assert_eq!(case["steps"].as_array().unwrap().len(), 1);
        let step = &case["steps"][0];
        assert_eq!(step["actor"], FOUNDER);
        assert_eq!(
            step["facts"],
            json!({"chart":2,"staffing":4,"present":true})
        );
        assert_eq!(step["chain"][0]["need"]["agent"], PEER);
    }
    println!("service cases {}", saved["book"]["cases"]);
    app.store.db.drop().await.unwrap();
}

const WORKSPACE: &str = "wsp_01j00000000000000000000000";
const AGENT: &str = "agt_01j00000000000000000000001";
const COLLEAGUE: &str = "agt_01j00000000000000000000002";

#[test]
fn unknown_and_overbroad_key_evidence_never_activates() {
    assert!(guild::employee_ids(WORKSPACE, AGENT));
    assert!(!guild::employee_ids(AGENT, WORKSPACE));
    assert!(!guild::employee_ids(
        WORKSPACE,
        "agt_01j0000000000000000000000i"
    ));
    assert!(!keys::scoped_key(
        true,
        true,
        true,
        true,
        true,
        true,
        (true, false)
    ));
    assert!(!keys::scoped_key(
        true,
        true,
        true,
        true,
        true,
        true,
        (false, true)
    ));
    assert!(!keys::allowlist(0, 0, 0, true));
    assert!(!keys::allowlist(2, 1, 1, true));
    assert!(!keys::first_identity(1, 1, false, false));
    assert!(!keys::first_identity(1, 1, true, true));
    assert!(!keys::first_identity(1, 2, true, false));
    assert!(!keys::permit(false, false, true, true, true, 1, 2));
    assert!(!keys::permit(true, true, true, true, true, 1, 2));
    assert!(!keys::permit(true, false, false, true, true, 1, 2));
    assert!(!keys::permit(true, false, true, false, true, 1, 2));
    assert!(!keys::permit(true, false, true, true, false, 1, 2));
    assert!(!keys::permit(true, false, true, true, true, 3, 2));
    assert!(keys::permit(true, false, true, true, true, 2, 2));
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn revocation_during_guild_call_waits_for_evidence_without_resending() {
    let state = Arc::new(Mutex::new(Authority::default()));
    let server = authority(state.clone()).await;
    let db = format!("employee_test_{}", ObjectId::new());
    let mut app = replica(&server, &db).await;
    Arc::get_mut(&mut app).unwrap().guild_origin = Some(server.url.clone());
    let founder = login(&app, FOUNDER).await;
    expect(
        &app,
        M::PUT,
        &format!("{DIRECTORY}/{A}/bindings/{REQUEST}"),
        &founder,
        input(),
        200,
    )
    .await;
    let path = target(AGENT);
    let guild = format!("{path}/guild");
    expect(
        &app,
        M::PUT,
        &path,
        &founder,
        update(FIRST_KEY, REQUEST, REQUEST, 0),
        200,
    )
    .await;
    let pause = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    state.lock().unwrap().employee.pause = Some(pause.clone());
    let race = async {
        pause.0.notified().await;
        let revoke = json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":C,"expectedRevision":1,"change":{"kind":"revoke"}});
        expect(&app, M::PUT, &path, &founder, revoke, 200).await;
        let view = expect(&app, M::PUT, &guild, &founder, sync(2), 200).await;
        assert_eq!(view["state"], "revoked");
        assert_eq!(view["removalConfirmed"], false);
        expect(
            &app,
            M::POST,
            &format!("{path}/check"),
            &founder,
            check(REQUEST, 1, 1),
            409,
        )
        .await;
        pause.1.notify_one();
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(expect(&app, M::PUT, &guild, &founder, sync(1), 409), race);
    })
    .await
    .unwrap();
    let view = expect(&app, M::PUT, &guild, &founder, sync(2), 200).await;
    assert_eq!(view["removalConfirmed"], true);
    expect(&app, M::PUT, &guild, &founder, sync(2), 200).await;
    assert_eq!(state.lock().unwrap().employee.send_count, 1);
    assert_eq!(state.lock().unwrap().employee.removed_count, 1);
    state.lock().unwrap().employee.pause = None;
    state.lock().unwrap().employee.reject = true;
    expect(
        &app,
        M::PUT,
        &path,
        &founder,
        update(SECOND_KEY, SECOND, OTHER, 2),
        200,
    )
    .await;
    expect(&app, M::PUT, &guild, &founder, sync(3), 403).await;
    expect(&app, M::PUT, &guild, &founder, sync(3), 403).await;
    assert_eq!(state.lock().unwrap().employee.send_count, 2);
    app.store.db.drop().await.unwrap();
}

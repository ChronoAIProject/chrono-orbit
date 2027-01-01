use super::*;

#[path = "backends.rs"]
mod backends;
#[path = "capacity.rs"]
mod capacity;
#[path = "chart.rs"]
mod chart;
#[path = "departments.rs"]
mod departments;
#[path = "dispatch.rs"]
mod dispatch;
#[path = "duty.rs"]
mod duty;
#[path = "employee_keys.rs"]
mod employee_keys;
#[path = "employee_profiles.rs"]
mod employee_profiles;
#[path = "launch.rs"]
mod launch;
#[path = "memory.rs"]
mod memory;
#[path = "operations.rs"]
mod operations;
#[path = "performance.rs"]
mod performance;
#[path = "procurement.rs"]
mod procurement;
#[path = "skills.rs"]
mod skills;
#[path = "staffing.rs"]
mod staffing;
use axum::extract::Path;
use company_policy::{self as policy, CompanyAction};

const ISSUER: &str = "https://issuer.example";
const DIRECTORY: &str = "/api/v1/companies";
const FOUNDER: &str = "1fc763a7-fb00-4856-80e5-6cc0701b98f3";
const GUEST: &str = "2e8fd33f-d76d-46ef-86bb-fe79b7b598c5";
const A: &str = "1094cd5a-824b-4bd2-a412-7dec27837752";
const B: &str = "687d98de-1795-4d59-a009-3250863ebedb";
const C: &str = "d695b67f-c254-4141-b6f9-b44b1845af29";
const OUTSIDE: &str = "03027a55-53b1-46c7-9550-697cd99b1a7b";
const REQUEST: &str = "c22978dc-3e07-4261-9f09-37de3752d92a";
const OTHER: &str = "c22978dc-3e07-4261-9f09-37de3752d92b";

#[test]
fn company_permissions_and_replays_use_exact_evidence() {
    for (admin, member, viewer, can_read, can_manage) in [
        (true, false, false, true, true),
        (false, true, false, true, false),
        (false, false, true, true, false),
        (false, false, false, false, false),
    ] {
        assert_eq!(
            policy::allowed(CompanyAction::Read, admin, member, viewer),
            can_read
        );
        assert_eq!(
            policy::allowed(CompanyAction::Manage, admin, member, viewer),
            can_manage
        );
    }
    assert!(policy::personal_account(true, true, true));
    assert!(!policy::personal_account(true, false, true));
    assert!(!policy::personal_account(true, true, false));
    assert!(!policy::personal_account(false, true, true));
    assert!(!policy::current_membership(true, true));
    assert!(!policy::current_membership(false, false));
    assert!(policy::current_membership(true, false));
    assert!(policy::valid_name(256, false));
    assert!(!policy::valid_name(257, false));
    assert!(!policy::valid_name(1, true));
    assert!(!policy::valid_name(0, false));
    assert!(policy::replay_binding(true, true, true));
    assert!(!policy::replay_binding(false, true, true));
    assert!(!policy::replay_binding(true, false, true));
    assert!(!policy::replay_binding(true, true, false));
    assert_eq!(
        auth_policy::canonical_issuer("https://nyx-api.chrono-ai.fun"),
        "https://auth.nyxid.ai"
    );
    assert_eq!(auth_policy::canonical_issuer(ISSUER), ISSUER);
}

#[tokio::test]
async fn company_discovery_outage_is_unknown_not_expired() {
    let server = MockServer::start(Router::new().route(
        "/discovery",
        get(|| async { StatusCode::SERVICE_UNAVAILABLE }),
    ))
    .await;
    let mut app = Application::new(defaults(), &settings()).await.unwrap();
    Arc::get_mut(&mut app)
        .unwrap()
        .browser
        .as_mut()
        .unwrap()
        .discovery = server.url.join("discovery").unwrap();
    let founder = browser(&app, FOUNDER, Some(ObjectId::new().to_string()));
    let error = expect(&app, M::GET, DIRECTORY, &founder, Value::Null, 503).await;
    assert_eq!(error, json!({"error":"organization_unavailable"}));
}

#[tokio::test]
async fn company_routes_require_identity_and_never_resolve_slugs() {
    let app = Application::new(defaults(), &settings()).await.unwrap();
    use_provider(&app, &app.org_base);
    let headers = HeaderMap::new();
    expect(&app, M::GET, DIRECTORY, &headers, Value::Null, 401).await;
    expect(
        &app,
        M::GET,
        &format!("{DIRECTORY}/acme"),
        &headers,
        Value::Null,
        404,
    )
    .await;
    let path = format!("{DIRECTORY}/{A}/bindings/{REQUEST}");
    expect(&app, M::PUT, &path, &headers, input(), 401).await;
    let expired = browser(&app, FOUNDER, None);
    expect(&app, M::GET, DIRECTORY, &expired, Value::Null, 401).await;
}

fn input() -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"name":"Northwind"})
}

#[derive(Default)]
struct Authority {
    pause_role: Option<Arc<(tokio::sync::Notify, tokio::sync::Notify)>>,
    skip_roles: usize,
    peer_admin: bool,
    employee: employee_keys::Fixture,
    ambiguous_service: bool,
    on_inventory: Option<InventoryChange>,
    peer_member: bool,
    service_scope: Option<Vec<&'static str>>,
    omit_scope: bool,
    suspended_service: bool,
    creation: Option<StatusCode>,
    posts: usize,
    revoked: bool,
    unavailable: bool,
    renamed: bool,
    inactive: bool,
}

#[derive(Clone, Copy, Debug)]
enum InventoryChange {
    Revoke,
    Restrict,
    OmitScope,
    Outage,
    Demote,
}

// Publish the same test charter with the people authenticated by this provider.
fn duty_matrix() -> Value {
    use crate::blueprint::{
        controls_tests::{matrix, OWNER},
        governance_tests::R,
    };
    let mut draft = matrix();
    draft["reviewer"] = json!(GUEST);
    draft["holdings"][0]["subject"] = json!(FOUNDER);
    draft["assemblies"][0]["convener"] = json!(FOUNDER);
    draft["assemblies"][0]["seats"] = json!([FOUNDER]);
    for article in draft["articles"].as_array_mut().unwrap() {
        article["owner"] = json!(if article["owner"] == R {
            GUEST
        } else {
            FOUNDER
        });
    }
    for g in draft["controls"]["rules"][0]["grants"]
        .as_array_mut()
        .unwrap()
    {
        if g["subject"] == OWNER {
            g["subject"] = json!(FOUNDER);
        } else if g["role"] == "approve" {
            g["subject"] = json!(GUEST);
        }
    }
    draft
}

async fn duty_post(
    app: &App,
    path: &str,
    mut h: HeaderMap,
    key: &str,
    input: Value,
    status: u16,
) -> Value {
    h.insert("idempotency-key", key.parse().unwrap());
    let (code, _, result) = call(app, M::POST, path, h, input).await;
    println!("duty {key} {} {result}", code.as_u16());
    assert_eq!(code.as_u16(), status, "{result}");
    result
}

async fn publish_duties(
    app: &App,
    founder: &HeaderMap,
    reviewer: &HeaderMap,
    draft: Value,
) -> String {
    let root = format!("{DIRECTORY}/{A}/blueprint");
    app.store.durable_collection("companyOpenings").insert_one(doc!{
        "issuer":ISSUER, "subject":FOUNDER, "organizationId":A, "state":"created", "requestId":OTHER
    }).await.unwrap();
    for (i, (h, action)) in [
        (
            founder.clone(),
            json!({"kind":"convene","base":null,"opens":0,"closes":now()+600,"written":true,
            "proposal":{"kind":"charter","document":draft,"effectiveAt":0}}),
        ),
        (
            proxy(FOUNDER, "account:read"),
            json!({"kind":"vote","motion":1,"principal":FOUNDER,"choice":"yes"}),
        ),
        (
            reviewer.clone(),
            json!({"kind":"review","motion":1,"evidence":"Synthetic review"}),
        ),
        (
            proxy(FOUNDER, "account:read"),
            json!({"kind":"conclude","motion":1}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        duty_post(
            app,
            &format!("{root}/governance"),
            h,
            &format!("motion-{i}"),
            json!({"expectedRevision":i,"action":action}),
            200,
        )
        .await;
    }
    format!("{root}/controls")
}

fn subject(h: &HeaderMap) -> &'static str {
    // Synthetic provider only. Resolve both types of grant to the subject used by the test signer.
    let delegated = h["authorization"]
        .to_str()
        .ok()
        .and_then(|t| t.split('.').nth(1))
        .and_then(|p| B64.decode(p).ok())
        .and_then(|v| serde_json::from_slice::<Value>(&v).ok());
    if h["authorization"] == format!("Bearer {}", grant(ISSUER, GUEST))
        || delegated.is_some_and(|c| c["delegated"] == true && c["sub"] == GUEST)
    {
        GUEST
    } else {
        FOUNDER
    }
}

async fn authority(state: Arc<Mutex<Authority>>) -> MockServer {
    let inventory = state.clone();
    let creation = state.clone();
    let directory = state.clone();
    let membership = state.clone();
    let profile = state.clone();
    MockServer::start(Router::new()
        .merge(employee_keys::routes(state))
        .route("/keys", get(jwks))
        .route("/oauth/userinfo", get(move |h: HeaderMap| async move { Json(json!({"sub":subject(&h)})) }))
        .route("/api/v1/users/me", get(move |h:HeaderMap| {
            let active = !profile.lock().unwrap().inactive;
            async move {
                Json(json!({"id":subject(&h),"user_type":"person","is_active":active,
                    "email":"founder@example.test","email_verified":true,"mfa_enabled":true,
                    "has_password":false,"is_admin":false,"is_operator":false,"role":"user",
                    "created_at":"then","updated_at":"now",
                    "capabilities":{"billing_available":false,"create_feature_flags":false,
                        "enabled_features":[],"manage_all_feature_flags":false,"manage_catalog":false,
                        "manage_credit_grants":false,"manage_tools":false,"read_admin_usage":false,
                        "read_feature_flags":false},
                    "profile_config":{"analytics":{"prompt_seen":false},"onboarding":{},
                        "security":{"skip_mfa_for_approved_sign_ins":false}}}))
            }
        }))
        .route("/api/v1/user-services", get(move |h: HeaderMap| {
            let (ambiguous,suspended,member) = {
                let mut state=inventory.lock().unwrap();
                let member = subject(&h)==GUEST && state.peer_member;
                match state.on_inventory.take() {
                    Some(InventoryChange::Revoke) => state.revoked=true,
                    Some(InventoryChange::Restrict) => state.service_scope=Some(vec![OTHER]),
                    Some(InventoryChange::OmitScope) => state.omit_scope=true,
                    Some(InventoryChange::Outage) => state.unavailable=true,
                    Some(InventoryChange::Demote) => state.peer_member=false,
                    None => (),
                }
                (state.ambiguous_service,state.suspended_service,member)
            };
            async move {
                let service = |id: &str, source: Value| json!({
                    "id":id, "slug":"same", "auth_method":"none","auth_key_name":"", "admin_only":member && id==employee_keys::SECOND,
                    "is_active":!(suspended && id==REQUEST), "credential_source":source, "state_version":1,
                    "created_at":"then","updated_at":"now", "endpoint_id":"private", "node_priority":0,
                    "forward_access_token":false,"identity_include_email":false,"identity_include_name":false,
                    "identity_include_user_id":false,"identity_propagation_mode":"none",
                    "inject_delegation_token":false,"delegation_token_scope":"", "resource_uri":"private",
                    "ssh_auth_mode":"none","ssh_node_keys_stale":false,"ws_frame_injections":[]
                });
                let org = |id: &str, allowed:bool| json!({"type":"org","org_id":id,"role":if member {"member"}else{"admin"},
                    "allowed":allowed,"org_name":"private","avatar_url":null});
                let mut rows = vec![
                    service(OUTSIDE,json!({"type":"personal"})),
                    service(OTHER,org(B,true)),
                    service(REQUEST,org(A,true)),
                    service(C,org(A,false)),
                    service(employee_keys::SECOND,org(A,true)),
                ];
                if ambiguous { rows.push(service(REQUEST,org(B,true))); }
                Json(json!({"services":rows}))
            }
        }))
        .route("/api/v1/orgs", post(move |h: HeaderMap, Json(input): Json<Value>| {
            let creation = creation.clone();
            async move {
                assert_eq!(h["authorization"], format!("Bearer {}", grant(ISSUER, FOUNDER)));
                assert_eq!(input, json!({"display_name":"Northwind"}));
                let mut state = creation.lock().unwrap();
                state.posts += 1;
                let Some(status) = state.creation else {
                    // NyxID committed but the response body was lost.
                    return StatusCode::CREATED.into_response();
                };
                (status, Json(json!({"id":A, "your_role":"admin"}))).into_response()
            }
        }).get(move |h: HeaderMap| {
            let directory = directory.clone();
            async move {
                let state = directory.lock().unwrap();
                if state.unavailable { return StatusCode::SERVICE_UNAVAILABLE.into_response(); }
                let org = |id: &str, role: &str| json!({
                    "id":id, "slug":if state.renamed { "changed" } else { "same" },
                    "display_name":if state.renamed { "Renamed" } else { "Example" },
                    "contact_email":null,"avatar_url":null,"your_role":role,"created_at":"then"
                });
                let rows = if subject(&h) == GUEST {
                    vec![org(A, "viewer")]
                } else {
                    let mut rows = vec![org(B, "admin"), org(C, "member")];
                    if !state.revoked { rows.insert(0, org(A, "admin")); }
                    rows
                };
                Json(json!({"orgs":rows})).into_response()
            }
        }))
        .route("/api/v1/orgs/{org}/members/{user}/authorization", get(move |Path((org, user)): Path<(String, String)>, h: HeaderMap| {
            let membership = membership.clone();
            async move {
                let pause={
                    let mut s=membership.lock().unwrap();
                    if s.skip_roles>0 {s.skip_roles-=1;None} else {s.pause_role.take()}
                };
                if let Some(pair)=pause {
                    pair.0.notify_one();
                    pair.1.notified().await;
                }
                let state = membership.lock().unwrap();
                if state.unavailable { return StatusCode::SERVICE_UNAVAILABLE.into_response(); }
                assert_eq!(subject(&h), user);
                let role = match (user.as_str(), org.as_str()) {
                    (FOUNDER, A | B) => "admin",
                    (FOUNDER, C) => "member",
                    (GUEST, A) if state.peer_admin => "admin",
                    (GUEST, A) if state.peer_member => "member",
                    (GUEST, A) => "viewer",
                    (_, OUTSIDE) => return StatusCode::NOT_FOUND.into_response(),
                    _ => return StatusCode::FORBIDDEN.into_response(),
                };
                let revoked = (state.revoked && org == A && user == FOUNDER).then_some("now");
                let mut row=json!({"user_id":user,"role":role,"revoked_at":revoked,"membership_id":"m",
                    "scope_source":"inherit","allowed_service_ids":null,
                    "effective_allowed_service_ids":if org==A {state.service_scope.as_ref()}else{None},"created_at":"then"});
                if state.omit_scope {row.as_object_mut().unwrap().remove("effective_allowed_service_ids");}
                Json(row).into_response()
            }
        }))
    ).await
}

async fn replica(server: &MockServer, db: &str) -> App {
    replica_at(server, db, std::env::var("TEST_MONGODB_URI").unwrap()).await
}

async fn replica_at(server: &MockServer, db: &str, uri: String) -> App {
    let mut env = settings();
    env.insert("MONGODB_URI".into(), uri);
    env.insert("MONGODB_DATABASE".into(), db.into());
    env.insert("NYXID_ORG_ID".into(), OUTSIDE.into());
    env.insert("NYXID_SERVICE_ID".into(), "test-service".into());
    env.insert("NYXID_JWT_ISSUER".into(), ISSUER.into());
    env.insert("NYXID_JWT_AUDIENCE".into(), ORIGIN.into());
    env.insert(
        "NYXID_JWKS_URL".into(),
        "https://issuer.example/keys".into(),
    );
    let mut app = Application::new(defaults(), &env).await.unwrap();
    let state = Arc::get_mut(&mut app).unwrap();
    state.org_base = server.url.clone();
    state
        .identity
        .test_key_url(server.url.join("keys").unwrap());
    use_provider(state, &server.url);
    app
}

async fn login(app: &App, user: &str) -> HeaderMap {
    let grant_id = ObjectId::new().to_string();
    let expires = now() + 600;
    let cipher = app.browser.as_ref().unwrap().seal(
        &format!("grant:{user}:{grant_id}"),
        grant(ISSUER, user),
        expires,
    );
    app.store
        .grants()
        .await
        .unwrap()
        .insert_one(doc! {
            "_id": &grant_id, "subject": user, "ciphertext": cipher,
            "expiresAt":DateTime::from_millis(expires as i64 * 1000),
        })
        .await
        .unwrap();
    let mut headers = browser(app, user, Some(grant_id));
    headers.insert("x-orbit-subject", user.parse().unwrap());
    headers
}

fn proxy(user: &str, scope: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(
        "x-nyxid-identity-token",
        signed(&json!({
            "iss":ISSUER,"aud":ORIGIN,"sub":user,"exp":now()+60,"iat":now(),
            "jti":ObjectId::new().to_string(),"nyx_service_id":"test-service",
        }))
        .parse()
        .unwrap(),
    );
    h.insert(
        "x-nyxid-delegation-token",
        signed(&json!({
            "iss":ISSUER,"aud":ISSUER,"sub":user,"exp":now()+60,"iat":now(),
            "token_type":"access","delegated":true,"delegation_origin":"service",
            "act":{"sub":"test-service"},"scope":scope,
        }))
        .parse()
        .unwrap(),
    );
    h
}

#[test]
fn company_service_rejects_ambiguous_inactive_foreign_and_denied_rows() {
    let access = policy::service_access;
    assert!(access(
        true,
        true,
        true,
        true,
        true,
        policy::service_role(true, false, true)
    ));
    assert!(access(
        true,
        true,
        true,
        true,
        true,
        policy::service_role(false, true, false)
    ));
    assert!(!access(
        false,
        true,
        true,
        true,
        true,
        policy::service_role(true, false, false)
    ));
    assert!(!access(
        true,
        false,
        true,
        true,
        true,
        policy::service_role(true, false, false)
    ));
    assert!(!access(
        true,
        true,
        false,
        true,
        true,
        policy::service_role(true, false, false)
    ));
    assert!(!access(
        true,
        true,
        true,
        false,
        true,
        policy::service_role(true, false, false)
    ));
    assert!(!access(
        true,
        true,
        true,
        true,
        false,
        policy::service_role(true, false, false)
    ));
    assert!(!access(
        true,
        true,
        true,
        true,
        true,
        policy::service_role(false, true, true)
    ));
    assert!(!access(
        true,
        true,
        true,
        true,
        true,
        policy::service_role(false, false, false)
    ));
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn service_ownership_checks_the_bound_tenant_even_with_identical_slugs() {
    let state = Arc::new(Mutex::new(Authority::default()));
    let server = authority(state.clone()).await;
    let db = format!("service_test_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let founder = login(&app, FOUNDER).await;
    let guest = login(&app, GUEST).await;
    let delegated = || proxy(FOUNDER, "account:read");
    let template = discovered_path(&app, "get", "getCompanyService").await;
    let path = |org: &str, service: &str| {
        template
            .replace("{organization}", org)
            .replace("{service}", service)
    };
    let selected = path(A, REQUEST);
    let read = async |headers: &HeaderMap, status: u16| {
        expect(&app, M::GET, &selected, headers, Value::Null, status).await
    };
    read(&HeaderMap::new(), 401).await;
    read(&proxy(FOUNDER, "openid"), 403).await;
    read(&founder, 404).await;
    for org in [A, B] {
        expect(
            &app,
            M::PUT,
            &format!("{DIRECTORY}/{org}/bindings/{REQUEST}"),
            &founder,
            input(),
            200,
        )
        .await;
    }
    for (org, id) in [
        (A, OTHER),
        (B, REQUEST),
        (A, OUTSIDE),
        (A, C),
        (A, "same"),
        (OUTSIDE, REQUEST),
    ] {
        let denied = expect(&app, M::GET, &path(org, id), &delegated(), Value::Null, 404).await;
        assert_eq!(denied, json!({"error":"not_found"}));
        assert_eq!(
            denied,
            expect(&app, M::GET, &path(org, id), &founder, Value::Null, 404).await
        );
    }
    expect(&app, M::GET, &path(A, REQUEST), &guest, Value::Null, 404).await;
    for (org, id) in [(A, REQUEST), (B, OTHER)] {
        let evidence = expect(&app, M::GET, &path(org, id), &founder, Value::Null, 200).await;
        assert_eq!(
            evidence,
            json!({"issuer":ISSUER,"organizationId":org,"subject":FOUNDER,"serviceId":id,"slug":"same"})
        );
        assert_eq!(
            evidence,
            expect(&app, M::GET, &path(org, id), &delegated(), Value::Null, 200).await
        );
    }
    let member_channels = || [guest.clone(), proxy(GUEST, "account:read")];
    state.lock().unwrap().peer_member = true;
    for headers in member_channels() {
        let granted = read(&headers, 200).await;
        assert_eq!(granted["subject"], GUEST);
        assert_eq!(granted["organizationId"], A);
    }
    let restricted = path(A, employee_keys::SECOND);
    for headers in member_channels() {
        expect(&app, M::GET, &restricted, &headers, Value::Null, 404).await;
    }
    // The member role can stay unchanged while an older inventory still names
    // the formerly authorized connection. A slug or endpoint is never proof.
    for headers in member_channels() {
        state.lock().unwrap().service_scope = Some(vec![REQUEST]);
        state.lock().unwrap().on_inventory = Some(InventoryChange::Restrict);
        assert_eq!(read(&headers, 404).await, json!({"error":"not_found"}));
    }
    for (scope, status) in [
        (vec![], 404),
        (vec![OTHER], 404),
        (vec![employee_keys::SECOND], 404),
        (vec![REQUEST], 200),
        (vec![OTHER, REQUEST], 200),
    ] {
        state.lock().unwrap().service_scope = Some(scope.clone());
        for headers in member_channels() {
            read(&headers, status).await;
        }
        println!("browser and proxy: service {REQUEST} membership scope {scope:?} -> {status}");
    }
    state.lock().unwrap().service_scope = None;
    for headers in member_channels() {
        state.lock().unwrap().peer_member = true;
        state.lock().unwrap().on_inventory = Some(InventoryChange::Demote);
        read(&headers, 404).await;
    }
    for headers in [founder.clone(), delegated()] {
        state.lock().unwrap().on_inventory = Some(InventoryChange::Revoke);
        assert_eq!(read(&headers, 404).await, json!({"error":"not_found"}));
        expect(&app, M::GET, &path(B, OTHER), &founder, Value::Null, 200).await;
        state.lock().unwrap().revoked = false;
    }
    for change in [InventoryChange::Outage, InventoryChange::OmitScope] {
        for headers in [founder.clone(), delegated()] {
            state.lock().unwrap().on_inventory = Some(change);
            assert_eq!(
                read(&headers, 503).await,
                json!({"error":"organization_unavailable"})
            );
            let mut auth = state.lock().unwrap();
            auth.unavailable = false;
            auth.omit_scope = false;
        }
        println!("browser and proxy: {change:?} -> 503");
    }
    state.lock().unwrap().ambiguous_service = true;
    expect(&app, M::GET, &path(A, REQUEST), &founder, Value::Null, 404).await;
    state.lock().unwrap().ambiguous_service = false;
    state.lock().unwrap().revoked = true;
    expect(
        &app,
        M::GET,
        &path(A, REQUEST),
        &delegated(),
        Value::Null,
        404,
    )
    .await;
    expect(
        &app,
        M::GET,
        &path(B, OTHER),
        &delegated(),
        Value::Null,
        200,
    )
    .await;
    app.store.db.drop().await.unwrap();
}

#[test]
fn opening_requires_a_confirmed_person_and_exact_organization_evidence() {
    assert!(policy::opening_name(256, false, 128));
    assert!(!policy::opening_name(129, false, 129));
    assert!(!policy::opening_name(257, false, 120));
    assert!(policy::create_once(true, true, 1));
    assert!(!policy::create_once(false, true, 1));
    assert!(!policy::create_once(true, false, 1));
    assert!(!policy::create_once(true, true, 0));
    assert!(!policy::created_organization(200, true, true));
    assert!(!policy::created_organization(201, true, false));
    assert!(!policy::created_organization(201, false, true));
    assert!(policy::created_organization(201, true, true));
    assert!(policy::creation_denied(401));
    assert!(policy::creation_denied(403));
    assert!(!policy::creation_denied(503));
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn opening_keeps_unknown_after_a_lost_nyxid_receipt_and_blocks_a_new_key() {
    let state = Arc::new(Mutex::new(Authority::default()));
    let server = authority(state.clone()).await;
    let db = format!("opening_test_{}", ObjectId::new());
    let first = replica(&server, &db).await;
    let second = replica(&server, &db).await;
    let founder = login(&first, FOUNDER).await;
    let guest = login(&second, GUEST).await;
    let path = format!("/api/v1/company-openings/{REQUEST}");
    let confirm = format!("{path}/confirmation");
    let delegated = || proxy(FOUNDER, "account:read");
    expect(
        &first,
        M::PUT,
        &path,
        &proxy(A, "account:read"),
        input(),
        403,
    )
    .await;
    expect(&first, M::PUT, &confirm, &founder, input(), 404).await;
    let draft = expect(&first, M::PUT, &path, &delegated(), input(), 200).await;
    assert_eq!(draft["state"], "draft");
    assert_eq!(
        draft,
        expect(&second, M::PUT, &confirm, &delegated(), input(), 200).await
    );
    assert_eq!(
        draft,
        expect(&second, M::PUT, &path, &founder, input(), 200).await
    );
    assert_eq!(state.lock().unwrap().posts, 0);
    expect(&first, M::GET, &path, &guest, Value::Null, 404).await;
    let mut changed = input();
    changed["name"] = json!("Southwind");
    expect(&first, M::PUT, &path, &founder, changed.clone(), 409).await;
    expect(&second, M::PUT, &confirm, &founder, changed, 409).await;
    state.lock().unwrap().creation = Some(StatusCode::FORBIDDEN);
    expect(&first, M::PUT, &confirm, &founder, input(), 403).await;
    assert_eq!(
        draft,
        expect(&second, M::GET, &path, &founder, Value::Null, 200).await
    );
    state.lock().unwrap().creation = None;
    let lost = expect(&second, M::PUT, &confirm, &founder, input(), 200).await;
    assert_eq!(lost["state"], "pending");
    assert!(lost["organizationId"].is_null());
    let reentered = login(&first, FOUNDER).await;
    assert_eq!(
        lost,
        expect(&first, M::GET, &path, &delegated(), Value::Null, 200).await
    );
    assert_eq!(
        lost,
        expect(&first, M::PUT, &confirm, &reentered, input(), 200).await
    );
    let directory = expect(&first, M::GET, DIRECTORY, &reentered, Value::Null, 200).await;
    assert_eq!(directory["openings"], json!([lost]));
    let another = format!("/api/v1/company-openings/{OTHER}");
    expect(&second, M::PUT, &another, &reentered, input(), 200).await;
    expect(
        &first,
        M::PUT,
        &format!("{another}/confirmation"),
        &reentered,
        input(),
        409,
    )
    .await;
    assert_eq!(state.lock().unwrap().posts, 2);
    assert_eq!(
        first
            .store
            .durable_collection("companyBindings")
            .count_documents(doc! {})
            .await
            .unwrap(),
        0
    );
    first.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn opening_concurrently_confirms_once_and_recovers_the_exact_uuid() {
    let state = Arc::new(Mutex::new(Authority {
        creation: Some(StatusCode::CREATED),
        ..Default::default()
    }));
    let server = authority(state.clone()).await;
    let db = format!("opening_test_{}", ObjectId::new());
    let first = replica(&server, &db).await;
    let second = replica(&server, &db).await;
    let founder = login(&first, FOUNDER).await;
    let path = format!("/api/v1/company-openings/{REQUEST}");
    let confirm = format!("{path}/confirmation");
    expect(&first, M::PUT, &path, &founder, input(), 200).await;
    let (one, two) = tokio::join!(
        expect(&first, M::PUT, &confirm, &founder, input(), 200),
        expect(&second, M::PUT, &confirm, &founder, input(), 200),
    );
    for receipt in [one, two] {
        assert!(receipt["state"] == "created" || receipt["state"] == "pending");
    }
    let created = expect(
        &first,
        M::GET,
        &path,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(created["state"], "created");
    assert_eq!(created["organizationId"], A);
    assert_eq!(
        created,
        expect(&second, M::PUT, &confirm, &founder, input(), 200).await
    );
    assert_eq!(state.lock().unwrap().posts, 1);
    let directory = expect(&first, M::GET, DIRECTORY, &founder, Value::Null, 200).await;
    assert_eq!(directory["openings"], json!([created]));
    let binding = format!("{DIRECTORY}/{A}/bindings/{REQUEST}");
    expect(&second, M::PUT, &binding, &founder, input(), 200).await;
    let directory = expect(&first, M::GET, DIRECTORY, &founder, Value::Null, 200).await;
    assert_eq!(directory["openings"], json!([]));
    state.lock().unwrap().revoked = true;
    expect(&first, M::GET, &path, &founder, Value::Null, 404).await;
    first.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn company_bindings_survive_relogin_competition_and_revocation() {
    let state = Arc::new(Mutex::new(Authority::default()));
    let server = authority(state.clone()).await;
    let db = format!("company_test_{}", ObjectId::new());
    let first = replica(&server, &db).await;
    let second = replica(&server, &db).await;
    let third = replica(&server, &db).await;
    let founder = login(&first, FOUNDER).await;
    let guest = login(&second, GUEST).await;
    let path = |org: &str, request: &str| format!("{DIRECTORY}/{org}/bindings/{request}");
    let a = path(A, REQUEST);
    let b = path(B, REQUEST);
    let other = path(A, OTHER);
    let detail = format!("{DIRECTORY}/{A}");
    let records = first.store.durable_collection("companyBindings");
    let delegated = || proxy(FOUNDER, "account:read");

    // A current non-admin, an unrelated organization, unknown authority and old form must all leave no write.
    expect(&first, M::PUT, &a, &guest, input(), 403).await;
    expect(&first, M::PUT, &b, &guest, input(), 404).await;
    expect(&first, M::PUT, &a, &proxy(FOUNDER, "proxy"), input(), 403).await;
    expect(&first, M::PUT, &a, &proxy(A, "account:read"), input(), 403).await;
    state.lock().unwrap().inactive = true;
    expect(&first, M::PUT, &a, &delegated(), input(), 403).await;
    state.lock().unwrap().inactive = false;
    state.lock().unwrap().unavailable = true;
    expect(&first, M::PUT, &a, &founder, input(), 503).await;
    expect(&first, M::GET, DIRECTORY, &delegated(), Value::Null, 503).await;
    state.lock().unwrap().unavailable = false;
    let mut stale = input();
    stale["issuer"] = json!("https://other.example");
    expect(&first, M::PUT, &a, &founder, stale, 409).await;
    let mut old = founder.clone();
    old.insert("x-orbit-subject", GUEST.parse().unwrap());
    expect(&first, M::GET, DIRECTORY, &old, Value::Null, 409).await;
    assert_eq!(records.count_documents(doc! {}).await.unwrap(), 0);

    let (one, two) = tokio::join!(
        call(&first, M::PUT, &a, founder.clone(), input()),
        call(&second, M::PUT, &other, delegated(), input())
    );
    let (winner, loser, request) = if one.0 == StatusCode::OK {
        (one, two, &a)
    } else {
        (two, one, &other)
    };
    assert_eq!(winner.0, StatusCode::OK, "{}", winner.2);
    assert_eq!(loser.0, StatusCode::CONFLICT, "{}", loser.2);
    assert_eq!(records.count_documents(doc! {}).await.unwrap(), 1);
    let recovered = expect(&third, M::GET, request, &delegated(), Value::Null, 200).await;
    assert_eq!(winner.2, recovered);
    assert_eq!(
        expect(&second, M::PUT, request, &founder, input(), 200).await,
        recovered
    );
    let mut changed = input();
    changed["name"] = json!("Changed");
    expect(&second, M::PUT, request, &delegated(), changed, 409).await;
    let id = recovered["requestId"].as_str().unwrap();
    let other_tenant = expect(&third, M::PUT, &path(B, id), &founder, input(), 200).await;
    assert_eq!(other_tenant["organizationId"], B);
    assert_eq!(other_tenant["requestId"], id);

    // An existing company was founded by another member. The same UUID at another issuer is a different company.
    for (issuer, name) in [(ISSUER, "Company C"), ("https://other.example", "Foreign")] {
        records
            .insert_one(doc! {
                "_id": {"issuer":issuer,"organizationId":C}, "name": name,
                "subject":GUEST, "requestId":OTHER, "revision":1_i64,
            })
            .await
            .unwrap();
    }
    let reentered = login(&third, FOUNDER).await;
    state.lock().unwrap().renamed = true;
    let directory = expect(&first, M::GET, DIRECTORY, &reentered, Value::Null, 200).await;
    assert_eq!(
        directory,
        expect(&second, M::GET, DIRECTORY, &delegated(), Value::Null, 200).await
    );
    let rows = directory["organizations"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (row, (org, role, name)) in rows.iter().zip([
        (A, "admin", "Northwind"),
        (B, "admin", "Northwind"),
        (C, "member", "Company C"),
    ]) {
        assert_eq!(row["organizationId"], org);
        assert_eq!(row["organizationName"], "Renamed");
        assert_eq!(row["role"], role);
        assert_eq!(row["company"]["name"], name);
    }
    let only_a = expect(&second, M::GET, DIRECTORY, &guest, Value::Null, 200).await;
    assert_eq!(only_a["organizations"].as_array().unwrap().len(), 1);
    assert_eq!(only_a["organizations"][0]["role"], "viewer");
    expect(&first, M::GET, request, &guest, Value::Null, 403).await;
    let proxy_read = delegated();
    let direct = expect(&first, M::GET, &detail, &reentered, Value::Null, 200).await;
    assert_eq!(
        direct,
        expect(&second, M::GET, &detail, &proxy_read, Value::Null, 200).await
    );
    expect(&third, M::GET, &detail, &proxy_read, Value::Null, 401).await;

    state.lock().unwrap().revoked = true;
    let hidden = expect(&first, M::GET, &detail, &reentered, Value::Null, 404).await;
    assert_eq!(
        hidden,
        expect(
            &third,
            M::GET,
            &format!("{DIRECTORY}/{OUTSIDE}"),
            &delegated(),
            Value::Null,
            404
        )
        .await
    );
    expect(&third, M::GET, request, &delegated(), Value::Null, 404).await;
    expect(&first, M::PUT, request, &reentered, input(), 404).await;
    expect(
        &second,
        M::GET,
        &format!("{DIRECTORY}/{B}"),
        &reentered,
        Value::Null,
        200,
    )
    .await;
    expect(&first, M::GET, &detail, &guest, Value::Null, 200).await;
    assert_eq!(records.count_documents(doc! {}).await.unwrap(), 4);
    expect(
        &first,
        M::POST,
        "/api/auth/nyxid/logout",
        &founder,
        Value::Null,
        200,
    )
    .await;
    expect(&third, M::GET, DIRECTORY, &founder, Value::Null, 401).await;
    first.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn budget_browser_and_proxy_share_receipts_and_recheck_membership() {
    let state = Arc::new(Mutex::new(Authority::default()));
    let server = authority(state.clone()).await;
    let db = format!("orbit_budget_http_{}", ObjectId::new());
    let first = replica(&server, &db).await;
    let second = replica(&server, &db).await;
    let owner = login(&first, FOUNDER).await;
    let guest = login(&second, GUEST).await;
    let path = format!("{DIRECTORY}/{A}/budget");
    let month = format!("{path}?period=202701");
    let delegated = || proxy(FOUNDER, "account:read");
    let post = |key: &str, command: Value| {
        json!({"issuer":ISSUER,"subject":FOUNDER,
        "entry":{"key":key,"period":202701,"command":command}})
    };
    let opening = post(
        "p",
        json!({"kind":"open","currency":"SGD",
        "limits":{"company":100,"department":100,"project":100,"employee":100,"root":100}}),
    );
    expect(&first, M::POST, &path, &owner, opening.clone(), 404).await;
    for org in [A, B] {
        expect(
            &first,
            M::PUT,
            &format!("{DIRECTORY}/{org}/bindings/{REQUEST}"),
            &owner,
            input(),
            200,
        )
        .await;
    }
    expect(&first, M::POST, &path, &guest, opening.clone(), 403).await;
    expect(
        &second,
        M::POST,
        &path,
        &proxy(FOUNDER, "proxy"),
        opening.clone(),
        403,
    )
    .await;
    expect(
        &first,
        M::POST,
        &path,
        &HeaderMap::new(),
        opening.clone(),
        401,
    )
    .await;
    let created = expect(&first, M::POST, &path, &owner, opening.clone(), 200).await;
    assert_eq!(
        created,
        expect(&second, M::POST, &path, &delegated(), opening, 200).await
    );
    let reserve = |id: &str| {
        post(
            id,
            json!({"kind":"reserve","amount":70,
        "scope":{"department":"dept","project":"news","employee":"writer","root":"one"}}),
        )
    };
    let (x, y) = tokio::join!(
        call(&first, M::POST, &path, owner.clone(), reserve("x")),
        call(&second, M::POST, &path, delegated(), reserve("y"))
    );
    assert!(
        matches!((x.0.as_u16(), y.0.as_u16()), (200, 409) | (409, 200)),
        "{:?} {:?}",
        x.2,
        y.2
    );
    let order = if x.0.is_success() { "x" } else { "y" };
    let entry: crate::budget::BudgetEntry =
        serde_json::from_value(reserve(order)["entry"].clone()).unwrap();
    let manager = crate::companies::authorize(
        &first,
        &owner,
        &M::POST,
        A,
        crate::companies::CompanyAction::Manage,
    )
    .await
    .unwrap();
    let reader = crate::companies::authorize(
        &second,
        &guest,
        &M::GET,
        A,
        crate::companies::CompanyAction::Read,
    )
    .await
    .unwrap();
    let prior = crate::budget::apply_entry(&first, &manager, &entry)
        .await
        .unwrap();
    assert_eq!(prior.revision, 2);
    assert_eq!(prior.balance.held, 70);
    assert_eq!(
        crate::budget::read_book(&second, &manager, 202701)
            .await
            .unwrap()
            .receipts[1],
        prior
    );
    assert_eq!(
        crate::budget::read_book(&second, &reader, 202701)
            .await
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        crate::budget::apply_entry(&second, &reader, &entry)
            .await
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    let settle = post(
        "invoice",
        json!({"kind":"settle","amount":45,"reservation":order}),
    );
    let paid = expect(&second, M::POST, &path, &delegated(), settle.clone(), 200).await;
    assert_eq!(paid["balance"], json!({"held":0,"spent":45,"available":55}));
    assert_eq!(
        paid,
        expect(&first, M::POST, &path, &owner, settle, 200).await
    );
    let direct = expect(&first, M::GET, &month, &owner, Value::Null, 200).await;
    assert_eq!(direct["revision"], 3);
    assert_eq!(
        direct,
        expect(&second, M::GET, &month, &delegated(), Value::Null, 200).await
    );
    let other = expect(
        &first,
        M::GET,
        &format!("{DIRECTORY}/{B}/budget?period=202701"),
        &owner,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(other["revision"], 0);
    state.lock().unwrap().revoked = true;
    for h in [owner, delegated()] {
        expect(&first, M::POST, &path, &h, reserve("lost"), 404).await;
    }
    expect(&second, M::GET, &month, &delegated(), Value::Null, 404).await;
    state.lock().unwrap().revoked = false;
    assert_eq!(
        direct,
        expect(&second, M::GET, &month, &delegated(), Value::Null, 200).await
    );
    first.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn budget_evidence_survives_backend_changes_and_late_exchange_corrections() {
    let server = authority(Arc::new(Mutex::new(Authority::default()))).await;
    let db = format!("orbit_rates_{}", ObjectId::new());
    let first = replica(&server, &db).await;
    let second = replica(&server, &db).await;
    let owner = login(&first, FOUNDER).await;
    let path = format!("{DIRECTORY}/{A}/budget");
    let delegated = || proxy(FOUNDER, "account:read");
    let post = |key: &str, command: Value| {
        json!({"issuer":ISSUER,"subject":FOUNDER,
        "entry":{"key":key,"period":202701,"command":command}})
    };
    expect(
        &first,
        M::PUT,
        &format!("{DIRECTORY}/{A}/bindings/{REQUEST}"),
        &owner,
        input(),
        200,
    )
    .await;
    let plan = post(
        "open",
        json!({"kind":"open","currency":"SGD","limits":{"company":200,"employee":100,"department":200,"root":100,"project":200}}),
    );
    expect(&first, M::POST, &path, &owner, plan, 200).await;
    let hold = |key: &str, amount: i64| {
        post(
            key,
            json!({"kind":"reserve","amount":amount,"scope":{"department":"dept","project":"news","employee":"writer","root":"original"}}),
        )
    };
    expect(&first, M::POST, &path, &owner, hold("child", 70), 200).await;
    let quote = post(
        "offer",
        json!({"kind":"quote","reservation":"child","backend":"before","amount":60}),
    );
    let offer = expect(&second, M::POST, &path, &delegated(), quote.clone(), 200).await;
    assert_eq!(
        offer["balance"],
        json!({"spent":0,"held":70,"available":130})
    );
    assert_eq!(
        offer,
        expect(&first, M::POST, &path, &owner, quote, 200).await
    );
    for (key, backend, unit) in [
        ("u1", "before", "token"),
        ("u2", "after", "second"),
        ("u3", "after", "unknown"),
    ] {
        let input = post(
            key,
            json!({"kind":"usage","reservation":"child","backend":backend,"unit":unit,"quantity":2}),
        );
        let used = expect(&first, M::POST, &path, &owner, input.clone(), 200).await;
        assert_eq!(used["balance"], offer["balance"]);
        assert_eq!(
            used,
            expect(&second, M::POST, &path, &delegated(), input, 200).await
        );
    }
    expect(
        &second,
        M::POST,
        &path,
        &delegated(),
        hold("sibling", 31),
        409,
    )
    .await;
    let rate = |num: u32, period: u32, source: &str| json!({"currency":"USD","original":81,"period":period,"numerator":num,"denominator":2,"source":source});
    let invoice = |amount: i64| {
        post(
            "bill",
            json!({"kind":"settle","amount":amount,"reservation":"child","rate":rate(3,202702,"bank-a")}),
        )
    };
    expect(&first, M::POST, &path, &owner, invoice(121), 400).await;
    let paid = expect(&second, M::POST, &path, &delegated(), invoice(122), 200).await;
    assert_eq!(
        paid["balance"],
        json!({"held":0,"spent":122,"available":78})
    );
    let revise = |key: &str, previous: &str, num: u32| {
        post(
            key,
            json!({"kind":"revalue","invoice":"bill","previous":previous,"rate":rate(num,202703,key)}),
        )
    };
    let adj = expect(
        &first,
        M::POST,
        &path,
        &owner,
        revise("fx-b", "bill", 4),
        200,
    )
    .await;
    assert_eq!(adj["costDelta"], 40);
    assert_eq!(
        adj,
        expect(
            &second,
            M::POST,
            &path,
            &delegated(),
            revise("fx-b", "bill", 4),
            200
        )
        .await
    );
    expect(
        &second,
        M::POST,
        &path,
        &delegated(),
        revise("stale", "bill", 5),
        409,
    )
    .await;
    let refund = |key: &str, invoice: &str, amount: i64| {
        post(
            key,
            json!({"kind":"refund","invoice":invoice,"amount":amount}),
        )
    };
    expect(
        &second,
        M::POST,
        &path,
        &delegated(),
        refund("wrong", "fx-b", 1),
        409,
    )
    .await;
    expect(
        &first,
        M::POST,
        &path,
        &owner,
        refund("credit", "bill", 90),
        200,
    )
    .await;
    expect(
        &first,
        M::POST,
        &path,
        &owner,
        revise("below", "fx-b", 2),
        409,
    )
    .await;
    let down = expect(
        &first,
        M::POST,
        &path,
        &owner,
        revise("fx-c", "fx-b", 3),
        200,
    )
    .await;
    assert_eq!(down["costDelta"], -40);
    expect(
        &first,
        M::POST,
        &path,
        &owner,
        refund("too-much", "bill", 33),
        409,
    )
    .await;
    let last = expect(
        &second,
        M::POST,
        &path,
        &delegated(),
        refund("final", "bill", 32),
        200,
    )
    .await;
    assert_eq!(last["balance"], json!({"held":0,"spent":0,"available":200}));
    assert_eq!(
        paid,
        expect(&first, M::POST, &path, &owner, invoice(122), 200).await
    );
    let month = format!("{path}?period=202701");
    let journal = expect(&first, M::GET, &month, &owner, Value::Null, 200).await;
    assert_eq!(journal["revision"], 11);
    assert_eq!(journal["receipts"][6], paid);
    assert_eq!(
        journal,
        expect(&second, M::GET, &month, &delegated(), Value::Null, 200).await
    );
    assert_eq!(
        expect(
            &first,
            M::GET,
            &format!("{path}?period=202702"),
            &owner,
            Value::Null,
            200
        )
        .await["revision"],
        0
    );
    first.store.db.drop().await.unwrap();
}

async fn pause_before_supply_write(
    app: &App,
    other: &App,
    path: &str,
    h: &HeaderMap,
    command: Value,
    boundary: &'static tokio::task::LocalKey<Arc<(tokio::sync::Notify, tokio::sync::Notify)>>,
) {
    let before = expect(app, M::GET, path, h, Value::Null, 200).await;
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let late = boundary.scope(
        race.clone(),
        call(
            other,
            M::POST,
            path,
            proxy(FOUNDER, "account:read"),
            command.clone(),
        ),
    );
    tokio::pin!(late);
    tokio::select! {
        _=race.0.notified()=>{},
        (s,_,b)=&mut late=>panic!("expected a valid pending change, got {s} {b}"),
    }
    let states = app.store.durable_collection("orbitLifecycle");
    let id = doc! {"issuer":ISSUER,"organization":A,"year":0_i64};
    let stop = doc! {"_id":&id,"revision":1_i64,"records":{"mode":"paused","resumed":0_i64}};
    states.insert_one(stop.clone()).await.unwrap();
    assert_eq!(
        states.find_one(doc! {"_id":&id}).await.unwrap(),
        Some(stop.clone())
    );
    assert_eq!(before, expect(app, M::GET, path, h, Value::Null, 200).await);
    race.1.notify_one();
    let (code, _, body) = late.await;
    let after = expect(app, M::GET, path, h, Value::Null, 200).await;
    println!(
        "supply across pause {} {code} r{} -> r{}",
        command["change"]["kind"], before["revision"], after["revision"]
    );
    assert_eq!(code, 409);
    assert_eq!(body["error"], "company_paused");
    assert_eq!(before, after);
    assert_eq!(states.find_one(doc! {"_id":&id}).await.unwrap(), Some(stop));
    states
        .update_one(
            doc! {"_id":&id},
            doc! {"$set":{"records.mode":"active","revision":2_i64}},
        )
        .await
        .unwrap();
    let receipt = expect(app, M::POST, path, h, command.clone(), 200).await;
    states
        .update_one(
            doc! {"_id":&id},
            doc! {"$set":{"records.mode":"paused","revision":3_i64}},
        )
        .await
        .unwrap();
    assert_eq!(
        receipt,
        expect(
            other,
            M::POST,
            path,
            &proxy(FOUNDER, "account:read"),
            command,
            200
        )
        .await
    );
    states.delete_one(doc! {"_id":id}).await.unwrap();
}

async fn simultaneous_supply_retry(
    app: &App,
    other: &App,
    path: &str,
    h: &HeaderMap,
    command: Value,
) {
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let first = crate::companies::SUPPLY_STAGED.scope(
        race.clone(),
        call(app, M::POST, path, h.clone(), command.clone()),
    );
    tokio::pin!(first);
    tokio::select! {
        _ = race.0.notified()=>{},
        result = &mut first => panic!("first command never staged {result:?}"),
    }
    let retry = Arc::new(tokio::sync::Notify::new());
    let duplicate = crate::companies::SUPPLY_CONTENDED.scope(
        retry.clone(),
        call(
            other,
            M::POST,
            path,
            proxy(FOUNDER, "account:read"),
            command.clone(),
        ),
    );
    tokio::pin!(duplicate);
    tokio::select! {
        _ = retry.notified()=>{},
        result = &mut duplicate=>panic!("peer returned before first commit {result:?}"),
    }
    race.1.notify_one();
    let (saved, second) = tokio::join!(first, duplicate);
    println!(
        "supply duplicate {} first={} peer={} result={}",
        command["change"]["kind"], saved.0, second.0, second.2["error"]
    );
    assert_eq!(saved.0, 200);
    assert_eq!(second.0, 200);
    assert_eq!(saved.2, second.2);
    let mut changed = command.clone();
    changed["expectedRevision"] = saved.2["revision"].clone();
    expect(
        other,
        M::POST,
        path,
        &proxy(FOUNDER, "account:read"),
        changed,
        409,
    )
    .await;
    let book = expect(app, M::GET, path, h, Value::Null, 200).await;
    assert_eq!(book["revision"], saved.2["revision"]);
    assert_eq!(
        book["history"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["input"]["requestId"] == command["requestId"])
            .count(),
        1
    );
}

use super::*;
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
    revoked: bool,
    unavailable: bool,
    renamed: bool,
    inactive: bool,
}

fn subject(h: &HeaderMap) -> &'static str {
    if h["authorization"] == format!("Bearer {}", grant(ISSUER, GUEST)) {
        GUEST
    } else {
        FOUNDER
    }
}

async fn authority(state: Arc<Mutex<Authority>>) -> MockServer {
    let directory = state.clone();
    let membership = state.clone();
    let profile = state.clone();
    MockServer::start(Router::new()
        .route("/keys", get(jwks))
        .route("/oauth/userinfo", get(move |h: HeaderMap| async move { Json(json!({"sub":subject(&h)})) }))
        .route("/api/v1/users/me", get(move || {
            let active = !profile.lock().unwrap().inactive;
            async move {
                Json(json!({"id":FOUNDER,"user_type":"person","is_active":active,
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
        .route("/api/v1/orgs", get(move |h: HeaderMap| {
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
                let state = membership.lock().unwrap();
                if state.unavailable { return StatusCode::SERVICE_UNAVAILABLE.into_response(); }
                assert_eq!(subject(&h), user);
                let role = match (user.as_str(), org.as_str()) {
                    (FOUNDER, A | B) => "admin",
                    (FOUNDER, C) => "member",
                    (GUEST, A) => "viewer",
                    (_, OUTSIDE) => return StatusCode::NOT_FOUND.into_response(),
                    _ => return StatusCode::FORBIDDEN.into_response(),
                };
                let revoked = (state.revoked && org == A && user == FOUNDER).then_some("now");
                Json(json!({"user_id":user,"role":role,"revoked_at":revoked,"membership_id":"m",
                    "scope_source":"role","allowed_service_ids":null,
                    "effective_allowed_service_ids":[],"created_at":"then"})).into_response()
            }
        }))
    ).await
}

async fn replica(server: &MockServer, db: &str) -> App {
    let mut env = settings();
    env.insert(
        "MONGODB_URI".into(),
        std::env::var("TEST_MONGODB_URI").unwrap(),
    );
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

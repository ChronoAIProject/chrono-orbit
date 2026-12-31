use super::*;
use crate::blueprint::tests::{graph, scenario};
use axum::extract::Path;

const ISSUER: &str = "https://issuer.example";
const ACCOUNT: &str = "80000000-0000-4000-8000-000000000001";
const SERVICE: &str = "80000000-0000-4000-8000-000000000002";
const ORG: &str = "80000000-0000-4000-8000-000000000003";
const OTHER: &str = "80000000-0000-4000-8000-000000000004";

fn proxy() -> HeaderMap {
    proxy_until(now() + 60)
}

fn proxy_until(expires: u64) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-nyxid-identity-token",
        signed(&json!({
            "iss":ISSUER,"aud":ORIGIN,"sub":ACCOUNT,"exp":expires,"iat":expires-60,
            "jti":ObjectId::new().to_hex(),"nyx_service_id":SERVICE
        }))
        .parse()
        .unwrap(),
    );
    headers.insert(
        "x-nyxid-delegation-token",
        signed(&json!({
            "iss":ISSUER,"aud":ISSUER,"sub":ACCOUNT,"exp":now()+60,"iat":now(),
            "token_type":"access","delegated":true,"delegation_origin":"service",
            "act":{"sub":"studio"},"scope":"account:read"
        }))
        .parse()
        .unwrap(),
    );
    headers
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_company_authorization_and_receipts_match_across_both_channels() {
    let role = Arc::new(Mutex::new("admin"));
    let provider = MockServer::start(Router::new()
        .route("/keys", get(jwks))
        .route("/oauth/userinfo", get(|| async { Json(json!({"sub":ACCOUNT})) }))
        .route("/api/v1/users/me", get(|| async {
            Json(json!({"id":ACCOUNT,"user_type":"person","is_active":true,
                "email":"synthetic@example.test","email_verified":true,"mfa_enabled":true,"has_password":false,
                "is_admin":false,"is_operator":false,"role":"user","created_at":"then","updated_at":"now",
                "capabilities":{"billing_available":false,"create_feature_flags":false,"enabled_features":[],
                    "manage_all_feature_flags":false,"manage_catalog":false,"manage_credit_grants":false,
                    "manage_tools":false,"read_admin_usage":false,"read_feature_flags":false},
                "profile_config":{"analytics":{"prompt_seen":false},"onboarding":{},
                    "security":{"skip_mfa_for_approved_sign_ins":false}}}))
        }))
        .route("/api/v1/orgs/{org}/members/{subject}/authorization", get({
            let role = role.clone();
            move |Path((org, subject)): Path<(String,String)>| {
                let role = *role.lock().unwrap();
                async move {
                    if org != ORG || subject != ACCOUNT {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(json!({"membership_id":"m","user_id":ACCOUNT,"role":role,"revoked_at":null,
                        "scope_source":"role","allowed_service_ids":null,"effective_allowed_service_ids":[],
                        "created_at":"then"})).into_response()
                }
            }
        }))).await;

    let mut env = settings();
    env.extend([
        ("NYXID_SERVICE_ID".into(), SERVICE.into()),
        ("NYXID_JWT_ISSUER".into(), ISSUER.into()),
        ("NYXID_JWT_AUDIENCE".into(), ORIGIN.into()),
        ("NYXID_JWKS_URL".into(), format!("{ISSUER}/keys")),
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("blueprint_channels_{}", ObjectId::new()),
        ),
    ]);
    let mut app = Application::new(defaults(), &env).await.unwrap();
    let state = Arc::get_mut(&mut app).unwrap();
    state.org_base = provider.url.clone();
    state
        .identity
        .test_key_url(provider.url.join("keys").unwrap());
    use_provider(state, &provider.url);
    let expires = now() + 600;
    let config = app.browser.as_ref().unwrap();
    app.store
        .grants()
        .await
        .unwrap()
        .insert_one(doc! {
            "_id":"g","subject":ACCOUNT,
            "ciphertext":config.seal(&format!("grant:{ACCOUNT}:g"), grant(ISSUER,ACCOUNT), expires),
            "expiresAt": DateTime::from_millis(expires as i64 * 1000),
        })
        .await
        .unwrap();

    let browser_headers = || browser(&app, ACCOUNT, Some("g".into()));
    let binding = format!("/api/v1/companies/{ORG}/bindings/80000000-0000-4000-8000-000000000005");
    expect(
        &app,
        M::PUT,
        &binding,
        &browser_headers(),
        json!({"issuer":ISSUER,"subject":ACCOUNT,"name":"Synthetic"}),
        200,
    )
    .await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let preview = format!("{root}/preview");
    let receipt = format!("{root}/operations/first");
    let input = json!({"expectedRevision":0,"change":{"kind":"draft","definition":graph()}});
    let mut admin = browser_headers();
    admin.insert("idempotency-key", "first".parse().unwrap());
    let mut agent = proxy();
    agent.insert("idempotency-key", "first".parse().unwrap());
    let browser_write = expect(&app, M::POST, &root, &admin, input.clone(), 200).await;
    let proxy_write = expect(&app, M::POST, &root, &agent, input.clone(), 200).await;
    assert_eq!(browser_write, proxy_write);
    assert_eq!(browser_write["revision"], 1);
    let mut changed = input.clone();
    changed["change"]["definition"]["objects"][0]["label"] = json!("Changed");
    // An idempotency key is reusable. A NyxID assertion is single use.
    expect(&app, M::POST, &root, &agent, changed.clone(), 401).await;
    let mut fresh = proxy();
    fresh.insert("idempotency-key", "first".parse().unwrap());
    for headers in [&admin, &fresh] {
        let conflict = expect(&app, M::POST, &root, headers, changed.clone(), 409).await;
        assert_eq!(conflict["error"], "idempotency_conflict");
    }
    let mut agent = proxy();
    agent.insert("idempotency-key", "publish".parse().unwrap());
    let publish = json!({"expectedRevision":1,"change":{"kind":"publish","draft":1}});
    let publication = expect(&app, M::POST, &root, &agent, publish, 200).await;
    assert_eq!(publication["version"], 2);
    let mut create = admin.clone();
    create.insert("idempotency-key", "record".parse().unwrap());
    let entry = json!({"expectedRevision":2,"change":{"kind":"create","version":2,
        "record":{"object":"brief","values":{"title":"Synthetic record"}}}});
    expect(&app, M::POST, &root, &create, entry, 200).await;
    let snapshot = expect(&app, M::GET, &root, &admin, Value::Null, 200).await;
    assert_eq!(snapshot["published"], 2);
    assert_eq!(snapshot["views"][0]["counts"], json!({"proposed":1}));
    assert_eq!(
        snapshot["views"][0]["rows"][0]["values"]["title"],
        "Synthetic record"
    );
    assert!(snapshot.get("operations").is_none());
    println!("blueprint view {}", snapshot["views"]);
    assert_eq!(
        snapshot,
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
    );
    for headers in [admin.clone(), proxy()] {
        assert_eq!(
            expect(&app, M::GET, &receipt, &headers, Value::Null, 200).await,
            browser_write
        );
    }
    let stored = app.store.durable_collection("orbitBlueprints");
    let before = stored.find_one(doc! {}).await.unwrap().unwrap();
    for mut headers in [admin.clone(), proxy()] {
        headers.insert("idempotency-key", "invalid".parse().unwrap());
        let mut invalid = input.clone();
        invalid["expectedRevision"] = json!(3);
        invalid["change"]["definition"]["objects"][0]["transitions"][0]["when"] =
            json!({"kind":"script"});
        let evidence = expect(&app, M::POST, &root, &headers, invalid, 422).await;
        assert_eq!(
            evidence["problems"][0]["path"],
            "/change/definition/objects/0/transitions/0/when/kind"
        );
        println!("blueprint rejected {evidence}");
        expect(
            &app,
            M::GET,
            &format!("{root}/operations/invalid"),
            &admin,
            Value::Null,
            404,
        )
        .await;
    }
    let good = expect(&app, M::POST, &preview, &admin, scenario(), 200).await;
    assert_eq!(
        good,
        expect(&app, M::POST, &preview, &proxy(), scenario(), 200).await
    );
    for (field, value, code) in [
        ("budgetMinor", json!(499), "over_budget"),
        ("reviewer", Value::Null, "reviewer_missing"),
        ("qualification", json!(false), "qualification_missing"),
        ("requestedPermissions", json!(["write"]), "scope_too_broad"),
        ("estimatedMinor", Value::Null, "cost_unknown"),
    ] {
        let mut rejected = scenario();
        rejected[field] = value;
        let bad = expect(&app, M::POST, &preview, &admin, rejected.clone(), 200).await;
        assert_eq!(bad["status"], "rejected");
        assert_eq!(bad["problems"][0]["code"], code);
        assert_eq!(
            bad,
            expect(&app, M::POST, &preview, &proxy(), rejected, 200).await
        );
        println!("blueprint preview {bad}");
    }
    assert_eq!(stored.find_one(doc! {}).await.unwrap().unwrap(), before);
    assert_eq!(
        snapshot,
        expect(&app, M::GET, &root, &admin, Value::Null, 200).await
    );

    for (method, path, body) in [
        (M::GET, root.clone(), Value::Null),
        (M::POST, root.clone(), input),
        (M::POST, preview, scenario()),
        (M::GET, receipt, Value::Null),
    ] {
        *role.lock().unwrap() = "member";
        let denied = expect(&app, method.clone(), &path, &admin, body.clone(), 403).await;
        assert_eq!(
            denied,
            expect(&app, method.clone(), &path, &proxy(), body.clone(), 403).await
        );
        *role.lock().unwrap() = "admin";
        let foreign = path.replace(ORG, OTHER);
        let missing = expect(&app, method.clone(), &foreign, &admin, body.clone(), 404).await;
        assert_eq!(
            missing,
            expect(&app, method.clone(), &foreign, &proxy(), body.clone(), 404).await
        );
        let mut no_grant = proxy();
        no_grant.remove("x-nyxid-delegation-token");
        let mut expired_browser = browser_headers();
        let session = Session {
            user: User {
                subject: ACCOUNT.into(),
                name: None,
            },
            grant: Some("g".into()),
        };
        let expired = config.seal("session", session, now() - 120);
        expired_browser.insert(
            "cookie",
            format!("__Host-chrono-session={expired}").parse().unwrap(),
        );
        for headers in [
            HeaderMap::new(),
            no_grant,
            expired_browser,
            proxy_until(now() - 120),
        ] {
            expect(&app, method.clone(), &path, &headers, body.clone(), 401).await;
        }
        for mut headers in [admin.clone(), proxy()] {
            headers.insert("x-orbit-subject", OTHER.parse().unwrap());
            let error = expect(&app, method.clone(), &path, &headers, body.clone(), 409).await;
            assert_eq!(error["error"], "account_changed");
        }
    }
    assert_eq!(
        snapshot,
        expect(&app, M::GET, &root, &admin, Value::Null, 200).await
    );
    app.store.db.drop().await.unwrap();
}

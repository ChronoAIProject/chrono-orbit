use super::*;
use crate::blueprint::effect_tests::{Cut, Interruption, INTERRUPT};
use crate::blueprint::governance_tests::{document, R as REVIEWER};
use crate::blueprint::reporting_tests::TWO;
use crate::blueprint::settlement_tests::CHECK;
use crate::blueprint::tests::{graph, scenario};
use axum::extract::Path;

const ISSUER: &str = "https://issuer.example";
const ACCOUNT: &str = "80000000-0000-4000-8000-000000000001";
const SERVICE: &str = "80000000-0000-4000-8000-000000000002";
const ORG: &str = "80000000-0000-4000-8000-000000000003";
const OTHER: &str = "80000000-0000-4000-8000-000000000004";
const DESK_VISITOR: &str = "80000000-0000-4000-8000-000000000039";
const THIRD_HOLDER: &str = "80000000-0000-4000-8000-000000000040";

fn proxy() -> HeaderMap {
    proxy_until(now() + 60)
}

fn proxy_until(expires: u64) -> HeaderMap {
    proxy_as(ACCOUNT, expires)
}
fn scoped_delegation(subject: &str) -> String {
    let issued = now();
    signed(&json!({
        "iss":ISSUER,"aud":ISSUER,"sub":subject,"exp":issued+60,"iat":issued,
        "token_type":"access","delegated":true,"delegation_origin":"service",
        "act":{"sub":"studio"},"scope":"account:read"
    }))
}

// The mock provider verifies this request's issued token. Never default an
// unknown token to the creator or share a 60-second issue time across tests.
fn fixture_subject(h: &HeaderMap) -> Option<String> {
    use jsonwebtoken::{jwk::Jwk, Algorithm, DecodingKey, Validation};
    static KEY: LazyLock<DecodingKey> = LazyLock::new(|| {
        let public = Jwk::from_encoding_key(&SIGNER, Algorithm::RS256).unwrap();
        DecodingKey::from_jwk(&public).unwrap()
    });
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(&[ISSUER]);
    validation.set_issuer(&[ISSUER]);
    validation.leeway = 0;
    let bearer = h
        .get("authorization")?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?;
    let claims = jsonwebtoken::decode::<Value>(bearer, &KEY, &validation)
        .ok()?
        .claims;
    claims["sub"].as_str().map(str::to_owned)
}
fn proxy_as(subject: &str, expires: u64) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-nyxid-identity-token",
        signed(&json!({
            "iss":ISSUER,"aud":ORIGIN,"sub":subject,"exp":expires,"iat":expires-60,
            "jti":ObjectId::new().to_hex(),"nyx_service_id":SERVICE
        }))
        .parse()
        .unwrap(),
    );
    headers.insert(
        "x-nyxid-delegation-token",
        scoped_delegation(subject).parse().unwrap(),
    );
    headers
}

type Calls = Arc<Mutex<Vec<(M, String)>>>;
type Writes = Arc<Mutex<Vec<String>>>;
async fn bound(
    uri: String,
) -> (
    App,
    MockServer,
    Arc<Mutex<&'static str>>,
    Calls,
    Writes,
    Arc<tokio::sync::Notify>,
) {
    bound_with(uri, crate::Settings::default(), None).await
}
async fn bound_with(
    uri: String,
    extra: crate::Settings,
    guild: Option<url::Url>,
) -> (
    App,
    MockServer,
    Arc<Mutex<&'static str>>,
    Calls,
    Writes,
    Arc<tokio::sync::Notify>,
) {
    let role = Arc::new(Mutex::new("admin"));
    let calls: Calls = Arc::default();
    let observed = calls.clone();
    let reviewer_grant = grant(ISSUER, REVIEWER);
    let checker_grant = grant(ISSUER, CHECK);
    let provider = MockServer::start(Router::new()
        .route("/keys", get(jwks))
        .route("/oauth/userinfo", get(|h:HeaderMap| async move {
            let subject=fixture_subject(&h).ok_or(StatusCode::UNAUTHORIZED)?;
            Ok::<_,StatusCode>(Json(json!({"sub":subject})))
        }))
        .route("/api/v1/users/me", get(|h:HeaderMap| async move {
            let subject=fixture_subject(&h).ok_or(StatusCode::UNAUTHORIZED)?;
            Ok::<_,StatusCode>(Json(json!({"id":subject,"user_type":"person","is_active":true,
                "email":"synthetic@example.test","email_verified":true,"mfa_enabled":true,"has_password":false,
                "is_admin":false,"is_operator":false,"role":"user","created_at":"then","updated_at":"now",
                "capabilities":{"billing_available":false,"create_feature_flags":false,"enabled_features":[],
                    "manage_all_feature_flags":false,"manage_catalog":false,"manage_credit_grants":false,
                    "manage_tools":false,"read_admin_usage":false,"read_feature_flags":false},
                "profile_config":{"analytics":{"prompt_seen":false},"onboarding":{},
                    "security":{"skip_mfa_for_approved_sign_ins":false}}})))
        }))
        .route("/api/v1/orgs/{org}/members/{subject}/authorization", get({
            let role = role.clone();
            move |Path((org, subject)): Path<(String,String)>| {
                let role = {
                    let mut current=role.lock().unwrap();
                    match (*current,org.as_str()) {
                        ("last-admin-request",ORG) => { *current="member"; "admin" }
                        ("last-before-removal",ORG) => { *current="removed"; "admin" }
                        ("last-before-outage",ORG) => { *current="outage"; "admin" }
                        ("lead-revoked",ORG) if subject==ACCOUNT => "removed",
                        ("deputy-revoked",ORG) if subject==CHECK => "removed",
                        ("lead-revoked"|"deputy-revoked",ORG) => "admin",
                        ("removed"|"outage",TWO) => "admin",
                        _ => *current,
                    }
                };
                async move {
                    if role=="outage" {return StatusCode::SERVICE_UNAVAILABLE.into_response();}
                    if role=="removed" || (org != ORG && org!=TWO) || (org==TWO && role=="peer-revoked") || !matches!(subject.as_str(), ACCOUNT|REVIEWER|CHECK|DESK_VISITOR|THIRD_HOLDER) {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    let revoked = role == "revoked" && subject == ACCOUNT;
                    let role = if revoked { "admin" } else { role };
                    Json(json!({"membership_id":"m","user_id":subject,"role":if subject==DESK_VISITOR {"viewer"}else if role=="editorial-team" || role=="sales-team" && (subject==ACCOUNT || subject==REVIEWER) {"admin"}else if subject!=ACCOUNT || role=="peer-revoked" {"member"}else{role},"revoked_at":revoked.then_some("2026-01-01T00:00:00Z"),
                        "scope_source":"role","allowed_service_ids":null,"effective_allowed_service_ids":[],
                        "created_at":"then"})).into_response()
                }
            }
        })).layer(axum::middleware::from_fn(move |req:Request<Body>,next:axum::middleware::Next|{
            observed.lock().unwrap().push((req.method().clone(),req.uri().path().to_owned()));
            next.run(req)
        }))).await;

    let database = format!("blueprint_channels_{}", ObjectId::new());
    let (app, writes, subscribed) = channel_app(uri, database, extra, guild, &provider).await;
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

    app.store
        .grants()
        .await
        .unwrap()
        .insert_one(doc! {
            "_id":"review","subject":REVIEWER,
            "ciphertext":config.seal(&format!("grant:{REVIEWER}:review"),reviewer_grant,expires),
            "expiresAt":DateTime::from_millis(expires as i64*1000)
        })
        .await
        .unwrap();
    app.store
        .grants()
        .await
        .unwrap()
        .insert_one(doc! {
            "_id":"check","subject":CHECK,
            "ciphertext":config.seal(&format!("grant:{CHECK}:check"),checker_grant,expires),
            "expiresAt":DateTime::from_millis(expires as i64*1000)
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
    (app, provider, role, calls, writes, subscribed)
}

// Reconnect without rebinding the company, reseeding grants or sharing a Mongo client.
async fn channel_app(
    uri: String,
    database: String,
    extra: crate::Settings,
    guild: Option<url::Url>,
    provider: &MockServer,
) -> (App, Writes, Arc<tokio::sync::Notify>) {
    use mongodb::{
        event::{command::CommandEvent, EventHandler},
        options::ClientOptions,
        Client,
    };
    let mut env = settings();
    env.extend(extra);
    env.extend([
        ("NYXID_SERVICE_ID".into(), SERVICE.into()),
        ("NYXID_JWT_ISSUER".into(), ISSUER.into()),
        ("NYXID_JWT_AUDIENCE".into(), ORIGIN.into()),
        ("NYXID_JWKS_URL".into(), format!("{ISSUER}/keys")),
        ("MONGODB_URI".into(), uri),
        ("MONGODB_DATABASE".into(), database),
    ]);
    let mut app = Application::new(defaults(), &env).await.unwrap();
    let state = Arc::get_mut(&mut app).unwrap();
    let writes: Writes = Arc::default();
    let seen = writes.clone();
    let subscribed = Arc::new(tokio::sync::Notify::new());
    let event_signal = subscribed.clone();
    let mut options = ClientOptions::parse(&env["MONGODB_URI"]).await.unwrap();
    options.command_event_handler = Some(EventHandler::callback(move |event: CommandEvent| {
        if let CommandEvent::Started(started) = event {
            if started.command_name == "getMore"
                && matches!(started.command.get_str("collection"), Ok("orbitBlueprints"))
            {
                event_signal.notify_one();
            }
            if matches!(
                started.command_name.as_str(),
                "insert" | "update" | "delete" | "findAndModify" | "bulkWrite"
            ) {
                seen.lock().unwrap().push(
                    started
                        .command
                        .get_str(&started.command_name)
                        .unwrap_or("unknown")
                        .into(),
                );
            }
        }
    }));
    state.store.db = Client::with_options(options)
        .unwrap()
        .database(&env["MONGODB_DATABASE"]);
    state.guild_origin = guild;
    state.org_base = provider.url.clone();
    state
        .identity
        .test_key_url(provider.url.join("keys").unwrap());
    use_provider(state, &provider.url);
    (app, writes, subscribed)
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_company_authorization_and_receipts_match_across_both_channels() {
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let config = app.browser.as_ref().unwrap();
    let browser_headers = || browser(&app, ACCOUNT, Some("g".into()));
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
        (M::GET, format!("{root}/plans/1"), Value::Null),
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

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_replays_recorded_codex_turns_through_browser_and_proxy() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let guild_calls = Arc::new(AtomicUsize::new(0));
    let observed = guild_calls.clone();
    let guild = MockServer::start(Router::new().fallback(move || {
        observed.fetch_add(1, Ordering::SeqCst);
        async { StatusCode::FORBIDDEN }
    }))
    .await;
    let (app, _provider, _, calls, writes, _) = bound_with(
        std::env::var("TEST_MONGODB_URI").unwrap(),
        Default::default(),
        Some(guild.url.clone()),
    )
    .await;
    let admin = browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let stored = app.store.durable_collection("orbitBlueprints");
    let cases: Vec<Value> = serde_json::from_str(include_str!("blueprint_plans.json")).unwrap();
    assert_eq!(cases.len(), 3);
    let claim = "123456789012abcdef123456";
    let mut prior = Value::Null;
    for (i, case) in cases.iter().enumerate() {
        let id = i * 3 + 1;
        let job = format!("{root}/plans/{id}");
        let counts = &case["counts"];
        let request = &case["input"]["job"]["request"];
        assert_eq!(request["goal"], cases[0]["input"]["job"]["request"]["goal"]);
        assert_eq!(request["mode"], ["blank", "template", "dialogue"][i]);
        let complete = json!({"kind":"completePlan","id":id,"claim":claim,"model":counts["model"],
            "usage":{"turns":counts["turns"],"tools":counts["tools"].as_array().unwrap().len(),
                "inputTokens":counts["usage"][0]["input_tokens"],"outputTokens":counts["usage"][0]["output_tokens"]},
            "outline":case["outline"]});
        for (offset, change) in [
            json!({"kind":"requestPlan","request":request}),
            json!({"kind":"claimPlan","id":id,"claim":claim}),
            complete,
        ]
        .into_iter()
        .enumerate()
        {
            let mut a = admin.clone();
            let mut b = proxy();
            let key = format!("plan-{id}-{offset}");
            for h in [&mut a, &mut b] {
                h.insert("idempotency-key", key.parse().unwrap());
            }
            let mut command = json!({"expectedRevision":id+offset-1,"change":change});
            let receipt = expect(&app, M::POST, &root, &a, command.clone(), 200).await;
            assert_eq!(receipt["revision"], id + offset);
            assert_eq!(
                receipt,
                expect(&app, M::POST, &root, &b, command.clone(), 200).await
            );
            assert_eq!(
                receipt,
                expect(
                    &app,
                    M::GET,
                    &format!("{root}/operations/{key}"),
                    &proxy(),
                    Value::Null,
                    200
                )
                .await
            );
            command["expectedRevision"] = json!(100);
            assert_eq!(
                expect(&app, M::POST, &root, &a, command, 409).await["error"],
                "idempotency_conflict"
            );
            let work = expect(&app, M::GET, &job, &admin, Value::Null, 200).await;
            assert_eq!(
                work,
                expect(&app, M::GET, &job, &proxy(), Value::Null, 200).await
            );
            assert_eq!(work["job"]["request"], *request);
            assert_eq!(work["baseline"], case["input"]["baseline"]);
            assert_eq!(work["objects"], case["input"]["objects"]);
            assert_eq!(
                work["job"]["result"],
                if offset == 2 {
                    json!(id + 2)
                } else {
                    Value::Null
                }
            );
            if offset == 1 {
                let mut replay = proxy();
                replay.insert("idempotency-key", "already-claimed".parse().unwrap());
                assert_eq!(
                    expect(
                        &app,
                        M::POST,
                        &root,
                        &replay,
                        json!({"expectedRevision":id+1,
                    "change":{"kind":"claimPlan","id":id,"claim":claim}}),
                        409
                    )
                    .await["error"],
                    "plan_claimed"
                );
            }
        }
        let snapshot = expect(&app, M::GET, &root, &admin, Value::Null, 200).await;
        assert_eq!(snapshot["published"], Value::Null);
        assert_eq!(snapshot["pendingPlans"], json!([]));
        let version = &snapshot["versions"][i];
        let plan = &version["plan"];
        assert_eq!(version["revision"], id + 2);
        assert_eq!(plan["generator"], ACCOUNT);
        assert_eq!(plan["outline"], case["outline"]);
        assert_eq!(plan["model"], counts["model"]);
        assert_eq!(plan["request"], *request);
        let changes: Vec<_> = plan["outline"]
            .as_object()
            .unwrap()
            .keys()
            .filter(|k| prior[*k] != plan["outline"][*k])
            .collect();
        assert!(!changes.is_empty());
        println!(
            "blueprint generation {}",
            json!({"version":version,"changed":changes})
        );
        prior = plan["outline"].clone();
        let goal = &request["goal"];
        let scenario = json!({"definition":version["definition"],"sample":plan["sample"],
            "budgetMinor":goal["budgetMinor"],"estimatedMinor":goal["maxMinor"],"reviewer":goal["reviewer"],
            "qualification":goal["qualification"],"allowedPermissions":goal["allowedPermissions"],
            "requestedPermissions":goal["requestedPermissions"],"stepLimit":8});
        let original = stored.find_one(doc! {}).await.unwrap().unwrap();
        // The verifier retains the original Mongo client from Application::new.
        // The business command observer cannot count its single-use proxy claims.
        let claims = app.store.durable_collection("nyxAssertionClaims");
        let previous_claims = claims.count_documents(doc! {}).await.unwrap();
        calls.lock().unwrap().clear();
        assert!(std::mem::take(&mut *writes.lock().unwrap())
            .iter()
            .any(|name| name == "orbitBlueprints"));
        for (field, value, result) in [
            ("budgetMinor", json!(2999), "over_budget"),
            ("reviewer", Value::Null, "reviewer_missing"),
            ("qualification", json!(false), "qualification_missing"),
            ("requestedPermissions", json!(["write"]), "scope_too_broad"),
            ("estimatedMinor", Value::Null, "cost_unknown"),
            ("stepLimit", json!(1), "timeout"),
            ("stepLimit", json!(8), "completed"),
        ] {
            let mut scenario = scenario.clone();
            scenario[field] = value;
            let preview = format!("{root}/preview");
            let answer = expect(&app, M::POST, &preview, &admin, scenario.clone(), 200).await;
            assert_eq!(answer["estimatedMinor"], scenario["estimatedMinor"]);
            assert_eq!(
                answer,
                expect(&app, M::POST, &preview, &proxy(), scenario, 200).await
            );
            let n = match result {
                "completed" => [6, 6, 8][i],
                "timeout" => 1,
                _ => {
                    let path = if field == "budgetMinor" {
                        "/estimatedMinor".to_owned()
                    } else {
                        format!("/{field}")
                    };
                    assert_eq!(answer["problems"], json!([{"path":path,"code":result}]));
                    assert_eq!(answer["status"], "rejected");
                    0
                }
            };
            if n > 0 {
                assert_eq!(answer["status"], result);
            }
            let mut trace = vec!["start".to_string()];
            trace.extend((1..=n).map(|k| format!("stage_{k}")));
            assert_eq!(answer["trace"], json!(trace));
            println!(
                "blueprint trace {}",
                json!({"version":id+2,"outcome":answer})
            );
        }
        let observed = std::mem::take(&mut *calls.lock().unwrap());
        let unexpected = observed
            .iter()
            .filter(|(m, path)| {
                m != M::GET
                    || !matches!(
                        path.as_str(),
                        "/keys" | "/oauth/userinfo" | "/api/v1/users/me"
                    ) && !path.ends_with("/authorization")
            })
            .count();
        assert!(!observed.is_empty());
        assert_eq!(unexpected, 0, "{observed:?}");
        let after = stored.find_one(doc! {}).await.unwrap().unwrap();
        assert_eq!(original, after);
        let writes = std::mem::take(&mut *writes.lock().unwrap());
        let business_writes = writes
            .iter()
            .filter(|name| name.as_str() != "nyxAssertionClaims")
            .count();
        assert_eq!(business_writes, 0, "{writes:?}");
        let current_claims = claims.count_documents(doc! {}).await.unwrap();
        assert_eq!(current_claims, previous_claims + 7);
        let received = guild_calls.load(Ordering::SeqCst);
        assert_eq!(received, 0);
        println!(
            "blueprint counts {}",
            json!({"version":id+2,"providerCalls":observed.len(),
            "unexpectedProviderCalls":unexpected,"businessWrites":business_writes,"guildCalls":received,
            "replayWrites":current_claims-previous_claims,"documentChanged":original!=after})
        );
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI replica set"]
async fn blueprint_plan_wait_ends_with_browser_session_without_a_draft() {
    use crate::blueprint::plan_tests::proposal;
    for expiry in [false, true] {
        let (app, _provider, _, _, _, subscribed) = bound(funded_uri()).await;
        let web = browser(&app, ACCOUNT, Some("g".into()));
        let root = format!("/api/v1/companies/{ORG}/blueprint");
        let requested = expect(
            &app,
            M::POST,
            &root,
            &keyed(web.clone(), "pending"),
            json!({"expectedRevision":0,"change":proposal("blank", None, None)}),
            200,
        )
        .await;
        assert_eq!(requested["revision"], 1);
        let path = format!("{root}/plans/1");
        let watch = format!("{path}?wait=true");
        let original = expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await;
        assert!(original["job"]["result"].is_null());
        if expiry {
            let deadline = DateTime::from_millis(DateTime::now().timestamp_millis() + 3000);
            let changed = app
                .store
                .grants()
                .await
                .unwrap()
                .update_one(
                    doc! {"subject":ACCOUNT},
                    doc! {"$set":{"expiresAt":deadline}},
                )
                .await
                .unwrap();
            assert_eq!(changed.modified_count, 1);
        }
        let end = async {
            subscribed.notified().await;
            println!("plan wait active expiry={expiry}");
            if !expiry {
                expect(
                    &app,
                    M::POST,
                    "/api/auth/nyxid/logout",
                    &web,
                    Value::Null,
                    200,
                )
                .await;
                println!("plan wait logout committed");
            }
        };
        let result = tokio::time::timeout(std::time::Duration::from_secs(8), async {
            tokio::join!(call(&app, M::GET, &watch, web.clone(), Value::Null), end)
        })
        .await;
        // The executor did not submit anything. A fresh personal assertion can still read the job.
        let unchanged = expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await;
        assert_eq!(original, unchanged);
        expect(&app, M::GET, &path, &web, Value::Null, 401).await;
        app.store.db.drop().await.unwrap();
        let ((status, _, error), ()) =
            result.expect("wait still pending after browser session ended");
        println!("plan wait expiry={expiry} {status} {error}");
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(error["error"], "organization_sign_in_required");
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI backed by a replica set"]
async fn blueprint_one_wait_reads_the_committed_draft_and_rechecks_current_role() {
    use crate::blueprint::plan_tests::{answer, proposal};
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let (app, _provider, role, _, _, subscribed) = bound(uri).await;
    let admin = browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let plan = discovered_path(&app, "get", "getOrbitPlan")
        .await
        .replace("{organization}", ORG);
    let commit = |revision: usize, change: Value| {
        let mut h = proxy();
        h.insert(
            "idempotency-key",
            format!("stream-{revision}").parse().unwrap(),
        );
        let app = &app;
        let root = &root;
        async move {
            expect(
                app,
                M::POST,
                root,
                &h,
                json!({"expectedRevision":revision,"change":change}),
                200,
            )
            .await
        }
    };
    let second = format!("/api/v1/companies/{TWO}/blueprint");
    expect(
        &app,
        M::PUT,
        &format!("/api/v1/companies/{TWO}/bindings/{OTHER}"),
        &admin,
        json!({"issuer":ISSUER,"subject":ACCOUNT,"name":"Synthetic"}),
        200,
    )
    .await;
    for (id, status, transition) in [
        (1, 200, "admin"),
        (4, 403, "last-admin-request"),
        (7, 503, "last-before-outage"),
        (10, 404, "last-before-removal"),
    ] {
        *role.lock().unwrap() = "admin";
        commit(id - 1, proposal("blank", None, None)).await;
        commit(
            id,
            json!({"kind":"claimPlan","id":id,"claim":"0123456789abcdef01234567"}),
        )
        .await;
        let path = format!("{}?wait=true", plan.replace("{id}", &id.to_string()));
        assert_eq!(
            expect(&app, M::GET, &path, &proxy(), Value::Null, 400).await["error"],
            "immediate_read_required"
        );
        let receive = expect(&app, M::GET, &path, &admin, Value::Null, status);
        let complete = async {
            subscribed.notified().await;
            // Complete as the administrator, then revoke before the waiting browser reauthorizes.
            *role.lock().unwrap() = transition;
            let receipt = commit(id + 1, answer(id as i64)).await;
            assert_eq!(receipt["revision"], id + 2);
        };
        let (work, ()) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::join!(receive, complete)
        })
        .await
        .unwrap();
        if status != 200 {
            assert_eq!(
                work,
                json!({"error": match status {
                    403=>"forbidden", 404=>"not_found", _=>"organization_unavailable",
                }})
            );
            println!("blueprint subscription rejected {status} {work}");
        } else {
            assert_eq!(work["job"]["result"], id + 2);
            assert_eq!(
                work,
                expect(&app, M::GET, &path, &admin, Value::Null, 200).await
            );
            println!(
                "blueprint subscription confirmed revision {}",
                work["job"]["result"]
            );
        }
    }
    let hidden = expect(
        &app,
        M::GET,
        &root.replace(ORG, OTHER),
        &admin,
        Value::Null,
        404,
    )
    .await;
    for headers in [admin.clone(), proxy()] {
        assert_eq!(
            expect(&app, M::GET, &root, &headers, Value::Null, 404).await,
            hidden
        );
    }
    for mut headers in [admin.clone(), proxy()] {
        headers.insert("idempotency-key", "stream-0".parse().unwrap());
        let body = json!({"expectedRevision":0,"change":proposal("blank",None,None)});
        assert_eq!(
            expect(&app, M::POST, &root, &headers, body, 404).await,
            hidden
        );
    }
    let mut other = proxy();
    other.insert("idempotency-key", "stream-0".parse().unwrap());
    let body = json!({"expectedRevision":0,"change":proposal("blank",None,None)});
    let receipt = expect(&app, M::POST, &second, &other, body, 200).await;
    assert_eq!(receipt["revision"], 1);
    let plan = format!("{second}/plans/1");
    let retained = expect(&app, M::GET, &plan, &admin, Value::Null, 200).await;
    assert_eq!(
        retained,
        expect(&app, M::GET, &plan, &proxy(), Value::Null, 200).await
    );
    assert!(retained["job"]["result"].is_null());
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI replica set"]
async fn blueprint_clock_resubscribes_after_stream_invalidation_without_restarting_http() {
    use futures_util::TryStreamExt;
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let (app, _provider, _, _, _, subscribed) = bound(uri).await;
    let db = &app.store.db;
    db.create_collection("orbitBlueprints").await.unwrap();
    let rows = app.store.durable_collection("orbitBlueprints");
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let server = async {
        // Invalidate only the empty collection in this fresh test database. No API restart.
        subscribed.notified().await;
        rows.drop().await.unwrap();
        let mut writes = db
            .watch()
            .pipeline(vec![doc! {"$match":{
                "ns.coll":"orbitBlueprints", "fullDocument.revision":4
            }}])
            .await
            .unwrap();
        let mut graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
        graphs[7]["nodes"][0]["action"]["seconds"] = json!(1);
        let actions = [
            json!({"kind":"save","graph":graphs[7]}),
            json!({"kind":"publish","draft":1}),
            json!({"kind":"start","trigger":"manual","key":"reconnected","version":2,
                "input":{"amountMinor":1,"values":{"brief":"synthetic"}}}),
        ];
        for (i, action) in actions.into_iter().enumerate() {
            let mut h = browser(&app, ACCOUNT, Some("g".into()));
            h.insert("idempotency-key", format!("reconnect-{i}").parse().unwrap());
            let body = json!({"expectedRevision":i,"change":{"kind":"flow","action":action}});
            expect(&app, M::POST, &root, &h, body, 200).await;
        }
        writes.try_next().await.unwrap().unwrap();
        let read = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
        assert_eq!(read["revision"], 4);
        let runs = read["workflows"]["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0]["result"], false);
        assert_eq!(
            runs[0]["trace"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["outcome"] == "timeout")
                .count(),
            1
        );
    };
    let observed = tokio::time::timeout(
        std::time::Duration::from_secs(12),
        crate::blueprint::with_clock(&app, server),
    )
    .await;
    db.drop().await.unwrap();
    observed.expect("same HTTP process must commit a new durable timeout after invalidation");
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI replica set"]
async fn blueprint_flow_channels_lock_tenants_and_accept_only_verified_dispatches() {
    use crate::blueprint::{
        pending_dispatches, record_dispatch, Dispatch, DispatchReport, DispatchState,
    };
    use crate::companies::{authorize, CompanyAction};
    let (app, _provider, role, _, _, _) = bound(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
    )
    .await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let preview = format!("{root}/flows/preview");
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    let input = json!({"amountMinor":1,"values":{"brief":"synthetic"}});
    let sample = json!({"graph":graphs[9],"input":input,"events":[]});
    let a = expect(&app, M::POST, &preview, &admin(), sample.clone(), 200).await;
    assert_eq!(
        a,
        expect(&app, M::POST, &preview, &proxy(), sample.clone(), 200).await
    );
    assert_eq!(a["result"], Value::Null);
    assert_eq!(
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await["revision"],
        0
    );
    let actions = [
        json!({"kind":"save","graph":graphs[9]}),
        json!({"kind":"publish","draft":1}),
        json!({"kind":"start","trigger":"manual","key":"article","input":input,"version":2}),
    ];
    for (i, action) in actions.into_iter().enumerate() {
        let cmd = json!({"expectedRevision":i,"change":{"kind":"flow","action":action}});
        let mut out = vec![];
        for mut h in if i == 1 {
            [proxy(), admin()]
        } else {
            [admin(), proxy()]
        } {
            h.insert("idempotency-key", format!("flow-{i}").parse().unwrap());
            out.push(expect(&app, M::POST, &root, &h, cmd.clone(), 200).await);
        }
        assert_eq!(out[0], out[1]);
    }
    let member = authorize(&app, &admin(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    let pending: Vec<Dispatch> = pending_dispatches(&app, &member).await.unwrap();
    assert_eq!(pending.len(), 1);
    let item = &pending[0];
    assert_eq!(item.subject, ACCOUNT);
    assert_eq!(item.values["brief"], "synthetic");
    let report = DispatchReport {
        key: item.key.clone(),
        ticket: "synthetic-ticket".into(),
        state: DispatchState::Rejected,
        evidence: "review-1".into(),
    };
    for mut h in [admin(), proxy()] {
        h.insert("idempotency-key", "injected".parse().unwrap());
        expect(&app,M::POST,&root,&h,json!({"expectedRevision":3,"change":{"kind":"flow","action":{"kind":"recordDispatch","report":report}}}),422).await;
    }
    let (a, b) = tokio::join!(
        record_dispatch(&app, &member, report.clone()),
        record_dispatch(&app, &member, report.clone())
    );
    assert_eq!(a.unwrap(), b.unwrap());
    assert!(record_dispatch(
        &app,
        &member,
        DispatchReport {
            state: DispatchState::Completed,
            ..report
        }
    )
    .await
    .is_err());
    assert!(pending_dispatches(&app, &member).await.unwrap().is_empty());
    let snapshot = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
    assert_eq!(
        snapshot,
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
    );
    assert_eq!(snapshot["revision"], 4);
    assert_eq!(
        snapshot["workflows"]["runs"][0]["stack"][0]["step"],
        "revise"
    );
    for h in [admin(), proxy()] {
        expect(
            &app,
            M::POST,
            &preview.replace(ORG, OTHER),
            &h,
            sample.clone(),
            404,
        )
        .await;
    }
    *role.lock().unwrap() = "member";
    for h in [admin(), proxy()] {
        expect(&app, M::POST, &preview, &h, sample.clone(), 403).await;
    }
    let mut expired = admin();
    let cookie = app.browser.as_ref().unwrap().seal(
        "session",
        Session {
            user: User {
                subject: ACCOUNT.into(),
                name: None,
            },
            grant: Some("g".into()),
        },
        now() - 120,
    );
    expired.insert(
        "cookie",
        format!("__Host-chrono-session={cookie}").parse().unwrap(),
    );
    for h in [expired, proxy_until(now() - 120)] {
        expect(&app, M::POST, &preview, &h, sample.clone(), 401).await;
    }
    println!(
        "workflow dispatch channels {}",
        snapshot["workflows"]["runs"]
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_template_preview_and_stage_are_scoped_to_the_same_company_admin() {
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let path = format!("{root}/upgrades/preview");
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let plan = json!({"base":1,"local":2,"target":3,"choices":[]});
    for (i,change) in [
 json!({"kind":"template","action":{"kind":"import","definition":graph(),"source":"brief","release":"1"}}),
 json!({"kind":"publish","draft":1}),
 json!({"kind":"template","action":{"kind":"import","definition":graph(),"source":"brief","release":"2"}}),
 json!({"kind":"template","action":{"kind":"stage","plan":plan}}),
 json!({"kind":"template","action":{"kind":"activate","job":4}}),
 json!({"kind":"template","action":{"kind":"rollback","job":4}})
 ].into_iter().enumerate(){
 if i==3{
  let first=expect(&app,M::POST,&path,&admin(),plan.clone(),200).await;
  assert_eq!(first["affected"],0);assert_eq!(first,expect(&app,M::POST,&path,&proxy(),plan.clone(),200).await);
  for headers in [admin(),proxy()]{expect(&app,M::POST,&path.replace(ORG,OTHER),&headers,plan.clone(),404).await;}
  *role.lock().unwrap()="member";
  for headers in [admin(),proxy()]{expect(&app,M::POST,&path,&headers,plan.clone(),403).await;}
  *role.lock().unwrap()="admin";
  expect(&app,M::POST,&path,&proxy_until(now()-120),plan.clone(),401).await;
  expect(&app,M::POST,&path,&HeaderMap::new(),plan.clone(),401).await;
 }
 let cmd=json!({"expectedRevision":i,"change":change});
 let mut seen=vec![];
 for mut h in if i%2==0{[admin(),proxy()]}else{[proxy(),admin()]}{
    h.insert("idempotency-key",format!("template-{i}").parse().unwrap());
    seen.push(expect(&app,M::POST,&root,&h,cmd.clone(),200).await);
 }
 assert_eq!(seen[0],seen[1]);
 }
    let snapshot = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
    assert_eq!(
        snapshot,
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
    );
    assert_eq!(snapshot["published"], 6);
    assert_eq!(snapshot["templates"]["jobs"][0]["phase"], "reverted");
    println!("template channels {}", snapshot["templates"]);
    app.store.db.drop().await.unwrap();
}

fn keyed(mut headers: HeaderMap, key: &str) -> HeaderMap {
    headers.insert("idempotency-key", key.parse().unwrap());
    headers
}
fn flow_change(revision: i64, action: Value) -> Value {
    json!({"expectedRevision":revision,"change":{"kind":"flow","action":action}})
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_decisions_cross_channel_competing_answer_replay_and_revoke() {
    use crate::blueprint::decision_tests::{review, start_for_other, table_graph};
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let mut rule = review(false, false, 1);
    rule["verdict"]["seats"][0]["principal"] = json!(ACCOUNT);
    let graph = table_graph(json!([rule]));
    let path = format!("{root}/flows/preview");
    let sample =
        json!({"graph":graph,"input":{"amountMinor":100,"values":{"brief":"sample"}},"events":[]});
    let preview = expect(&app, M::POST, &path, &admin(), sample.clone(), 200).await;
    assert_eq!(
        preview,
        expect(&app, M::POST, &path, &proxy(), sample, 200).await
    );
    assert_eq!(preview["decisions"][0]["status"], "waiting");
    let save = flow_change(0, json!({"kind":"save","graph":graph}));
    expect(&app, M::POST, &root, &keyed(admin(), "draft"), save, 200).await;
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "publish"),
        flow_change(1, json!({"kind":"publish","draft":1})),
        200,
    )
    .await;
    let run = start_for_other(&app, ISSUER, ORG).await;
    let before = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
    let binding = &before["workflows"]["runs"][0]["decisions"][0]["binding"];
    let mut vote = flow_change(
        3,
        json!({"kind":"signal","run":run,"activation":1,"key":"vote","signal":{"kind":"decide","reply":{"binding":binding,"seat":0,"approved":true}}}),
    );
    let mut bad = vote.clone();
    bad["change"]["action"]["signal"]["reply"]["binding"]["amountMinor"] = json!(101);
    for h in [admin(), proxy()] {
        let e = expect(&app, M::POST, &root, &keyed(h, "bad"), bad.clone(), 409).await;
        assert_eq!(e["error"], "invalid_approval");
        println!("altered amount {e}");
    }
    for h in [admin(), proxy()] {
        expect(
            &app,
            M::POST,
            &root.replace(ORG, OTHER),
            &keyed(h, "other"),
            vote.clone(),
            404,
        )
        .await;
    }
    *role.lock().unwrap() = "member";
    for h in [admin(), proxy()] {
        expect(&app, M::POST, &root, &keyed(h, "denied"), vote.clone(), 403).await;
    }
    *role.lock().unwrap() = "admin";
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(
            &app,
            M::POST,
            &root,
            &keyed(h, "expired"),
            vote.clone(),
            401,
        )
        .await;
    }
    let (first, second) = tokio::join!(
        call(
            &app,
            M::POST,
            &root,
            keyed(admin(), "decision"),
            vote.clone()
        ),
        call(
            &app,
            M::POST,
            &root,
            keyed(proxy(), "decision"),
            vote.clone()
        )
    );
    assert_eq!(first.0, 200);
    assert_eq!(second.0, 200);
    assert_eq!(first.2, second.2);
    vote["expectedRevision"] = json!(4);
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "duplicate"),
        vote,
        409,
    )
    .await;
    let revoke = flow_change(4, json!({"kind":"revoke","run":run,"activation":1}));
    let first = expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "cancel"),
        revoke.clone(),
        200,
    )
    .await;
    assert_eq!(
        first,
        expect(&app, M::POST, &root, &keyed(admin(), "cancel"), revoke, 200).await
    );
    let after = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
    assert_eq!(
        after,
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
    );
    let result = &after["workflows"]["runs"][0]["decisions"][0];
    assert_eq!(result["status"], "revoked");
    assert_eq!(result["answers"].as_array().unwrap().len(), 1);
    println!("decision channels {result}");
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_effects_discovered_authorized_and_reconciled_on_both_channels() {
    use crate::blueprint::decision_tests::{row, table_graph};
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let api = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let (route, _) = api["paths"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, entry)| entry["post"]["operationId"] == "commitOrbitBlueprint")
        .unwrap();
    let root = route.replace("{organization}", ORG);
    for schema in [
        "EffectRequest",
        "EffectProof",
        "EffectIntent",
        "DecisionTable",
        "DecisionReply",
    ] {
        assert!(api["components"]["schemas"][schema].is_object(), "{schema}")
    }
    let mut graph = table_graph(json!([row("auto", "permit")]));
    graph["nodes"][0]["action"]["table"]["action"] = json!("simulate_publish");
    let mut run = Value::Null;
    for (i,action) in [
 json!({"kind":"save","graph":graph}),
 json!({"kind":"publish","draft":1}),
 json!({"kind":"start","version":2,"key":"brief","trigger":"manual","input":{"amountMinor":120,"values":{"brief":"synthetic"}}}),
 ].into_iter().enumerate(){
   let r=expect(&app,M::POST,&root,&keyed(admin(),&format!("effect-{i}")),flow_change(i as i64,action),200).await;
   run=r["instance"].clone()
 }
    let original = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
    println!("effect input {original}");
    let cmd = |v, request: Value| flow_change(v, json!({"kind":"effect","request":request}));
    let prepare = cmd(
        3,
        json!({"kind":"prepare","key":"external","owner":"legal","run":run}),
    );
    let execute = cmd(4, json!({"kind":"recover","key":"external"}));
    let correction = cmd(
        7,
        json!({"kind":"compensate","key":"external","reason":"update"}),
    );
    let finalize = cmd(8, json!({"kind":"recover","key":"external"}));
    for (i, operation) in [prepare, execute, correction, finalize]
        .into_iter()
        .enumerate()
    {
        let id = format!("operation-{i}");
        for h in [admin(), proxy()] {
            expect(
                &app,
                M::POST,
                &root.replace(ORG, OTHER),
                &keyed(h, &id),
                operation.clone(),
                404,
            )
            .await;
        }
        *role.lock().unwrap() = "member";
        for h in [admin(), proxy()] {
            expect(&app, M::POST, &root, &keyed(h, &id), operation.clone(), 403).await;
        }
        *role.lock().unwrap() = "admin";
        let mut expired = admin();
        let cookie = app.browser.as_ref().unwrap().seal(
            "session",
            Session {
                user: User {
                    subject: ACCOUNT.into(),
                    name: None,
                },
                grant: Some("g".into()),
            },
            now() - 120,
        );
        expired.insert(
            "cookie",
            format!("__Host-chrono-session={cookie}").parse().unwrap(),
        );
        for h in [expired, proxy_until(now() - 120)] {
            expect(&app, M::POST, &root, &keyed(h, &id), operation.clone(), 401).await;
        }
        let mut spoof = operation.clone();
        spoof["change"]["action"]["request"]["proof"] = json!("success");
        expect(&app, M::POST, &root, &keyed(proxy(), &id), spoof, 422).await;
        let [left, right] = if i % 2 == 0 {
            [admin(), proxy()]
        } else {
            [proxy(), admin()]
        };
        let saved = expect(
            &app,
            M::POST,
            &root,
            &keyed(left, &id),
            operation.clone(),
            200,
        )
        .await;
        assert_eq!(
            saved,
            expect(
                &app,
                M::POST,
                &root,
                &keyed(right, &id),
                operation.clone(),
                200
            )
            .await
        );
        if i == 0 {
            let mut other = operation.clone();
            other["change"]["action"]["request"]["owner"] = json!("changed");
            expect(
                &app,
                M::POST,
                &root,
                &keyed(admin(), &id),
                other.clone(),
                409,
            )
            .await;
            other["expectedRevision"] = json!(4);
            expect(
                &app,
                M::POST,
                &root,
                &keyed(proxy(), "different"),
                other,
                409,
            )
            .await;
        }
        let snapshot = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
        assert_eq!(
            snapshot,
            expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
        );
        let value = &snapshot["workflows"]["effects"][0];
        assert_eq!(
            value["phase"],
            ["prepared", "confirmed", "compensating", "corrected"][i]
        );
        println!("effect channels {i} {value}");
        println!("effect receipt {i} {saved}");
    }
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_desk_rebuilds_from_current_role_and_hides_admin_data() {
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let api = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let (route, _) = api["paths"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, entry)| entry["get"]["operationId"] == "getOrbitDesk")
        .unwrap();
    assert!(api["paths"][route]["get"]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["name"] == "after" && p["in"] == "query"));
    println!("desk39 operation {}", api["paths"][route]["get"]);
    let path = route.replace("{organization}", ORG);
    let desk = |request: Value| json!({"kind":"desk","request":request});
    let mut g =
        serde_json::from_str::<Value>(include_str!("blueprint_flows.json")).unwrap()[9].clone();
    g["nodes"][0]["action"]["parent"] = Value::Null;
    g["nodes"][0]["action"]["blockers"] = json!([]);
    let resolve = desk(
        json!({"kind":"resolve","key":"release","subject":ACCOUNT,"due":now()+300,"decision":"confirm draft","version":2,"input":{"amountMinor":10,"values":{"brief":"restricted input"}}}),
    );
    for (i,action) in [
  json!({"kind":"save","graph":g}),json!({"kind":"publish","draft":1}),
  desk(json!({"kind":"design","panels":["inbox","goals","board","calendar","decisions","details","load","organization","forecast","meetings"],"objective":"confidential","forecastMinor":12})),
  desk(json!({"kind":"release","draft":3})),
  desk(json!({"kind":"propose","key":"release","meeting":"spring","topic":"Review"})),resolve.clone()
 ].into_iter().enumerate(){
   let key=format!("desk-{i}");
   let cmd=flow_change(i as i64,action);
   let [left,right]=if i%2==0{[proxy(),admin()]}else{[admin(),proxy()]};
   let result=expect(&app,M::POST,&root,&keyed(left,&key),cmd.clone(),200).await;
   assert_eq!(result,expect(&app,M::POST,&root,&keyed(right,&key),cmd,200).await)
 }
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "duplicate"),
        flow_change(6, resolve),
        409,
    )
    .await;
    let close = flow_change(
        6,
        desk(json!({"kind":"close","key":"release","meeting":"summer"})),
    );
    expect(
        &app,
        M::POST,
        &root,
        &keyed(admin(), "premature"),
        close.clone(),
        409,
    )
    .await;
    for actor in ["admin", "member", "viewer"] {
        *role.lock().unwrap() = actor;
        let (status, h, view) = call(&app, M::GET, &path, admin(), Value::Null).await;
        assert_eq!(status, 200);
        assert_eq!(h["cache-control"], "no-store");
        assert_eq!(
            view,
            expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await
        );
        assert_eq!(view["issuer"], ISSUER);
        assert_eq!(view["role"], actor);
        assert_eq!(view["layoutVersion"], 4);
        assert_eq!(
            view["inbox"].as_array().unwrap().len(),
            usize::from(actor != "viewer")
        );
        if actor == "admin" {
            assert_eq!(view["activities"].as_array().unwrap().len(), 1);
            assert_eq!(
                view["admin"]["agenda"][0]["assignment"]["run"],
                view["activities"][0]["run"]
            );
        } else {
            for restricted in ["confidential", "restricted input", "confirm draft", "flow-"] {
                assert!(!view.to_string().contains(restricted));
            }
            assert!(view["admin"].is_null());
            assert!(view["revision"].is_null());
            for h in [proxy(), admin()] {
                expect(&app, M::POST, &root, &keyed(h, "close"), close.clone(), 403).await;
            }
        }
        println!("desk channels {actor} {view}");
    }
    for h in [proxy(), admin()] {
        expect(
            &app,
            M::GET,
            &path.replace(ORG, OTHER),
            &h,
            Value::Null,
            404,
        )
        .await;
    }
    for h in [proxy_until(now() - 120), HeaderMap::new()] {
        expect(&app, M::GET, &path, &h, Value::Null, 401).await;
    }
    *role.lock().unwrap() = "admin";
    let design =
        desk(json!({"kind":"design","base":4,"panels":["board","inbox"],"objective":"second"}));
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "redesign"),
        flow_change(6, design),
        200,
    )
    .await;
    let old = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(old["layoutVersion"], 4);
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "publish"),
        flow_change(7, desk(json!({"kind":"release","draft":7}))),
        200,
    )
    .await;
    let rebuilt = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(rebuilt["layoutVersion"], 8);
    assert_eq!(rebuilt["panels"], json!(["board", "inbox"]));
    assert_eq!(old["activities"], rebuilt["activities"]);
    println!("desk rebuild {rebuilt}");
    let hello = app.store.db.run_command(doc! {"hello":1}).await.unwrap();
    if !hello.contains_key("setName") && !matches!(hello.get_str("msg"), Ok("isdbgrid")) {
        let watch = format!("{path}?after={}", rebuilt["cursor"].as_str().unwrap());
        let unavailable = expect(&app, M::GET, &watch, &admin(), Value::Null, 503).await;
        assert_eq!(unavailable["error"], "change_stream_required");
        assert_eq!(
            rebuilt,
            expect(&app, M::GET, &path, &admin(), Value::Null, 200).await
        );
        println!("desk39 standalone {unavailable}");
    }
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_governance_routes_require_created_person_and_separate_reviewer() {
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let reviewer = || browser(&app, REVIEWER, Some("review".into()));
    let api = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let (route, methods) = api["paths"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, entry)| entry["get"]["operationId"] == "getOrbitGovernance")
        .unwrap();
    assert_eq!(methods["post"]["operationId"], "commitOrbitGovernance");
    let path = route.replace("{organization}", ORG);
    let cmd = |revision: i64, action: Value| json!({"expectedRevision":revision,"action":action});
    let start = cmd(
        0,
        json!({"kind":"convene","base":null,"opens":0,"closes":now()+300,"written":true,"proposal":{"kind":"charter","document":document(1),"effectiveAt":0}}),
    );
    for h in [proxy(), admin()] {
        expect(&app, M::GET, &path, &h, Value::Null, 403).await;
    }
    expect(
        &app,
        M::POST,
        &path,
        &keyed(admin(), "open"),
        start.clone(),
        403,
    )
    .await;
    let openings = app.store.durable_collection("companyOpenings");
    openings.insert_one(doc!{"issuer":ISSUER,"subject":ACCOUNT,"organizationId":ORG,"state":"pending","requestId":OTHER}).await.unwrap();
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "open"),
        start.clone(),
        403,
    )
    .await;
    openings
        .update_one(doc! {"requestId":OTHER}, doc! {"$set":{"state":"created"}})
        .await
        .unwrap();
    let opened = expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "open"),
        start.clone(),
        200,
    )
    .await;
    assert_eq!(
        opened,
        expect(
            &app,
            M::POST,
            &path,
            &keyed(admin(), "open"),
            start.clone(),
            200
        )
        .await
    );
    let vote = cmd(
        1,
        json!({"kind":"vote","motion":1,"principal":ACCOUNT,"choice":"yes"}),
    );
    expect(
        &app,
        M::POST,
        &path,
        &keyed(reviewer(), "impersonate"),
        vote.clone(),
        409,
    )
    .await;
    *role.lock().unwrap() = "member";
    let answer = expect(
        &app,
        M::POST,
        &path,
        &keyed(admin(), "vote"),
        vote.clone(),
        200,
    )
    .await;
    assert_eq!(
        answer,
        expect(&app, M::POST, &path, &keyed(proxy(), "vote"), vote, 200).await
    );
    let review = cmd(
        2,
        json!({"kind":"review","motion":1,"evidence":"Synthetic jurisdiction review"}),
    );
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "review"),
        review.clone(),
        409,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(reviewer(), "review"),
        review,
        200,
    )
    .await;
    let conclude = cmd(3, json!({"kind":"conclude","motion":1}));
    let (left, right) = tokio::join!(
        call(
            &app,
            M::POST,
            &path,
            keyed(admin(), "conclude"),
            conclude.clone()
        ),
        call(
            &app,
            M::POST,
            &path,
            keyed(proxy(), "conclude"),
            conclude.clone()
        )
    );
    assert_eq!(left.0, 200);
    assert_eq!(right.0, 200);
    assert_eq!(left.2, right.2);
    let report = cmd(
        4,
        json!({"kind":"report","motion":1,"evidence":"internal only"}),
    );
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "report"),
        report.clone(),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(admin(), "conclude"),
        report,
        409,
    )
    .await;
    let historical = format!("{path}?at=1");
    assert!(
        expect(&app, M::GET, &historical, &admin(), Value::Null, 200).await["active"].is_null()
    );
    let fixed = format!("{path}?at={}", now());
    let current = expect(&app, M::GET, &fixed, &proxy(), Value::Null, 200).await;
    assert_eq!(
        current,
        expect(&app, M::GET, &fixed, &admin(), Value::Null, 200).await
    );
    assert_eq!(current["active"], 4);
    assert_eq!(current["book"]["motions"].as_array().unwrap().len(), 1);
    let task = &current["book"]["motions"][0]["outcome"]["task"];
    assert_eq!(task["signatureVerified"], false);
    assert_eq!(task["report"]["actor"], ACCOUNT);
    println!("governance channels {current}");
    *role.lock().unwrap() = "viewer";
    for h in [admin(), proxy()] {
        expect(&app, M::GET, &path, &h, Value::Null, 403).await;
    }
    for h in [admin(), proxy()] {
        expect(
            &app,
            M::GET,
            &path.replace(ORG, OTHER),
            &h,
            Value::Null,
            404,
        )
        .await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(&app, M::GET, &path, &h, Value::Null, 401).await;
    }
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_controls_across_sessions_and_personal_delegations() {
    use crate::blueprint::controls_tests::{matrix, process};
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let expires = now() + 600;
    app.store.grants().await.unwrap().insert_one(doc!{
        "_id":"session-b","subject":ACCOUNT,
        "ciphertext":app.browser.as_ref().unwrap().seal(&format!("grant:{ACCOUNT}:session-b"),grant(ISSUER,ACCOUNT),expires),
        "expiresAt":DateTime::from_millis(expires as i64*1000)
    }).await.unwrap();
    let other = || browser(&app, ACCOUNT, Some("session-b".into()));
    let review = || browser(&app, REVIEWER, Some("review".into()));
    let api = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let (path, ops) = api["paths"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, x)| x["get"]["operationId"] == "getOrbitControls")
        .unwrap();
    assert_eq!(ops["post"]["operationId"], "commitOrbitControls");
    let path = path.replace("{organization}", ORG);
    let gov = path.replace("/controls", "/governance");
    expect(&app, M::GET, &path, &web(), Value::Null, 403).await;
    app.store.durable_collection("companyOpenings").insert_one(doc!{"issuer":ISSUER,"subject":ACCOUNT,"organizationId":ORG,"state":"created","requestId":OTHER}).await.unwrap();
    let mut draft = matrix();
    draft["controls"]["officers"] = json!([REVIEWER]);
    draft["controls"]["rules"][0]["grants"][2]["subject"] = json!(REVIEWER);
    let mut routine = draft["controls"]["rules"][0].clone();
    let mut routine_article = draft["articles"][5].clone();
    routine_article["key"] = json!("routine");
    routine_article["action"] = json!("routine");
    draft["articles"]
        .as_array_mut()
        .unwrap()
        .push(routine_article);
    routine["action"] = json!("routine");
    routine["separate"] = json!(false);
    draft["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(routine);
    let mut restricted = draft["controls"]["rules"][0].clone();
    restricted["action"] = json!("sign");
    restricted["obligation"] = json!("signature");
    draft["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(restricted);
    for (i,(h,action)) in [
   (web(),json!({"kind":"convene","base":null,"opens":0,"closes":now()+600,"written":true,"proposal":{"kind":"charter","document":draft,"effectiveAt":0}})),
   (proxy(),json!({"kind":"vote","motion":1,"principal":ACCOUNT,"choice":"yes"})),
   (review(),json!({"kind":"review","motion":1,"evidence":"Synthetic review"})),
   (proxy(),json!({"kind":"conclude","motion":1}))
 ].into_iter().enumerate(){
    expect(&app,M::POST,&gov,&keyed(h,&format!("motion-{i}")),json!({"expectedRevision":i,"action":action}),200).await;
 }
    let make = |rev: u32, action: Value| json!({"expectedRevision":rev,"edition":4,"need":{"scope":"orders"},"action":action});
    let maker = make(4, process("maker", 1));
    let saved = expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "case-1"),
        maker.clone(),
        200,
    )
    .await;
    assert_eq!(
        saved,
        expect(
            &app,
            M::POST,
            &path,
            &keyed(proxy(), "case-1"),
            maker.clone(),
            200
        )
        .await
    );
    let applicant = expect(&app, M::GET, &path, &web(), Value::Null, 200).await;
    assert!(!applicant["next"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["grant"] == "self"));
    let can_approve = expect(&app, M::GET, &path, &review(), Value::Null, 200).await;
    assert!(can_approve["next"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["grant"] == "boss" && g["object"] == "order-1"));
    let mut forged = make(5, process("maker", 2));
    forged["facts"] = json!({"chart":1,"staffing":1,"present":true});
    expect(&app, M::POST, &path, &keyed(proxy(), "forged"), forged, 422).await;
    let stop = make(
        5,
        json!({"kind":"stop","target":{"kind":"company"},"reason":"incident"}),
    );
    for h in [other(), proxy()] {
        let r = expect(
            &app,
            M::POST,
            &path,
            &keyed(h, "conflict"),
            make(5, process("self", 1)),
            409,
        )
        .await;
        assert_eq!(r["error"], "duty_conflict")
    }
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "no-officer"),
        stop.clone(),
        403,
    )
    .await;
    expect(&app, M::POST, &path, &keyed(review(), "stop"), stop, 200).await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "frozen"),
        make(6, process("maker", 2)),
        409,
    )
    .await;
    expect(&app,M::POST,&path,&keyed(review(),"resume"),make(6,json!({"kind":"resume","stop":6,"open":["case:order:order-1"],"disposition":"Hold until approval"})),200).await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(review(), "approve"),
        make(7, process("boss", 1)),
        200,
    )
    .await;
    let mut sign = process("maker", 2);
    sign["action"] = json!("sign");
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "sign"),
        make(8, sign),
        200,
    )
    .await;
    let view = expect(&app, M::GET, &path, &web(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await
    );
    assert_eq!(view["book"]["cases"][0]["stage"], "authorized");
    assert_eq!(view["book"]["cases"][1]["stage"], "handoff");
    assert_eq!(view["book"]["stops"], json!([]));
    let officer = expect(&app, M::GET, &path, &review(), Value::Null, 200).await;
    assert_eq!(officer["book"]["stops"][0]["recovery"]["revision"], 7);
    assert_eq!(officer["exposures"][0]["unresolved"], true);
    println!("control channels {officer}");

    // A decision table alone cannot release a controlled Guild dispatch.
    use crate::blueprint::{
        decision_tests::{row, table_graph},
        pending_dispatches, record_dispatch, DispatchReport, DispatchState,
    };
    use crate::companies::{authorize, CompanyAction};
    let graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    let mut graph = table_graph(json!([row("auto", "permit")]));
    graph["nodes"][0]["action"]["allow"] = json!("begin");
    graph["nodes"].as_array_mut().unwrap().remove(1);
    graph["nodes"]
        .as_array_mut()
        .unwrap()
        .extend(graphs[9]["nodes"].as_array().unwrap().clone());
    let root = path.trim_end_matches("/controls");
    let mut run = Value::Null;
    for (i,action) in [
        json!({"kind":"save","graph":graph}),
        json!({"kind":"publish","draft":10}),
        json!({"kind":"start","version":11,"key":"order-3","trigger":"manual","input":{"amountMinor":10,"values":{"brief":"synthetic"}}})
    ].into_iter().enumerate(){
        run=expect(&app,M::POST,root,&keyed(web(),&format!("workflow-{i}")),flow_change(9+i as i64,action),200).await["instance"].clone();
    }
    assert!(run.is_string());
    let member = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    assert!(pending_dispatches(&app, &member).await.unwrap().is_empty());
    let mut linked = process("maker", 3);
    linked["entries"][0]["run"] = run;
    let mut changed = linked.clone();
    changed["entries"][0]["amountMinor"] = json!(9);
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "different-amount"),
        make(12, changed),
        409,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "linked"),
        make(12, linked.clone()),
        200,
    )
    .await;
    assert!(pending_dispatches(&app, &member).await.unwrap().is_empty());
    linked["grant"] = json!("boss");
    expect(
        &app,
        M::POST,
        &path,
        &keyed(review(), "linked-approval"),
        make(13, linked),
        200,
    )
    .await;
    let dispatches = pending_dispatches(&app, &member).await.unwrap();
    assert_eq!(dispatches.len(), 1);
    let job = &dispatches[0];
    expect(&app,M::POST,&path,&keyed(review(),"stop-flow"),make(14,json!({"kind":"stop","target":{"kind":"flow","flow":"policy"},"reason":"pause dispatch"})),200).await;
    assert!(pending_dispatches(&app, &member).await.unwrap().is_empty());
    let unresolved = expect(&app, M::GET, &path, &review(), Value::Null, 200).await;
    assert_eq!(unresolved["exposures"][0]["status"], "Unconfirmed");
    record_dispatch(
        &app,
        &member,
        DispatchReport {
            key: job.key.clone(),
            ticket: "server-ticket".into(),
            state: DispatchState::Completed,
            evidence: "server readback".into(),
        },
    )
    .await
    .unwrap();
    let final_view = expect(&app, M::GET, &path, &review(), Value::Null, 200).await;
    assert_eq!(final_view["exposures"][0]["references"][0], "server-ticket");
    assert_eq!(final_view["exposures"][0]["unresolved"], false);
    println!(
        "dispatch halted {:?} then {:?}",
        unresolved["exposures"], final_view["exposures"]
    );
    let mut batch = process("maker", 1);
    batch["action"] = json!("routine");
    batch["entries"] = json!((1..=21)
        .map(|n| process("maker", n)["entries"][0].clone())
        .collect::<Vec<_>>());
    let payload = make(16, batch);
    let (a, b) = tokio::join!(
        call(&app, M::POST, &path, keyed(web(), "batch"), payload.clone()),
        call(
            &app,
            M::POST,
            &path,
            keyed(proxy(), "batch"),
            payload.clone()
        )
    );
    assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK));
    assert_eq!(a.2, b.2);
    let batch_view = expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await;
    assert_eq!(
        batch_view,
        expect(&app, M::GET, &path, &other(), Value::Null, 200).await
    );
    let stages = batch_view["book"]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["action"] == "routine")
        .map(|c| &c["stage"])
        .collect::<Vec<_>>();
    assert_eq!(stages.len(), 21);
    assert!(stages[..20].iter().all(|s| **s == "authorized"));
    assert_eq!(stages[20], "awaitApproval");
    println!("control batch {batch_view}");
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "batch"),
        make(17, process("maker", 4)),
        409,
    )
    .await;
    for h in [proxy(), web()] {
        expect(
            &app,
            M::GET,
            &path.replace(ORG, OTHER),
            &h,
            Value::Null,
            404,
        )
        .await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(&app, M::GET, &path, &h, Value::Null, 401).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [proxy(), web()] {
        expect(&app, M::GET, &path, &h, Value::Null, 403).await;
    }
    for h in [proxy(), web()] {
        expect(
            &app,
            M::POST,
            &path,
            &keyed(h, "case-1"),
            maker.clone(),
            403,
        )
        .await;
    }
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI replica set"]
async fn blueprint_desk_meeting_review_escalation_and_recovery() {
    use crate::blueprint::{
        improvement_tests::{control_cmd, correction_flow, mandates},
        pending_dispatches, record_dispatch, DispatchReport, DispatchState,
    };
    use crate::companies::{authorize, CompanyAction};
    let (app, _provider, _, _, _, _) = bound(funded_uri()).await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let path = format!("{root}/desk");
    let controls = format!("{root}/controls");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let manager = || browser(&app, REVIEWER, Some("review".into()));
    let owner = || browser(&app, CHECK, Some("check".into()));
    let visitor = || browser(&app, DESK_VISITOR, Some("visitor".into()));
    let expires = now() + 600;
    app.store.grants().await.unwrap().insert_one(doc!{
        "_id":"visitor","subject":DESK_VISITOR,
        "ciphertext":app.browser.as_ref().unwrap().seal(&format!("grant:{DESK_VISITOR}:visitor"),grant(ISSUER,DESK_VISITOR),expires),
        "expiresAt":DateTime::from_millis(expires as i64*1000)
    }).await.unwrap();
    let mut charter = mandates();
    let rule = charter["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["action"] == "correct")
        .unwrap();
    rule["review"] = json!(true);
    rule["separate"] = json!(true);
    let review_until = now() + 12;
    for (key, subject, role) in [
        ("approve", CHECK, "approve"),
        ("inspect", REVIEWER, "review"),
    ] {
        let mut g = rule["grants"][0].clone();
        g["key"] = json!(key);
        g["subject"] = json!(subject);
        g["role"] = json!(role);
        g["objects"] = json!(["meeting-fix_one"]);
        if subject == REVIEWER {
            g["until"] = json!(review_until);
        }
        rule["grants"].as_array_mut().unwrap().push(g);
    }
    annual_foundation(&app, charter).await;
    let desk = |request: Value| json!({"kind":"desk","request":request});
    for (i, action) in [
        json!({"kind":"save","graph":correction_flow()}),
        json!({"kind":"publish","draft":5}),
        desk(json!({"kind":"propose","key":"fix_one","meeting":"春季例会","topic":"核对交付期限"})),
    ]
    .into_iter()
    .enumerate()
    {
        expect(
            &app,
            M::POST,
            &root,
            &keyed(web(), &format!("initial-{i}")),
            flow_change(4 + i as i64, action),
            200,
        )
        .await;
    }
    let due = now() + 4;
    let resolution = flow_change(
        7,
        desk(
            json!({"kind":"resolve","key":"fix_one","decision":"核清依赖后安排交付","subject":CHECK,"due":due,"version":6,"input":{"amountMinor":0,"values":{"brief":"private details"}}}),
        ),
    );
    let commit = expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "resolve"),
        resolution.clone(),
        200,
    )
    .await;
    assert_eq!(
        commit,
        expect(
            &app,
            M::POST,
            &root,
            &keyed(web(), "resolve"),
            resolution,
            200
        )
        .await
    );
    let run = commit["instance"].as_str().unwrap();
    let close = |r, meeting: &str| {
        flow_change(
            r,
            desk(json!({"kind":"close","key":"fix_one","meeting":meeting})),
        )
    };
    expect(
        &app,
        M::POST,
        &root,
        &keyed(web(), "early"),
        close(8, "夏季例会"),
        409,
    )
    .await;
    let hidden = expect(&app, M::GET, &path, &manager(), Value::Null, 200).await;
    assert_eq!(hidden["inbox"], json!([]));
    for (rev, key, h) in [(8, "maker", web()), (9, "approve", owner())] {
        let mut body = control_cmd(rev, "fix_one", run);
        body["action"]["grant"] = json!(key);
        expect(&app, M::POST, &controls, &keyed(h, key), body, 200).await;
    }
    let m = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    assert!(pending_dispatches(&app, &m).await.unwrap().is_empty());
    let mut review = control_cmd(10, "fix_one", run);
    review["action"]["grant"] = json!("inspect");
    for (alias, subject, headers) in [
        ("manager", REVIEWER, manager()),
        ("owner", CHECK, owner()),
        ("visitor", DESK_VISITOR, visitor()),
    ] {
        let via = || proxy_as(subject, now() + 60);
        let view = expect(&app, M::GET, &path, &headers, Value::Null, 200).await;
        assert_eq!(
            view,
            expect(&app, M::GET, &path, &via(), Value::Null, 200).await
        );
        assert!(
            view["admin"].is_null()
                && view["revision"].is_null()
                && view["activities"] == json!([])
        );
        assert!(!view.to_string().contains("private details"));
        let inbox = &view["inbox"];
        assert_eq!(
            inbox.as_array().unwrap().len(),
            usize::from(subject != DESK_VISITOR)
        );
        if subject != DESK_VISITOR {
            assert_eq!(inbox[0]["run"], run);
            assert_eq!(inbox[0]["meeting"], "春季例会");
        }
        if subject == REVIEWER {
            assert_eq!(inbox[0]["review"]["canReview"], true);
            assert_eq!(inbox[0]["review"]["responsible"], CHECK);
            let actions = expect(&app, M::GET, &controls, &headers, Value::Null, 200).await;
            assert_eq!(
                actions,
                expect(&app, M::GET, &controls, &via(), Value::Null, 200).await
            );
            assert!(actions["next"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["object"] == inbox[0]["review"]["object"]
                    && v["action"] == inbox[0]["review"]["action"]));
            println!("desk39 controls {actions}");
        } else {
            assert!(!view.to_string().contains("核清依赖后安排交付"));
            for h in [headers.clone(), via()] {
                expect(
                    &app,
                    M::POST,
                    &controls,
                    &keyed(h, "review"),
                    review.clone(),
                    403,
                )
                .await;
            }
        }
        for h in [headers, via()] {
            expect(
                &app,
                M::POST,
                &root,
                &keyed(h, "close"),
                close(10, "夏季例会"),
                403,
            )
            .await;
        }
        println!("desk39 {alias} {view}");
    }
    let ok = expect(
        &app,
        M::POST,
        &controls,
        &keyed(proxy_as(REVIEWER, now() + 60), "review"),
        review.clone(),
        200,
    )
    .await;
    assert_eq!(
        ok,
        expect(
            &app,
            M::POST,
            &controls,
            &keyed(manager(), "review"),
            review,
            200
        )
        .await
    );
    let before = expect(&app, M::GET, &path, &manager(), Value::Null, 200).await;
    assert_eq!(before["inbox"][0]["review"]["canReview"], false);
    assert_eq!(before["inbox"][0]["escalated"], false);
    let watch = format!("{path}?after={}", before["cursor"].as_str().unwrap());
    let manager_headers = manager();
    let server = expect(&app, M::GET, &watch, &manager_headers, Value::Null, 200);
    let changed = tokio::time::timeout(
        std::time::Duration::from_secs(12),
        crate::blueprint::with_clock(&app, server),
    )
    .await
    .unwrap();
    assert!(changed["inbox"][0]["escalatedAt"].as_u64().unwrap() >= due);
    println!("desk39 escalated {changed}");
    let jobs = pending_dispatches(&app, &m).await.unwrap();
    assert_eq!(jobs.len(), 1);
    let report = DispatchReport {
        key: jobs[0].key.clone(),
        state: DispatchState::Completed,
        ticket: "ORB-39".into(),
        evidence: "synthetic receipt".into(),
    };
    let ack = record_dispatch(&app, &m, report.clone()).await.unwrap();
    assert_eq!(ack, record_dispatch(&app, &m, report).await.unwrap());
    assert_eq!(ack.revision, 13);
    assert!(pending_dispatches(&app, &m).await.unwrap().is_empty());
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "same"),
        close(13, "春季例会"),
        409,
    )
    .await;
    let body = close(13, "夏季例会");
    for h in [manager(), proxy_as(REVIEWER, now() + 60)] {
        expect(&app, M::POST, &root, &keyed(h, "close"), body.clone(), 403).await;
    }
    let end = expect(
        &app,
        M::POST,
        &root,
        &keyed(web(), "close"),
        body.clone(),
        200,
    )
    .await;
    assert_eq!(
        end,
        expect(&app, M::POST, &root, &keyed(proxy(), "close"), body, 200).await
    );
    assert_eq!(end["instance"], run);
    let admin = expect(&app, M::GET, &path, &web(), Value::Null, 200).await;
    assert_eq!(
        admin,
        expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await
    );
    assert_eq!(admin["revision"], 14);
    assert_eq!(admin["activities"].as_array().unwrap().len(), 1);
    let job = &admin["activities"][0];
    let agenda = &admin["admin"]["agenda"][0];
    assert_eq!(job["agendaKey"], "fix_one");
    assert_eq!(agenda["key"], job["agendaKey"]);
    assert_eq!(agenda["assignment"]["run"], job["run"]);
    assert_eq!(agenda["assignment"]["dispatch"], jobs[0].key);
    assert_eq!(agenda["followUp"]["ticket"], job["tickets"][0]);
    assert_eq!(agenda["followUp"]["ticket"], "ORB-39");
    println!("desk39 admin {admin}");
    // Reconnect with the pre-escalation cursor after two further commits.
    let rebuilt = expect(&app, M::GET, &watch, &manager(), Value::Null, 200).await;
    assert_eq!(
        rebuilt,
        expect(
            &app,
            M::GET,
            &path,
            &proxy_as(REVIEWER, now() + 60),
            Value::Null,
            200
        )
        .await
    );
    assert_eq!(rebuilt["inbox"][0]["ticket"], "ORB-39");
    assert_eq!(rebuilt["inbox"][0]["followUpMeeting"], "夏季例会");
    assert_eq!(
        rebuilt["inbox"][0]["escalatedAt"],
        changed["inbox"][0]["escalatedAt"]
    );
    assert!(!rebuilt.to_string().contains("synthetic receipt"));
    println!("desk39 rebuilt {rebuilt}");
    let next = format!("{path}?after={}", rebuilt["cursor"].as_str().unwrap());
    let revoked = tokio::time::timeout(
        std::time::Duration::from_secs(16),
        expect(&app, M::GET, &next, &manager(), Value::Null, 200),
    )
    .await
    .unwrap();
    assert!(now() >= review_until);
    assert_eq!(revoked, hidden);
    assert_eq!(
        revoked,
        expect(
            &app,
            M::GET,
            &path,
            &proxy_as(REVIEWER, now() + 60),
            Value::Null,
            200
        )
        .await
    );
    let owner_view = expect(&app, M::GET, &path, &owner(), Value::Null, 200).await;
    assert_eq!(owner_view["inbox"][0]["ticket"], "ORB-39");
    assert!(owner_view["inbox"][0]["review"].is_null());
    assert_eq!(
        admin,
        expect(&app, M::GET, &path, &web(), Value::Null, 200).await
    );
    println!("desk39 expired {revoked}");
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI replica set"]
async fn blueprint_desk_filters_downgrade_on_wake() {
    let (app, _provider, role, calls, _, subscribed) = bound(funded_uri()).await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let path = format!("{root}/desk");
    let web = browser(&app, ACCOUNT, Some("g".into()));
    let before = expect(&app, M::GET, &path, &web, Value::Null, 200).await;
    let watch = format!("{path}?after={}", before["cursor"].as_str().unwrap());
    let bad = expect(
        &app,
        M::GET,
        &format!("{path}?after=invalid"),
        &web,
        Value::Null,
        400,
    )
    .await;
    assert_eq!(bad["error"], "invalid_cursor");
    let delegated = proxy();
    calls.lock().unwrap().clear();
    let rejected = expect(&app, M::GET, &watch, &delegated, Value::Null, 400).await;
    assert_eq!(rejected["error"], "immediate_read_required");
    assert_eq!(
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, p)| p == "/api/v1/users/me")
            .count(),
        1
    );
    expect(&app, M::GET, &path, &delegated, Value::Null, 401).await;
    expect(
        &app,
        M::GET,
        &watch.replace(ORG, OTHER),
        &web,
        Value::Null,
        404,
    )
    .await;
    let change = async {
        subscribed.notified().await;
        *role.lock().unwrap() = "last-admin-request";
        let cmd = flow_change(
            0,
            json!({"kind":"desk","request":{"kind":"propose","key":"secret","meeting":"first","topic":"restricted"}}),
        );
        expect(&app, M::POST, &root, &keyed(proxy(), "downgrade"), cmd, 200).await;
    };
    let (downgraded, ()) = tokio::time::timeout(std::time::Duration::from_secs(8), async {
        tokio::join!(expect(&app, M::GET, &watch, &web, Value::Null, 200), change)
    })
    .await
    .unwrap();
    assert_eq!(downgraded["role"], "member");
    assert!(downgraded["admin"].is_null() && downgraded["revision"].is_null());
    assert!(!downgraded.to_string().contains("restricted"));
    assert_eq!(
        downgraded,
        expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await
    );
    println!("desk39 downgrade {downgraded}");
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI replica set"]
async fn blueprint_desk_session_end_needs_no_workspace_change() {
    for expiry in [false, true] {
        let (app, _provider, _, _, _, subscribed) = bound(funded_uri()).await;
        let path = format!("/api/v1/companies/{ORG}/blueprint/desk");
        let web = browser(&app, ACCOUNT, Some("g".into()));
        let grants = app.store.grants().await.unwrap();
        if expiry {
            grants.update_one(doc!{"subject":ACCOUNT},doc!{"$set":{"expiresAt":DateTime::from_millis(DateTime::now().timestamp_millis()+3000)}}).await.unwrap();
        }
        let before = expect(&app, M::GET, &path, &web, Value::Null, 200).await;
        let watch = format!("{path}?after={}", before["cursor"].as_str().unwrap());
        let stop = async {
            subscribed.notified().await;
            if !expiry {
                expect(
                    &app,
                    M::POST,
                    "/api/auth/nyxid/logout",
                    &web,
                    Value::Null,
                    200,
                )
                .await;
            }
        };
        let (rejected, ()) = tokio::time::timeout(std::time::Duration::from_secs(8), async {
            tokio::join!(expect(&app, M::GET, &watch, &web, Value::Null, 401), stop)
        })
        .await
        .unwrap();
        assert_eq!(rejected["error"], "organization_sign_in_required");
        println!("desk39 invalidated expiry={expiry} HTTP 401 {rejected}");
        // Simulate logout between initial authorization and registering the wait.
        assert!(matches!(
            crate::auth::browser_invalidation(&app, &web).await,
            Err(crate::ApiError(StatusCode::UNAUTHORIZED, _))
        ));
        expect(&app, M::GET, &path, &web, Value::Null, 401).await;
        assert_eq!(
            before,
            expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await
        );
        app.store.db.drop().await.unwrap();
    }
}

// Run the browser session and a fresh signed assertion against the same operation.
// A successful write must replay the original receipt, including after reconnect.
async fn charter_pair(
    app: &App,
    path: &str,
    actor: &str,
    request: Option<(&str, Value)>,
    status: u16,
) -> Value {
    let grant = match actor {
        ACCOUNT => "g",
        REVIEWER => "review",
        CHECK => "check",
        THIRD_HOLDER => "third",
        _ => panic!("unknown synthetic holder"),
    };
    let web = browser(app, actor, Some(grant.into()));
    let (key, body) = request.unwrap_or(("", Value::Null));
    let send = async |headers: HeaderMap| {
        if key.is_empty() {
            expect(app, M::GET, path, &headers, Value::Null, status).await
        } else {
            expect(
                app,
                M::POST,
                path,
                &keyed(headers, key),
                body.clone(),
                status,
            )
            .await
        }
    };
    let proxy_first = matches!(key, "publish" | "resolve" | "within");
    let signed = || proxy_as(actor, now() + 60);
    let (left, right) = if proxy_first {
        let right = send(signed()).await;
        (send(web).await, right)
    } else {
        (send(web).await, send(signed()).await)
    };
    assert_eq!(left, right, "{path} {key}");
    println!(
        "charter pair {}",
        json!({"path":path,"actor":actor,"key":key,"status":status,"body":body,"proxyFirst":proxy_first,"browser":left,"proxy":right})
    );
    left
}

// The same template and the same duty grants in each independent company.
// Only the institution, seat roll, capital and decision procedure vary.
fn company_terms(model: &str, units: &[u32], seats: &[&str]) -> Value {
    let mut draft = crate::blueprint::controls_tests::matrix();
    draft["holdings"] = json!(seats
        .iter()
        .zip(units)
        .map(|(subject, units)| json!({"subject":subject,"class":"ordinary","units":units}))
        .collect::<Vec<_>>());
    let sole = seats.len() == 1;
    draft["assemblies"] = json!([{"key":model,"convener":ACCOUNT,"seats":seats,
        "procedure":{"weighted":model!="board","numerator":if sole{1}else{2},"denominator":if sole{1}else{3},
        "quorum":if sole{1}else{2},"noticeSeconds":0,"countWindowSeconds":86400,"written":true,"proxy":!sole,"vetoClass":null}}]);
    for a in draft["articles"].as_array_mut().unwrap() {
        if a["assembly"] == "council" {
            a["assembly"] = json!(model);
            if a["limit"] == "reserved" {
                a["text"] = json!("Resolution of the designated assembly required");
            }
        }
    }
    let mut article = draft["articles"][5].clone();
    article["key"] = json!("routine");
    article["action"] = json!("routine");
    draft["articles"].as_array_mut().unwrap().push(article);
    draft["controls"]["officers"] = json!([REVIEWER]);
    let mut order = draft["controls"]["rules"][0].clone();
    order["grants"]
        .as_array_mut()
        .unwrap()
        .retain(|g| g["subject"] == ACCOUNT);
    order["total"] = json!(10);
    let mut routine = order.clone();
    routine["action"] = json!("routine");
    routine["separate"] = json!(false);
    draft["controls"]["rules"] = json!([order, routine]);
    draft
}

async fn sole_dispositions(app: &App, path: &str, edition: i64, revision: i64) -> Value {
    use crate::blueprint::controls_tests::process;
    let submit = async |actor: &str, key: &str, rev: i64, step: Value, status: u16| {
        let body = json!({"expectedRevision":rev,"edition":edition,"need":{"scope":"orders"},"action":step});
        charter_pair(app, path, actor, Some((key, body)), status).await
    };
    let routine = |n, amount| {
        let mut step = process("maker", n);
        step["action"] = json!("routine");
        step["entries"][0]["amountMinor"] = json!(amount);
        step
    };
    // Identical person in two channels, no other Approve grant. The independent
    // charter reviewer is a control officer but cannot take the applicant's role.
    submit(ACCOUNT, "separate", revision, process("maker", 1), 200).await;
    let r = revision + 1;
    let waiting = charter_pair(app, path, ACCOUNT, None, 200).await;
    assert_eq!(waiting["book"]["cases"][0]["stage"], "awaitApproval");
    assert_eq!(
        submit(ACCOUNT, "self", r, process("self", 1), 409).await["error"],
        "duty_conflict"
    );
    submit(REVIEWER, "officer", r, process("self", 1), 403).await;
    submit(ACCOUNT, "over-personal", r, routine(2, 101), 409).await;
    let stale = json!({"expectedRevision":r,"edition":edition-1,"need":{"scope":"orders"},"action":routine(2,10)});
    assert_eq!(
        charter_pair(app, path, ACCOUNT, Some(("old", stale)), 409).await["error"],
        "duty_unconfirmed"
    );
    assert_eq!(waiting, charter_pair(app, path, ACCOUNT, None, 200).await);
    submit(ACCOUNT, "over-item", r, routine(2, 11), 200).await;
    submit(ACCOUNT, "within", r + 1, routine(3, 10), 200).await;
    submit(ACCOUNT, "over-total", r + 2, routine(4, 1), 200).await;
    let view = charter_pair(app, path, ACCOUNT, None, 200).await;
    assert_eq!(view["officer"], false);
    assert_eq!(view["revision"], r + 3);
    let cases = view["book"]["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 4);
    for (i, stage) in [
        "awaitApproval",
        "awaitApproval",
        "authorized",
        "awaitApproval",
    ]
    .iter()
    .enumerate()
    {
        let c = &cases[i];
        assert_eq!(c["stage"], *stage);
        assert_eq!(c["item"]["object"], format!("order-{}", i + 1));
        assert_eq!(c["steps"].as_array().unwrap().len(), 1);
        let step = &c["steps"][0];
        assert_eq!(step["actor"], ACCOUNT);
        assert_eq!(step["edition"], edition);
        assert_eq!(step["revision"], r + i as i64);
        assert_eq!(step["chain"][0]["role"], "handle");
    }
    assert_eq!(
        view["next"],
        json!([
            {"action":"order","object":null,"grant":"maker"},
            {"action":"routine","object":null,"grant":"maker"}
        ])
    );
    let officer = charter_pair(app, path, REVIEWER, None, 200).await;
    assert_eq!(officer["officer"], true);
    assert_eq!(officer["next"], json!([]));
    charter_pair(app, path, CHECK, None, 403).await;
    view
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_governance_one_template_three_constitutions_and_sole_controls() {
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let import = json!({"kind":"template","action":{"kind":"import","definition":graph(),"source":"brief","release":"1"}});
    for (model, units, choices, yes, eligible, passed) in [
        ("sole", vec![100], vec!["yes"], 100, 100, true),
        // Edit the default equal split. A majority still falls short of 2/3.
        ("partners", vec![65, 35], vec!["yes", "no"], 65, 100, false),
        (
            "board",
            vec![60, 30, 10],
            vec!["no", "yes", "yes"],
            2,
            3,
            true,
        ),
    ] {
        let seats = &[ACCOUNT, CHECK, THIRD_HOLDER][..units.len()];
        let draft = company_terms(model, &units, seats);
        let (app, provider, role, _, _, _) = bound(uri.clone()).await;
        let db = app.store.db.name().to_owned();
        println!("charter company {}", json!({"model":model,"db":db}));
        if seats.contains(&THIRD_HOLDER) {
            let expires = now() + 600;
            app.store.grants().await.unwrap().insert_one(doc!{
                "_id":"third","subject":THIRD_HOLDER,
                "ciphertext":app.browser.as_ref().unwrap().seal(&format!("grant:{THIRD_HOLDER}:third"),grant(ISSUER,THIRD_HOLDER),expires),
                "expiresAt":DateTime::from_millis(expires as i64*1000)
            }).await.unwrap();
        }
        let gov = annual_path(&app, "getOrbitGovernance", "commitOrbitGovernance", None).await;
        let controls = annual_path(&app, "getOrbitControls", "commitOrbitControls", None).await;
        let root = gov.strip_suffix("/governance").unwrap();
        for (i, change) in [import.clone(), json!({"kind":"publish","draft":1})]
            .into_iter()
            .enumerate()
        {
            let command = json!({"expectedRevision":i,"change":change});
            charter_pair(
                &app,
                root,
                ACCOUNT,
                Some((&format!("template-{i}"), command)),
                200,
            )
            .await;
        }
        let source = charter_pair(&app, root, ACCOUNT, None, 200).await;
        assert_eq!(source["published"], 2);
        let act =
            async |a: &App, actor: &str, key: &str, revision: i64, action: Value, status: u16| {
                let cmd = json!({"expectedRevision":revision,"action":action});
                charter_pair(a, &gov, actor, Some((key, cmd)), status).await
            };
        let convene = |base: Option<i64>, proposal: Value| json!({"kind":"convene","base":base,"opens":0,"closes":now()+600,"written":true,"proposal":proposal});
        let vote = |id: i64, who: &str, choice: &str| json!({"kind":"vote","principal":who,"choice":choice,"motion":id});
        let conclude = |id: i64| json!({"kind":"conclude","motion":id});
        let found = convene(
            None,
            json!({"kind":"charter","document":draft,"effectiveAt":0}),
        );
        act(&app, ACCOUNT, "found", 2, found.clone(), 403).await;
        app.store.durable_collection("companyOpenings").insert_one(doc!{"issuer":ISSUER,"subject":ACCOUNT,"organizationId":ORG,"state":"created","requestId":OTHER}).await.unwrap();
        let empty = charter_pair(&app, &gov, ACCOUNT, None, 200).await;
        assert_eq!(empty["creator"], true);
        assert_eq!(empty["book"]["editions"], json!([]));
        act(&app, ACCOUNT, "found", 2, found, 200).await;
        *role.lock().unwrap() = "member";
        let mut r = 3;
        for &who in seats {
            act(
                &app,
                who,
                &format!("found-{r}"),
                r,
                vote(3, who, "yes"),
                200,
            )
            .await;
            r += 1;
        }
        assert_eq!(
            act(&app, ACCOUNT, "premature", r, conclude(3), 409).await["error"],
            "motion_pending"
        );
        let review = json!({"kind":"review","motion":3,"evidence":"Synthetic independent review"});
        act(&app, ACCOUNT, "self-review", r, review.clone(), 409).await;
        act(&app, REVIEWER, "independent", r, review, 200).await;
        act(&app, ACCOUNT, "publish", r + 1, conclude(3), 200).await;
        let edition = r + 2;
        let fixed = format!("{gov}?at={}", now());
        let original = charter_pair(&app, &fixed, ACCOUNT, None, 200).await;
        let published = &original["book"]["editions"][0];
        assert_eq!(original["active"], edition);
        let charter = &original["book"]["motions"][0];
        assert_eq!(charter["review"]["actor"], REVIEWER);
        assert_eq!(charter["outcome"]["count"]["yes"], seats.len());
        for (vote, &holder) in charter["votes"].as_array().unwrap().iter().zip(seats) {
            assert_eq!(vote["principal"], holder);
            assert_eq!(vote["actor"], holder);
        }
        assert_eq!(published["charter"]["assemblies"], draft["assemblies"]);
        assert_eq!(published["charter"]["holdings"], draft["holdings"]);
        assert_eq!(
            published["charter"],
            original["book"]["motions"][0]["proposal"]["document"]
        );
        let at = published["effectiveAt"].as_u64().unwrap();
        assert_eq!(published["publishedAt"], at);
        drop(app);
        let (app, _, _) =
            channel_app(uri.clone(), db.clone(), Default::default(), None, &provider).await;
        assert_eq!(
            original,
            charter_pair(&app, &fixed, ACCOUNT, None, 200).await
        );
        for (second, active) in [(at - 1, Value::Null), (at, json!(edition))] {
            let path = format!("{gov}?at={second}");
            assert_eq!(
                charter_pair(&app, &path, ACCOUNT, None, 200).await["active"],
                active
            );
        }
        // No client-supplied seat roll or threshold on the new motion.
        let motion = edition + 1;
        let proposal = json!({"kind":"mandate","action":"publish","text":"Internal sample","executor":REVIEWER});
        act(
            &app,
            ACCOUNT,
            "agenda",
            edition,
            convene(Some(edition), proposal),
            200,
        )
        .await;
        let mut r = motion;
        for (&who, choice) in seats.iter().zip(choices) {
            act(
                &app,
                who,
                &format!("ballot-{r}"),
                r,
                vote(motion, who, choice),
                200,
            )
            .await;
            r += 1;
        }
        let result = act(&app, ACCOUNT, "resolve", r, conclude(motion), 200).await;
        let path = format!("{gov}?at={}", now());
        let decided = charter_pair(&app, &path, ACCOUNT, None, 200).await;
        let m = &decided["book"]["motions"][1];
        assert_eq!(m["base"], edition);
        assert_eq!(m["assembly"], model);
        assert_eq!(m["procedure"], draft["assemblies"][0]["procedure"]);
        for (i, &subject) in seats.iter().enumerate() {
            assert_eq!(m["electorate"][i]["subject"], subject);
            assert_eq!(
                m["electorate"][i]["weight"],
                if model == "board" { 1 } else { units[i] }
            );
        }
        let count = &m["outcome"]["count"];
        assert_eq!(count["yes"], yes);
        assert_eq!(count["eligible"], eligible);
        assert_eq!(count["passed"], passed);
        let task = &m["outcome"]["task"];
        if passed {
            assert_eq!(task["id"], motion);
            assert_eq!(task["executor"], REVIEWER);
            assert_eq!(task["signatureVerified"], false);
            assert!(task["report"].is_null());
        } else {
            assert!(task.is_null());
        }
        let cases = if model == "sole" {
            Some(sole_dispositions(&app, &controls, edition, r + 1).await)
        } else {
            None
        };
        *role.lock().unwrap() = "viewer";
        charter_pair(&app, &path, ACCOUNT, None, 403).await;
        charter_pair(&app, &controls, ACCOUNT, None, 403).await;
        charter_pair(&app, &gov.replace(ORG, OTHER), ACCOUNT, None, 404).await;
        *role.lock().unwrap() = "member";
        drop(app);
        let (app, _, _) = channel_app(uri.clone(), db, Default::default(), None, &provider).await;
        assert_eq!(
            result,
            act(&app, ACCOUNT, "resolve", r, conclude(motion), 200).await
        );
        let restored = charter_pair(&app, &path, ACCOUNT, None, 200).await;
        assert_eq!(restored["book"], decided["book"]);
        assert_eq!(restored["active"], edition);
        assert_eq!(
            restored["revision"],
            r + 1 + if cases.is_some() { 4 } else { 0 }
        );
        if let Some(cases) = cases {
            assert_eq!(
                cases,
                charter_pair(&app, &controls, ACCOUNT, None, 200).await
            );
        }
        *role.lock().unwrap() = "admin";
        let snapshot = charter_pair(&app, root, ACCOUNT, None, 200).await;
        assert_eq!(snapshot["published"], 2);
        assert_eq!(snapshot["versions"], source["versions"]);
        assert_eq!(snapshot["templates"], source["templates"]);
        assert!(snapshot.get("governance").is_none() && snapshot.get("controls").is_none());
        app.store.db.drop().await.unwrap();
    }
}

async fn annual_foundation(app: &App, draft: Value) {
    foundation_for(app, ORG, draft).await;
}
async fn foundation_for(app: &App, org: &str, draft: Value) {
    let gov = format!("/api/v1/companies/{org}/blueprint/governance");
    app.store.durable_collection("companyOpenings").insert_one(doc!{"issuer":ISSUER,"subject":ACCOUNT,"organizationId":org,"state":"created","requestId":if org==ORG{OTHER}else{TWO}}).await.unwrap();
    for (i,(h,action)) in [
   (browser(app,ACCOUNT,Some("g".into())),json!({"kind":"convene","base":null,"opens":0,"closes":now()+600,"written":true,"proposal":{"kind":"charter","document":draft,"effectiveAt":0}})),
   (proxy(),json!({"kind":"vote","motion":1,"principal":ACCOUNT,"choice":"yes"})),
   (browser(app,REVIEWER,Some("review".into())),json!({"kind":"review","motion":1,"evidence":"Synthetic review"})),
   (proxy(),json!({"kind":"conclude","motion":1}))
 ].into_iter().enumerate(){
    expect(app,M::POST,&gov,&keyed(h,&format!("motion-{i}")),json!({"expectedRevision":i,"action":action}),200).await;
 }
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_annual_baseline_dual_channels() {
    use crate::blueprint::strategy_tests::{mandate, plan};
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let path = annual_path(
        &app,
        "getOrbitStrategy",
        "commitOrbitStrategy",
        Some("previewOrbitStrategy"),
    )
    .await;
    let url = format!("{path}?year=2027");
    let preview = format!("{path}/preview");
    expect(&app, M::GET, &url, &web(), Value::Null, 403).await;
    annual_foundation(&app, mandate()).await;
    *role.lock().unwrap() = "member";
    let denied = browser(&app, REVIEWER, Some("review".into()));
    expect(&app, M::GET, &url, &denied, Value::Null, 403).await;
    let mut p = plan();
    p["plan"]["capitalMinor"] = json!(999);
    let gap = expect(&app, M::POST, &preview, &web(), p.clone(), 200).await;
    assert_eq!(gap["blocked"], json!(["safety"]));
    expect(&app, M::POST, &path, &keyed(proxy(), "annual"), p, 409).await;
    let mut draft = plan();
    let expected = expect(&app, M::POST, &preview, &proxy(), draft.clone(), 200).await;
    let baseline = expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "annual"),
        draft.clone(),
        200,
    )
    .await;
    assert_eq!(
        expect(
            &app,
            M::POST,
            &path,
            &keyed(proxy(), "annual"),
            draft.clone(),
            200
        )
        .await,
        baseline
    );
    draft["plan"]["demand"] = json!(1);
    draft["plan"]["goals"][1]["target"] = json!(65);
    draft["expectedRevision"] = json!(5);
    draft["base"] = json!(5);
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "annual"),
        draft.clone(),
        409,
    )
    .await;
    let second = expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "forecast"),
        draft.clone(),
        200,
    )
    .await;
    assert_eq!(second["revision"], 6);
    expect(&app, M::POST, &path, &keyed(web(), "stale"), draft, 409).await;
    let result = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        result,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    assert_eq!(result["versions"][0]["evaluation"], expected);
    let next = &result["versions"][1];
    assert_eq!(next["baseline"], 5);
    assert_eq!(next["evaluation"]["allocations"][1]["key"], "repair");
    assert_eq!(next["evaluation"]["totals"][0]["observed"], 30);
    println!("strategy channels {result}");
    expect(
        &app,
        M::GET,
        &url,
        &proxy_until(now() - 120),
        Value::Null,
        401,
    )
    .await;
    for h in [proxy(), web()] {
        expect(&app, M::GET, &url.replace(ORG, OTHER), &h, Value::Null, 404).await;
    }
    expect(
        &app,
        M::GET,
        &url.replace("2027", "2028"),
        &web(),
        Value::Null,
        403,
    )
    .await;
    *role.lock().unwrap() = "viewer";
    for h in [proxy(), web()] {
        expect(&app, M::POST, &path, &keyed(h, "annual"), plan(), 403).await;
    }
    app.store.db.drop().await.unwrap()
}

async fn annual_path(app: &App, get_id: &str, post_id: &str, preview: Option<&str>) -> String {
    let api = expect(
        app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let paths = api["paths"].as_object().unwrap();
    let (path, ops) = paths
        .iter()
        .find(|(_, x)| x["get"]["operationId"] == get_id)
        .unwrap();
    assert_eq!(ops["post"]["operationId"], post_id);
    if let Some(name) = preview {
        assert_eq!(
            paths[&format!("{path}/preview")]["post"]["operationId"],
            name
        );
    }
    path.replace("{organization}", ORG)
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_accounting_source_approval_and_recovery_on_both_channels() {
    use crate::blueprint::accounting_tests::{decide, prepare, rules, sale, settings, source};
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let review = || browser(&app, REVIEWER, Some("review".into()));
    let path = annual_path(&app, "getOrbitAccounting", "commitOrbitAccounting", None).await;
    let root = path.trim_end_matches("/accounting");
    let url = format!("{path}?year=2027");
    expect(&app, M::GET, &url, &proxy(), Value::Null, 403).await;
    annual_foundation(&app, rules()).await;
    let mut instance = Value::Null;
    for (i, change) in source("USD", 1200).into_iter().enumerate() {
        instance = expect(
            &app,
            M::POST,
            root,
            &keyed(web(), &format!("input-{i}")),
            json!({"expectedRevision":4+i,"change":change}),
            200,
        )
        .await["instance"]
            .clone();
    }
    let id = instance.as_str().unwrap();
    *role.lock().unwrap() = "member";
    let make = |r: i64, a: Value| json!({"year":2027,"expectedRevision":r,"edition":4,"action":a});
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "chart"),
        make(7, settings(0)),
        403,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(review(), "chart"),
        make(7, settings(0)),
        200,
    )
    .await;
    let mut invalid = make(8, prepare(id, "order", 1, sale()));
    invalid["action"]["input"]["lines"] = json!([]);
    expect(&app, M::POST, &path, &keyed(web(), "forged"), invalid, 422).await;
    let order = prepare(id, "order", 1, sale());
    let cmd = make(8, order.clone());
    let (one, two) = tokio::join!(
        call(&app, M::POST, &path, keyed(web(), "sale"), cmd.clone()),
        call(&app, M::POST, &path, keyed(proxy(), "sale"), cmd.clone())
    );
    assert_eq!((one.0, two.0), (StatusCode::OK, StatusCode::OK));
    assert_eq!(one.2, two.2);
    let unposted = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
    assert_eq!(unposted["debit"], 0);
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "self"),
        make(9, decide(9)),
        409,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(review(), "approve"),
        make(9, decide(9)),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "duplicate"),
        make(10, order),
        409,
    )
    .await;
    let monthly = prepare(id, "service", 1, json!({"kind":"deliver","sale":9}));
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "service"),
        make(10, monthly),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(review(), "recognize"),
        make(11, decide(11)),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(review(), "close"),
        make(
            12,
            json!({"kind":"close","month":1,"evidence":"ledger review"}),
        ),
        200,
    )
    .await;
    let result = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        result,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    assert_eq!(result["debit"], 1300);
    assert_eq!(result["credit"], 1300);
    assert_eq!(result["complianceVerified"], false);
    assert_eq!(result["externalEvidenceVerified"], false);
    assert_eq!(result["deferred"][0]["recognized"], 100);
    assert_eq!(result["deferred"][0]["remaining"], 1100);
    assert_eq!(result["deferred"][0]["cash"], 1200);
    for row in result["trial"].as_array().unwrap() {
        for number in row["vouchers"].as_array().unwrap() {
            let v = result["journal"]["vouchers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["prepared"]["revision"] == *number)
                .unwrap();
            assert_eq!(v["posted"]["subject"], REVIEWER);
            assert_eq!(v["prepared"]["subject"], ACCOUNT);
            assert_eq!(v["input"]["instance"], id);
            assert_eq!(v["input"]["version"], 6);
            assert!(v["input"]["evidence"].is_string());
            assert!(v["lines"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x["account"] == row["account"]));
        }
    }
    println!("accounting channels {result}");
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "late"),
        make(
            13,
            prepare(id, "late", 1, json!({"kind":"reverse","original":11})),
        ),
        409,
    )
    .await;
    expect(
        &app,
        M::GET,
        &url,
        &proxy_until(now() - 120),
        Value::Null,
        401,
    )
    .await;
    for h in [proxy(), web()] {
        expect(&app, M::GET, &url.replace(ORG, OTHER), &h, Value::Null, 404).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [proxy(), web()] {
        expect(&app, M::POST, &path, &keyed(h, "sale"), cmd.clone(), 403).await;
    }
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn funded_effect_keeps_the_actual_hold_when_compensation_is_unconfirmed() {
    for scenario in ["failed", "reversed", "settled", "blind", "race"] {
        funded_order(scenario).await;
    }
}
fn funded_uri() -> String {
    // Arming and releasing a funded effect each require a two-document transaction.
    std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap()
}

fn recover(revision: i64) -> Value {
    flow_change(
        revision,
        json!({"kind":"effect","request":{"kind":"recover","key":"order-7"}}),
    )
}

async fn prepare_funded(app: &App, blind: bool, base: i64) -> (Value, Value, Value, Value) {
    use crate::blueprint::decision_tests::{row, table_graph};
    let admin = || browser(app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let budget = format!("/api/v1/companies/{ORG}/budget");
    let mut graph = table_graph(json!([row("auto", "permit")]));
    graph["nodes"][0]["action"]["table"]["action"] = json!(if blind {
        "simulate_blind"
    } else {
        "simulate_order"
    });
    let mut run = Value::Null;
    for (i,action) in [
        json!({"kind":"save","graph":graph}),
        json!({"kind":"publish","draft":base+1}),
        json!({"kind":"start","version":base+2,"key":"order","trigger":"manual","input":{"amountMinor":70,"values":{"brief":"synthetic"}}}),
    ].into_iter().enumerate(){
        let r=expect(app,M::POST,&root,&keyed(admin(),&format!("setup-{i}")),flow_change(base+i as i64,action),200).await;
        run=r["instance"].clone()
    }
    let entry = |key: &str, command: Value| json!({"issuer":ISSUER,"subject":ACCOUNT,"entry":{"period":202701,"key":key,"command":command}});
    let open = entry(
        "caps",
        json!({"kind":"open","currency":"USD","limits":{"company":200,"project":200,"department":200,"employee":200,"root":200}}),
    );
    expect(app, M::POST, &budget, &admin(), open, 200).await;
    let reserve = |key: &str, root: &Value, amount: i64| {
        entry(
            key,
            json!({"kind":"reserve","scope":{"root":root,"department":"ops","project":"orders","employee":"alpha"},"amount":amount}),
        )
    };
    for request in [
        reserve("other", &json!("wrong"), 70),
        reserve("short", &run, 20),
        reserve("matching", &run, 70),
    ] {
        expect(app, M::POST, &budget, &proxy(), request, 200).await;
    }
    let prepare = |month: u32, currency: &str, reservation: &str| {
        flow_change(
            base + 3,
            json!({"kind":"effect","request":{"kind":"prepare","key":"order-7","owner":"finance","run":run,"funding":{"period":month,"currency":currency,"reservation":reservation}}}),
        )
    };
    for bad in [
        prepare(202702, "USD", "matching"),
        prepare(202701, "EUR", "matching"),
        prepare(202701, "USD", "short"),
        prepare(202701, "USD", "other"),
    ] {
        expect(app, M::POST, &root, &keyed(admin(), "prepare"), bad, 409).await;
    }
    let prepared = prepare(202701, "USD", "matching");
    let accepted = expect(
        app,
        M::POST,
        &root,
        &keyed(admin(), "prepare"),
        prepared.clone(),
        200,
    )
    .await;
    let mut changed = prepare(202702, "USD", "matching");
    changed["expectedRevision"] = json!(base + 4);
    expect(app, M::POST, &root, &keyed(proxy(), "switch"), changed, 409).await;
    let settle = entry(
        "invoice",
        json!({"kind":"settle","reservation":"matching","amount":0}),
    );
    (prepared, accepted, settle, reserve("extra", &run, 41))
}

fn sent_commands(writes: &Writes) -> usize {
    writes
        .lock()
        .unwrap()
        .iter()
        .filter(|name| name.as_str() == "orbitSyntheticDeliveries")
        .count()
}

async fn service_record(app: &App, count: u64) -> Value {
    let service = app.store.durable_collection("orbitSyntheticDeliveries");
    assert_eq!(service.count_documents(doc! {}).await.unwrap(), count);
    if count == 0 {
        return Value::Null;
    }
    let mut row = service.find_one(doc! {}).await.unwrap().unwrap();
    assert_eq!(
        row.get_document("_id").unwrap(),
        &doc! {"issuer":ISSUER,"organization":ORG,"key":"order-7","step":"Original"}
    );
    row.remove("_id");
    mongodb::bson::deserialize_from_document(row).unwrap()
}

async fn interrupt_funded(at: Cut) {
    use tokio::time::{sleep, timeout, Duration};
    let (app, provider, _, _, writes, _) = bound(funded_uri()).await;
    let database = app.store.db.name().to_owned();
    let (prepared, accepted, settle, extra) = prepare_funded(&app, false, 0).await;
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let budget = format!("/api/v1/companies/{ORG}/budget");
    let month = format!("{budget}?period=202701");
    let mark = Arc::new(Interruption {
        at,
        reached: Default::default(),
        resume: Default::default(),
    });
    // Drop the in-flight request at this task's barrier, without fabricating a lease expiry.
    timeout(Duration::from_secs(15), async {
        let send = INTERRUPT.scope(
            mark.clone(),
            call(&app, M::POST, &root, keyed(proxy(), "submit"), recover(4)),
        );
        tokio::select! {
            _=mark.reached.notified()=>(),
            r=send=>panic!("{at:?} request returned early {} {}",r.0,r.2),
        }
    })
    .await
    .unwrap();
    let receipt = expect(
        &app,
        M::GET,
        &format!("{root}/operations/submit"),
        &admin(),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(receipt["revision"], 5);
    let state = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
    let item = &state["workflows"]["effects"][0];
    let lease = &item["attempts"][0];
    assert_eq!(lease["generation"], 5);
    assert_eq!(lease["armed"], true);
    let until = lease["until"].as_u64().unwrap();
    assert_eq!(until, lease["started"].as_u64().unwrap() + 30);
    let recorded = at == Cut::AfterRecord;
    let count = u64::from(at != Cut::BeforeSend);
    let mut proof = service_record(&app, count).await;
    assert_eq!(sent_commands(&writes), count as usize);
    let book = expect(&app, M::GET, &month, &admin(), Value::Null, 200).await;
    assert_eq!(book["revision"], 4);
    assert_eq!(book["receipts"][3]["balance"]["held"], 160);
    assert_eq!(book["receipts"][3]["entry"]["command"]["amount"], 70);
    if recorded {
        assert_eq!(state["revision"], 7);
        assert_eq!(item["phase"], "confirmed");
        assert_eq!(item["proofs"], json!([proof]));
        assert!(book.get("protectedEffects").is_none());
    } else {
        assert_eq!(state["revision"], 6);
        assert_eq!(item["phase"], "checking");
        assert_eq!(item["proofs"], json!([]));
        assert_eq!(book["protectedEffects"], json!(["matching"]));
        assert_eq!(
            expect(&app, M::POST, &budget, &admin(), settle.clone(), 409).await["error"],
            "budget_effect_pending"
        );
    }
    assert_eq!(
        expect(&app, M::POST, &budget, &proxy(), extra.clone(), 409).await["error"],
        "budget_limit"
    );
    println!("{at:?} cut submit={} delivery={count} phase={} lease={}..{until} held={} protected={} extra41=409",receipt,item["phase"],lease["started"],book["receipts"][3]["balance"]["held"],book["protectedEffects"]);
    drop(app);
    if !recorded {
        sleep(Duration::from_secs(until.saturating_sub(now()) + 1)).await;
    }
    let mut reconciled = None;
    let mut original = None;
    let mut sends = count as usize;
    for round in 1..=2 {
        let (app, writes, _) = channel_app(
            funded_uri(),
            database.clone(),
            Default::default(),
            None,
            &provider,
        )
        .await;
        let admin = || browser(&app, ACCOUNT, Some("g".into()));
        assert_eq!(
            expect(
                &app,
                M::POST,
                &root,
                &keyed(admin(), "submit"),
                recover(4),
                200
            )
            .await,
            receipt
        );
        assert_eq!(
            expect(
                &app,
                M::POST,
                &root,
                &keyed(proxy(), "prepare"),
                prepared.clone(),
                200
            )
            .await,
            accepted
        );
        if !recorded {
            let h = if round == 1 { admin() } else { proxy() };
            let ack = expect(
                &app,
                M::POST,
                &root,
                &keyed(h, "reconcile"),
                recover(6),
                200,
            )
            .await;
            assert_eq!(ack["revision"], 7);
            assert_eq!(reconciled.get_or_insert(ack.clone()), &ack);
        }
        let snapshot = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
        let current = &snapshot["workflows"]["effects"][0];
        assert_eq!(current["phase"], "confirmed");
        assert_eq!(current["funding"], item["funding"]);
        assert_eq!(current["binding"], item["binding"]);
        assert_eq!(current["attempts"][0], *lease);
        assert_eq!(
            current["attempts"].as_array().unwrap().len(),
            if recorded { 1 } else { 2 }
        );
        if !recorded {
            assert_eq!(current["attempts"][1]["generation"], 7);
            assert_eq!(current["attempts"][1]["armed"], count == 0);
        }
        assert_eq!(original.get_or_insert(current.clone()), current);
        let delivered = service_record(&app, 1).await;
        if proof.is_null() {
            proof = delivered.clone();
        }
        assert_eq!(delivered, proof);
        assert_eq!(current["proofs"], json!([proof]));
        assert_eq!(current["binding"], proof["binding"]);
        sends += sent_commands(&writes);
        assert_eq!(sends, 1);
        let revision = snapshot["revision"].as_i64().unwrap();
        assert_eq!(
            expect(
                &app,
                M::POST,
                &root,
                &keyed(admin(), "duplicate"),
                recover(revision),
                409
            )
            .await["error"],
            "effect_unavailable"
        );
        assert_eq!(
            expect(&app, M::POST, &budget, &admin(), extra.clone(), 409).await["error"],
            "budget_limit"
        );
        let after = expect(&app, M::GET, &month, &proxy(), Value::Null, 200).await;
        assert_eq!(after["receipts"], book["receipts"]);
        assert_eq!(after["revision"], 4);
        assert!(after.get("protectedEffects").is_none());
        println!("{at:?} recovery={round} rev={revision} delivered=1 insert_commands={sends} proof={proof} hold={} extra41=409",after["receipts"][3]);
        if round == 2 {
            let invoice = expect(&app, M::POST, &budget, &admin(), settle.clone(), 200).await;
            assert_eq!(invoice["balance"]["held"], 90);
            assert_eq!(
                expect(&app, M::POST, &budget, &proxy(), settle.clone(), 200).await,
                invoice
            );
            let closed = expect(&app, M::GET, &month, &admin(), Value::Null, 200).await;
            assert_eq!(closed["revision"], 5);
            assert_eq!(closed["receipts"][4], invoice);
            assert_eq!(service_record(&app, 1).await, proof);
            println!("{at:?} settled once {invoice}");
            app.store.db.drop().await.unwrap();
        }
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI"]
async fn blueprint_funded_four_interruptions() {
    tokio::join!(
        Box::pin(interrupt_funded(Cut::BeforeSend)),
        Box::pin(interrupt_funded(Cut::BeforeReply)),
        Box::pin(interrupt_funded(Cut::BeforeRecord)),
        Box::pin(interrupt_funded(Cut::AfterRecord)),
    );
}

async fn funded_order(scenario: &str) {
    let (app, _provider, _, _, _, _) = bound(funded_uri()).await;
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let budget = format!("/api/v1/companies/{ORG}/budget");
    let blind = matches!(scenario, "blind" | "race");
    let (prepared, accepted, settle, _) = prepare_funded(&app, blind, 0).await;
    if blind || scenario == "settled" {
        let send = call(&app, M::POST, &root, keyed(proxy(), "submit"), recover(4));
        let release = call(&app, M::POST, &budget, admin(), settle);
        let (submitted, closed) = match scenario {
            "settled" => {
                let c = release.await;
                (send.await, c)
            }
            "blind" => (send.await, release.await),
            _ => tokio::join!(send, release),
        };
        assert_eq!(submitted.0, 200);
        let state = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
        let ledger = expect(
            &app,
            M::GET,
            &format!("{budget}?period=202701"),
            &proxy(),
            Value::Null,
            200,
        )
        .await;
        let sent = app
            .store
            .durable_collection("orbitSyntheticDeliveries")
            .count_documents(mongodb::bson::doc! {})
            .await
            .unwrap();
        let intent = &state["workflows"]["effects"][0];
        if closed.0 == 200 {
            assert_ne!(scenario, "blind");
            assert_eq!(sent, 0);
            assert_eq!(ledger["receipts"][4]["balance"]["held"], 90);
            assert_eq!(intent["attempts"][0]["armed"], false);
        } else {
            assert_ne!(scenario, "settled");
            assert_eq!(closed.0, 409);
            assert_eq!(sent, 1);
            assert_eq!(intent["phase"], "frozen");
            assert_eq!(ledger["protectedEffects"], json!(["matching"]));
            assert_eq!(ledger["revision"], 4);
        }
        assert_eq!(
            accepted,
            expect(
                &app,
                M::POST,
                &root,
                &keyed(proxy(), "prepare"),
                prepared,
                200
            )
            .await
        );
        println!(
            "{scenario} settle={} delivered={sent} held={}",
            closed.0,
            ledger["receipts"].as_array().unwrap().last().unwrap()["balance"]["held"]
        );
        app.store.db.drop().await.unwrap();
        return;
    }
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "submit"),
        recover(4),
        200,
    )
    .await;
    let first = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
    let original = &first["workflows"]["effects"][0];
    assert_eq!(original["phase"], "confirmed");
    assert_eq!(original["funding"]["reservation"], "matching");
    let compensation = flow_change(
        7,
        json!({"kind":"effect","request":{"kind":"compensate","key":"order-7","reason":"cancel"}}),
    );
    if scenario == "failed" {
        app.store.db.run_command(mongodb::bson::doc!{"collMod":"orbitSyntheticDeliveries","validator":{"step":"original"}}).await.unwrap();
    }
    expect(
        &app,
        M::POST,
        &root,
        &keyed(admin(), "undo"),
        compensation,
        200,
    )
    .await;
    let retry = recover(8);
    for h in [admin(), proxy()] {
        expect(
            &app,
            M::POST,
            &root,
            &keyed(h, "recover"),
            retry.clone(),
            200,
        )
        .await;
    }
    if scenario == "reversed" {
        let state = expect(&app, M::GET, &root, &admin(), Value::Null, 200).await;
        let complete = &state["workflows"]["effects"][0];
        assert_eq!(complete["phase"], "reversed");
        assert_eq!(
            complete["proofs"][1]["previous"],
            original["proofs"][0]["reference"]
        );
        let invoice = expect(&app, M::POST, &budget, &proxy(), settle.clone(), 200).await;
        assert_eq!(invoice["balance"]["held"], 90);
        assert_eq!(
            invoice,
            expect(&app, M::POST, &budget, &admin(), settle, 200).await
        );
        assert_eq!(
            accepted,
            expect(
                &app,
                M::POST,
                &root,
                &keyed(proxy(), "prepare"),
                prepared,
                200
            )
            .await
        );
        app.store.db.drop().await.unwrap();
        return;
    }
    for h in [admin(), proxy()] {
        expect(&app, M::POST, &budget, &h, settle.clone(), 409).await;
    }
    let book = expect(
        &app,
        M::GET,
        &format!("{budget}?period=202701"),
        &proxy(),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(book["revision"], 4);
    assert_eq!(book["receipts"][3]["balance"]["held"], 160);
    assert_eq!(book["protectedEffects"], json!(["matching"]));
    let after = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
    let pending = &after["workflows"]["effects"][0];
    assert_eq!(pending["phase"], "compensating");
    assert_eq!(pending["proofs"], original["proofs"]);
    assert_eq!(pending["attempts"][1]["armed"], true);
    assert_eq!(
        accepted,
        expect(
            &app,
            M::POST,
            &root,
            &keyed(proxy(), "prepare"),
            prepared,
            200
        )
        .await
    );
    println!(
        "failed reversal retained hold={} phase={} proofs={}",
        book["receipts"][3]["balance"]["held"], pending["phase"], pending["proofs"]
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_settlements_discover_reconcile_and_close_once_across_channels() {
    use crate::blueprint::{
        accounting_tests::{decide, prepare, source},
        settlement_tests::{allocate, chart, invoice, request, rules, statement},
    };
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let review = || browser(&app, REVIEWER, Some("review".into()));
    let path = annual_path(&app, "getOrbitSettlements", "commitOrbitSettlements", None).await;
    let root = path.trim_end_matches("/settlements");
    let journal = format!("{root}/accounting");
    let url = format!("{path}?year=2027");
    expect(&app, M::GET, &url, &web(), Value::Null, 403).await;
    annual_foundation(&app, rules()).await;
    let mut instance = Value::Null;
    for (i, change) in source("USD", 1000).into_iter().enumerate() {
        instance = expect(
            &app,
            M::POST,
            root,
            &keyed(web(), &format!("input-{i}")),
            json!({"expectedRevision":4+i,"change":change}),
            200,
        )
        .await["instance"]
            .clone();
    }
    *role.lock().unwrap() = "member";
    let id = instance.as_str().unwrap();
    let make = |r: i64, a: Value| json!({"year":2027,"expectedRevision":r,"edition":4,"action":a});
    for (rev, h, a) in [
        (7, review(), chart()),
        (8, proxy(), prepare(id, "invoice", 1, invoice())),
        (9, review(), decide(9)),
    ] {
        expect(
            &app,
            M::POST,
            &journal,
            &keyed(h, &format!("journal-{rev}")),
            make(rev, a),
            200,
        )
        .await;
    }
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "request"),
        make(10, request("application")),
        200,
    )
    .await;
    for (r, key, n, expected) in [(11, "s1", 600, 400), (14, "s2", 400, 0)] {
        let same = make(r, statement(key, n));
        let receipt = expect(
            &app,
            M::POST,
            &path,
            &keyed(proxy(), key),
            same.clone(),
            200,
        )
        .await;
        assert_eq!(
            receipt,
            expect(&app, M::POST, &path, &keyed(web(), key), same, 200).await
        );
        expect(
            &app,
            M::POST,
            &path,
            &keyed(proxy(), "duplicate"),
            make(r + 1, statement(key, n)),
            409,
        )
        .await;
        expect(
            &app,
            M::POST,
            &path,
            &keyed(web(), &format!("match-{r}")),
            make(r + 1, allocate(key)),
            200,
        )
        .await;
        let before = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
        assert_eq!(before["aging"][0]["open"], n + expected);
        expect(
            &app,
            M::POST,
            &journal,
            &keyed(review(), &format!("post-{r}")),
            make(r + 2, decide(r + 2)),
            200,
        )
        .await;
        let result = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
        assert_eq!(
            result,
            expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
        );
        assert_eq!(result["aging"][0]["open"], expected);
        assert_eq!(result["paymentsEnabled"], false);
        println!("settlement channels {result}");
    }
    let mut unknown = statement("unknown", 500);
    unknown["line"]["order"] = json!(900);
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "orphan"),
        make(17, unknown),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "no-offset"),
        make(18, allocate("unknown")),
        409,
    )
    .await;
    let result = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(result["unmatched"], json!(["unknown"]));
    let balances = expect(
        &app,
        M::GET,
        &format!("{journal}?year=2027"),
        &proxy(),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(balances["deferred"][0]["cash"], 1000);
    assert_eq!(balances["deferred"][0]["receivable"], 0);
    println!("settlement unmatched {result}");
    expect(
        &app,
        M::GET,
        &url,
        &proxy_until(now() - 120),
        Value::Null,
        401,
    )
    .await;
    for h in [proxy(), web()] {
        expect(&app, M::GET, &url.replace(ORG, OTHER), &h, Value::Null, 404).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [proxy(), web()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_payable_approval_send_inquiry_and_bounce_use_three_identities() {
    use crate::blueprint::{
        accounting_tests::{decide, prepare, source},
        settlement_tests::{allocate, approve, chart, expense, request, rules, send},
    };
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let review = || browser(&app, REVIEWER, Some("review".into()));
    let check = || browser(&app, CHECK, Some("check".into()));
    let path = annual_path(&app, "getOrbitSettlements", "commitOrbitSettlements", None).await;
    let root = path.trim_end_matches("/settlements");
    let journal = format!("{root}/accounting");
    let url = format!("{path}?year=2027");
    annual_foundation(&app, rules()).await;
    let mut instance = Value::Null;
    for (i, change) in source("USD", 1000).into_iter().enumerate() {
        instance = expect(
            &app,
            M::POST,
            root,
            &keyed(web(), &format!("input-{i}")),
            json!({"expectedRevision":4+i,"change":change}),
            200,
        )
        .await["instance"]
            .clone();
    }
    *role.lock().unwrap() = "member";
    let id = instance.as_str().unwrap();
    let make = |r: i64, a: Value| json!({"year":2027,"expectedRevision":r,"edition":4,"action":a});
    let mut changed = send();
    changed["account"] = json!("changed");
    let probe = json!({"kind":"probe","order":11});
    for (r, endpoint, h, key, action, status) in [
        (7, &journal, review(), "chart", chart(), 200),
        (
            8,
            &journal,
            proxy(),
            "expense",
            prepare(id, "claim", 1, expense("expense")),
            200,
        ),
        (9, &journal, review(), "post", decide(9), 200),
        (
            10,
            &journal,
            web(),
            "reclaim",
            prepare(id, "again", 1, expense("expense")),
            409,
        ),
        (10, &path, web(), "order", request("syntheticBounce"), 200),
        (11, &path, proxy(), "self", approve(), 409),
        (11, &path, review(), "authorize", approve(), 200),
        (12, &path, web(), "tamper", changed, 409),
        (12, &path, proxy(), "dispatch", send(), 200),
        (12, &path, web(), "dispatch", send(), 200),
        (13, &path, review(), "own-check", probe.clone(), 409),
        (13, &path, check(), "verify", probe, 200),
        (14, &path, web(), "early", allocate("bank:11:return"), 409),
        (14, &path, web(), "clear", allocate("bank:11:debit"), 200),
        (15, &journal, review(), "confirm", decide(15), 200),
        (
            16,
            &journal,
            review(),
            "premature",
            json!({"kind":"close","month":1,"evidence":"due"}),
            409,
        ),
        (16, &path, proxy(), "undo", allocate("bank:11:return"), 200),
        (17, &journal, review(), "return", decide(17), 200),
    ] {
        let result = expect(
            &app,
            M::POST,
            endpoint,
            &keyed(h, key),
            make(r, action),
            status,
        )
        .await;
        println!("settlement decision {key} {status} {result}");
        if key == "dispatch" {
            assert_eq!(result["revision"], 13)
        }
        if key == "confirm" {
            let pending = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
            assert_eq!(pending["aging"][0]["state"], "reversalPending");
            assert_eq!(pending["differences"][0]["reference"], "bank:11:return");
            println!("settlement reversing {pending}")
        }
    }
    let result = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        result,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    assert_eq!(result["aging"][0]["state"], "bounced");
    assert_eq!(result["aging"][0]["open"], 1000);
    assert_eq!(result["differences"], json!([]));
    assert_eq!(result["book"]["orders"][0]["checked"]["subject"], CHECK);
    assert_eq!(
        app.store
            .durable_collection("orbitSyntheticBank")
            .count_documents(doc! {})
            .await
            .unwrap(),
        1
    );
    println!("settlement bounce {result}");
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_market_cannot_deliver_after_a_cross_channel_withdrawal() {
    let (app, _provider, role, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let url = format!("/api/v1/companies/{ORG}/blueprint");
    let mut source = Value::Null;
    for (i,change) in [
    json!({"kind":"draft","definition":graph()}),
    json!({"kind":"publish","draft":1}),
    json!({"kind":"create","version":2,"record":{"object":"brief","values":{"title":"synthetic"}}}),
 ].into_iter().enumerate(){
   source=expect(&app,M::POST,&url,&keyed(web(),&format!("source-{i}")),json!({"expectedRevision":i,"change":change}),200).await["instance"].clone();
 }
    let cmd = |rev, action: Value| json!({"expectedRevision":rev,"change":{"kind":"market","action":action}});
    let input = cmd(
        3,
        json!({"kind":"capture","customer":"sample","instance":source,"segment":"studio","evidence":"interview-1","campaign":"spring","owner":"sales","due":now()+3600}),
    );
    let contact = |kind: &str| json!({"kind":kind,"customer":"sample","purpose":"marketing","channel":"mail"});
    let mut grant = contact("consent");
    grant["until"] = json!(now() + 60);
    grant["evidence"] = json!("permit-1");
    let mut withdraw = contact("consent");
    withdraw["evidence"] = json!("withdraw-1");
    for (i, body) in [
        input.clone(),
        cmd(4, grant.clone()),
        cmd(5, contact("queue")),
        cmd(6, withdraw),
        cmd(7, grant),
    ]
    .into_iter()
    .enumerate()
    {
        let key = format!("market-{i}");
        if i == 3 {
            pause_before_journal(
                &app,
                &url,
                "market-send",
                cmd(6, json!({"kind":"simulate","customer":"sample","queued":6})),
            )
            .await;
        }
        let [first, second] = if i % 2 == 0 {
            [web(), proxy()]
        } else {
            [proxy(), web()]
        };
        let saved = expect(&app, M::POST, &url, &keyed(first, &key), body.clone(), 200).await;
        assert_eq!(
            saved,
            expect(&app, M::POST, &url, &keyed(second, &key), body, 200).await
        );
    }
    let delivery = cmd(8, json!({"kind":"simulate","customer":"sample","queued":6}));
    for h in [web(), proxy()] {
        expect(&app, M::POST, &url, &keyed(h, "out"), delivery.clone(), 409).await;
    }
    let a = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        a,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    assert_eq!(a["revision"], 8);
    assert_eq!(
        a["market"]["customers"][0]["messages"][0]["status"],
        "suppressed"
    );
    let mut changed = input.clone();
    changed["change"]["action"]["campaign"] = json!("other");
    expect(
        &app,
        M::POST,
        &url,
        &keyed(proxy(), "market-0"),
        changed,
        409,
    )
    .await;
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &url.replace(ORG, OTHER),
            &keyed(h, "outside"),
            input.clone(),
            404,
        )
        .await;
    }
    *role.lock().unwrap() = "member";
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &url,
            &keyed(h, "market-0"),
            input.clone(),
            403,
        )
        .await;
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_group_reports_authenticate_once_check_both_and_never_release_detail() {
    use crate::blueprint::{
        accounting_tests::{decide, prepare, source},
        reporting_tests::{command, origin, rules},
        settlement_tests::chart,
    };
    let (app, _provider, role, calls, writes, _) =
        bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let review = || browser(&app, REVIEWER, Some("review".into()));
    let path = annual_path(
        &app,
        "getOrbitReports",
        "publishOrbitReport",
        Some("previewOrbitReport"),
    )
    .await;
    let doc = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let group = doc["paths"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, v)| v["get"]["operationId"] == "getOrbitConsolidation")
        .unwrap()
        .0
        .replace("{organization}", ORG);
    let combined = format!("{group}?year=2027&month=1&counterparty={TWO}");
    for other in [
        TWO,
        OTHER,
        ORG,
        "NOT-AN-ID",
        "80000000-0000-4000-8000-0000000000AA",
    ] {
        for h in [web(), proxy()] {
            let err = expect(
                &app,
                M::GET,
                &combined.replace(TWO, other),
                &h,
                Value::Null,
                404,
            )
            .await;
            assert_eq!(err, json!({"error":"not_found"}))
        }
    }
    expect(
        &app,
        M::PUT,
        &format!("/api/v1/companies/{TWO}/bindings/{OTHER}"),
        &web(),
        json!({"issuer":ISSUER,"subject":ACCOUNT,"name":"Private company"}),
        200,
    )
    .await;
    let make = |r: i64, a: Value| json!({"year":2027,"edition":4,"expectedRevision":r,"action":a});
    for (org, peer, inbound) in [(ORG, TWO, true), (TWO, ORG, false)] {
        foundation_for(&app, org, rules(peer)).await;
        let reports = path.replace(ORG, org);
        let root = reports.trim_end_matches("/reporting");
        let journal = format!("{root}/accounting");
        let mut instance = Value::Null;
        for (i, change) in source("USD", 100).into_iter().enumerate() {
            instance = expect(
                &app,
                M::POST,
                root,
                &keyed(proxy(), &format!("input-{i}")),
                json!({"expectedRevision":4+i,"change":change}),
                200,
            )
            .await["instance"]
                .clone();
        }
        let id = instance.as_str().unwrap();
        for (r, h, action) in [
            (7, review(), chart()),
            (8, web(), origin(id, peer, inbound, 100)),
            (9, review(), decide(9)),
        ] {
            expect(
                &app,
                M::POST,
                &journal,
                &keyed(h, &format!("journal-{r}")),
                make(r, action),
                200,
            )
            .await;
        }
        if inbound {
            let bad = expect(
                &app,
                M::POST,
                &format!("{reports}/preview"),
                &review(),
                command(10),
                200,
            )
            .await;
            assert_eq!(bad["blocked"], json!(["delivery_period"]));
            expect(
                &app,
                M::POST,
                &reports,
                &keyed(review(), "early"),
                command(10),
                409,
            )
            .await;
            expect(
                &app,
                M::POST,
                &journal,
                &keyed(web(), "fulfil"),
                make(
                    10,
                    prepare(id, "delivery", 1, json!({"kind":"deliver","sale":9})),
                ),
                200,
            )
            .await;
            expect(
                &app,
                M::POST,
                &journal,
                &keyed(review(), "fulfil-checked"),
                make(11, decide(11)),
                200,
            )
            .await;
        }
        let rev = if inbound { 12 } else { 10 };
        let good = command(rev);
        let preview = expect(
            &app,
            M::POST,
            &format!("{reports}/preview"),
            &review(),
            good.clone(),
            200,
        )
        .await;
        assert_eq!(preview["blocked"], json!([]));
        assert_eq!(preview["closeRevision"], Value::Null);
        let via_proxy = expect(
            &app,
            M::POST,
            &format!("{reports}/preview"),
            &proxy_as(REVIEWER, now() + 60),
            good.clone(),
            200,
        )
        .await;
        assert_eq!(preview["stress"], via_proxy["stress"]);
        assert_eq!(preview["trace"], via_proxy["trace"]);
        for invalid in [HeaderMap::new(), proxy_until(now() - 180)] {
            expect(
                &app,
                M::GET,
                &format!("{reports}?year=2027"),
                &invalid,
                Value::Null,
                401,
            )
            .await;
            expect(
                &app,
                M::POST,
                &format!("{reports}/preview"),
                &invalid,
                good.clone(),
                401,
            )
            .await;
            expect(
                &app,
                M::POST,
                &reports,
                &keyed(invalid, "expired"),
                good.clone(),
                401,
            )
            .await;
        }
        for h in [web(), proxy()] {
            expect(
                &app,
                M::POST,
                &reports,
                &keyed(h, "unauthorized"),
                good.clone(),
                403,
            )
            .await;
        }
        let result = expect(
            &app,
            M::POST,
            &reports,
            &keyed(proxy_as(REVIEWER, now() + 60), "release"),
            good.clone(),
            200,
        )
        .await;
        assert_eq!(
            result,
            expect(
                &app,
                M::POST,
                &reports,
                &keyed(review(), "release"),
                good.clone(),
                200
            )
            .await
        );
        expect(
            &app,
            M::POST,
            &reports,
            &keyed(review(), "again"),
            command(rev + 1),
            409,
        )
        .await;
        let url = format!("{reports}?year=2027");
        let view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
        assert_eq!(
            view,
            expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
        );
        assert_eq!(view["reports"][0]["closeRevision"], rev + 1);
        assert_eq!(view["reports"][0]["trace"], preview["trace"]);
        println!("reporting channels {view}");
        if inbound {
            expect(&app, M::GET, &combined, &proxy(), Value::Null, 404).await;
        }
    }
    let requests = calls.lock().unwrap().len();
    let before = writes.lock().unwrap().len();
    let report = expect(&app, M::GET, &combined, &proxy(), Value::Null, 200).await;
    {
        let lock = calls.lock().unwrap();
        let actions = &lock[requests..];
        assert_eq!(
            actions
                .iter()
                .filter(|(_, p)| p.ends_with("/users/me"))
                .count(),
            1
        );
        for org in [ORG, TWO] {
            assert_eq!(
                actions
                    .iter()
                    .filter(|(_, p)| p.contains(org) && p.ends_with("/authorization"))
                    .count(),
                1
            )
        }
    }
    assert_eq!(
        report,
        expect(&app, M::GET, &combined, &web(), Value::Null, 200).await
    );
    assert_eq!(report["eliminated"], 100);
    assert_eq!(report["combined"]["receivable"], 0);
    assert_eq!(report["combined"]["payable"], 0);
    let text = report.to_string();
    for sensitive in [
        "private",
        "source",
        "journal",
        "trace",
        "voucher",
        "supplier",
        "Private company",
        "pair-private",
        "checklist",
        "instance",
    ] {
        assert!(!text.contains(sensitive))
    }
    println!("reporting consolidation {report}");
    expect(&app, M::GET, &combined, &review(), Value::Null, 404).await;
    expect(
        &app,
        M::GET,
        &combined,
        &proxy_until(now() - 180),
        Value::Null,
        401,
    )
    .await;
    expect(&app, M::GET, &combined, &HeaderMap::new(), Value::Null, 401).await;
    *role.lock().unwrap() = "peer-revoked";
    for h in [web(), proxy()] {
        expect(&app, M::GET, &combined, &h, Value::Null, 404).await;
    }
    assert_eq!(before, writes.lock().unwrap().len());
    app.store.db.drop().await.unwrap()
}

// Follow the object references in both directions after reconnecting. Neither the
// desk activity order nor the position of a job identifies its trial.
fn check_improvement_links(view: &Value, desk: &Value, runs: &Value) {
    let case = &view["cases"][0];
    let rounds = case["rounds"].as_array().unwrap();
    assert_eq!(runs.as_array().unwrap().len(), 2);
    assert_eq!(desk["activities"].as_array().unwrap().len(), 2);
    for field in ["run", "dispatch"] {
        assert_ne!(rounds[0][field], rounds[1][field]);
    }
    for field in ["strategy", "hypothesis"] {
        assert_ne!(rounds[0]["order"][field], rounds[1]["order"][field]);
    }
    for round in rounds {
        let order = &round["order"];
        let key = order["key"].as_str().unwrap();
        let id = round["run"].as_str().unwrap();
        let agenda = improvement_row(&desk["admin"]["agenda"], "key", key);
        let assignment = &agenda["assignment"];
        let activity = improvement_row(&desk["activities"], "run", id);
        let job = improvement_row(&view["jobs"], "key", key);
        let run = improvement_row(runs, "id", id);
        assert_eq!(assignment["run"], id);
        assert_eq!(assignment["dispatch"], round["dispatch"]);
        assert_eq!(assignment["subject"], case["target"]["owner"]);
        assert_eq!(assignment["decision"], order["strategy"]);
        assert_eq!(assignment["due"], order["due"]);
        assert_eq!(assignment["version"], order["version"]);
        assert_eq!(agenda["meeting"], order["meeting"]);
        assert_eq!(activity["agendaKey"], key);
        assert_eq!(activity["object"], format!("meeting-{key}"));
        assert_eq!(activity["result"], true);
        assert_eq!(activity["tickets"], json!([round["outcome"]["ticket"]]));
        assert_eq!(run["key"], activity["object"]);
        assert_eq!(run["version"], order["version"]);
        assert_eq!(run["input"]["values"]["brief"], order["strategy"]);
        let binding = &run["decisions"][0]["binding"];
        assert_eq!(binding["action"], "correct");
        assert_eq!(binding["object"], run["key"]);
        assert_eq!(binding["run"], id);
        assert_eq!(run["reports"], json!([job["report"]]));
        let event = improvement_row(&run["trace"], "key", round["dispatch"].as_str().unwrap());
        assert_eq!(event["outcome"], "guild:Completed");
        assert_eq!(
            round["dispatch"],
            format!("flow-{id}-{}", event["activation"])
        );
        assert_eq!(event["at"], round["outcome"]["executedAt"]);
        assert_eq!(event["at"], job["executedAt"]);
        println!(
            "improvement links {key} {}",
            json!({"agenda":agenda,"activity":activity,"run":run,"job":job})
        );
    }
}

// Verify the three extracts from the submitted events, independently of the API's totals.
fn check_extract(raw: &Value, measured: &Value, prior: Option<&Value>) {
    let mut events = raw["events"].as_array().unwrap().clone();
    events.sort_by_key(|e| e["event"].as_str().unwrap().to_owned());
    events.dedup();
    assert_eq!(events.len(), 2);
    assert_ne!(events[0]["event"], events[1]["event"]);
    let mut sample = raw.clone();
    sample["events"] = json!(events);
    assert_eq!(measured["sample"], sample);
    assert_eq!(
        measured["duplicates"],
        raw["events"].as_array().unwrap().len() - events.len()
    );
    let total = |field: &str| {
        events
            .iter()
            .map(|e| e[field].as_u64().unwrap())
            .sum::<u64>()
    };
    let (revenue, refund) = (total("revenue"), total("refund"));
    assert_eq!(measured["revenue"], revenue);
    assert_eq!(measured["refund"], refund);
    assert_eq!(measured["met"], revenue >= 1000);
    assert_eq!(measured["within"], refund * 10000 <= revenue * 500);
    if let Some(old) = prior {
        assert_ne!(raw["evidence"], old["sample"]["evidence"]);
        assert_eq!(
            measured["stable"],
            refund * old["revenue"].as_u64().unwrap() <= revenue * old["refund"].as_u64().unwrap()
        );
    }
}

fn improvement_row<'a>(rows: &'a Value, field: &str, key: &str) -> &'a Value {
    let mut matching = rows
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row[field] == key);
    let row = matching.next().expect("missing linked order");
    assert!(matching.next().is_none(), "duplicate {field}={key}");
    row
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_improvement_two_rounds_across_channels() {
    use crate::blueprint::{
        improvement_tests::{
            control_cmd, correction_flow, launch_cmd, mandates, order, revenue_plan, study_cmd,
        },
        pending_dispatches, record_dispatch, DispatchReport, DispatchState,
    };
    use crate::companies::{authorize, CompanyAction};
    let uri = std::env::var("TEST_MONGODB_URI").unwrap();
    let (app, provider, role, _, _, _) = bound(uri.clone()).await;
    let path = annual_path(
        &app,
        "getOrbitImprovement",
        "commitOrbitImprovement",
        Some("previewOrbitImprovement"),
    )
    .await;
    let url = format!("{path}?year=2027");
    let preview = format!("{path}/preview");
    let root = path.trim_end_matches("/improvement");
    let desk_url = format!("{root}/desk");
    let conflict = async |app: &App, path: &str, h: HeaderMap, cmd: &Value, reason: &str| {
        let (status, _, error) = call(app, M::POST, path, h, cmd.clone()).await;
        println!("improvement refusal {path} {status} {error}");
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(error["error"], reason);
    };
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let reviewer = || browser(&app, REVIEWER, Some("review".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    for h in [&web as &dyn Fn() -> HeaderMap, &proxy] {
        expect(&app, M::GET, &url, &h(), Value::Null, 403).await;
    }
    annual_foundation(&app, mandates()).await;
    expect(
        &app,
        M::POST,
        &format!("{root}/strategy"),
        &keyed(proxy(), "revenue"),
        revenue_plan(),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        root,
        &keyed(web(), "pilot"),
        flow_change(5, json!({"kind":"save","graph":correction_flow()})),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        root,
        &keyed(proxy(), "live"),
        flow_change(6, json!({"kind":"publish","draft":6})),
        200,
    )
    .await;
    let first = launch_cmd(now());
    let mut insufficient = first.clone();
    insufficient["action"]["before"]["events"] = json!([]);
    for h in [&web as &dyn Fn() -> HeaderMap, &proxy] {
        let x = expect(&app, M::POST, &preview, &h(), insufficient.clone(), 200).await;
        assert_eq!(x["known"], false);
        expect(
            &app,
            M::POST,
            &path,
            &keyed(h(), "missing"),
            insufficient.clone(),
            409,
        )
        .await;
    }
    let before = expect(&app, M::POST, &preview, &web(), first.clone(), 200).await;
    assert_eq!(
        before,
        expect(&app, M::POST, &preview, &proxy(), first.clone(), 200).await
    );
    assert_eq!(
        (before["revenue"].as_u64(), before["refund"].as_u64()),
        (Some(1000), Some(120))
    );
    assert_eq!(before["within"], false);
    assert_eq!(before["duplicates"], 1);
    check_extract(&first["action"]["before"], &before, None);
    println!("improvement launch {first}");
    let mut prior = before.clone();
    let mut reviews = vec![];
    let mut closed = vec![];
    let mut cmd = first.clone();
    let mut revision = 7;
    let mut saved = None;
    let m = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    for (key, amount, decision) in [("fix_one", 150, "reopen"), ("fix_two", 30, "adopt")] {
        if key == "fix_two" {
            assert_eq!(cmd["action"]["previous"], "fix_one");
            assert_eq!(
                expect(&app, M::POST, &preview, &proxy(), cmd.clone(), 200).await,
                prior
            );
        }
        let (maker, other) = if saved.is_none() {
            (web(), proxy())
        } else {
            (proxy(), web())
        };
        expect(
            &app,
            M::POST,
            &path,
            &keyed(peer(), "deny"),
            cmd.clone(),
            403,
        )
        .await;
        let receipt = expect(&app, M::POST, &path, &keyed(maker, key), cmd.clone(), 200).await;
        let replay = expect(&app, M::POST, &path, &keyed(other, key), cmd.clone(), 200).await;
        assert_eq!(receipt, replay);
        let run = receipt["instance"].as_str().unwrap();
        revision += 1;
        assert_eq!(receipt["revision"], revision);
        assert!(pending_dispatches(&app, &m).await.unwrap().is_empty());
        let mut injected = study_cmd(key, revision, now() - 10, 10, "adopt");
        conflict(
            &app,
            &path,
            keyed(reviewer(), "early"),
            &injected,
            "execution_unverified",
        )
        .await;
        injected["action"]["ticket"] = json!("client");
        expect(&app, M::POST, &path, &keyed(peer(), "spoof"), injected, 422).await;
        expect(
            &app,
            M::POST,
            &format!("{root}/controls"),
            &keyed(web(), &format!("allow-{key}")),
            control_cmd(revision, key, run),
            200,
        )
        .await;
        revision += 1;
        let jobs = pending_dispatches(&app, &m).await.unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].run, run);
        assert_eq!(jobs[0].values["brief"], cmd["action"]["order"]["strategy"]);
        let report = DispatchReport {
            key: jobs[0].key.clone(),
            state: DispatchState::Completed,
            ticket: format!("synthetic-{key}"),
            evidence: format!("server-evidence-{key}"),
        };
        let ack = record_dispatch(&app, &m, report.clone()).await.unwrap();
        assert_eq!(ack, record_dispatch(&app, &m, report).await.unwrap());
        revision += 1;
        assert_eq!(ack.revision, revision);
        let unreviewed = expect(&app, M::GET, &url, &reviewer(), Value::Null, 200).await;
        let job = improvement_row(&unreviewed["jobs"], "key", key);
        let executed = job["executedAt"].as_u64().unwrap();
        assert_eq!(job["report"]["key"], jobs[0].key);
        assert_eq!(
            unreviewed["cases"][0]["rounds"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["outcome"],
            Value::Null
        );
        println!("improvement pending {key} {unreviewed}");
        // The first admissible one-second cohort starts after the server timestamp.
        // One native deadline per observation. No status query or retry.
        let start = executed + 1;
        let study = study_cmd(key, revision, start, amount, decision);
        let mature = std::time::UNIX_EPOCH + std::time::Duration::from_secs(start + 2);
        tokio::time::sleep_until(
            tokio::time::Instant::now()
                + mature
                    .duration_since(std::time::SystemTime::now())
                    .unwrap_or_default(),
        )
        .await;
        // Even a mature, passing cohort is ineligible if it starts at execution.
        let simultaneous = study_cmd(key, revision, executed, 30, "adopt");
        let mut missing = study.clone();
        missing["action"]["after"]["events"] = json!([]);
        let request = json!({"kind":"close","key":key,"meeting":"standalone review"});
        let close = flow_change(revision, json!({"kind":"desk","request":request}));
        for h in [&peer as &dyn Fn() -> HeaderMap, &reviewer] {
            let (status, _, error) = call(
                &app,
                M::POST,
                root,
                keyed(h(), "direct-close"),
                close.clone(),
            )
            .await;
            println!("improvement direct-close {key} {status} {error}");
            assert_eq!(status, StatusCode::FORBIDDEN);
            for endpoint in [&preview, &path] {
                conflict(
                    &app,
                    endpoint,
                    keyed(h(), "same-second"),
                    &simultaneous,
                    "review_invalid",
                )
                .await;
            }
            let pending = expect(&app, M::POST, &preview, &h(), missing.clone(), 200).await;
            assert_eq!(pending["mature"], true);
            assert_eq!(pending["known"], false);
            assert_eq!(pending["verdict"], "pending");
            conflict(&app, &path, keyed(h(), "empty"), &missing, "study_blocked").await;
            println!("improvement pending-sample {key} {pending}");
        }
        expect(
            &app,
            M::POST,
            &path,
            &keyed(proxy(), "self"),
            study.clone(),
            403,
        )
        .await;
        let result = expect(&app, M::POST, &preview, &peer(), study.clone(), 200).await;
        assert_eq!(
            result,
            expect(&app, M::POST, &preview, &reviewer(), study.clone(), 200).await
        );
        check_extract(&study["action"]["after"], &result, Some(&prior));
        assert_eq!(result["stable"], decision == "adopt");
        assert_eq!(
            result["verdict"],
            if decision == "adopt" {
                "pass"
            } else {
                "reopen"
            }
        );
        // The Web form previews before the reviewer chooses a final decision.
        let mut draft = study.clone();
        draft["action"]["decision"] = json!("reopen");
        if draft != study {
            assert_eq!(
                expect(&app, M::POST, &preview, &reviewer(), draft.clone(), 200).await,
                result
            );
        }
        println!(
            "improvement review {key} {}",
            json!({"draft":draft,"command":study,"measure":result})
        );
        if decision == "reopen" {
            let mut promote = study.clone();
            promote["action"]["decision"] = json!("adopt");
            for h in [peer(), reviewer()] {
                conflict(
                    &app,
                    &path,
                    keyed(h, "early-adopt"),
                    &promote,
                    "study_blocked",
                )
                .await;
            }
        }
        let previewed_at = now();
        assert_eq!(
            unreviewed,
            expect(&app, M::GET, &url, &peer(), Value::Null, 200).await
        );
        let open = expect(&app, M::GET, &desk_url, &web(), Value::Null, 200).await;
        let agenda = improvement_row(&open["admin"]["agenda"], "key", key);
        assert!(agenda["followUp"].is_null());
        assert_eq!(open["revision"], revision);
        // Separate preview and adoption even with second-resolution server stamps.
        if decision == "adopt" {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        let from = now();
        let token = format!("review-{key}");
        let (a, b) = tokio::join!(
            async {
                expect(
                    &app,
                    M::POST,
                    &path,
                    &keyed(peer(), &token),
                    study.clone(),
                    200,
                )
                .await
            },
            async {
                expect(
                    &app,
                    M::POST,
                    &path,
                    &keyed(reviewer(), &token),
                    study.clone(),
                    200,
                )
                .await
            }
        );
        let until = now();
        assert_eq!(a, b);
        assert_eq!(a["instance"], run);
        revision += 1;
        assert_eq!(a["revision"], revision);
        let view = expect(&app, M::GET, &url, &reviewer(), Value::Null, 200).await;
        assert_eq!(
            view,
            expect(&app, M::GET, &url, &peer(), Value::Null, 200).await
        );
        assert_eq!(view["targets"], json!([]));
        assert_eq!(view["revision"], revision);
        let rounds = view["cases"][0]["rounds"].as_array().unwrap();
        let round = rounds.last().unwrap();
        assert_eq!(round["order"], cmd["action"]["order"]);
        assert_eq!(round["run"], run);
        assert_eq!(round["dispatch"], jobs[0].key);
        let last = &round["outcome"];
        assert_eq!(last["after"], result);
        assert_eq!(last["executedAt"], executed);
        assert_eq!(last["stamp"]["subject"], REVIEWER);
        assert_eq!(last["stamp"]["revision"], revision);
        assert_eq!(last["lesson"], study["action"]["lesson"]);
        assert_eq!(last["meeting"], study["action"]["meeting"]);
        let at = last["stamp"]["at"].as_u64().unwrap();
        assert!((from..=until).contains(&at));
        if decision == "adopt" {
            assert!(at > previewed_at);
        }
        assert_eq!(last["decision"], decision);
        assert_eq!(last["ticket"], format!("synthetic-{key}"));
        let desk = expect(&app, M::GET, &desk_url, &web(), Value::Null, 200).await;
        assert_eq!(
            desk,
            expect(&app, M::GET, &desk_url, &proxy(), Value::Null, 200).await
        );
        assert_eq!(desk["revision"], revision);
        let linked = improvement_row(&desk["admin"]["agenda"], "key", key);
        let follow = &linked["followUp"];
        assert_eq!(follow["ticket"], last["ticket"]);
        assert_eq!(follow["meeting"], last["meeting"]);
        assert_eq!(follow["author"], REVIEWER);
        assert_eq!(follow["at"], at);
        assert_eq!(follow["evidence"], job["report"]["evidence"]);
        assert_eq!(linked["assignment"], agenda["assignment"]);
        closed.push(linked.clone());
        prior = result;
        println!(
            "improvement commit {key} {}",
            json!({"previewedAt":previewed_at,"from":from,"until":until,"receipt":a})
        );
        reviews.push((token, study, a));
        println!("improvement followed {key} {follow}");
        println!("improvement reviewed {key} {view}");
        assert!(last["stamp"]["at"].as_u64().unwrap() >= start + 2);
        if let Some(ref original) = saved {
            assert_eq!(original, &rounds[0]);
            assert_eq!(rounds.len(), 2)
        }
        saved = Some(rounds[0].clone());
        cmd = json!({"year":2027,"edition":4,"expectedRevision":revision,"action":{"kind":"revise","previous":key,"order":order("fix_two",now())}});
    }
    let view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    assert_eq!(view["cases"][0]["baseline"], before);
    assert_eq!(view["jobs"].as_array().unwrap().len(), 2);
    println!("improvement channels {view}");
    let (fresh, writes, _) = channel_app(
        uri,
        app.store.db.name().to_owned(),
        Default::default(),
        None,
        &provider,
    )
    .await;
    for (token, study, original) in reviews {
        for h in [reviewer(), peer()] {
            let restored = expect(
                &fresh,
                M::POST,
                &path,
                &keyed(h, &token),
                study.clone(),
                200,
            )
            .await;
            assert_eq!(restored, original);
            println!("improvement replay {token} {restored}");
        }
    }
    let stale = study_cmd("fix_one", revision, now() - 5, 30, "adopt");
    conflict(
        &fresh,
        &path,
        keyed(peer(), "old-round"),
        &stale,
        "trial_stale",
    )
    .await;
    let mut extra = order("fix_more", now());
    extra["hypothesis"] = json!("Packing is unclear");
    extra["strategy"] = json!("Describe packing");
    let after_adoption = json!({"year":2027,"edition":4,"expectedRevision":revision,
        "action":{"kind":"revise","previous":"fix_two","order":extra}});
    for h in [web(), proxy()] {
        conflict(
            &fresh,
            &path,
            keyed(h, "revise-again"),
            &after_adoption,
            "revision_required",
        )
        .await;
    }
    assert_eq!(
        view,
        expect(&fresh, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    let desk = expect(&fresh, M::GET, &desk_url, &web(), Value::Null, 200).await;
    let agendas = &desk["admin"]["agenda"];
    assert_eq!(agendas.as_array().unwrap().len(), closed.len());
    for item in closed {
        assert_eq!(
            improvement_row(agendas, "key", item["key"].as_str().unwrap()),
            &item
        );
    }
    let snapshot = expect(&fresh, M::GET, root, &proxy(), Value::Null, 200).await;
    assert!(!writes
        .lock()
        .unwrap()
        .iter()
        .any(|name| name == "orbitBlueprints"));
    check_improvement_links(&view, &desk, &snapshot["workflows"]["runs"]);
    assert!(pending_dispatches(&fresh, &m).await.unwrap().is_empty());
    for h in [&web as &dyn Fn() -> HeaderMap, &proxy] {
        expect(
            &app,
            M::GET,
            &url.replace(ORG, OTHER),
            &h(),
            Value::Null,
            404,
        )
        .await;
        expect(
            &app,
            M::GET,
            &url.replace("2027", "2028"),
            &h(),
            Value::Null,
            403,
        )
        .await;
        expect(
            &app,
            M::POST,
            &path,
            &keyed(h(), "fix_one"),
            cmd.clone(),
            409,
        )
        .await;
    }
    for h in [&HeaderMap::new as &dyn Fn() -> HeaderMap, &|| {
        proxy_until(now() - 120)
    }] {
        expect(&app, M::GET, &url, &h(), Value::Null, 401).await;
        expect(&app, M::POST, &preview, &h(), first.clone(), 401).await;
        expect(
            &app,
            M::POST,
            &path,
            &keyed(h(), "fix_one"),
            first.clone(),
            401,
        )
        .await;
    }
    *role.lock().unwrap() = "member";
    for h in [&web as &dyn Fn() -> HeaderMap, &proxy] {
        expect(
            &app,
            M::POST,
            &path,
            &keyed(h(), "fix_one"),
            first.clone(),
            403,
        )
        .await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [&web as &dyn Fn() -> HeaderMap, &proxy] {
        expect(&app, M::GET, &url, &h(), Value::Null, 403).await;
    }
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_sales_requires_exact_current_bilateral_evidence() {
    use crate::blueprint::decision_tests::{row, table_graph};
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use ring::signature::Ed25519KeyPair;
    let (app, _provider, role, seller, buyer) = signed_sales().await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let url = format!("{root}/sales");
    let cmd = |version, action: Value| json!({"expectedRevision":version,"action":action});
    let seal = cmd(
        0,
        json!({"kind":"execute","quote":7,"seller":"verbal","buyer":"internal"}),
    );
    for h in [web(), proxy()] {
        expect(&app, M::POST, &url, &keyed(h, "verbal"), seal.clone(), 409).await;
    }
    let mut allow = row("allow", "permit");
    let mut high = row("high", "deny");
    allow["conditions"] = json!([{"field":"risk","test":{"kind":"equal","value":"normal"}}]);
    high["conditions"] = json!([{"field":"risk","test":{"kind":"equal","value":"review"}}]);
    high["verdict"] = json!({"kind":"review","serial":false,"veto":true,"quorum":1,"seats":[{"role":"finance","principal":REVIEWER}]});
    let mut graph = table_graph(json!([allow, high]));
    graph["nodes"][0]["action"]["table"]["action"] = json!("quote");
    expect(
        &app,
        M::POST,
        &root,
        &keyed(web(), "draft"),
        flow_change(0, json!({"kind":"save","graph":graph})),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "publish"),
        flow_change(1, json!({"kind":"publish","draft":1})),
        200,
    )
    .await;
    let rates = json!({"kind":"publish","currency":"USD","source":"approved schedule","rates":[
        {"sku":"analysis","unit":"slot","price":101,"floor":80,"taxBps":750,"discountLimitBps":1000},
        {"sku":"support","unit":"call","price":25,"floor":0,"taxBps":0,"discountLimitBps":0}]});
    expect(
        &app,
        M::POST,
        &url,
        &keyed(proxy(), "rates"),
        cmd(2, rates),
        200,
    )
    .await;
    let start = now();
    let mut terms = json!({"agreement":"service","kind":"initial","catalog":3,"policy":2,"customer":"buyer","sellerSigner":"seller","buyerSigner":"buyer-sign","scope":"monthly review","obligation":"supply report","capacity":"three slots","delivery":start+2000,"expires":start+1000,"lines":[
       {"sku":"analysis","mode":"once","quantity":1,"periods":1,"discountBps":1000},
       {"sku":"analysis","mode":"recurring","quantity":2,"periods":3,"discountBps":500},
       {"sku":"support","mode":"metered","quantity":7,"periods":1,"discountBps":0}]});
    let proposal = |r, t: &Value| cmd(r, json!({"kind":"propose","terms":t}));
    for (ptr, bad) in [
        ("/expires", json!(start)),
        ("/lines/0/discountBps", json!(3000)),
        ("/lines/2/periods", json!(2)),
        ("/buyerSigner", json!("seller")),
    ] {
        let mut invalid = terms.clone();
        *invalid.pointer_mut(ptr).unwrap() = bad;
        expect(
            &app,
            M::POST,
            &url,
            &keyed(web(), "invalid"),
            proposal(3, &invalid),
            409,
        )
        .await;
    }
    expect(
        &app,
        M::POST,
        &url,
        &keyed(web(), "propose"),
        proposal(3, &terms),
        200,
    )
    .await;
    let first = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
    let offer = &first["sales"]["quotes"][0];
    assert_eq!(offer["elevated"], false);
    assert_eq!(
        offer["amounts"],
        json!([
      {"gross":101,"discount":10,"net":91,"tax":7,"total":98},
      {"gross":606,"discount":30,"net":576,"tax":43,"total":619},
      {"gross":175,"discount":0,"net":175,"tax":0,"total":175}])
    );
    assert_eq!(offer["total"], 892);
    let sign = |key: &Ed25519KeyPair, q: &Value| {
        STANDARD.encode(key.sign(q["payload"].as_str().unwrap().as_bytes()).as_ref())
    };
    let execute = |rev, q: &Value| {
        cmd(
            rev,
            json!({"kind":"execute","quote":q["revision"],"seller":sign(&seller,q),"buyer":sign(&buyer,q)}),
        )
    };
    let agreed = execute(4, offer);
    for forged in [json!(""), json!("verbal"), json!(sign(&seller, offer))] {
        let mut invalid = agreed.clone();
        invalid["action"]["buyer"] = forged;
        let denial = expect(
            &app,
            M::POST,
            &url,
            &keyed(proxy(), "unsigned"),
            invalid,
            409,
        )
        .await;
        assert_eq!(denial["error"], "external_signatures_required");
    }
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &url.replace(ORG, OTHER),
            &keyed(h, "other"),
            agreed.clone(),
            404,
        )
        .await;
    }
    pause_before_journal(&app, &url, "signed", agreed.clone()).await;
    let maker = keyed(web(), "signed");
    let delegated = keyed(proxy(), "signed");
    let (ok, second) = tokio::join!(
        expect(&app, M::POST, &url, &maker, agreed.clone(), 200),
        expect(&app, M::POST, &url, &delegated, agreed.clone(), 200)
    );
    assert_eq!(ok, second);
    assert_eq!(
        ok,
        expect(
            &app,
            M::GET,
            &format!("{root}/operations/signed"),
            &web(),
            Value::Null,
            200
        )
        .await
    );
    let mut changed = agreed.clone();
    changed["action"]["seller"] = json!("other");
    expect(&app, M::POST, &url, &keyed(web(), "signed"), changed, 409).await;
    expect(
        &app,
        M::POST,
        &url,
        &keyed(proxy_until(now() - 120), "expired"),
        agreed,
        401,
    )
    .await;
    use crate::blueprint::{pending_dispatches, record_dispatch, DispatchReport, DispatchState};
    use crate::companies::{authorize, CompanyAction};
    let member = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    let graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    expect(
        &app,
        M::POST,
        &root,
        &keyed(web(), "work-draft"),
        flow_change(5, json!({"kind":"save","graph":graphs[9]})),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "work-publish"),
        flow_change(6, json!({"kind":"publish","draft":6})),
        200,
    )
    .await;
    let assign = |rev, order| cmd(rev, json!({"kind":"assign","order":order,"workflow":7}));
    expect(
        &app,
        M::POST,
        &url,
        &keyed(web(), "unbound-order"),
        assign(7, 4),
        409,
    )
    .await;
    let assigned = expect(
        &app,
        M::POST,
        &url,
        &keyed(web(), "assign"),
        assign(7, 5),
        200,
    )
    .await;
    let pending = pending_dispatches(&app, &member).await.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].values["brief"], "supply report");
    let report = DispatchReport {
        key: pending[0].key.clone(),
        ticket: "synthetic-sale".into(),
        state: DispatchState::Completed,
        evidence: "synthetic review".into(),
    };
    let done = record_dispatch(&app, &member, report).await.unwrap();
    assert_eq!(done.revision, 9);
    let mut rev = 9;
    let mut latest_order = 5;
    let mut prior = offer.clone();
    let mut originals = Value::Null;
    let states = app.store.durable_collection("orbitLifecycle");
    let company = doc! {"issuer":ISSUER,"organization":ORG,"year":0_i64};
    for kind in ["amend", "pause", "renew", "terminate"] {
        let closure = matches!(kind, "pause" | "terminate");
        if closure {
            states.insert_one(doc! {"_id":&company,"revision":1_i64,"records":{"mode":"paused","resumed":0_i64}}).await.unwrap();
        }
        let before = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
        if rev == 9 {
            originals = before["sales"]["orders"][0].clone()
        }
        terms["kind"] = json!(kind);
        terms["replaces"] = prior["revision"].clone();
        terms["delivery"] = json!(start + 2000 + rev as u64);
        terms["lines"] = if matches!(kind, "pause" | "terminate") {
            json!([])
        } else {
            json!([{"sku":"analysis","mode":"once","quantity":1,"periods":1,"discountBps":1500}])
        };
        let r = expect(
            &app,
            M::POST,
            &url,
            &keyed(proxy(), kind),
            proposal(rev, &terms),
            200,
        )
        .await;
        rev += 1;
        let after = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
        let q = after["sales"]["quotes"].as_array().unwrap().last().unwrap();
        assert_eq!(q["elevated"], true);
        assert_eq!(q["basis"], latest_order);
        let check = &after["workflows"]["runs"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["decisions"][0];
        assert_eq!(check["status"], "waiting");
        expect(
            &app,
            M::POST,
            &url,
            &keyed(web(), "pending"),
            execute(rev, q),
            409,
        )
        .await;
        let vote = flow_change(
            rev,
            json!({"kind":"signal","run":r["instance"],"activation":1,"key":"vote","signal":{"kind":"decide","reply":{"binding":check["binding"],"seat":0,"approved":true}}}),
        );
        expect(
            &app,
            M::POST,
            &root,
            &keyed(web(), "self"),
            vote.clone(),
            409,
        )
        .await;
        let reviewer = browser(&app, REVIEWER, Some("review".into()));
        expect(
            &app,
            M::POST,
            &root,
            &keyed(reviewer, &format!("vote-{kind}")),
            vote,
            200,
        )
        .await;
        rev += 1;
        let mut rebound = execute(rev, q);
        rebound["action"]["buyer"] = json!(sign(&buyer, &prior));
        expect(&app, M::POST, &url, &keyed(web(), "old"), rebound, 409).await;
        expect(
            &app,
            M::POST,
            &url,
            &keyed(proxy(), &format!("sign-{kind}")),
            execute(rev, q),
            200,
        )
        .await;
        rev += 1;
        latest_order = rev;
        prior = q.clone();
        if closure {
            assert_eq!(
                states
                    .delete_one(doc! {"_id":&company})
                    .await
                    .unwrap()
                    .deleted_count,
                1
            );
        }
    }
    terms["replaces"] = prior["revision"].clone();
    expect(
        &app,
        M::POST,
        &url,
        &keyed(web(), "ended"),
        proposal(rev, &terms),
        409,
    )
    .await;
    let last = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    assert_eq!(
        last,
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
    );
    assert_eq!(last["sales"]["orders"][0], originals);
    assert_eq!(
        last["sales"]["orders"][1]["affectedTickets"],
        json!(["synthetic-sale"])
    );
    assert_eq!(
        last["sales"]["orders"][1]["affectedRuns"],
        json!([assigned["instance"]])
    );
    assert_eq!(last["sales"]["orders"][2]["affectedTickets"], json!([]));
    expect(
        &app,
        M::POST,
        &url,
        &keyed(proxy(), "old-order"),
        assign(rev, 5),
        409,
    )
    .await;
    expect(
        &app,
        M::POST,
        &url,
        &keyed(proxy(), "ended-order"),
        assign(rev, rev),
        409,
    )
    .await;
    assert_eq!(last["sales"]["orders"].as_array().unwrap().len(), 5);
    assert_eq!(last["sales"]["quotes"][0], *offer);
    *role.lock().unwrap() = "viewer";
    expect(&app, M::POST, &url, &keyed(web(), "no-grant"), seal, 403).await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_integrity_confidential_scopes_and_independent_retest() {
    use crate::blueprint::integrity_tests::{mandates, obligation};
    let (app, _provider, role, _, _, _) = bound(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
    )
    .await;
    let path = annual_path(&app, "getOrbitIntegrity", "commitOrbitIntegrity", None).await;
    let root = path.trim_end_matches("/integrity");
    let url = format!("{path}?year=2027");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let check = || browser(&app, CHECK, Some("check".into()));
    let audit = || browser(&app, REVIEWER, Some("review".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    let command = |rev: i64, action: Value| json!({"year":2027,"edition":4,"expectedRevision":rev,"action":action});
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
    annual_foundation(&app, mandates()).await;
    let original = expect(&app, M::GET, root, &web(), Value::Null, 200).await;
    let secret = "synthetic restricted ref 751";
    let report = |category: &str, handler: &str| json!({"kind":"submit","category":category,"handler":handler,"evidence":secret});
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &path,
            &keyed(h, "admin"),
            command(0, report("report", REVIEWER)),
            403,
        )
        .await;
    }
    expect(
        &app,
        M::POST,
        &path,
        &keyed(check(), "wrong"),
        command(0, report("report", ACCOUNT)),
        403,
    )
    .await;
    for (i, kind) in ["report", "conflict", "gift", "thirdParty"]
        .into_iter()
        .enumerate()
    {
        let x = expect(
            &app,
            M::POST,
            &path,
            &keyed(check(), kind),
            command(i as i64, report(kind, REVIEWER)),
            200,
        )
        .await;
        assert_eq!(x["revision"], i + 1);
    }
    for h in [web(), proxy(), check()] {
        let v = expect(&app, M::GET, &url, &h, Value::Null, 200).await;
        assert_eq!(v["inbox"], json!([]));
        assert!(!v.to_string().contains(secret));
    }
    let assigned = expect(&app, M::GET, &url, &peer(), Value::Null, 200).await;
    assert_eq!(
        assigned,
        expect(&app, M::GET, &url, &audit(), Value::Null, 200).await
    );
    assert_eq!(assigned["inbox"].as_array().unwrap().len(), 4);
    assert_eq!(
        assigned["inbox"][0]["submission"]["stamp"]["subject"],
        CHECK
    );
    assert_eq!(assigned["inbox"][0]["submission"]["evidence"], secret);
    let at = now();
    let first = command(4, obligation(at));
    let ack = expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "obligation"),
        first.clone(),
        200,
    )
    .await;
    assert_eq!(
        ack,
        expect(
            &app,
            M::POST,
            &path,
            &keyed(web(), "obligation"),
            first.clone(),
            200
        )
        .await
    );
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "obligation"),
        command(4, obligation(at + 1)),
        409,
    )
    .await;
    let off = || json!({"kind":"assess","key":"breach","applicable":true,"appetite":8,"evidence":"charter 4"});
    let respond = |kind: &str, r: u8| json!({"kind":"respond","key":"breach","treatment":kind,"residual":r,"until":at+600,"evidence":format!("response {kind}")});
    let sample = |selected: i64, passed: bool| json!({"kind":"sample","key":"breach","selected":selected,"passed":passed,"evidence":"sampling sheet"});
    let close = || json!({"kind":"close","key":"breach","evidence":"officer decision"});
    let resolve = || json!({"kind":"resolve","submission":1,"category":"report","key":"breach","evidence":"independent response"});
    let repeat = |passed: bool, evidence: &str| json!({"kind":"retest","key":"breach","passed":passed,"evidence":evidence});
    let act = |kind: &str, e: &str| json!({"kind":kind,"key":"breach","evidence":e});
    let mut revision = 5;
    let mut unknown = off();
    unknown["applicable"] = Value::Null;
    for (step, (h, action, code, state)) in [
        (web(), off(), 403, "unknown"),
        (peer(), unknown, 200, "unknown"),
        (proxy(), respond("reduce", 3), 409, "unknown"),
        (audit(), off(), 200, "assess"),
        (web(), respond("avoid", 1), 409, "assess"),
        (proxy(), respond("avoid", 0), 200, "sample"),
        (web(), respond("reduce", 10), 200, "escalate"),
        (peer(), respond("accept", 9), 409, "escalate"),
        (proxy(), respond("transfer", 5), 200, "sample"),
        (web(), respond("accept", 5), 403, "sample"),
        (audit(), respond("accept", 5), 200, "sample"),
        (web(), act("execute", "delivery A"), 200, "sample"),
        (proxy(), act("execute", "delivery B"), 200, "sample"),
        (web(), sample(12, true), 409, "sample"),
        (peer(), sample(10, true), 409, "sample"),
        (audit(), sample(12, false), 200, "remediate"),
        (peer(), sample(13, true), 409, "remediate"),
        (audit(), repeat(true, "before repair"), 409, "remediate"),
        (peer(), resolve(), 409, "remediate"),
        (web(), act("repair", "removal A"), 200, "retest"),
        (peer(), close(), 409, "retest"),
        (proxy(), repeat(true, "self"), 409, "retest"),
        (peer(), repeat(true, "removal A"), 409, "retest"),
        (audit(), repeat(false, "still fails"), 200, "remediate"),
        (proxy(), act("repair", "removal B"), 200, "retest"),
        (peer(), repeat(true, "independent pass"), 200, "ready"),
        (audit(), close(), 200, "closed"),
        (peer(), resolve(), 200, "closed"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = expect(
            &app,
            M::POST,
            &path,
            &keyed(h, &format!("case-{step}")),
            command(revision, action),
            code,
        )
        .await;
        if code == 200 {
            revision += 1;
            assert_eq!(x["revision"], revision)
        }
        let view = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
        assert_eq!(view["risks"][0]["state"], state, "step {step}");
        assert!(!view.to_string().contains(secret));
        assert!(!view.to_string().contains(CHECK));
        println!("integrity step={step} status={code} revision={revision} state={state}");
    }
    let final_view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        final_view,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    let risk = &final_view["risks"][0]["risk"];
    assert_eq!(risk["audits"][0]["population"], json!([12, 13]));
    assert_eq!(risk["audits"][0]["retests"].as_array().unwrap().len(), 2);
    crate::blueprint::integrity_tests::check_expiry(risk.clone(), at);
    println!("integrity authorized register {final_view}");
    let assigned = expect(&app, M::GET, &url, &peer(), Value::Null, 200).await;
    assert_eq!(assigned["inbox"][0]["finding"]["risk"], "breach");
    assert_eq!(
        expect(&app, M::GET, root, &proxy(), Value::Null, 200).await,
        original
    );
    let shared = app
        .store
        .durable_collection("orbitBlueprints")
        .find_one(doc! {})
        .await
        .unwrap()
        .unwrap();
    for part in [
        secret,
        "sampling sheet",
        "removal B",
        "independent response",
    ] {
        assert!(!shared.to_string().contains(part));
    }
    for h in [&web as &dyn Fn() -> HeaderMap, &proxy] {
        expect(
            &app,
            M::GET,
            &url.replace(ORG, OTHER),
            &h(),
            Value::Null,
            404,
        )
        .await;
        expect(
            &app,
            M::GET,
            &url.replace("2027", "2028"),
            &h(),
            Value::Null,
            403,
        )
        .await;
        expect(
            &app,
            M::GET,
            &format!("{root}/operations/obligation"),
            &h(),
            Value::Null,
            404,
        )
        .await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(&app, M::GET, &url, &h, Value::Null, 401).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &path,
            &keyed(h, "obligation"),
            first.clone(),
            403,
        )
        .await;
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_integrity_revision_fence_rolls_back_and_serializes_publication() {
    use crate::blueprint::{
        guard_revision,
        integrity_tests::{mandates, obligation},
    };
    use crate::companies::{authorize, CompanyAction};
    let (app, _p, ..) = bound(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
    )
    .await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    annual_foundation(&app, mandates()).await;
    let member = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Read)
        .await
        .unwrap();
    let path = annual_path(&app, "getOrbitIntegrity", "commitOrbitIntegrity", None).await;
    let cmd = json!({"year":2027,"edition":4,"expectedRevision":0,"action":obligation(now())});
    let db = &app.store.db;
    let shared = app.store.durable_collection("orbitBlueprints");
    let filter = doc! {"_id":{"issuer":ISSUER,"organization":ORG}};
    shared
        .update_one(
            filter.clone(),
            doc! {"$set":{"future":{"vote":"unchanged"}}},
        )
        .await
        .unwrap();
    let original = shared.find_one(filter.clone()).await.unwrap().unwrap();
    let mut first = db.client().start_session().await.unwrap();
    first.start_transaction().await.unwrap();
    guard_revision(&app, &member, &mut first, 4).await.unwrap();
    let mut other = db.client().start_session().await.unwrap();
    other.start_transaction().await.unwrap();
    let fail = db
        .collection::<mongodb::bson::Document>("orbitBlueprints")
        .update_one(
            filter.clone(),
            doc! {"$inc":{"revision":1},"$set":{"future.vote":"other"}},
        )
        .session(&mut other)
        .await
        .unwrap_err();
    assert!(fail.contains_label("TransientTransactionError"), "{fail:?}");
    first.commit_transaction().await.unwrap();
    assert_eq!(
        shared.find_one(filter.clone()).await.unwrap().unwrap(),
        original
    );
    // The revision-only transaction preserved the unknown field. Full readers must
    // reject a future schema before authorization, even when the private book is empty.
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "future"),
        cmd.clone(),
        503,
    )
    .await;
    assert_eq!(
        shared.find_one(filter.clone()).await.unwrap().unwrap(),
        original
    );
    let reverted=shared.update_one(doc!{"_id":{"issuer":ISSUER,"organization":ORG},"revision":4_i64,"future.vote":"unchanged"},doc!{"$unset":{"future":""}}).await.unwrap();
    assert_eq!(reverted.modified_count, 1);
    let original = shared.find_one(filter.clone()).await.unwrap().unwrap();
    // Deliberately reject the second collection's write, then recover via the original key.
    db.create_collection("orbitIntegrity")
        .validator(doc! {"revision":{"$lt":0}})
        .await
        .unwrap();
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "fault"),
        cmd.clone(),
        503,
    )
    .await;
    assert_eq!(
        shared.find_one(filter.clone()).await.unwrap().unwrap(),
        original
    );
    let private = app.store.durable_collection("orbitIntegrity");
    assert_eq!(private.count_documents(doc! {}).await.unwrap(), 0);
    db.run_command(doc! {"collMod":"orbitIntegrity","validator":{}})
        .await
        .unwrap();
    let saved = expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "fault"),
        cmd.clone(),
        200,
    )
    .await;
    assert_eq!(
        saved,
        expect(
            &app,
            M::POST,
            &path,
            &keyed(web(), "fault"),
            cmd.clone(),
            200
        )
        .await
    );
    assert_eq!(
        shared.find_one(filter.clone()).await.unwrap().unwrap(),
        original
    );
    // A real amendment revokes the old grant before the stale write uses it.
    let gov = format!("{}/governance", path.trim_end_matches("/integrity"));
    let mut revoked = mandates();
    for g in revoked["controls"]["rules"][1]["grants"]
        .as_array_mut()
        .unwrap()
    {
        g["until"] = json!(now() - 1);
    }
    let opens = now() + 3;
    for (i,(h,action)) in [
        (web(),json!({"kind":"convene","base":4,"opens":opens,"closes":now()+600,"written":true,"proposal":{"kind":"charter","document":revoked,"effectiveAt":0}})),
        (proxy(),json!({"kind":"vote","motion":5,"principal":ACCOUNT,"choice":"yes"})),
        (browser(&app,REVIEWER,Some("review".into())),json!({"kind":"review","motion":5,"evidence":"expire grants"})),
        (proxy(),json!({"kind":"conclude","motion":5}))
    ].into_iter().enumerate(){
        if i==1 {
            // The standing charter requires notice. Issue a single vote at opening.
            tokio::time::sleep(std::time::Duration::from_secs(opens.saturating_sub(now()))).await;
        }
        expect(&app,M::POST,&gov,&keyed(h,&format!("revocation-{i}")),json!({"expectedRevision":4+i,"action":action}),200).await;
    }
    first.start_transaction().await.unwrap();
    let err = guard_revision(&app, &member, &mut first, 4)
        .await
        .unwrap_err();
    assert_eq!(err.0, StatusCode::CONFLICT);
    first.abort_transaction().await.unwrap();
    for h in [&web as &dyn Fn() -> HeaderMap, &proxy] {
        expect(
            &app,
            M::GET,
            &format!("{path}?year=2027"),
            &h(),
            Value::Null,
            403,
        )
        .await;
        expect(&app, M::POST, &path, &keyed(h(), "fault"), cmd.clone(), 403).await;
    }
    assert_eq!(
        shared
            .find_one(filter)
            .await
            .unwrap()
            .unwrap()
            .get_i64("revision")
            .unwrap(),
        8
    );
    assert_eq!(
        private
            .find_one(doc! {})
            .await
            .unwrap()
            .unwrap()
            .get_i64("revision")
            .unwrap(),
        1
    );
    println!("integrity charter 4 -> 8, race rejected, validation failure rolled back, private revision 1, expired mandate blocks both reads and replay");
}

async fn signed_sales() -> (
    App,
    MockServer,
    Arc<Mutex<&'static str>>,
    ring::signature::Ed25519KeyPair,
    ring::signature::Ed25519KeyPair,
) {
    signed_support(None).await
}
async fn signed_support(
    other: Option<&ring::signature::Ed25519KeyPair>,
) -> (
    App,
    MockServer,
    Arc<Mutex<&'static str>>,
    ring::signature::Ed25519KeyPair,
    ring::signature::Ed25519KeyPair,
) {
    signed_support_at(other, std::env::var("TEST_MONGODB_URI").unwrap()).await
}
async fn signed_support_at(
    other: Option<&ring::signature::Ed25519KeyPair>,
    uri: String,
) -> (
    App,
    MockServer,
    Arc<Mutex<&'static str>>,
    ring::signature::Ed25519KeyPair,
    ring::signature::Ed25519KeyPair,
) {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let new_key = || {
        let der = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        Ed25519KeyPair::from_pkcs8(der.as_ref()).unwrap()
    };
    let (seller, buyer) = (new_key(), new_key());
    let grant = |party: &str, subject: &str, key: &Ed25519KeyPair| json!({"issuer":ISSUER,"organization":ORG,"party":party,"subject":subject,"start":0,"until":now()+5000,"publicKey":STANDARD.encode(key.public_key().as_ref())});
    let mut buyer_grant = grant("buyer", "buyer-sign", &buyer);
    let mut mandates = vec![grant(ORG, "seller", &seller)];
    if let Some(key) = other {
        buyer_grant["supportReader"] = json!(REVIEWER);
        let mut second = grant("another", "independent", key);
        second["supportReader"] = json!(CHECK);
        mandates.push(second);
    }
    mandates.push(buyer_grant);
    let env =
        crate::Settings::from([("ORBIT_CONTRACT_SIGNERS".into(), json!(mandates).to_string())]);
    let (app, _provider, role, _, _, _) = bound_with(uri, env, None).await;
    *role.lock().unwrap() = "sales-team";

    (app, _provider, role, seller, buyer)
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_signed_deliverables_require_evidence_not_internal_completion() {
    let (app, _p, ..) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let path = format!("{root}/sales");
    let cmd = json!({"expectedRevision":0,"action":{"kind":"deliver","order":5,"step":{"kind":"respond","item":"first","accepted":true,"signature":"informal"}}});
    let (code, _, value) = call(&app, M::POST, &path, keyed(proxy(), "without-order"), cmd).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(code, StatusCode::CONFLICT, "{value}");
}

async fn publish_support_flows(app: &App, root: &str) {
    publish_sales_flows_at(app, root, 0, None).await
}
async fn publish_sales_flows_at(app: &App, root: &str, base: i64, delivery: Option<Value>) {
    use crate::blueprint::decision_tests::{row, table_graph};
    let web = || browser(app, ACCOUNT, Some("g".into()));
    let mut allow = row("allow", "permit");
    let mut high = row("high", "deny");
    allow["conditions"] = json!([{"field":"risk","test":{"kind":"equal","value":"normal"}}]);
    high["conditions"] = json!([{"field":"risk","test":{"kind":"equal","value":"review"}}]);
    high["verdict"] = json!({"kind":"review","serial":false,"veto":true,"quorum":1,"seats":[{"role":"finance","principal":REVIEWER}]});
    let mut graph = table_graph(json!([allow, high]));
    graph["nodes"][0]["action"]["table"]["action"] = json!("quote");
    let flows: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    for (r, action) in [
        json!({"kind":"save","graph":graph}),
        json!({"kind":"publish","draft":base+1}),
        json!({"kind":"save","graph":delivery.as_ref().unwrap_or(&flows[9])}),
        json!({"kind":"publish","draft":base+3}),
    ]
    .into_iter()
    .enumerate()
    {
        expect(
            app,
            M::POST,
            root,
            &keyed(web(), &format!("setup-{r}")),
            flow_change(base + r as i64, action),
            200,
        )
        .await;
    }
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_milestones_partial_acceptance_rework_and_handover() {
    use crate::blueprint::{pending_dispatches, record_dispatch, DispatchReport, DispatchState};
    use crate::companies::{authorize, CompanyAction};
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use ring::signature::Ed25519KeyPair;
    let (app, _provider, _role, seller, buyer) = signed_sales().await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let review = || browser(&app, REVIEWER, Some("review".into()));
    let member = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let url = format!("{root}/sales");
    publish_support_flows(&app, &root).await;
    let mut rev = 4;
    macro_rules! action {
        ($actor:expr,$value:expr,$status:expr) => {{
            let body=json!({"expectedRevision":rev,"action":$value});
            let k=format!("delivery-{rev}");
            let result=expect(&app,M::POST,&url,&keyed($actor,&k),body.clone(),$status).await;
            if $status==200 {
                rev+=1;
                assert_eq!(result["revision"],rev);
                if body["action"]["step"]["kind"]=="respond" {
                    assert_eq!(result,expect(&app,M::POST,&url,&keyed(proxy(),&k),body,200).await);
                }
            }
            result
        }}
    }
    action!(
        web(),
        json!({"kind":"publish","currency":"USD","source":"agreed units","rates":[{"sku":"report","unit":"page","price":100,"floor":0,"taxBps":0,"discountLimitBps":0}]}),
        200
    );
    let at = now();
    let lines: Vec<_> = (1..=3)
        .map(|i| json!({"sku":"report","mode":"once","quantity":i,"periods":1,"discountBps":0}))
        .collect();
    let mut terms = json!({"agreement":"launch","kind":"initial","catalog":5,"policy":2,"customer":"buyer","sellerSigner":"seller","buyerSigner":"buyer-sign","scope":"audit","obligation":"three reports","capacity":"booked writers","delivery":at+7000,"expires":at+600,"lines":lines,"deliverables":[
        {"milestone":"draft","item":"first","standard":"signed first","due":at+4000},
        {"milestone":"draft","item":"second","standard":"signed second","due":at+4000},
        {"milestone":"final","item":"third","standard":"signed third","due":at+5000,"prerequisite":"first"}]});
    for (ptr, bad) in [
        ("/deliverables/0/prerequisite", json!("third")),
        ("/deliverables/2/item", json!("first")),
        ("/deliverables/0/due", json!(at + 7100)),
    ] {
        let mut wrong = terms.clone();
        if ptr.ends_with("prerequisite") {
            wrong["deliverables"][0]["prerequisite"] = bad;
        } else {
            *wrong.pointer_mut(ptr).unwrap() = bad;
        }
        action!(web(), json!({"kind":"propose","terms":wrong}), 409);
    }
    let sign = |k: &Ed25519KeyPair, v: &Value| {
        STANDARD.encode(k.sign(v.as_str().unwrap().as_bytes()).as_ref())
    };
    for agreement in ["launch", "other"] {
        terms["agreement"] = json!(agreement);
        action!(proxy(), json!({"kind":"propose","terms":terms}), 200);
        let view = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
        let quote = view["sales"]["quotes"].as_array().unwrap().last().unwrap();
        assert_eq!(quote["total"], 600);
        let payload = &quote["payload"];
        action!(
            web(),
            json!({"kind":"execute","quote":quote["revision"],"seller":sign(&seller,payload),"buyer":sign(&buyer,payload)}),
            200
        );
    }
    action!(web(), json!({"kind":"assign","order":7,"workflow":4}), 409);
    let start = now();
    let reserve = |order, item: &str, resource: &str| json!({"kind":"deliver","order":order,"step":{"kind":"reserve","item":item,"resource":resource,"calendar":"shift A","start":start,"end":start+3200}});
    let task = |item: &str| json!({"kind":"deliver","order":7,"step":{"kind":"start","item":item,"workflow":4}});
    let pass = json!({"kind":"deliver","order":7,"step":{"kind":"handover","serviceOwner":"service","documentation":"case 741"}});
    action!(web(), task("first"), 409);
    action!(web(), reserve(7, "third", "room"), 200);
    let clash = action!(proxy(), reserve(9, "first", "room"), 409);
    assert_eq!(clash["error"], "resource_busy");
    action!(web(), task("third"), 409);
    let mut snapshots = Vec::new();
    let mut old_accept = String::new();
    for (item, resource, accepted, total) in [
        ("first", "desk", true, 100),
        ("second", "bench", true, 300),
        ("third", "room", false, 300),
        ("third", "backup", true, 600),
    ] {
        if resource != "room" {
            action!(web(), reserve(7, item, resource), 200);
        }
        action!(review(), task(item), 409);
        action!(web(), task(item), 200);
        let pending = pending_dispatches(&app, &member).await.unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].values["brief"], format!("signed {item}"));
        let inspect = json!({"kind":"deliver","order":7,"step":{"kind":"inspect","item":item,"evidence":"checked artifact"}});
        action!(review(), &inspect, 409);
        let done = record_dispatch(
            &app,
            &member,
            DispatchReport {
                key: pending[0].key.clone(),
                ticket: format!("fixture-{rev}"),
                state: DispatchState::Completed,
                evidence: format!("guild:studio:3:{rev:064x}"),
            },
        )
        .await
        .unwrap();
        rev += 1;
        assert_eq!(done.revision, rev);
        action!(web(), &inspect, 409);
        action!(review(), &inspect, 200);
        let v = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
        let b = v["delivery"]["bookings"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .find(|b| b["item"] == item)
            .unwrap();
        assert!(b["response"].is_null());
        assert_eq!(b["inspection"]["digest"].as_str().unwrap().len(), 64);
        let accept = sign(&buyer, &b["inspection"]["accept"]);
        let reject = sign(&buyer, &b["inspection"]["reject"]);
        let respond = |proof: &str| json!({"kind":"deliver","order":7,"step":{"kind":"respond","item":item,"accepted":accepted,"signature":proof}});
        action!(web(), &pass, 409);
        action!(proxy(), respond("verbal"), 409);
        action!(
            web(),
            respond(if accepted { &reject } else { &accept }),
            409
        );
        if resource == "backup" {
            action!(web(), respond(&old_accept), 409);
        }
        old_accept = accept.clone();
        let right = respond(if accepted { &accept } else { &reject });
        action!(web(), &right, 200);
        action!(proxy(), &right, 409);
        let v = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
        let rows = v["delivery"]["bookings"].as_array().unwrap();
        let b = rows.iter().rev().find(|b| b["item"] == item).unwrap();
        assert_eq!(b["response"]["eligibleTotal"], total);
        if !accepted {
            assert_eq!(b["response"]["minor"], 0);
        }
        for old in &snapshots {
            assert!(rows.contains(old));
        }
        snapshots.push(b.clone());
    }
    action!(web(), &pass, 200);
    action!(proxy(), &pass, 409);
    let v = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    assert_eq!(v["revision"], rev);
    assert_eq!(v["delivery"]["handovers"][0]["eligibleTotal"], 600);
    assert_eq!(v["delivery"]["bookings"].as_array().unwrap().len(), 4);
    assert_eq!(
        v,
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
    );

    // A new specification needs its own approval and both signatures.
    let prior = &v["sales"]["quotes"][1];
    action!(web(), reserve(9, "added", "fourth"), 409);
    action!(web(), reserve(9, "first", "hold"), 200);
    terms["kind"] = json!("amend");
    terms["replaces"] = prior["revision"].clone();
    terms["delivery"] = json!(at + 9000);
    terms["scope"] = json!("additional annual report");
    terms["deliverables"] =
        json!([{"item":"added","milestone":"close","standard":"additional report","due":at+8200}]);
    terms["lines"] =
        json!([{"sku":"report","mode":"once","quantity":7,"periods":1,"discountBps":0}]);
    let amendment = action!(web(), json!({"kind":"propose","terms":terms}), 200);
    let next = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
    let offer = &next["sales"]["quotes"][2];
    assert_eq!(offer["total"], 700);
    let execute = json!({"kind":"execute","quote":offer["revision"],"seller":sign(&seller,&offer["payload"]),"buyer":sign(&buyer,&offer["payload"])});
    action!(web(), &execute, 409);
    let bind = &next["workflows"]["runs"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["decisions"][0]["binding"];
    let vote = flow_change(
        rev,
        json!({"kind":"signal","run":amendment["instance"],"activation":1,"key":"vote","signal":{"kind":"decide","reply":{"binding":bind,"seat":0,"approved":true}}}),
    );
    expect(
        &app,
        M::POST,
        &root,
        &keyed(review(), "revise-approval"),
        vote,
        200,
    )
    .await;
    rev += 1;
    action!(proxy(), &execute, 200);
    let replacement = rev;
    action!(
        web(),
        json!({"kind":"deliver","order":9,"step":{"kind":"start","item":"first","workflow":4}}),
        409
    );
    let mut slot = reserve(replacement, "added", "fourth");
    slot["step"]["start"] = json!(at - 1);
    action!(web(), &slot, 409);
    slot["step"]["start"] = json!(now());
    action!(web(), &slot, 200);
    action!(
        web(),
        json!({"kind":"deliver","order":replacement,"step":{"kind":"start","item":"added","workflow":4}}),
        200
    );
    let jobs = pending_dispatches(&app, &member).await.unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].values["brief"], "additional report");
    let final_view = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    assert_eq!(final_view["revision"], rev);
    assert_eq!(final_view["sales"]["quotes"][1], *prior);
    assert_eq!(
        final_view["delivery"]["handovers"],
        v["delivery"]["handovers"]
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_privacy_restore_replays_field_withdrawals() {
    use crate::blueprint::privacy_tests::*;
    let (app, _p, role, _, _, _) = bound(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
    )
    .await;
    let path = annual_path(&app, "getOrbitPrivacy", "commitOrbitPrivacy", None).await;
    let url = format!("{path}?year=2027");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let audit = || browser(&app, REVIEWER, Some("review".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    let cmd = |rev: i64, action: Value| json!({"year":2027,"edition":4,"expectedRevision":rev,"action":action});
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
    annual_foundation(&app, mandates()).await;

    let start = now();
    let first = cmd(0, collect("address", "synthetic obsolete", start, false));
    let receipt = expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "first"),
        first.clone(),
        200,
    )
    .await;
    assert_eq!(
        receipt,
        expect(&app, M::POST, &path, &keyed(proxy(), "first"), first, 200).await
    );
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "first"),
        cmd(0, collect("other", "different", start, false)),
        409,
    )
    .await;
    let initial = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    let image = &initial["items"][0]["image"];
    let restricted = expect(&app, M::GET, &url, &audit(), Value::Null, 200).await;
    assert!(restricted["items"][0]["image"].is_null());
    assert!(!restricted.to_string().contains("synthetic obsolete"));
    assert_eq!(
        restricted,
        expect(&app, M::GET, &url, &peer(), Value::Null, 200).await
    );
    let mut wrong = image.clone();
    wrong["organizationId"] = json!(OTHER);
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "other"),
        cmd(1, json!({"kind":"restore","image":wrong})),
        404,
    )
    .await;
    let hold = |freeze| json!({"kind":"hold","id":1,"freeze":freeze,"reference":"case_hold"});
    let license = |author: &str, expires: u64| json!({"kind":"license","id":1,"permit":{"instrument":"terms","author":author,"purpose":"shipping","region":"SG","expires":expires}});
    let usage =
        |region: &str| json!({"kind":"checkUse","id":1,"region":region,"purpose":"shipping"});
    let mut rev = 1;
    for (i, (h, action, status)) in [
        (web(), usage("SG"), 409),
        (audit(), license("", start + 500), 409),
        (peer(), license("writer", start - 1), 409),
        (audit(), license("writer", start + 500), 200),
        (web(), usage("US"), 409),
        (proxy(), usage("SG"), 200),
        (
            web(),
            json!({"kind":"correct","id":1,"value":"synthetic current"}),
            200,
        ),
        (proxy(), usage("SG"), 409),
        (web(), json!({"kind":"restore","image":image}), 200),
        (
            proxy(),
            collect("country", "synthetic country", start, true),
            200,
        ),
        (web(), hold(true), 403),
        (peer(), hold(true), 200),
        (web(), json!({"kind":"withdraw","id":1}), 200),
        (proxy(), json!({"kind":"withdraw","id":6}), 200),
    ]
    .into_iter()
    .enumerate()
    {
        let result = expect(
            &app,
            M::POST,
            &path,
            &keyed(h, &format!("entry-{i}")),
            cmd(rev, action),
            status,
        )
        .await;
        if status == 200 {
            rev += 1;
            assert_eq!(result["revision"], rev)
        }
        if rev == 5 {
            let view = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
            assert_eq!(view["items"][0]["image"]["value"], "synthetic current");
            assert_eq!(view["history"][4]["action"], "discarded");
            assert!(!view.to_string().contains("obsolete"));
        }
        println!("privacy step {i} status {status} revision {rev}");
    }
    let held = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert!(held["items"][0]["image"].is_null());
    assert_eq!(held["items"][0]["held"], true);
    assert_eq!(held["items"][1]["externalPending"], true);
    let private = app.store.durable_collection("orbitPrivacy");
    let stored = private
        .find_one(doc! {})
        .await
        .unwrap()
        .unwrap()
        .to_string();
    assert!(stored.contains("synthetic current"));
    for value in ["obsolete", "synthetic country"] {
        assert!(!stored.contains(value))
    }
    expect(
        &app,
        M::POST,
        &path,
        &keyed(audit(), "release"),
        cmd(rev, hold(false)),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "restore"),
        cmd(rev + 1, json!({"kind":"restore","image":image})),
        200,
    )
    .await;
    let view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    assert_eq!(view["items"][0]["cleared"], true);
    assert_eq!(view["items"][1]["cleared"], false);
    assert_eq!(view["history"][10]["action"], "discarded");
    assert!(!private
        .find_one(doc! {})
        .await
        .unwrap()
        .unwrap()
        .to_string()
        .contains("synthetic "));
    let general = app
        .store
        .durable_collection("orbitBlueprints")
        .find_one(doc! {})
        .await
        .unwrap()
        .unwrap();
    assert!(!general.to_string().contains("synthetic current"));
    println!("privacy safe view {view}");
    // Competing clients at the same revision must converge on one receipt.
    let next = cmd(11, collect("working", "private-current", start, false));
    let web_key = keyed(web(), "new-record");
    let proxy_key = keyed(proxy(), "new-record");
    let (left, right) = tokio::join!(
        call(&app, M::POST, &path, web_key, next.clone()),
        call(&app, M::POST, &path, proxy_key, next.clone())
    );
    assert!(left.0 == StatusCode::OK || right.0 == StatusCode::OK);
    let recovered = expect(&app, M::POST, &path, &keyed(web(), "new-record"), next, 200).await;
    for (s, _, v) in [left, right] {
        if s == StatusCode::OK {
            assert_eq!(v, recovered)
        } else {
            assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE)
        }
    }
    let backup =
        expect(&app, M::GET, &url, &web(), Value::Null, 200).await["items"][2]["image"].clone();
    private
        .update_one(
            doc! {},
            doc! {"$unset":{"records.items.2.cache":"","records.items.2.index":""}},
        )
        .await
        .unwrap();
    let missing = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert!(missing["items"][2]["image"].is_null());
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "recover"),
        cmd(12, json!({"kind":"restore","image":backup})),
        200,
    )
    .await;
    let read = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(read["items"][2]["image"], backup);
    assert_eq!(read["history"][12]["action"], "restored");

    for h in [web(), proxy()] {
        expect(&app, M::GET, &url.replace(ORG, OTHER), &h, Value::Null, 404).await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(&app, M::GET, &url, &h, Value::Null, 401).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_same_customer_keys_and_messages_stay_in_the_selected_company() {
    let (app, _provider, _, _, _, _) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    expect(
        &app,
        M::PUT,
        &format!("/api/v1/companies/{TWO}/bindings/{OTHER}"),
        &web(),
        json!({"issuer":ISSUER,"subject":ACCOUNT,"name":"Synthetic"}),
        200,
    )
    .await;
    let template = discovered_path(&app, "get", "getOrbitBlueprint").await;
    let root = |org: &str| template.replace("{organization}", org);
    let left = root(ORG);
    let right = root(TWO);
    let write = async |path: &str, key: &str, revision: i64, change: Value| {
        let input = json!({"expectedRevision":revision,"change":change});
        let receipt = expect(&app, M::POST, path, &keyed(web(), key), input.clone(), 200).await;
        assert_eq!(
            receipt,
            expect(&app, M::POST, path, &keyed(proxy(), key), input, 200).await
        );
        receipt
    };
    let populate = async |path: &str, marker: &str| {
        let mut definition = graph();
        definition["objects"][0]["label"] = json!(marker);
        write(
            path,
            "draft",
            0,
            json!({"kind":"draft","definition":definition}),
        )
        .await;
        write(path, "publish", 1, json!({"kind":"publish","draft":1})).await;
        let record = write(
            path,
            "source",
            2,
            json!({"kind":"create","version":2,
            "record":{"object":"brief","values":{"title":marker}}}),
        )
        .await;
        let capture = json!({"kind":"capture","customer":"sample","instance":record["instance"],
            "segment":"studio","evidence":marker,"owner":"sales","due":now()+3600});
        let permit = json!({"kind":"consent","customer":"sample","purpose":"marketing","channel":"mail","evidence":marker,"until":now()+3600});
        let queue =
            json!({"kind":"queue","customer":"sample","purpose":"marketing","channel":"mail"});
        for (rev, key, action) in [
            (3, "lead", capture),
            (4, "permit", permit),
            (5, "queue", queue),
        ] {
            write(path, key, rev, json!({"kind":"market","action":action})).await;
        }
        record
    };
    let (a, b) = tokio::join!(populate(&left, "Redwood"), populate(&right, "Sequoia"));
    write(
        &left,
        "withdraw",
        6,
        json!({"kind":"market","action":{"kind":"consent",
        "customer":"sample","purpose":"marketing","channel":"mail","evidence":"withdrawn"}}),
    )
    .await;
    expect(
        &app,
        M::GET,
        &format!("{right}/operations/withdraw"),
        &web(),
        Value::Null,
        404,
    )
    .await;
    for (path, org, record, own, foreign, status) in [
        (left, ORG, a, "Redwood", "Sequoia", "suppressed"),
        (right, TWO, b, "Sequoia", "Redwood", "queued"),
    ] {
        let receipt = format!("{path}/operations/source");
        for headers in [web(), proxy()] {
            assert_eq!(
                expect(&app, M::GET, &receipt, &headers, Value::Null, 200).await,
                record
            );
        }
        let (code, h, view) = call(&app, M::GET, &path, web(), Value::Null).await;
        assert_eq!(code, 200);
        assert_eq!(h["cache-control"], "no-store");
        assert_eq!(
            view,
            expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await
        );
        assert!(!view.to_string().contains(foreign));
        assert_eq!(
            view["versions"][1]["definition"]["objects"][0]["label"],
            own
        );
        assert_eq!(view["views"][0]["rows"][0]["values"]["title"], own);
        let customer = &view["market"]["customers"][0];
        assert_eq!(customer["key"], "sample");
        assert_eq!(customer["sources"][0]["evidence"], own);
        assert_eq!(customer["messages"][0]["status"], status);
        // Retain the actual synthetic HTTP payload for the two-window browser replay.
        println!("ISOLATION_SNAPSHOT {org} {view}");
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_quality_stops_bad_release_and_checks_actual_restore() {
    use crate::blueprint::quality_tests::*;
    const WS: &str = "wsp_01j00000000000000000000000";
    const AG: &str = "agt_01j00000000000000000000001";
    let guild=MockServer::start(Router::new()
    .route("/v1/me",get(||async{Json(json!({"subject":ACCOUNT,"person_present":true,"memberships":[{"workspace_id":WS,"role":"admin"}]}))}))
    .route("/v1/workspaces/{ws}",get(||async{Json(json!({"id":WS,"owner":{"type":"organization","id":ORG},"state":"active"}))}))
    .route("/v1/workspaces/{ws}/agents/{agent}",get(||async{Json(json!({"id":AG,"state":"active","enabled":true,"owner":{"type":"workspace"}}))}))).await;
    let (app, _p, role, _, _, _) = bound_with(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
        crate::Settings::default(),
        Some(guild.url.clone()),
    )
    .await;
    let path = annual_path(&app, "getOrbitQuality", "commitOrbitQuality", None).await;
    let url = format!("{path}?year=2027");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let audit = || browser(&app, REVIEWER, Some("review".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    let cmd = |rev: i64, action: Value| json!({"year":2027,"edition":4,"expectedRevision":rev,"action":action});
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
    annual_foundation(&app, with_lifecycle(mandates())).await;

    let profile = format!("/api/v1/companies/{ORG}/workspaces/{WS}/agents/{AG}/profile");
    let edit = |r: i64, change: Value| json!({"issuer":ISSUER,"subject":ACCOUNT,"requestId":format!("aaaaaaaa-aaaa-4aaa-8aaa-{r:012}"),"expectedRevision":r,"change":change});
    let publish = |r: i64| {
        edit(
            r,
            json!({"kind":"publish","profile":{"mission":format!("restricted mission {r}"),"position":"invoices","task":"calc {{topic}}","values":"fair","boundaries":"none","language":"zh","output":"number"},"topic":"synthetic","limit":1024}),
        )
    };
    let freeze = |n: i64| json!({"kind":"freeze","plan":{"target":{"workspace":WS,"agent":AG,"baseline":1,"candidate":n},"risk":"confidential","minAccuracy":90,"maxMs":40,"budget":100}});
    let save = |rev: i64, action: Value, h: HeaderMap, status: u16| {
        let c = cmd(rev, action);
        let path = &path;
        let app = &app;
        async move {
            expect(
                app,
                M::POST,
                path,
                &keyed(h, &format!("op{rev}")),
                c,
                status,
            )
            .await
        }
    };
    save(0, freeze(2), audit(), 403).await;
    save(0, freeze(2), proxy(), 409).await;
    for r in 0..2 {
        expect(
            &app,
            M::POST,
            &format!("{profile}/preview"),
            &proxy(),
            publish(r),
            200,
        )
        .await;
        expect(&app, M::PUT, &profile, &web(), publish(r), 200).await;
    }
    let id = doc! {"issuer":ISSUER,"organizationId":ORG,"workspaceId":WS,"agentId":AG};
    for store in [
        app.store.employee_keys().await.unwrap().clone(),
        app.store.durable_collection("employeeBackends"),
    ] {
        store
            .insert_one(doc! {"_id":&id,"revision":1_i64,"pending":{"ref":"changing"}})
            .await
            .unwrap();
        save(0, freeze(2), web(), 409).await;
        store
            .update_one(doc! {"_id":&id}, doc! {"$unset":{"pending":""}})
            .await
            .unwrap();
    }
    save(0, freeze(2), proxy(), 200).await;
    let bad = evaluation(1, true, false);
    save(1, bad.clone(), web(), 403).await;
    let mut short = bad.clone();
    short["rows"].as_array_mut().unwrap().pop();
    save(1, short, peer(), 409).await;
    let a = save(1, bad.clone(), audit(), 200).await;
    assert_eq!(a, save(1, bad, peer(), 200).await);
    let reserve = |id: i64, task: &str, parent: Option<&str>, amount: u32| json!({"kind":"reserve","id":id,"task":task,"parent":parent,"amount":amount});
    save(2, reserve(1, "root", None, 1), peer(), 409).await;
    let confirm = json!({"kind":"confirmRestore","id":1});
    save(2, confirm.clone(), web(), 409).await;
    let restore = edit(2, json!({"kind":"restore","version":1}));
    expect(&app, M::PUT, &profile, &web(), restore, 200).await;
    save(2, confirm, proxy(), 200).await;
    expect(&app, M::PUT, &profile, &web(), publish(3), 200).await;
    save(3, freeze(4), web(), 200).await;
    save(4, evaluation(4, false, false), peer(), 200).await;
    // First let the reservation hold the charter write. The decision must
    // lose this race, and its very same key can then win against the child.
    let pause = lifecycle_vote(&app, ORG, "2027 0 Pause".into()).await;
    let mark = Arc::new(Interruption {
        at: Cut::JournalStaged,
        reached: Default::default(),
        resume: Default::default(),
    });
    let first = INTERRUPT.scope(
        mark.clone(),
        save(5, reserve(4, "root", None, 40), audit(), 200),
    );
    tokio::pin!(first);
    tokio::select! {
        _=mark.reached.notified()=>{}
        r=&mut first=>panic!("missing trial guard {r}"),
    }
    let (code, _, error) = operating_decision(&app, pause, 0, "pause").await;
    println!("private guard held for root, pause HTTP {code} {error}");
    assert!(matches!(
        code,
        StatusCode::CONFLICT | StatusCode::SERVICE_UNAVAILABLE
    ));
    mark.resume.notify_one();
    let root = first.await;
    assert_eq!(root["revision"], 6);
    let child = reserve(4, "child", Some("root"), 30);
    pause_before_private_commit(
        &app,
        &path,
        "orbitQuality",
        pause,
        audit(),
        cmd(6, child.clone()),
    )
    .await;
    let denied = save(6, child.clone(), peer(), 409).await;
    assert_eq!(denied["error"], "company_paused");
    assert_eq!(
        save(5, reserve(4, "root", None, 40), peer(), 200).await,
        root
    );
    assert_eq!(
        save(5, reserve(4, "root", None, 41), peer(), 409).await["error"],
        "idempotency_conflict"
    );
    resume_private_company(&app).await;
    assert_eq!(
        save(6, child.clone(), peer(), 200).await,
        save(6, child.clone(), audit(), 200).await
    );
    save(7, child, peer(), 409).await;
    save(7, reserve(4, "grand", Some("child"), 31), peer(), 200).await;
    save(8, reserve(4, "retry", Some("child"), 1), peer(), 409).await;
    let view = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &web(), Value::Null, 200).await
    );
    let r = &view["runs"][0];
    assert_eq!(r["after"][2]["critical"], 1);
    assert_eq!(r["before"][2]["totalMs"], 320);
    assert_eq!(r["after"][2]["totalMs"], 40);
    assert_eq!(r["rollback"], 3);
    assert_eq!(r["stop"], "critical");
    assert_eq!(view["runs"][1]["stop"], "overBudget");
    assert_eq!(view["runs"][1]["charges"].as_array().unwrap().len(), 2);
    assert!(!view.to_string().contains("restricted mission"));
    println!("quality authorized view {view}");
    expect(&app, M::PUT, &profile, &web(), publish(4), 200).await;
    save(8, freeze(5), web(), 200).await;
    let keys = app.store.employee_keys().await.unwrap();
    keys.update_one(doc! {"_id":&id}, doc! {"$inc":{"revision":1_i64}})
        .await
        .unwrap();
    save(9, evaluation(9, false, false), audit(), 409).await;

    let wind = lifecycle_vote(&app, ORG, "2027 2 WindDown".into()).await;
    apply_operating_decision(&app, wind, 2, "windDown").await;
    assert_eq!(
        save(9, reserve(4, "later", Some("child"), 1), peer(), 409).await["error"],
        "company_paused"
    );
    let measure = json!({"kind":"measure","id":4,"task":"root","actual":34});
    let settled = save(9, measure.clone(), peer(), 200).await;
    assert_eq!(settled, save(9, measure, audit(), 200).await);
    let final_view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    let charges = &final_view["runs"][1]["charges"];
    assert_eq!(charges[0]["actual"], 34);
    assert_eq!(charges[1], view["runs"][1]["charges"][1]);
    assert_eq!(final_view["runs"][0], view["runs"][0]);
    println!("private wind-down root measurement {settled} charges={charges}");

    for h in [web(), proxy()] {
        expect(&app, M::GET, &url.replace(ORG, OTHER), &h, Value::Null, 404).await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(&app, M::GET, &url, &h, Value::Null, 401).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
}

async fn incident_flow(app: &App, key: &str, action: Value) -> Value {
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let web = browser(app, ACCOUNT, Some("g".into()));
    let w = expect(app, M::GET, &root, &web, Value::Null, 200).await;
    expect(
        app,
        M::POST,
        &root,
        &keyed(proxy(), key),
        flow_change(w["revision"].as_i64().unwrap(), action),
        200,
    )
    .await
}

async fn prepare_incident(app: &App, k: &str, scope: &str) {
    use crate::blueprint::decision_tests::{row, table_graph};
    let web = || browser(app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let effect = |request: Value| json!({"kind":"effect","request":request});
    let mut g = table_graph(json!([row("auto", "permit")]));
    g["nodes"][0]["action"]["table"]["action"] = json!(scope);
    g["key"] = json!(k);
    let saved = incident_flow(app, &format!("save-{k}"), json!({"kind":"save","graph":g})).await;
    let published = incident_flow(
        app,
        &format!("publish-{k}"),
        json!({"kind":"publish","draft":saved["revision"]}),
    )
    .await;
    let run=incident_flow(app, &format!("start-{k}"),json!({"kind":"start","version":published["revision"],"key":k,"trigger":"manual","input":{"amountMinor":120,"values":{"brief":"synthetic"}}})).await;
    let state = expect(app, M::GET, &root, &web(), Value::Null, 200).await;
    let permit = json!({"expectedRevision":state["revision"],"edition":4,"need":{"scope":scope},"action":{"kind":"process","action":scope,"grant":"operator","entries":[{"object":k,"amountMinor":120,"run":run["instance"]}]}});
    expect(
        app,
        M::POST,
        &format!("{root}/controls"),
        &keyed(web(), &format!("control-{k}")),
        permit,
        200,
    )
    .await;
    incident_flow(
        app,
        &format!("prepare-{k}"),
        effect(json!({"kind":"prepare","key":k,"owner":"duty","run":run["instance"]})),
    )
    .await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_incident_three_impacts_verify_independent_correction() {
    use crate::blueprint::incident_tests::*;
    let (app, _p, role, _, _, _) = bound(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
    )
    .await;
    let path = annual_path(&app, "getOrbitIncident", "commitOrbitIncident", None).await;
    let url = format!("{path}?year=2027");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let audit = || browser(&app, REVIEWER, Some("review".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    let cmd = |rev: i64, action: Value| json!({"year":2027,"edition":4,"expectedRevision":rev,"action":action});
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
    annual_foundation(&app, mandates()).await;

    let save = |rev: i64, action: Value, h: HeaderMap, status: u16| {
        let c = cmd(rev, action);
        let path = &path;
        let app = &app;
        async move {
            expect(
                app,
                M::POST,
                path,
                &keyed(h, &format!("op{rev}")),
                c,
                status,
            )
            .await
        }
    };
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let act = |key: &str, action: Value| {
        let key = key.to_owned();
        let app = &app;
        async move { incident_flow(app, &key, action).await }
    };
    let effect = |request: Value| json!({"kind":"effect","request":request});
    for (k, scope) in [
        ("bad", "simulate_publish"),
        ("lost", "simulate_blind"),
        ("down", "simulate_order"),
        ("blocked", "simulate_blind"),
    ] {
        prepare_incident(&app, k, scope).await;
        if k != "blocked" {
            act(
                &format!("send-{k}"),
                effect(json!({"kind":"recover","key":k})),
            )
            .await;
        }
    }
    let deputy = || browser(&app, CHECK, Some("check".into()));
    let signal = |key: &str, impact: &str| json!({"kind":"signal","key":key,"impact":impact,"customers":["cust_a","cust_b"],"effects":[key],"level":1,"evidence":"signal_a"});
    let send = signal("bad", "misdirection");
    save(0, signal("bad", "outage"), web(), 409).await;
    let orig = save(0, send.clone(), proxy(), 200).await;
    assert_eq!(orig, save(0, send.clone(), web(), 200).await);
    save(1, send.clone(), web(), 200).await;
    save(2, signal("lost", "misuse"), proxy(), 200).await;
    save(3, signal("down", "outage"), web(), 200).await;
    act(
        "refuse-original",
        effect(json!({"kind":"recover","key":"blocked"})),
    )
    .await;
    let w = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    let blocked = &w["workflows"]["effects"][3];
    assert_eq!(blocked["attempts"][0]["armed"], false);
    assert_eq!(blocked["proofs"], json!([]));
    let notice = |k: &str| json!({"kind":"authorize","key":k,"notice":"on_call_only"});
    let escalate = |k: &str| json!({"kind":"escalate","key":k,"evidence":"handoff_ticket"});
    let healthy = |k: &str| json!({"kind":"health","key":k,"healthy":true,"evidence":"http_200"});
    let review = |k: &str| json!({"kind":"reviewCase","key":k,"followUp":{"factors":"stale cache","owner":ACCOUNT,"due":now()+3600,"task":"repair"}});
    save(4, notice("bad"), web(), 403).await;
    save(4, notice("bad"), peer(), 409).await;
    for (i, k) in ["bad", "lost", "down"].into_iter().enumerate() {
        let rev = 4 + 3 * i as i64;
        save(rev, escalate(k), web(), 200).await;
        save(rev + 1, notice(k), peer(), 200).await;
        save(rev + 2, healthy(k), proxy(), 200).await;
    }
    save(13, review("bad"), audit(), 409).await;
    save(13, review("lost"), peer(), 409).await;
    save(
        13,
        json!({"kind":"offer","key":"down","successor":CHECK}),
        proxy(),
        200,
    )
    .await;
    save(14, json!({"kind":"take","key":"down"}), web(), 409).await;
    save(14, json!({"kind":"take","key":"down"}), deputy(), 200).await;
    save(15, healthy("down"), web(), 409).await;
    save(15, json!({"kind":"reconcile","key":"down"}), deputy(), 200).await;
    act(
        "fix",
        effect(json!({"kind":"compensate","key":"bad","reason":"wrong address"})),
    )
    .await;
    act("read-fix", effect(json!({"kind":"recover","key":"bad"}))).await;
    save(16, json!({"kind":"reconcile","key":"bad"}), web(), 200).await;
    save(17, review("bad"), peer(), 200).await;
    let drill =
        |passed: bool| json!({"kind":"rehearse","key":"bad","passed":passed,"evidence":"repeat_a"});
    save(18, drill(false), audit(), 200).await;
    save(19, drill(true), peer(), 409).await;
    save(19, escalate("bad"), web(), 200).await;
    save(20, notice("bad"), audit(), 200).await;
    save(21, healthy("bad"), proxy(), 200).await;
    save(22, review("bad"), peer(), 200).await;
    save(23, drill(true), audit(), 200).await;
    let view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    let cases = view["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 3);
    assert_eq!(cases[0]["closed"], true);
    assert_eq!(cases[1]["lines"][0]["resolved"], false);
    assert_eq!(cases[1]["lines"][0]["owner"], "duty");
    assert_eq!(cases[2]["commander"], CHECK);
    println!("incident authorized view {view}");
    save(24, send, web(), 200).await;
    let again = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
    assert_eq!(again["cases"][0]["closed"], false);
    assert_eq!(again["cases"][0]["healthy"], false);

    for h in [web(), proxy()] {
        expect(&app, M::GET, &url.replace(ORG, OTHER), &h, Value::Null, 404).await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(&app, M::GET, &url, &h, Value::Null, 401).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
}

fn shift(revision: i64, action: Value) -> Value {
    json!({"year":2027,"edition":4,"expectedRevision":revision,"action":action})
}

async fn shift_post(
    app: &App,
    path: &str,
    h: HeaderMap,
    key: &str,
    command: Value,
    status: u16,
) -> Value {
    let channel = if h.contains_key("cookie") {
        "browser"
    } else {
        "proxy"
    };
    let (code, _, body) = call(app, M::POST, path, keyed(h, key), command.clone()).await;
    println!("incident {channel} key={key} input={command} HTTP {code} {body}");
    assert_eq!(code, status);
    body
}

async fn incident_alarm(app: &App, until: Option<u64>) -> String {
    let path = annual_path(app, "getOrbitIncident", "commitOrbitIncident", None).await;
    let mut draft = crate::blueprint::incident_tests::mandates();
    draft["controls"]["officers"] = json!([REVIEWER]);
    if let Some(end) = until {
        let rules = draft["controls"]["rules"].as_array_mut().unwrap();
        let incident = rules
            .iter_mut()
            .find(|r| r["action"] == "incident")
            .unwrap();
        assert_eq!(incident["grants"][0]["subject"], ACCOUNT);
        incident["grants"][0]["until"] = json!(end);
    }
    annual_foundation(app, draft).await;
    prepare_incident(app, "down", "simulate_order").await;
    let web = browser(app, ACCOUNT, Some("g".into()));
    let signal = json!({"kind":"signal","key":"down","impact":"outage","level":2,"customers":["cust_a"],"effects":["down"],"evidence":"alarm_a"});
    shift_post(app, &path, web, "alarm", shift(0, signal), 200).await;
    path
}

async fn open_shift(app: &App, until: Option<u64>) -> String {
    let path = incident_alarm(app, until).await;
    let take = shift(1, json!({"kind":"take","key":"down"}));
    shift_post(app, &path, proxy_as(CHECK, now() + 60), "take", take, 409).await;
    let offer = shift(1, json!({"kind":"offer","key":"down","successor":CHECK}));
    shift_post(app, &path, proxy(), "offer", offer, 200).await;
    path
}

async fn staged_shift(
    app: &App,
    path: &str,
    h: HeaderMap,
    request: Value,
    during: impl std::future::Future<Output = ()>,
) -> (StatusCode, Value) {
    let mark = Arc::new(Interruption {
        at: Cut::BeforeJournal,
        reached: Default::default(),
        resume: Default::default(),
    });
    let post = INTERRUPT.scope(mark.clone(), call(app, M::POST, path, h, request));
    tokio::pin!(post);
    tokio::select! {
        _=mark.reached.notified()=>{}
        (code,_,body)=&mut post=>panic!("before journal not reached {code} {body}"),
    }
    during.await;
    mark.resume.notify_one();
    let (status, _, result) = post.await;
    (status, result)
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_incident_revoked_while_staged() {
    let (app, _p, role, calls, _, _) = bound(funded_uri()).await;
    let path = open_shift(&app, None).await;
    let rows = app.store.durable_collection("orbitIncident");
    let before = rows.find_one(doc! {}).await.unwrap().unwrap();
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let order = shift(
        2,
        json!({"kind":"escalate","key":"down","evidence":"ticket_74"}),
    );
    let endpoint = format!("/api/v1/orgs/{ORG}/members/{ACCOUNT}/authorization");
    let count = || {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, s)| s == &endpoint)
            .count()
    };
    for (h, change, expected) in [
        (proxy(), "removed", 404),
        (web(), "removed", 404),
        (proxy(), "revoked", 404),
        (web(), "revoked", 404),
        (web(), "viewer", 403),
        (proxy(), "viewer", 403),
        (proxy(), "outage", 503),
        (web(), "outage", 503),
    ] {
        let channel = if h.contains_key("cookie") {
            "browser"
        } else {
            "proxy"
        };
        let headers = keyed(h, "dispatch");
        let start = count();
        let (status, result) = staged_shift(&app, &path, headers.clone(), order.clone(), async {
            assert_eq!(count() - start, 1);
            *role.lock().unwrap() = change;
        })
        .await;
        let after = rows.find_one(doc! {}).await.unwrap().unwrap();
        println!(
            "incident {channel} actor={ACCOUNT} input={order} cut=BeforeJournal transition={change} checks={} HTTP {status} {result} DB {}->{} unchanged={}",
            count()-start,before.get_i64("revision").unwrap(),after.get_i64("revision").unwrap(),before==after
        );
        assert_eq!(status, expected);
        assert_eq!(before, after);
        assert_eq!(count() - start, 2);
        if channel == "proxy" {
            expect(&app, M::POST, &path, &headers, order.clone(), 401).await;
        }
        for h in [web(), proxy()] {
            shift_post(&app, &path, h, "dispatch", order.clone(), expected).await;
        }
        *role.lock().unwrap() = "admin";
    }
    // A role change within the eligible set does not cancel the personal duty.
    let (status, receipt) = staged_shift(
        &app,
        &path,
        keyed(proxy(), "dispatch"),
        order.clone(),
        async {
            *role.lock().unwrap() = "member";
        },
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(receipt["revision"], 3);
    assert_eq!(
        receipt,
        shift_post(&app, &path, web(), "dispatch", order, 200).await
    );
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_incident_relief_after_revocation_and_worsening() {
    let (app, provider, role, _, writes, _) = bound(funded_uri()).await;
    let path = open_shift(&app, None).await;
    let url = format!("{path}?year=2027");
    let deputy = || proxy_as(CHECK, now() + 60);
    *role.lock().unwrap() = "lead-revoked";
    let old = shift(2, json!({"kind":"reconcile","key":"down"}));
    for h in [proxy(), browser(&app, ACCOUNT, Some("g".into()))] {
        shift_post(&app, &path, h, "reconcile", old.clone(), 404).await;
    }
    let signal = |level| json!({"kind":"signal","key":"down","impact":"outage","level":level,"customers":["cust_a","cust_b"],"effects":["down"],"evidence":"alarm_b"});
    let web = browser(&app, CHECK, Some("check".into()));
    let first = shift_post(&app, &path, web.clone(), "second", shift(2, signal(2)), 200).await;
    assert_eq!(
        first,
        shift_post(&app, &path, deputy(), "second", shift(2, signal(2)), 200).await
    );
    let before = expect(&app, M::GET, &url, &web, Value::Null, 200).await;
    shift_post(&app, &path, deputy(), "worse", shift(3, signal(1)), 200).await;
    let db = app.store.db.name().to_owned();
    drop(app);
    let (app, rebuilt_writes, _) =
        channel_app(funded_uri(), db, Default::default(), None, &provider).await;
    let view = expect(&app, M::GET, &url, &deputy(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &web, Value::Null, 200).await
    );
    let take = shift(4, json!({"kind":"take","key":"down"}));
    let (status, _, result) = call(
        &app,
        M::POST,
        &path,
        keyed(web.clone(), "take"),
        take.clone(),
    )
    .await;
    println!("incident lead removed before={before} after P1 and rebuild={view} named take={status} {result}");
    assert_eq!(status, 200);
    assert_eq!(view["cases"].as_array().unwrap().len(), 1);
    let row = &view["cases"][0];
    assert_eq!(row["offer"], CHECK);
    assert_eq!(row["commander"], ACCOUNT);
    assert_eq!(row["customers"], json!(["cust_a", "cust_b"]));
    assert_eq!(row["lines"].as_array().unwrap().len(), 1);
    assert_eq!(row["started"], before["cases"][0]["started"]);
    assert_eq!(
        row["due"].as_u64().unwrap(),
        row["timeline"][3]["at"].as_u64().unwrap() + 900
    );
    assert_eq!(
        before["cases"][0]["due"].as_u64().unwrap(),
        row["started"].as_u64().unwrap() + 1800
    );
    assert_eq!(
        result,
        shift_post(&app, &path, deputy(), "take", take, 200).await
    );
    let escalate = shift(
        5,
        json!({"kind":"escalate","key":"down","evidence":"shift_log"}),
    );
    let notice = shift(
        6,
        json!({"kind":"authorize","key":"down","notice":"on_call_only"}),
    );
    shift_post(&app, &path, deputy(), "urgent", escalate, 200).await;
    shift_post(&app, &path, web.clone(), "notice", notice.clone(), 403).await;
    shift_post(
        &app,
        &path,
        proxy_as(REVIEWER, now() + 60),
        "notice",
        notice,
        200,
    )
    .await;
    let saved = expect(&app, M::GET, &url, &web, Value::Null, 200).await;
    assert_eq!(
        saved,
        expect(&app, M::GET, &url, &deputy(), Value::Null, 200).await
    );
    println!("incident relief view {saved}");
    let record = &saved["cases"][0];
    assert_eq!(record["commander"], CHECK);
    assert!(record["offer"].is_null());
    assert_eq!(record["due"], row["due"]);
    assert_eq!(record["timeline"].as_array().unwrap().len(), 7);
    for (i, action, who) in [(5, "escalate", CHECK), (6, "authorize", REVIEWER)] {
        let event = &record["timeline"][i];
        assert_eq!(event["who"], who);
        assert_eq!(event["action"], action);
        assert_eq!(event["onTime"], true);
        assert!(event["at"].as_u64().unwrap() <= record["due"].as_u64().unwrap());
    }
    assert_eq!(sent_commands(&writes), 0);
    assert_eq!(sent_commands(&rebuilt_writes), 0);
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_incident_no_offer_is_not_an_implicit_takeover() {
    let (app, _provider, role, _, _, _) = bound(funded_uri()).await;
    let path = incident_alarm(&app, None).await;
    let rows = app.store.durable_collection("orbitIncident");
    let before = rows.find_one(doc! {}).await.unwrap().unwrap();
    *role.lock().unwrap() = "lead-revoked";
    let offer = shift(1, json!({"kind":"offer","key":"down","successor":CHECK}));
    let take = shift(1, json!({"kind":"take","key":"down"}));
    let command = shift(1, json!({"kind":"reconcile","key":"down"}));
    for (subject, grant_name, action, expected) in [
        (ACCOUNT, "g", offer, 404),
        (CHECK, "check", take.clone(), 409),
        (CHECK, "check", command, 409),
        (REVIEWER, "review", take, 403),
    ] {
        for h in [
            browser(&app, subject, Some(grant_name.into())),
            proxy_as(subject, now() + 60),
        ] {
            shift_post(&app, &path, h, "vacant", action.clone(), expected).await;
        }
    }
    let view = expect(
        &app,
        M::GET,
        &format!("{path}?year=2027"),
        &proxy_as(CHECK, now() + 60),
        Value::Null,
        200,
    )
    .await;
    println!("incident vacant view {view}");
    assert_eq!(view["cases"][0]["commander"], ACCOUNT);
    assert!(view["cases"][0]["offer"].is_null());
    assert_eq!(before, rows.find_one(doc! {}).await.unwrap().unwrap());
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_incident_end_of_mandate_during_decision() {
    for expiry in [false, true] {
        let (app, _provider, _, _, _, _) = bound(funded_uri()).await;
        let until = expiry.then(|| now() + 10);
        let path = open_shift(&app, until).await;
        let rows = app.store.durable_collection("orbitIncident");
        let before = rows.find_one(doc! {}).await.unwrap().unwrap();
        let web = || browser(&app, ACCOUNT, Some("g".into()));
        let order = shift(
            2,
            json!({"kind":"health","key":"down","healthy":true,"evidence":"probe"}),
        );
        let withdraw = async {
            if let Some(end) = until {
                let started = now();
                assert!(started < end);
                tokio::time::sleep(std::time::Duration::from_secs(end - started + 1)).await;
                assert!(now() >= end);
            } else {
                let root = format!("/api/v1/companies/{ORG}/blueprint");
                let w = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
                let stop = json!({
                    "expectedRevision": w["revision"], "edition":4, "need":{"scope":"incident"},
                    "action":{"kind":"stop","target":{"kind":"employee","agent":ACCOUNT},"reason":"shift ended"}
                });
                let reviewer = keyed(proxy_as(REVIEWER, now() + 60), "stop");
                let receipt = expect(
                    &app,
                    M::POST,
                    &format!("{root}/controls"),
                    &reviewer,
                    stop,
                    200,
                )
                .await;
                println!("incident independent personal stop {receipt}");
            }
        };
        let (status, result) =
            staged_shift(&app, &path, keyed(web(), "probe"), order.clone(), withdraw).await;
        let after = rows.find_one(doc! {}).await.unwrap().unwrap();
        println!(
            "incident until={until:?} at={} suspended decision HTTP {status} {result} unchanged={}",
            now(),
            before == after
        );
        assert_eq!(status, 403);
        assert_eq!(before, after);
        let offer = shift(1, json!({"kind":"offer","key":"down","successor":CHECK}));
        for (h, replay) in [(web(), web()), (proxy(), proxy())] {
            shift_post(&app, &path, h, "probe", order.clone(), 403).await;
            shift_post(&app, &path, replay, "offer", offer.clone(), 403).await;
        }
        let take = shift(2, json!({"kind":"take","key":"down"}));
        let deputy = browser(&app, CHECK, Some("check".into()));
        let accepted = shift_post(&app, &path, deputy, "take", take, 200).await;
        assert_eq!(accepted["revision"], 3);
        let view = expect(
            &app,
            M::GET,
            &format!("{path}?year=2027"),
            &proxy_as(CHECK, now() + 60),
            Value::Null,
            200,
        )
        .await;
        println!("incident mandate relief {view}");
        assert_eq!(view["cases"][0]["commander"], CHECK);
        assert_eq!(view["cases"][0]["healthy"], false);
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_incident_interrupted_handoff_has_one_winner() {
    let (app, provider, role, _, _, _) = bound(funded_uri()).await;
    let path = open_shift(&app, None).await;
    let rows = app.store.durable_collection("orbitIncident");
    let before = rows.find_one(doc! {}).await.unwrap().unwrap();
    let deputy = || proxy_as(CHECK, now() + 60);
    let take = |r| shift(r, json!({"kind":"take","key":"down"}));
    let reconcile = |r| shift(r, json!({"kind":"reconcile","key":"down"}));
    let (status, result) = staged_shift(&app, &path, keyed(deputy(), "take"), take(2), async {
        *role.lock().unwrap() = "deputy-revoked";
    })
    .await;
    println!("incident deputy removed mid-take HTTP {status} {result}");
    assert_eq!(status, 404);
    *role.lock().unwrap() = "admin";
    // Cancel the future before the write, then reconnect using a separate Mongo client.
    let mark = Arc::new(Interruption {
        at: Cut::BeforeJournal,
        reached: Default::default(),
        resume: Default::default(),
    });
    tokio::select! {
        _=mark.reached.notified()=>{},
        r=INTERRUPT.scope(mark.clone(),call(&app,M::POST,&path,keyed(deputy(),"take"),take(2)))=>panic!("early reply {}",r.0)
    }
    assert_eq!(before, rows.find_one(doc! {}).await.unwrap().unwrap());
    let (other, _, _) = channel_app(
        funded_uri(),
        app.store.db.name().into(),
        Default::default(),
        None,
        &provider,
    )
    .await;
    let web = || browser(&other, CHECK, Some("check".into()));
    shift_post(&other, &path, web(), "reconcile", reconcile(2), 409).await;
    shift_post(&app, &path, proxy(), "old", reconcile(2), 200).await;
    shift_post(&other, &path, web(), "take", take(2), 409).await;
    let (lost, error) = staged_shift(&app, &path, keyed(proxy(), "stale"), reconcile(3), async {
        let win = shift_post(&other, &path, web(), "take", take(3), 200).await;
        assert_eq!(win["revision"], 4);
        assert_eq!(
            win,
            shift_post(&app, &path, deputy(), "take", take(3), 200).await
        );
    })
    .await;
    println!("incident take wins r4 competing old HTTP {lost} {error}");
    assert_eq!(lost, 409);
    assert_eq!(error["error"], "revision_conflict");
    for h in [browser(&app, ACCOUNT, Some("g".into())), proxy()] {
        shift_post(&app, &path, h, "late", reconcile(4), 409).await;
    }
    shift_post(&other, &path, web(), "reconcile", reconcile(4), 200).await;
    let url = format!("{path}?year=2027");
    let view = expect(&other, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &deputy(), Value::Null, 200).await
    );
    println!("incident serialized view {view}");
    let row = &view["cases"][0];
    assert_eq!(row["commander"], CHECK);
    assert!(row["offer"].is_null());
    assert_eq!(row["timeline"].as_array().unwrap().len(), 5);
    for (i, who, action) in [
        (2, ACCOUNT, "pending"),
        (3, CHECK, "take"),
        (4, CHECK, "pending"),
    ] {
        assert_eq!(row["timeline"][i]["action"], action);
        assert_eq!(row["timeline"][i]["who"], who);
    }
}

// Add the same independent lifecycle executor as in the company pause tests.
fn with_lifecycle(mut draft: Value) -> Value {
    let terms = crate::blueprint::lifecycle_tests::mandates(TWO);
    draft["assemblies"][0]["procedure"]["noticeSeconds"] = json!(0);
    for (target, source) in [
        ("/articles", &terms["articles"]),
        ("/controls/rules", &terms["controls"]["rules"]),
    ] {
        let entry = source
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["action"] == "lifecycle")
            .unwrap();
        draft
            .pointer_mut(target)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .push(entry.clone());
    }
    draft
}

async fn operating_decision(
    app: &App,
    motion: i64,
    revision: i64,
    directive: &str,
) -> (StatusCode, HeaderMap, Value) {
    let path = format!("/api/v1/companies/{ORG}/blueprint/lifecycle");
    let cmd = json!({"year":2027,"edition":4,"expectedRevision":revision,"action":{"kind":"decide","motion":motion,"directive":directive}});
    let executor = browser(app, CHECK, Some("check".into()));
    call(app, M::POST, &path, keyed(executor, directive), cmd).await
}

async fn apply_operating_decision(app: &App, motion: i64, revision: i64, directive: &str) {
    let (status, _, result) = operating_decision(app, motion, revision, directive).await;
    assert_eq!(status, 200, "{result}");
    assert_eq!(result["revision"], revision + 1);
    let view = expect(
        app,
        M::GET,
        &format!("/api/v1/companies/{ORG}/blueprint/lifecycle?year=2027"),
        &proxy(),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(view["revision"], revision + 1);
    assert_eq!(
        view["mode"],
        match directive {
            "pause" => "paused",
            "resume" => "active",
            "windDown" => "windingDown",
            _ => unreachable!(),
        }
    );
    println!(
        "private decision {directive} motion={motion} receipt={result} mode={}",
        view["mode"]
    );
}

// The vote is already final. Only the first lifecycle decision, which restores
// the charter revision, commits between fresh-work preflight and private CAS.
async fn pause_before_private_commit(
    app: &App,
    path: &str,
    collection: &str,
    motion: i64,
    headers: HeaderMap,
    request: Value,
) {
    let rows = app.store.durable_collection(collection);
    let filter = doc! {"_id.issuer":ISSUER,"_id.organization":ORG};
    let before = rows.find_one(filter.clone()).await.unwrap().unwrap();
    let rev = before.get_i64("revision").unwrap();
    assert_eq!(request["expectedRevision"], rev);
    let charter = app.store.durable_collection("orbitBlueprints");
    let original = charter.find_one(filter.clone()).await.unwrap().unwrap();
    let gate = app.store.durable_collection("orbitLifecycle");
    assert!(gate.find_one(filter.clone()).await.unwrap().is_none());
    let mark = Arc::new(Interruption {
        at: Cut::BeforeJournal,
        reached: Default::default(),
        resume: Default::default(),
    });
    let post = INTERRUPT.scope(
        mark.clone(),
        call(app, M::POST, path, keyed(headers, "late-private"), request),
    );
    tokio::pin!(post);
    tokio::select! {
        _=mark.reached.notified()=>{}
        (code,_,body)=&mut post=>panic!("{collection} did not reach private commit: {code} {body}"),
    }
    println!("private staged {collection} r{rev} before first pause");
    apply_operating_decision(app, motion, 0, "pause").await;
    let paused = gate.find_one(filter.clone()).await.unwrap().unwrap();
    assert_eq!(paused.get_i64("revision").unwrap(), 1);
    assert_eq!(
        before,
        rows.find_one(filter.clone()).await.unwrap().unwrap()
    );
    mark.resume.notify_one();
    let (status, _, body) = post.await;
    let after = rows.find_one(filter.clone()).await.unwrap().unwrap();
    println!(
        "private resume {collection} HTTP {status} {body} revision {rev}->{} unchanged={}",
        after.get_i64("revision").unwrap(),
        before == after
    );
    assert_eq!(status, 409);
    assert_eq!(body["error"], "company_paused");
    assert_eq!(before, after);
    assert_eq!(
        paused,
        gate.find_one(filter.clone()).await.unwrap().unwrap()
    );
    assert_eq!(original, charter.find_one(filter).await.unwrap().unwrap());
}

async fn resume_private_company(app: &App) {
    let motion = lifecycle_vote(app, ORG, "2027 1 Resume".into()).await;
    apply_operating_decision(app, motion, 1, "resume").await;
}

async fn lifecycle_vote(app: &App, org: &str, text: String) -> i64 {
    let gov = format!("/api/v1/companies/{org}/blueprint/governance");
    let h = browser(app, ACCOUNT, Some("g".into()));
    let r = expect(app, M::GET, &gov, &h, Value::Null, 200).await["revision"]
        .as_i64()
        .unwrap();
    let motion = r + 1;
    for (n, action) in [
        json!({"kind":"convene","base":4,"opens":0,"closes":now()+600,"written":true,"proposal":{"kind":"mandate","action":"lifecycle","executor":CHECK,"text":text}}),
        json!({"kind":"vote","motion":motion,"principal":ACCOUNT,"choice":"yes"}),
        json!({"kind":"conclude","motion":motion})
    ].into_iter().enumerate() {
        expect(app,M::POST,&gov,&keyed(proxy(),&format!("vote-{motion}-{n}")),json!({"expectedRevision":r+n as i64,"action":action}),200).await;
    }
    motion
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_budget_ordinary_server_preserves_monthly_cas() {
    first_budget_pause(std::env::var("TEST_MONGODB_URI").unwrap(), false).await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_budget_first_pause_conflicts_with_inflight_reserve() {
    first_budget_pause(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
        true,
    )
    .await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_pause_orders_local_delivery() {
    tokio::join!(
        Box::pin(pause_during_effect(Cut::BeforeSend, false)),
        Box::pin(pause_during_effect(Cut::BeforeSend, true)),
        Box::pin(pause_during_effect(Cut::BeforeCommit, false)),
        Box::pin(pause_during_effect(Cut::BeforeReply, false)),
    );
}

async fn pause_during_effect(at: Cut, blind: bool) {
    use tokio::time::{sleep, timeout, Duration};
    let (app, _provider, _, _, writes, _) = bound(funded_uri()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let budget = format!("/api/v1/companies/{ORG}/budget");
    let month = format!("{budget}?period=202701");
    let path = format!("{root}/lifecycle");
    let scope = if blind {
        "simulate_blind"
    } else {
        "simulate_order"
    };
    let mut charter = crate::blueprint::lifecycle_tests::mandates(TWO);
    let drills = crate::blueprint::incident_tests::mandates();
    let article = drills["articles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == scope)
        .unwrap();
    charter["articles"]
        .as_array_mut()
        .unwrap()
        .push(article.clone());
    let mut rule = drills["controls"]["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["action"] == scope)
        .unwrap()
        .clone();
    rule["grants"][0]["objects"] = json!(["order"]);
    charter["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(rule);
    annual_foundation(&app, charter).await;
    let motion = lifecycle_vote(&app, ORG, "2027 0 Pause".into()).await;
    let (prepared, accepted, settle, mut extra) = prepare_funded(&app, blind, 7).await;
    let permit = json!({"expectedRevision":accepted["revision"],"edition":4,"need":{"scope":scope},"action":{"kind":"process","action":scope,"grant":"operator","entries":[{"object":"order","amountMinor":70,"run":accepted["instance"]}]}});
    let permit = expect(
        &app,
        M::POST,
        &format!("{root}/controls"),
        &keyed(web(), "operator"),
        permit,
        200,
    )
    .await;
    let before = permit["revision"].as_i64().unwrap();
    let original = expect(&app, M::GET, &month, &web(), Value::Null, 200).await;
    let mark = Arc::new(Interruption {
        at,
        reached: Default::default(),
        resume: Default::default(),
    });
    let send = INTERRUPT.scope(
        mark.clone(),
        call(
            &app,
            M::POST,
            &root,
            keyed(proxy(), "submit"),
            recover(before),
        ),
    );
    let stop = || {
        let cmd = json!({"year":2027,"edition":4,"expectedRevision":0,"action":{"kind":"decide","motion":motion,"directive":"pause"}});
        let executor = browser(&app, CHECK, Some("check".into()));
        call(&app, M::POST, &path, keyed(executor, "first-stop"), cmd)
    };
    let pause = async {
        mark.reached.notified().await;
        let (status, _, stop) = stop().await;
        if at == Cut::BeforeCommit {
            assert!(
                matches!(
                    status,
                    StatusCode::CONFLICT | StatusCode::SERVICE_UNAVAILABLE
                ),
                "{stop}"
            );
            assert_eq!(sent_commands(&writes), 1);
            service_record(&app, 0).await;
            assert_eq!(
                app.store
                    .durable_collection("orbitLifecycle")
                    .count_documents(doc! {})
                    .await
                    .unwrap(),
                0
            );
            println!("{scope} {at:?} pause={status} {stop} staged=1 visible=0 decisions=0");
            return;
        }
        assert_eq!(status, 200, "{stop}");
        assert_eq!(stop["revision"], 1);
        let view = expect(
            &app,
            M::GET,
            &format!("{path}?year=2027"),
            &proxy(),
            Value::Null,
            200,
        )
        .await;
        assert_eq!(view["mode"], "paused");
        assert_eq!(view["revision"], 1);
        for reason in ["reservation", "effect_pending"] {
            assert!(view["blockers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["reason"] == reason));
        }
        let count = app
            .store
            .durable_collection("orbitSyntheticDeliveries")
            .count_documents(doc! {})
            .await
            .unwrap();
        println!(
            "{scope} {at:?} pause confirmed {stop} mode={} delivered={count} blockers={}",
            view["mode"], view["blockers"]
        );
        assert_eq!(count, u64::from(at == Cut::BeforeReply));
    };
    let receipt = timeout(Duration::from_secs(15), async {
        tokio::pin!(send);
        tokio::select! {
            _=pause=>(),
            r=&mut send=>panic!("{at:?} request returned early {} {}",r.0,r.2),
        }
        if at == Cut::BeforeReply {
            return None;
        }
        mark.resume.notify_one();
        let (status, _, receipt) = send.await;
        assert_eq!(status, 200, "{receipt}");
        Some(receipt)
    })
    .await
    .unwrap();
    let replay = expect(
        &app,
        M::POST,
        &root,
        &keyed(web(), "submit"),
        recover(before),
        200,
    )
    .await;
    if let Some(r) = receipt {
        assert_eq!(replay, r);
    }
    assert_eq!(replay["revision"], before + 1);
    assert_eq!(
        accepted,
        expect(
            &app,
            M::POST,
            &root,
            &keyed(proxy(), "prepare"),
            prepared,
            200
        )
        .await
    );
    let snapshot = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
    let effect = &snapshot["workflows"]["effects"][0];
    let first = expect(&app, M::GET, &month, &web(), Value::Null, 200).await;
    if at == Cut::BeforeCommit {
        let proof = service_record(&app, 1).await;
        assert_eq!(effect["phase"], "confirmed");
        assert_eq!(effect["proofs"], json!([proof]));
        assert_eq!(first, original);
        let (status, _, decision) = stop().await;
        assert_eq!(status, 200, "{decision}");
        assert_eq!(decision["revision"], 1);
        let view = expect(
            &app,
            M::GET,
            &format!("{path}?year=2027"),
            &proxy(),
            Value::Null,
            200,
        )
        .await;
        assert_eq!(view["mode"], "paused");
        assert_eq!(view["history"].as_array().unwrap().len(), 1);
        // The original was committed before the pause. An independent reversal
        // still requires a verified prior effect and settlement stays separate.
        let reverse = flow_change(
            snapshot["revision"].as_i64().unwrap(),
            json!({"kind":"effect","request":{"kind":"compensate","key":"order-7","reason":"cancel"}}),
        );
        let undo = expect(&app, M::POST, &root, &keyed(web(), "undo"), reverse, 200).await;
        expect(&app, M::POST, &budget, &web(), settle.clone(), 409).await;
        let recover = recover(undo["revision"].as_i64().unwrap());
        for h in [proxy(), web()] {
            expect(
                &app,
                M::POST,
                &root,
                &keyed(h, "repair"),
                recover.clone(),
                200,
            )
            .await;
        }
        let state = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
        let reversed = &state["workflows"]["effects"][0];
        assert_eq!(reversed["phase"], "reversed");
        assert_eq!(reversed["proofs"][0], proof);
        assert_eq!(reversed["proofs"][1]["previous"], proof["reference"]);
        assert_eq!(sent_commands(&writes), 2);
        assert_eq!(
            app.store
                .durable_collection("orbitSyntheticDeliveries")
                .count_documents(doc! {})
                .await
                .unwrap(),
            2
        );
        let invoice = expect(&app, M::POST, &budget, &proxy(), settle, 200).await;
        assert_eq!(invoice["balance"]["held"], 90);
        println!("{scope} {at:?} pause retry={decision} delivered=1 reversed=1 proofs={} settled={invoice}",reversed["proofs"]);
        app.store.db.drop().await.unwrap();
        return;
    }
    let delivered = app
        .store
        .durable_collection("orbitSyntheticDeliveries")
        .count_documents(doc! {})
        .await
        .unwrap();
    println!("{scope} {at:?} after pause submit={replay} phase={} delivered={delivered} inserts={} held={} protected={}",effect["phase"],sent_commands(&writes),first["receipts"][3]["balance"]["held"],first["protectedEffects"]);
    let sent = at == Cut::BeforeReply;
    let proof = service_record(&app, u64::from(sent)).await;
    assert_eq!(effect["phase"], if blind { "frozen" } else { "checking" });
    assert_eq!(effect["attempts"][0]["armed"], true);
    assert_eq!(effect["proofs"], json!([]));
    assert_eq!(first["protectedEffects"], json!(["matching"]));
    assert_eq!(first["receipts"], original["receipts"]);
    extra["entry"]["command"]["amount"] = json!(1);
    assert_eq!(
        expect(&app, M::POST, &budget, &proxy(), extra, 409).await["error"],
        "company_paused"
    );
    let reserve = json!({"issuer":ISSUER,"subject":ACCOUNT,"entry":first["receipts"][3]["entry"]});
    assert_eq!(
        expect(&app, M::POST, &budget, &web(), reserve, 200).await,
        first["receipts"][3]
    );
    assert_eq!(
        expect(&app, M::POST, &budget, &web(), settle.clone(), 409).await["error"],
        "budget_effect_pending"
    );
    let until = effect["attempts"][0]["until"].as_u64().unwrap();
    if !blind {
        sleep(Duration::from_secs(until.saturating_sub(now()) + 1)).await;
    }
    let retry = recover(snapshot["revision"].as_i64().unwrap());
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &root,
            &keyed(h, "check"),
            retry.clone(),
            if blind { 409 } else { 200 },
        )
        .await;
    }
    let after = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    let last = &after["workflows"]["effects"][0];
    let book = expect(&app, M::GET, &month, &proxy(), Value::Null, 200).await;
    assert_eq!(service_record(&app, delivered).await, proof);
    assert_eq!(sent_commands(&writes), usize::from(sent));
    assert_eq!(book["receipts"], original["receipts"]);
    assert_eq!(book["receipts"][3]["balance"]["held"], 160);
    if sent {
        assert_eq!(last["phase"], "confirmed");
        assert_eq!(last["proofs"], json!([proof]));
        assert!(book.get("protectedEffects").is_none());
        let invoice = expect(&app, M::POST, &budget, &proxy(), settle, 200).await;
        assert_eq!(invoice["balance"]["held"], 90);
    } else {
        assert_eq!(last["phase"], effect["phase"]);
        assert_eq!(last["proofs"], json!([]));
        assert_eq!(first, book);
        expect(&app, M::POST, &budget, &proxy(), settle, 409).await;
    }
    println!("{scope} {at:?} paused recovery phase={} delivered={delivered} held={} protected={} extra1=409 proof={proof}",last["phase"],book["receipts"][3]["balance"]["held"],book["protectedEffects"]);
    app.store.db.drop().await.unwrap();
}

async fn first_budget_pause(uri: String, require_replica: bool) {
    let (app, _provider, ..) = bound(uri).await;
    let hello = app.store.db.run_command(doc! {"hello":1}).await.unwrap();
    let replica = hello.get_str("setName").is_ok();
    assert!(!require_replica || replica);
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let path = format!("/api/v1/companies/{ORG}/blueprint/lifecycle");
    let url = format!("{path}?year=2027");
    let b = format!("/api/v1/companies/{ORG}/budget");
    let month = format!("{b}?period=202701");
    let money = |key: &str, command: Value| json!({"issuer":ISSUER,"subject":ACCOUNT,"entry":{"period":202701,"key":key,"command":command}});
    let reserve = |key: &str| {
        money(
            key,
            json!({"kind":"reserve","scope":{"root":"root","department":"ops","project":"orders","employee":"alpha"},"amount":10}),
        )
    };
    let lifecycle = app.store.durable_collection("orbitLifecycle");
    expect(&app,M::POST,&b,&web(),money("caps",json!({"kind":"open","currency":"USD","limits":{"company":100,"project":100,"department":100,"employee":100,"root":100}})),200).await;
    let original = expect(&app, M::POST, &b, &proxy(), reserve("old"), 200).await;
    assert_eq!(lifecycle.count_documents(doc! {}).await.unwrap(), 0);
    assert_eq!(
        app.store
            .durable_collection("orbitBlueprints")
            .count_documents(doc! {})
            .await
            .unwrap(),
        0
    );
    annual_foundation(&app, crate::blueprint::lifecycle_tests::mandates(TWO)).await;
    let motion = lifecycle_vote(&app, ORG, "2027 0 Pause".into()).await;
    let cmd = json!({"year":2027,"edition":4,"expectedRevision":0,"action":{"kind":"decide","motion":motion,"directive":"pause"}});
    let execute = || {
        call(
            &app,
            M::POST,
            &path,
            keyed(browser(&app, CHECK, Some("check".into())), "first-stop"),
            cmd.clone(),
        )
    };
    if !replica {
        let failed = execute().await;
        assert_eq!(failed.0, StatusCode::SERVICE_UNAVAILABLE);
        let view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
        assert_eq!(view["revision"], 0);
        assert_eq!(view["history"], json!([]));
        assert_eq!(lifecycle.count_documents(doc! {}).await.unwrap(), 0);
        println!(
            "standalone budget r2, pause HTTP {} {}, no decision recorded",
            failed.0, failed.2
        );
    } else {
        // With no prior decision a read of the missing record cannot order a
        // concurrent insert. Hold the real fence until the first pause loses.
        let admin = crate::companies::authorize(
            &app,
            &web(),
            &M::POST,
            ORG,
            crate::companies::CompanyAction::Manage,
        )
        .await
        .unwrap();
        let mut txn = app.store.db.client().start_session().await.unwrap();
        txn.start_transaction().await.unwrap();
        crate::blueprint::guard_operating(&app, &admin, &mut txn)
            .await
            .unwrap();
        let conflict = execute().await;
        assert!(
            matches!(
                conflict.0,
                StatusCode::SERVICE_UNAVAILABLE | StatusCode::CONFLICT
            ),
            "{}",
            conflict.2
        );
        txn.commit_transaction().await.unwrap();
        assert_eq!(lifecycle.count_documents(doc! {}).await.unwrap(), 0);
        println!(
            "first pause during guard HTTP {} {}, no empty state committed",
            conflict.0, conflict.2
        );
        let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
        let late = crate::budget::BEFORE_GUARD.scope(
            race.clone(),
            call(&app, M::POST, &b, web(), reserve("stale-txn")),
        );
        let stop = async {
            race.0.notified().await;
            assert_eq!(lifecycle.count_documents(doc! {}).await.unwrap(), 0);
            let r = execute().await;
            assert_eq!(r.0, StatusCode::OK, "{}", r.2);
            assert_eq!(r.2["revision"], 1);
            let check = expect(&app, M::GET, &month, &proxy(), Value::Null, 200).await;
            assert_eq!(check["revision"], 2);
            race.1.notify_one();
        };
        let (rejected, ()) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
            tokio::join!(late, stop)
        })
        .await
        .unwrap();
        assert_eq!(rejected.0, StatusCode::CONFLICT, "{}", rejected.2);
        let view = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
        assert_eq!(view["revision"], 1);
        assert_eq!(view["mode"], "paused");
        assert_eq!(view["history"].as_array().unwrap().len(), 1);
        assert!(view["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["reason"] == "reservation"));
        println!("replica first pause r1, previously staged uncommitted reserve HTTP {} {}, initial hold blocks exit",rejected.0,rejected.2);
    }
    assert_eq!(
        original,
        expect(&app, M::POST, &b, &web(), reserve("old"), 200).await
    );
    assert_eq!(
        expect(&app, M::GET, &month, &proxy(), Value::Null, 200).await["revision"],
        2
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_subscription_usage_without_signed_period_is_blocked() {
    let (app, _p, ..) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let url = format!("/api/v1/companies/{ORG}/blueprint/sales");
    let cmd = json!({"expectedRevision":0,"action":{"kind":"subscription","order":7,"step":{"kind":"usage","event":"event01","occurred":now(),"units":5,"evidence":"meter"}}});
    let (status, _, value) = call(&app, M::POST, &url, keyed(proxy(), "no-period"), cmd).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{value}");
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_subscription_signed_daily_cycle_reconciles_across_clients() {
    let (app, _p, start, again) = future_cycle(None).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let url = format!("{root}/sales");
    let cycle = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
    let plan = &cycle["subscriptions"][0];
    assert_eq!(plan["status"], "upcoming");
    assert_eq!(plan["base"], 450);
    assert_eq!(plan["renewalConsent"], true);
    assert_eq!(plan["periods"][0]["until"], plan["periods"][1]["from"]);
    let step = |op: Value| json!({"expectedRevision":5,"action":{"kind":"subscription","order":5,"step":op}});
    let meter =
        step(json!({"kind":"usage","event":"first","occurred":start,"units":6,"evidence":"meter"}));
    expect(&app, M::POST, &url, &keyed(web(), "trial"), meter, 409).await;
    let states = app.store.durable_collection("orbitLifecycle");
    states.insert_one(doc! {"_id":{"issuer":ISSUER,"organization":ORG,"year":0_i64},"records":{"mode":"paused","resumed":0_i64}}).await.unwrap();
    let replay = expect(&app, M::POST, &url, &keyed(proxy(), "signed"), again, 200).await;
    assert_eq!(replay["revision"], 5);
    for action in [
        json!({"kind":"assign","order":5,"workflow":4}),
        json!({"kind":"deliver","order":5,"step":{"kind":"start","item":"first","workflow":4}}),
        json!({"kind":"subscription","order":5,"step":{"kind":"usage","event":"now","occurred":now(),"units":1,"evidence":"manual"}}),
    ] {
        let v = expect(
            &app,
            M::POST,
            &url,
            &keyed(web(), "blocked"),
            json!({"expectedRevision":5,"action":action}),
            409,
        )
        .await;
        assert_eq!(v["error"], "company_paused");
    }
    let cancel = step(json!({"kind":"cancel","evidence":"signed instruction"}));
    let reply = expect(
        &app,
        M::POST,
        &url,
        &keyed(web(), "cancel"),
        cancel.clone(),
        200,
    )
    .await;
    assert_eq!(
        reply,
        expect(&app, M::POST, &url, &keyed(proxy(), "cancel"), cancel, 200).await
    );
    let v = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    assert_eq!(v["subscriptions"][0]["renewalConsent"], false);
    assert_eq!(v["services"].as_array().unwrap().len(), 1);
    assert_eq!(
        v,
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_lifecycle_requires_reciprocal_mandates_and_stops_new_work() {
    use crate::blueprint::lifecycle_tests::*;
    let (app, _p, role, _, _, _) = bound(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
    )
    .await;
    let path = annual_path(&app, "getOrbitLifecycle", "commitOrbitLifecycle", None).await;
    let url = format!("{path}?year=2027");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let audit = || browser(&app, REVIEWER, Some("review".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    let cmd = |rev: i64, action: Value| json!({"year":2027,"edition":4,"expectedRevision":rev,"action":action});
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
    annual_foundation(&app, mandates(TWO)).await;

    let executor = || browser(&app, CHECK, Some("check".into()));
    let api = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let relation = api["paths"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, v)| v["get"]["operationId"] == "getOrbitRelationship")
        .unwrap()
        .0
        .replace("{organization}", ORG);
    let relationship = format!("{relation}?year=2027&counterparty={TWO}");
    for h in [proxy(), web()] {
        expect(&app, M::GET, &relationship, &h, Value::Null, 404).await;
    }
    expect(
        &app,
        M::PUT,
        &format!("/api/v1/companies/{TWO}/bindings/{OTHER}"),
        &web(),
        json!({"issuer":ISSUER,"subject":ACCOUNT,"name":"Private company"}),
        200,
    )
    .await;
    foundation_for(&app, TWO, mandates(ORG)).await;
    let root = path.trim_end_matches("/lifecycle");
    let pass = |org: &'static str, text: String| lifecycle_vote(&app, org, text);
    let save = |rev: i64, action: Value, h: HeaderMap, status: u16| {
        let c = cmd(rev, action);
        let path = &path;
        let app = &app;
        async move {
            expect(
                app,
                M::POST,
                path,
                &keyed(h, &format!("op{rev}")),
                c,
                status,
            )
            .await
        }
    };
    for (revision, directive) in ["group", "split", "merge"].into_iter().enumerate() {
        let revision = revision as i64;
        for (org, other) in [(ORG, TWO), (TWO, ORG)] {
            let name = match directive {
                "group" => "Group",
                "split" => "Split",
                _ => "Merge",
            };
            let motion = pass(
                org,
                format!("2027 {revision} {name} {other} source destination shared 4102444800"),
            )
            .await;
            let a = json!({"kind":"decide","motion":motion,"directive":directive,"terms":{"peer":other,"source":"source","destination":"destination","permit":"shared","until":4102444800_u64}});
            if org == ORG {
                let mut forged = a.clone();
                forged["terms"]["permit"] = json!("broader");
                save(revision, forged, executor(), 409).await;
                save(revision, a.clone(), proxy(), 403).await;
                save(revision, a.clone(), executor(), 200).await;
                expect(&app, M::GET, &relationship, &web(), Value::Null, 404).await;
            } else {
                expect(
                    &app,
                    M::POST,
                    &path.replace(ORG, TWO),
                    &keyed(executor(), &format!("link-{revision}")),
                    cmd(revision, a),
                    200,
                )
                .await;
            }
        }
        let shared = expect(&app, M::GET, &relationship, &web(), Value::Null, 200).await;
        assert_eq!(
            shared,
            expect(&app, M::GET, &relationship, &proxy(), Value::Null, 200).await
        );
        assert_eq!(shared["directive"], directive);
        assert!(!shared.to_string().contains("Private company"));
        println!("lifecycle matched {shared}");
    }
    *role.lock().unwrap() = "peer-revoked";
    for h in [web(), proxy()] {
        expect(&app, M::GET, &relationship, &h, Value::Null, 404).await;
    }
    *role.lock().unwrap() = "admin";
    let b = format!("/api/v1/companies/{ORG}/budget");
    let money = |key: &str, command: Value| json!({"issuer":ISSUER,"subject":ACCOUNT,"entry":{"period":202701,"key":key,"command":command}});
    let reserve = |key: &str| {
        money(
            key,
            json!({"kind":"reserve","scope":{"root":"root","department":"ops","project":"orders","employee":"alpha"},"amount":10}),
        )
    };
    expect(&app,M::POST,&b,&web(),money("caps",json!({"kind":"open","currency":"USD","limits":{"company":100,"project":100,"department":100,"employee":100,"root":100}})),200).await;
    let first = expect(&app, M::POST, &b, &web(), reserve("old"), 200).await;
    let pause = pass(ORG, "2027 3 Pause".into()).await;
    let decision = |motion: i64, d: &str| json!({"kind":"decide","motion":motion,"directive":d});
    let month = format!("{b}?period=202701");
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let late = crate::budget::BEFORE_POST.scope(
        race.clone(),
        call(&app, M::POST, &b, proxy(), reserve("late")),
    );
    let stop = async {
        race.0.notified().await;
        let r = save(3, decision(pause, "pause"), executor(), 200).await;
        let paused = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
        assert_eq!(paused["mode"], "paused");
        let before = expect(&app, M::GET, &month, &proxy(), Value::Null, 200).await;
        assert_eq!(before["revision"], 2);
        assert_eq!(before["receipts"][1], first);
        println!(
            "before release pause={r} mode={} budget={} held={}",
            paused["mode"], before["revision"], before["receipts"][1]["balance"]["held"]
        );
        race.1.notify_one();
        r
    };
    let (late, r) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
        tokio::join!(late, stop)
    })
    .await
    .unwrap();
    let after = expect(&app, M::GET, &month, &web(), Value::Null, 200).await;
    println!(
        "after release late reserve HTTP {} {}. Monthly readback {after}",
        late.0, late.2
    );
    assert_eq!(late.0, StatusCode::CONFLICT);
    assert_eq!(late.2["error"], "company_paused");
    assert_eq!(after["revision"], 2);
    assert_eq!(after["receipts"][1], first);
    assert_eq!(r, save(3, decision(pause, "pause"), executor(), 200).await);
    let blocked = crate::blueprint::admit_new(&app, ISSUER, ORG, None)
        .await
        .unwrap_err();
    assert_eq!(blocked.1, "company_paused");
    let dispatch = json!({"issuer":ISSUER,"subject":ACCOUNT,"workspaceId":"wsp_01j00000000000000000000000","key":"flow-job","chartVersion":1,"action":"create"});
    let d = expect(
        &app,
        M::PUT,
        &format!("/api/v1/companies/{ORG}/dispatches"),
        &web(),
        dispatch,
        409,
    )
    .await;
    assert_eq!(d["error"], "company_paused");
    assert_eq!(
        app.store
            .dispatches()
            .await
            .unwrap()
            .count_documents(doc! {})
            .await
            .unwrap(),
        0
    );
    crate::blueprint::admit_new(&app, ISSUER, TWO, None)
        .await
        .unwrap();
    for h in [web(), proxy()] {
        expect(&app, M::POST, &b, &h, reserve("new"), 409).await;
    }
    for h in [web(), proxy()] {
        let mut altered = reserve("old");
        altered["entry"]["command"]["amount"] = json!(11);
        assert_eq!(
            expect(&app, M::POST, &b, &h, altered, 409).await["error"],
            "budget_conflict"
        );
    }
    assert_eq!(
        first,
        expect(&app, M::POST, &b, &proxy(), reserve("old"), 200).await
    );
    for (n,change) in [json!({"kind":"claimPlan","id":30,"claim":"test"}),json!({"kind":"flow","action":{"kind":"start","version":2,"key":"new","trigger":"manual","input":{"amountMinor":1,"values":{}}}})].into_iter().enumerate(){
 let e=expect(&app,M::POST,root,&keyed(web(),&format!("stop-{n}")),json!({"expectedRevision":16,"change":change}),409).await;
 assert_eq!(e["error"],"company_paused");
 }
    expect(&app, M::GET, &relationship, &proxy(), Value::Null, 404).await;
    let resume = pass(ORG, "2027 4 Resume".into()).await;
    save(4, decision(resume, "resume"), executor(), 200).await;
    let active = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    let at = active["resumed"].as_u64().unwrap();
    assert!(crate::blueprint::admit_new(&app, ISSUER, ORG, Some(at))
        .await
        .is_err());
    crate::blueprint::admit_new(&app, ISSUER, ORG, Some(at + 1))
        .await
        .unwrap();
    let raw = app.store.durable_collection("orbitLifecycle");
    let tenant = doc! {"_id":{"issuer":ISSUER,"organization":ORG,"year":0_i64}};
    let previous = raw.find_one(tenant.clone()).await.unwrap().unwrap();
    let resumed = expect(&app, M::POST, &b, &proxy(), reserve("resumed"), 200).await;
    assert_eq!(
        previous,
        raw.find_one(tenant.clone()).await.unwrap().unwrap()
    );
    let wind = pass(ORG, "2027 5 WindDown".into()).await;
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let inflight = crate::budget::BEFORE_GUARD.scope(
        race.clone(),
        call(&app, M::POST, &b, web(), reserve("late-exit")),
    );
    let stop = async {
        race.0.notified().await;
        save(5, decision(wind, "windDown"), executor(), 200).await;
        let check = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
        assert_eq!(check["mode"], "windingDown");
        assert!(check["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["reason"] == "reservation"));
        race.1.notify_one();
    };
    let (rejected, ()) = tokio::time::timeout(std::time::Duration::from_secs(15), async {
        tokio::join!(inflight, stop)
    })
    .await
    .unwrap();
    assert_eq!(rejected.0, StatusCode::CONFLICT, "{}", rejected.2);
    let after_exit = expect(&app, M::GET, &month, &proxy(), Value::Null, 200).await;
    assert_eq!(after_exit["revision"], 3);
    assert_eq!(after_exit["receipts"][2], resumed);
    println!(
        "wind-down r6, staged reserve HTTP {} {}, month r3 held 20",
        rejected.0, rejected.2
    );
    let invoice = money(
        "bill",
        json!({"kind":"settle","reservation":"resumed","amount":8}),
    );
    let paid = expect(&app, M::POST, &b, &web(), invoice.clone(), 200).await;
    assert_eq!(
        paid,
        expect(&app, M::POST, &b, &proxy(), invoice, 200).await
    );
    let credit = money(
        "credit",
        json!({"kind":"refund","invoice":"bill","amount":8}),
    );
    let refunded = expect(&app, M::POST, &b, &proxy(), credit.clone(), 200).await;
    assert_eq!(
        refunded["balance"],
        json!({"held":10,"spent":0,"available":90})
    );
    assert_eq!(
        refunded,
        expect(&app, M::POST, &b, &web(), credit, 200).await
    );
    let protected = app.store.durable_collection("orbitRegulated");
    let subject = doc! {"issuer":ISSUER,"organization":ORG,"year":2027_i64};
    protected
        .insert_one(doc! {"_id":&subject,"records":{"cases":[{"material":"private_test"}]}})
        .await
        .unwrap();
    let held = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert!(held["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["category"] == "retention" && r["reason"] == "protected"));
    assert!(!held.to_string().contains("private_test"));
    assert_eq!(
        protected
            .update_one(
                doc! {"_id":subject},
                doc! {"$set":{"records.cases.0.material":mongodb::bson::Bson::Null}}
            )
            .await
            .unwrap()
            .modified_count,
        1
    );
    let staffing = app.store.durable_collection("companyStaffing");
    let identity = doc! {"issuer":ISSUER,"organizationId":ORG,"workspaceId":"staffing-synthetic"};
    staffing.insert_one(doc!{"_id":&identity,"appointments":[{"agentId":"synthetic"}],"duty":{"departed":[],"cases":[{"items":[{"owner":null,"evidence":null}]}]}}).await.unwrap();
    let blocked = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
    assert!(blocked["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["reason"] == "handover"));
    assert!(!blocked.to_string().contains("staffing-synthetic"));
    assert_eq!(
        staffing
            .delete_one(doc! {"_id":identity})
            .await
            .unwrap()
            .deleted_count,
        1
    );
    let early = pass(ORG, "2027 6 Archive".into()).await;
    save(6, decision(early, "archive"), executor(), 409).await;
    let mut rev = 6;
    for k in [
        "orders",
        "refunds",
        "taxes",
        "receivables",
        "debts",
        "access",
        "assets",
        "retention",
    ] {
        let line = json!({"kind":"file","key":k,"category":k,"owner":ACCOUNT,"source":format!("register_{k}"),"since":at-86400,"due":at+86400,"amount":0});
        save(rev, line, web(), 200).await;
        let ok = json!({"kind":"verify","key":k,"evidence":format!("local_{k}"),"retained":k=="retention"});
        save(rev + 1, ok.clone(), proxy(), 403).await;
        save(rev + 1, ok, if rev == 6 { audit() } else { peer() }, 200).await;
        rev += 2;
    }
    let close = pass(ORG, format!("2027 {rev} Archive")).await;
    save(rev, decision(close, "archive"), executor(), 409).await;
    expect(
        &app,
        M::POST,
        &b,
        &web(),
        money(
            "settled",
            json!({"kind":"settle","reservation":"old","amount":0}),
        ),
        200,
    )
    .await;
    let archive = save(rev, decision(close, "archive"), executor(), 200).await;
    assert_eq!(
        archive,
        save(rev, decision(close, "archive"), executor(), 200).await
    );
    assert_eq!(
        first,
        expect(&app, M::POST, &b, &proxy(), reserve("old"), 200).await
    );
    expect(&app, M::POST, &b, &web(), reserve("after-archive"), 409).await;
    let final_book = expect(&app, M::GET, &month, &proxy(), Value::Null, 200).await;
    assert_eq!(
        final_book,
        expect(&app, M::GET, &month, &web(), Value::Null, 200).await
    );
    assert_eq!(final_book["revision"], 6);
    assert_eq!(
        final_book["receipts"][5]["balance"],
        json!({"held":0,"spent":0,"available":100})
    );
    println!("archived {archive}, original receipt visible, refunded and released {final_book}");
    let view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    assert_eq!(view["mode"], "archived");
    assert_eq!(view["inventory"].as_array().unwrap().len(), 8);
    assert_eq!(view["blockers"], json!([]));
    assert_eq!(view["inventory"][7]["retained"], true);
    assert!(crate::blueprint::admit_new(&app, ISSUER, ORG, None)
        .await
        .is_err());
    expect(
        &app,
        M::GET,
        &format!("/api/v1/companies/{ORG}"),
        &proxy(),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(
        expect(
            &app,
            M::GET,
            &url.replace(ORG, TWO),
            &web(),
            Value::Null,
            200
        )
        .await["mode"],
        "active"
    );
    println!("lifecycle authorized view {view}");

    for h in [web(), proxy()] {
        expect(&app, M::GET, &url.replace(ORG, OTHER), &h, Value::Null, 404).await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(&app, M::GET, &url, &h, Value::Null, 401).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn editorial_tenant_journal_and_review_are_shared_between_clients() {
    let uri = std::env::var("TEST_MONGODB_URI").unwrap();
    editorial_clients(uri.clone(), false).await;
    let replica = funded_uri();
    if replica != uri {
        editorial_clients(replica, true).await;
    }
}

// Pause only after the real route has built a valid row and is about to commit it.
async fn pause_before_journal(app: &App, path: &str, key: &str, request: Value) {
    if !crate::budget::transactional(&app.store.db).await.unwrap() {
        return;
    }
    let gates = app.store.durable_collection("orbitLifecycle");
    let rows = app.store.durable_collection("orbitBlueprints");
    let id = doc! {"issuer":ISSUER,"organization":ORG,"year":0_i64};
    let filter = doc! {"_id":{"issuer":ISSUER,"organization":ORG}};
    let cut = Arc::new(Interruption {
        at: Cut::BeforeJournal,
        reached: Default::default(),
        resume: Default::default(),
    });
    let post = INTERRUPT.scope(
        cut.clone(),
        call(app, M::POST, path, keyed(proxy(), key), request),
    );
    tokio::pin!(post);
    tokio::select! {
        _ = cut.reached.notified() => {}
        (code,_,body) = &mut post => panic!("expected journal write, got {code} {body}"),
    }
    gates
        .insert_one(doc! {"_id":&id,"revision":1_i64,"records":{"mode":"paused","resumed":0_i64}})
        .await
        .unwrap();
    let paused = gates.find_one(doc! {"_id":&id}).await.unwrap().unwrap();
    assert_eq!(
        paused
            .get_document("records")
            .unwrap()
            .get_str("mode")
            .unwrap(),
        "paused"
    );
    let before = rows.find_one(filter.clone()).await.unwrap().unwrap();
    cut.resume.notify_one();
    let (status, _, body) = post.await;
    let after = rows.find_one(filter).await.unwrap().unwrap();
    println!(
        "paused before {key} CAS: status={status} {body}, revision={:?}->{:?}",
        before.get("revision"),
        after.get("revision")
    );
    assert_eq!(status, 409);
    assert_eq!(body["error"], "company_paused");
    assert_eq!(before, after);
    gates.delete_one(doc! {"_id":id}).await.unwrap();
}

async fn editorial_clients(uri: String, require_replica: bool) {
    let catalog = Application::new(defaults(), &Settings::new())
        .await
        .unwrap();
    let spec = expect(
        &catalog,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let operations = &spec["paths"]["/api/v1/companies/{organization}/blueprint/editorial"];
    assert_eq!(operations["get"]["operationId"], "getOrbitEditorial");
    assert_eq!(operations["post"]["operationId"], "commitOrbitEditorial");
    assert!(spec["components"]["schemas"]["EditorialAction"]["oneOf"].is_array());
    let (app, _provider, role, _, _, _) = bound(uri.clone()).await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let path = format!("{root}/editorial");
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    let start = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(start["revision"], 0);
    let cmd = json!({"expectedRevision":0,"action":{"kind":"install","manual":{
        "principles":"Cite the original", "sources":["press"],"competitors":["post"],
        "columns":["daily"], "skills":["checking"],"channels":[{"key":"news","brand":"Studio","language":"zh","audience":"members","connector":"sandbox","offsetMinutes":720i32-((now()/60)%1440) as i32,"from":0,"until":1440}],
        "independent":true,"windows":[60,3600],"minimum":20
    }}});
    for (method, body) in [(M::GET, Value::Null), (M::POST, cmd.clone())] {
        *role.lock().unwrap() = "member";
        for headers in [admin(), proxy()] {
            expect(
                &app,
                method.clone(),
                &path,
                &keyed(headers, "wrong"),
                body.clone(),
                403,
            )
            .await;
        }
        *role.lock().unwrap() = "admin";
        for headers in [admin(), proxy()] {
            expect(
                &app,
                method.clone(),
                &path.replace(ORG, OTHER),
                &keyed(headers, "wrong"),
                body.clone(),
                404,
            )
            .await;
        }
        let expired = app.browser.as_ref().unwrap().seal(
            "session",
            Session {
                user: User {
                    subject: ACCOUNT.into(),
                    name: None,
                },
                grant: Some("g".into()),
            },
            now() - 120,
        );
        let mut stale = admin();
        stale.insert(
            "cookie",
            format!("__Host-chrono-session={expired}").parse().unwrap(),
        );
        for headers in [stale, proxy_until(now() - 120)] {
            expect(
                &app,
                method.clone(),
                &path,
                &keyed(headers, "wrong"),
                body.clone(),
                401,
            )
            .await;
        }
    }
    let mut unsafe_copy = cmd.clone();
    unsafe_copy["action"]["manual"]["token"] = json!("private");
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy(), "unsafe"),
        unsafe_copy,
        422,
    )
    .await;
    let first = expect(
        &app,
        M::POST,
        &path,
        &keyed(admin(), "guide"),
        cmd.clone(),
        200,
    )
    .await;
    assert_eq!(
        first,
        expect(
            &app,
            M::POST,
            &path,
            &keyed(proxy(), "guide"),
            cmd.clone(),
            200
        )
        .await
    );
    assert_eq!(
        first,
        expect(
            &app,
            M::GET,
            &format!("{root}/operations/guide"),
            &proxy(),
            Value::Null,
            200
        )
        .await
    );
    let mut changed = cmd.clone();
    changed["action"]["manual"]["minimum"] = json!(11);
    expect(&app, M::POST, &path, &keyed(proxy(), "guide"), changed, 409).await;
    expect(
        &app,
        M::POST,
        &path,
        &keyed(admin(), "stale"),
        cmd.clone(),
        409,
    )
    .await;
    let saved = expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await;
    assert_eq!(
        saved,
        expect(&app, M::GET, &path, &admin(), Value::Null, 200).await
    );
    assert_eq!(saved["portable"], cmd["action"]["manual"]);
    assert_eq!(saved["revision"], 1);
    println!("editorial company r1 proxy/browser same receipt, 401/403/404/409/422 checked");
    let research = [
        json!({"kind":"observe","entry":{"source":"press","locator":"post","original":"post","account":"press","class":"local","theme":"venue","quote":"42 seats","inference":"Check access","from":1,"until":9,"published":4,"available":true,"truncated":false}}),
        json!({"kind":"verifySource","finding":2,"basis":"Source confirmed"}),
    ];
    for (i, action) in research.into_iter().enumerate() {
        let body = json!({"expectedRevision":i+1,"action":action});
        let key = format!("source{i}");
        for h in [proxy(), admin()] {
            expect(
                &app,
                M::POST,
                &path,
                &keyed(h, &key),
                body.clone(),
                if i == 0 { 200 } else { 422 },
            )
            .await;
        }
    }
    let research = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(research["counts"]["originals"], 1);
    assert_eq!(research["revision"], 2);
    assert_eq!(
        research,
        expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await
    );
    *role.lock().unwrap() = "editorial-team";
    let checker = || browser(&app, CHECK, Some("check".into()));
    let reviewer = || browser(&app, REVIEWER, Some("review".into()));
    let start = now();
    for (index,(headers,action)) in [
       (checker(),json!({"kind":"verifySource","finding":2,"basis":"Read source","asset":"room"})),
       (admin(),json!({"kind":"pitch","pitch":{"finding":2,"purpose":"feature","audience":"readers","goal":"Plan visit","risk":"Full venue"}})),
       (admin(),json!({"kind":"handover","roster":{"channel":"news","account":"studio","owner":ACCOUNT,"writer":ACCOUNT,"checker":CHECK,"editor":REVIEWER,"publisher":ACCOUNT,"start":start,"due":start+7200,"reason":"Questions","next":"Draft"}})),
       (admin(),json!({"kind":"draft","copy":{"brief":4,"channel":"news","column":"daily","body":"42 seats","asset":"room","start":start,"end":start+3600}})),
       (checker(),json!({"kind":"review","draft":6,"facts":true,"verdict":"approve","reason":"Source matches"})),
       (proxy_as(REVIEWER,now()+60),json!({"kind":"review","draft":6,"facts":false,"verdict":"approve","reason":"Clear"})),
       (reviewer(),json!({"kind":"schedule","draft":6,"slot":"confirmed"}))
    ].into_iter().enumerate() {
        let body=json!({"expectedRevision":index+2,"action":action});
        let key=format!("manuscript{index}");
        expect(&app,M::POST,&path,&keyed(headers,&key),body,200).await;
    }
    let queued = expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await;
    assert_eq!(queued["queue"], json!([6]));
    assert_eq!(
        queued,
        expect(&app, M::GET, &path, &admin(), Value::Null, 200).await
    );
    println!(
        "editorial r9 browser/proxy original 2, draft 6, two named reviewers, confirmed queue [6]"
    );
    assert_eq!(queued["book"]["sandbox"], json!([]));
    let permit = json!({"expectedRevision":9,"action":{"kind":"authorizePost","scope":{"draft":6,"operation":"original","channel":"news","account":"studio","start":start,"end":start+3600,"reason":"Controlled simulation"}}});
    expect(
        &app,
        M::POST,
        &path,
        &keyed(reviewer(), "authorize"),
        permit,
        200,
    )
    .await;
    // A second application with its own MongoDB client shares only the tenant database and test issuer.
    let mut replica_env = settings();
    replica_env.extend([
        ("NYXID_SERVICE_ID".into(), SERVICE.into()),
        ("NYXID_JWT_ISSUER".into(), ISSUER.into()),
        ("NYXID_JWT_AUDIENCE".into(), ORIGIN.into()),
        ("NYXID_JWKS_URL".into(), format!("{ISSUER}/keys")),
        ("MONGODB_URI".into(), uri.clone()),
        ("MONGODB_DATABASE".into(), app.store.db.name().into()),
    ]);
    let mut replica = Application::new(defaults(), &replica_env).await.unwrap();
    let state = Arc::get_mut(&mut replica).unwrap();
    state.org_base = _provider.url.clone();
    state
        .identity
        .test_key_url(_provider.url.join("keys").unwrap());
    use_provider(state, &_provider.url);
    let send = json!({"expectedRevision":10,"action":{"kind":"simulatePost","permit":10,"response":"loseResponse"}});
    let gates = app.store.durable_collection("orbitLifecycle");
    let id = doc! {"issuer":ISSUER,"organization":ORG,"year":0_i64};
    let stop = doc! {"_id":id.clone(),"revision":1_i64,"records":{"mode":"paused","resumed":0_i64}};
    let transactional = crate::budget::transactional(&app.store.db).await.unwrap();
    assert!(transactional || !require_replica);
    pause_before_journal(&replica, &path, "send", send.clone()).await;
    let unchanged = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(unchanged["revision"], 10);
    assert_eq!(unchanged["book"]["sandbox"], json!([]));
    gates.insert_one(stop.clone()).await.unwrap();
    let blocked = expect(
        &app,
        M::POST,
        &path,
        &keyed(admin(), "send"),
        send.clone(),
        409,
    )
    .await;
    assert_eq!(blocked["error"], "company_paused");
    gates.delete_one(doc! {"_id":id}).await.unwrap();
    let peer = keyed(proxy(), "send");
    let local = keyed(admin(), "send");
    let (first, second) = if transactional {
        let cut = |at| {
            Arc::new(Interruption {
                at,
                reached: Default::default(),
                resume: Default::default(),
            })
        };
        let staged = cut(Cut::JournalStaged);
        let lost = cut(Cut::JournalContended);
        let winner = INTERRUPT.scope(
            staged.clone(),
            expect(&replica, M::POST, &path, &peer, send.clone(), 200),
        );
        let same = async {
            staged.reached.notified().await;
            let reply = INTERRUPT.scope(
                lost.clone(),
                call(&app, M::POST, &path, local, send.clone()),
            );
            tokio::pin!(reply);
            tokio::select! {
              _=lost.reached.notified()=>{}
              (code,_,body)=&mut reply=>panic!("expected a transaction collision, got {code} {body}"),
            }
            staged.resume.notify_one();
            lost.resume.notify_one();
            let (code, _, body) = reply.await;
            println!("contended editorial request: {code} {body}");
            assert_eq!(code, 200);
            body
        };
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::join!(winner, same)
        })
        .await
        .unwrap()
    } else {
        tokio::join!(
            async { expect(&replica, M::POST, &path, &peer, send.clone(), 200,).await },
            async { expect(&app, M::POST, &path, &local, send.clone(), 200,).await }
        )
    };
    assert_eq!(first, second);
    gates.insert_one(stop).await.unwrap();
    assert_eq!(
        first,
        expect(&replica, M::POST, &path, &keyed(proxy(), "send"), send, 200).await
    );
    let uncertain = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(uncertain["confirmed"], json!([]));
    assert_eq!(uncertain["queue"], json!([]));
    assert!(uncertain["book"]["sandbox"][0]["reference"].is_null());
    expect(&replica,M::POST,&path,&keyed(proxy(),"send"),json!({"expectedRevision":10,"action":{"kind":"simulatePost","permit":10,"response":"accept"}}),409).await;
    assert_eq!(
        first,
        expect(
            &replica,
            M::GET,
            &format!("{root}/operations/send"),
            &proxy(),
            Value::Null,
            200
        )
        .await
    );
    expect(
        &app,
        M::POST,
        &path,
        &keyed(admin(), "lookup"),
        json!({"expectedRevision":11,"action":{"kind":"lookupPost","post":11}}),
        200,
    )
    .await;
    let recovered = expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await;
    assert_eq!(recovered["confirmed"], json!([11]));
    assert_eq!(recovered["book"]["sandbox"].as_array().unwrap().len(), 1);
    assert_eq!(recovered["book"]["sandbox"][0]["asset"], "room");
    assert_eq!(recovered["book"]["sandbox"][0]["body"], "42 seats");
    assert_eq!(
        recovered,
        expect(&app, M::GET, &path, &admin(), Value::Null, 200).await
    );
    println!("editorial r12 concurrent browser/proxy, one sandbox effect, uncertain then confirmed by lookup");
    let early = json!({"expectedRevision":12,"action":{"kind":"snapshot","sample":{"post":11,"window":60,"metric":"read","paid":null,"organic":null,"hits":null}}});
    expect(&app, M::POST, &path, &keyed(proxy(), "early"), early, 200).await;
    let sampled = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(sampled["book"]["samples"][0]["timing"], "early");
    assert!(sampled["book"]["samples"][0]["sample"]["hits"].is_null());
    assert_eq!(sampled["observations"].as_array().unwrap().len(), 2);
    assert_eq!(
        sampled,
        expect(&app, M::GET, &path, &proxy(), Value::Null, 200).await
    );
    println!("editorial r13 two original windows, early retained with unknown readings");
    assert_eq!(sampled["book"]["sandbox"][0]["reference"], "sandbox-11");
    println!("editorial synthetic sample {}", sampled);
    expect(
        &app,
        M::PUT,
        &format!("/api/v1/companies/{TWO}/bindings/{OTHER}"),
        &admin(),
        json!({"issuer":ISSUER,"subject":ACCOUNT,"name":"Second desk"}),
        200,
    )
    .await;
    let second = path.replace(ORG, TWO);
    let mut imported = sampled["portable"].clone();
    imported["independent"] = json!(false);
    imported["channels"][0]["language"] = json!("en");
    imported["channels"][0]["offsetMinutes"] = json!(-300);
    imported["channels"][0]["brand"] = json!("Second");
    imported["columns"] = json!(["weekly"]);
    let import = json!({"expectedRevision":0,"action":{"kind":"install","manual":imported}});
    expect(
        &replica,
        M::POST,
        &second,
        &keyed(proxy(), "guide"),
        import,
        200,
    )
    .await;
    let solo = json!({"expectedRevision":1,"action":{"kind":"handover","roster":{"channel":"news","account":"second","owner":ACCOUNT,"writer":ACCOUNT,"checker":ACCOUNT,"editor":ACCOUNT,"publisher":ACCOUNT,"start":start,"due":start+3600,"reason":"Weekly","next":"Draft"}}});
    expect(
        &app,
        M::POST,
        &second,
        &keyed(admin(), "source0"),
        solo,
        200,
    )
    .await;
    let solo = expect(&replica, M::GET, &second, &proxy(), Value::Null, 200).await;
    assert_eq!(
        solo,
        expect(&app, M::GET, &second, &admin(), Value::Null, 200).await
    );
    assert_eq!(solo["revision"], 2);
    assert_eq!(solo["portable"], imported);
    for key in [
        "findings", "drafts", "permits", "sandbox", "samples", "notes",
    ] {
        assert_eq!(solo["book"][key], json!([]));
    }
    expect(
        &replica,
        M::GET,
        &format!("{}/operations/send", root.replace(ORG, TWO)),
        &proxy(),
        Value::Null,
        404,
    )
    .await;
    assert_eq!(
        sampled,
        expect(&replica, M::GET, &path, &proxy(), Value::Null, 200).await
    );
    println!("editorial independent tenant {}", solo);
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_regulated_requires_signed_qualified_handoff_and_consent() {
    use crate::blueprint::regulated_tests::*;
    let (app, _p, role, _, _, _) = bound(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
    )
    .await;
    let path = annual_path(&app, "getOrbitRegulated", "commitOrbitRegulated", None).await;
    let url = format!("{path}?year=2027");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let audit = || browser(&app, REVIEWER, Some("review".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    let cmd = |rev: i64, action: Value| json!({"year":2027,"edition":4,"expectedRevision":rev,"action":action});
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
    annual_foundation(&app, with_lifecycle(mandates())).await;
    use crate::blueprint::{
        decision_tests::{row, table_graph},
        pending_dispatches, record_dispatch, DispatchReport, DispatchState,
    };
    use crate::companies::{authorize, CompanyAction};
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let qualified = || browser(&app, CHECK, Some("check".into()));
    let signer = || proxy_as(CHECK, now() + 60);
    let mut mixed = signer();
    mixed.insert(
        "x-nyxid-delegation-token",
        scoped_delegation(REVIEWER).parse().unwrap(),
    );
    expect(&app, M::GET, &url, &mixed, Value::Null, 403).await;
    let root = path.trim_end_matches("/regulated");
    let member = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    let graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    let mut graph = table_graph(json!([row("auto", "permit")]));
    graph["fields"] = json!(["service_case"]);
    graph["nodes"][0]["action"]["table"]["action"] = json!("booking");
    graph["nodes"][0]["action"]["allow"] = json!("begin");
    graph["nodes"].as_array_mut().unwrap().remove(1);
    graph["nodes"]
        .as_array_mut()
        .unwrap()
        .extend(graphs[9]["nodes"].as_array().unwrap().clone());
    let job = &mut graph["nodes"][2]["action"];
    job["role"] = json!("scheduler");
    job["goal"] = json!("Schedule intake");
    job["acceptance"] = json!("Confirmed appointment");
    job["parent"] = Value::Null;
    job["blockers"] = json!([]);
    for (i, change) in [
        json!({"kind":"save","graph":graph}),
        json!({"kind":"publish","draft":5}),
    ]
    .into_iter()
    .enumerate()
    {
        expect(
            &app,
            M::POST,
            root,
            &keyed(web(), &format!("setup-{i}")),
            flow_change(4 + i as i64, change),
            200,
        )
        .await;
    }
    let save = |rev: i64, action: Value, h: HeaderMap, status: u16| {
        let c = cmd(rev, action);
        let path = &path;
        let app = &app;
        async move {
            expect(
                app,
                M::POST,
                path,
                &keyed(h, &format!("op{rev}")),
                c,
                status,
            )
            .await
        }
    };
    let at = now();
    let key = Ed25519KeyPair::from_pkcs8(
        Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .unwrap()
            .as_ref(),
    )
    .unwrap();
    let grant = |n: &str, zone: &str, skill: &str, until: u64| json!({"kind":"qualify","professional":{"number":n,"region":zone,"qualification":skill,"subject":CHECK,"source":"Independent synthetic verification","from":at-60,"until":until,"publicKey":URL_SAFE_NO_PAD.encode(key.public_key().as_ref())}});
    let follow = |reference: &str, step: &str| json!({"kind":"follow","reference":reference,"step":step,"evidence":format!("e_{step}").to_ascii_lowercase()});
    let sign =
        |reference: &str, s: &str| json!({"kind":"sign","reference":reference,"signature":s});
    let apply = |rev: i64, reference: &'static str| {
        let app = &app;
        async move {
            let start = json!({"kind":"start","version":6,"key":reference,"trigger":"manual","input":{"amountMinor":0,"values":{"service_case":reference}}});
            let run = expect(
                app,
                M::POST,
                root,
                &keyed(proxy(), &format!("start-{rev}")),
                flow_change(rev, start),
                200,
            )
            .await["instance"]
                .clone();
            let duty = json!({"expectedRevision":rev+1,"edition":4,"need":{"scope":"booking"},"action":{"kind":"process","action":"booking","grant":"booker","entries":[{"run":run,"object":reference,"amountMinor":0}]}});
            expect(
                app,
                M::POST,
                &format!("{root}/controls"),
                &keyed(proxy(), &format!("book-{rev}")),
                duty,
                200,
            )
            .await;
        }
    };
    let handoff = |rev: i64, reference: &'static str| {
        let app = &app;
        async move {
            let duty = json!({"expectedRevision":rev,"edition":4,"need":{"scope":"sign"},"action":{"kind":"process","action":"sign","grant":"applicant","entries":[{"object":reference,"amountMinor":0}]}});
            expect(
                app,
                M::POST,
                &format!("{root}/controls"),
                &keyed(proxy(), &format!("handoff-{rev}")),
                duty,
                200,
            )
            .await;
        }
    };
    let receipt = |k: String| DispatchReport {
        key: k,
        ticket: "wrk_synthetic".to_owned(),
        state: DispatchState::Completed,
        evidence: "guild:synthetic:3:reviewed".to_owned(),
    };
    let north = region("north", "cert_a", 3, 1);
    let south = region("south", "cert_b", 4, 86400);
    save(0, north.clone(), web(), 403).await;
    save(0, north, peer(), 200).await;
    save(1, south, audit(), 200).await;
    save(2, grant("expired", "north", "cert_a", at - 1), peer(), 409).await;
    save(2, grant("wrong", "north", "cert_b", at + 600), peer(), 409).await;
    save(2, grant("first", "north", "cert_a", at + 600), audit(), 200).await;
    save(3, grant("other", "south", "cert_b", at + 600), peer(), 200).await;
    save(4, intake(REF, "first", "south", 2, at), web(), 409).await;
    save(4, intake(REF, "first", "unknown", 2, at), proxy(), 409).await;
    let mut no = intake(REF, "first", "north", 1, at);
    no["request"]["consent"] = json!(false);
    save(4, no, web(), 409).await;
    save(4, intake(REF, "first", "north", 1, at), proxy(), 200).await;
    save(5, sign(REF, ""), qualified(), 409).await;
    apply(6, REF).await;
    assert!(pending_dispatches(&app, &member).await.unwrap().is_empty());
    save(5, follow(REF, "escalate"), audit(), 200).await;
    let jobs = pending_dispatches(&app, &member).await.unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(json!(jobs[0].values), json!({"service_case":REF}));
    println!("regulated only scheduling data {}", json!(jobs));
    let r = receipt(jobs[0].key.clone());
    let original = record_dispatch(&app, &member, r.clone()).await.unwrap();
    assert_eq!(original.revision, 9);
    assert_eq!(original, record_dispatch(&app, &member, r).await.unwrap());
    let before = expect(&app, M::GET, &url, &qualified(), Value::Null, 200).await;
    assert_eq!(before["cases"], json!([]));
    assert!(before["cases"][0]["challenge"].is_null());
    handoff(9, REF).await;
    let controls = format!("{root}/controls");
    let handover = expect(&app, M::GET, &controls, &web(), Value::Null, 200).await;
    let pending = handover["book"]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["action"] == "sign" && c["item"]["object"] == REF)
        .unwrap();
    assert_eq!(pending["stage"], "handoff");
    let view = expect(&app, M::GET, &url, &signer(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &qualified(), Value::Null, 200).await
    );
    let message = view["cases"][0]["challenge"].as_str().unwrap();
    assert_eq!(view["cases"][0]["case"]["material"], "classified_case");
    assert!(!message.contains("classified_case"));
    let valid = sign(REF, &URL_SAFE_NO_PAD.encode(key.sign(message.as_bytes())));
    save(6, sign(REF, ""), signer(), 409).await;
    save(
        6,
        sign(REF, &URL_SAFE_NO_PAD.encode(key.sign(b"different"))),
        qualified(),
        409,
    )
    .await;
    save(6, valid.clone(), web(), 403).await;
    let original = save(6, valid.clone(), qualified(), 200).await;
    assert_eq!(original, save(6, valid.clone(), signer(), 200).await);
    save(7, valid, signer(), 409).await;
    // The professional receipt is private to the simulation, never a change to the sign case.
    assert_eq!(
        expect(&app, M::GET, &controls, &proxy(), Value::Null, 200).await,
        handover
    );
    println!("regulated unchanged handoff {pending}");
    save(7, follow(REF, "appeal"), web(), 409).await;
    save(7, follow(REF, "complain"), web(), 200).await;
    save(8, follow(REF, "appeal"), proxy(), 200).await;
    save(9, follow(REF, "correct"), web(), 403).await;
    save(9, follow(REF, "correct"), peer(), 200).await;
    let v = expect(&app, M::GET, &url, &audit(), Value::Null, 200).await;
    assert!(!v.to_string().contains("classified_case"));
    let due = v["cases"][0]["case"]["renewAt"].as_u64().unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(due.saturating_sub(now()))).await;
    save(10, follow(REF, "remind"), audit(), 200).await;
    save(11, follow(REF, "remind"), peer(), 409).await;
    save(11, follow(REF, "exit"), web(), 200).await;
    save(12, follow(REF, "dispose"), peer(), 200).await;
    save(13, intake(SECOND, "other", "south", 2, at), web(), 200).await;
    apply(10, SECOND).await;
    let jobs = pending_dispatches(&app, &member).await.unwrap();
    assert_eq!(jobs.len(), 1);
    let mut r = receipt(jobs[0].key.clone());
    r.ticket = "wrk_second".into();
    record_dispatch(&app, &member, r).await.unwrap();
    handoff(13, SECOND).await;
    let v = expect(&app, M::GET, &url, &signer(), Value::Null, 200).await;
    let signature = key.sign(v["cases"][1]["challenge"].as_str().unwrap().as_bytes());
    let third = intake(THIRD, "other", "south", 2, at);
    let filed = save(14, third.clone(), web(), 200).await;
    apply(14, THIRD).await;
    let pending = pending_dispatches(&app, &member).await.unwrap();
    assert_eq!(pending.len(), 1);
    pause_before_private_commit(
        &app,
        &path,
        "orbitRegulated",
        lifecycle_vote(&app, ORG, "2027 0 Pause".into()).await,
        peer(),
        cmd(15, follow(THIRD, "escalate")),
    )
    .await;
    assert_eq!(filed, save(14, third, proxy(), 200).await);
    save(15, follow(THIRD, "withdraw"), proxy(), 200).await;
    resume_private_company(&app).await;
    assert!(pending_dispatches(&app, &member).await.unwrap().is_empty());
    assert!(!crate::blueprint::service_job(&app, &member, &pending[0])
        .await
        .unwrap());
    save(16, follow(THIRD, "dispose"), peer(), 409).await;
    save(
        16,
        json!({"kind":"revoke","number":"other","evidence":"expired_register"}),
        audit(),
        200,
    )
    .await;
    save(
        17,
        sign(SECOND, &URL_SAFE_NO_PAD.encode(signature)),
        signer(),
        409,
    )
    .await;
    let view = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    assert!(view["cases"][0]["case"]["material"].is_null());
    assert_eq!(view["cases"][0]["case"]["receipt"]["revision"], 7);
    let denied = expect(&app, M::GET, &url, &signer(), Value::Null, 200).await;
    assert_eq!(denied["cases"].as_array().unwrap().len(), 1);
    assert!(!denied.to_string().contains(SECOND));
    assert!(!denied.to_string().contains(THIRD));
    assert!(view["cases"][1]["case"]["receipt"].is_null());
    assert!(!view["cases"][2]["active"].as_bool().unwrap());
    assert!(view["cases"][2]["case"]["material"].is_null());
    let shared = expect(&app, M::GET, root, &web(), Value::Null, 200).await;
    assert!(!shared.to_string().contains("classified_case"));
    assert!(!shared.to_string().contains("cert_a"));
    println!("regulated authorized view {view}");
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url.replace(ORG, OTHER), &h, Value::Null, 404).await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(&app, M::GET, &url, &h, Value::Null, 401).await;
    }
    *role.lock().unwrap() = "viewer";
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn support_refuses_a_ticket_or_invented_customer_as_evidence() {
    let (app, _p, ..) = bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
    let path = format!("/api/v1/companies/{ORG}/blueprint/support");
    let body = json!({"expectedRevision":0,"order":7,"incident":"broken","action":{"kind":"confirm","signature":"ticket-completed"}});
    let (code, _, result) = call(&app, M::POST, &path, keyed(proxy(), "ticket-only"), body).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(code, StatusCode::CONFLICT, "{result}");
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn support_channels_buyers_recurrence_and_verified_dispatches() {
    use crate::blueprint::{pending_dispatches, record_dispatch, DispatchReport, DispatchState};
    use crate::companies::{authorize, CompanyAction};
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let key =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let other = ring::signature::Ed25519KeyPair::from_pkcs8(key.as_ref()).unwrap();
    let (app, _provider, role, seller, buyer) = signed_support(Some(&other)).await;
    *role.lock().unwrap() = "admin";
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let reader = || browser(&app, REVIEWER, Some("review".into()));
    let scoped = || proxy_as(REVIEWER, now() + 60);
    let actor = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let spec = expect(
        &app,
        M::GET,
        "/api/nyxid/openapi.json",
        &HeaderMap::new(),
        Value::Null,
        200,
    )
    .await;
    let locate = |method: &str, id: &str| {
        spec["paths"]
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, v)| v[method]["operationId"] == id)
            .unwrap()
            .0
            .replace("{organization}", ORG)
    };
    let write = locate("post", "commitOrbitSupport");
    let read = locate("get", "getOrbitSupport").replace("{order}", "7");
    publish_support_flows(&app, &root).await;
    let sales = format!("{root}/sales");
    let time = now();
    for (rev, action) in [
        (
            4,
            json!({"kind":"publish","currency":"USD","source":"support","rates":[{"sku":"repair","unit":"hour","price":1000,"floor":0,"taxBps":0,"discountLimitBps":0}]}),
        ),
        (
            5,
            json!({"kind":"propose","terms":{"agreement":"contract","kind":"initial","catalog":5,"policy":2,"customer":"buyer","sellerSigner":"seller","buyerSigner":"buyer-sign","scope":"assistance","obligation":"response","capacity":"allocated","delivery":time+7000,"expires":time+600,"lines":[{"sku":"repair","mode":"once","quantity":1,"periods":1,"discountBps":0}]}}),
        ),
    ] {
        expect(
            &app,
            M::POST,
            &sales,
            &keyed(web(), &format!("contract-{rev}")),
            json!({"expectedRevision":rev,"action":action}),
            200,
        )
        .await;
    }
    let q = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    let payload = q["sales"]["quotes"][0]["payload"]
        .as_str()
        .unwrap()
        .as_bytes();
    expect(&app,M::POST,&sales,&keyed(web(),"signed-order"),json!({"expectedRevision":6,"action":{"kind":"execute","quote":6,"seller":STANDARD.encode(seller.sign(payload).as_ref()),"buyer":STANDARD.encode(buyer.sign(payload).as_ref())}}),200).await;
    let cmd = |r: i64, action: Value| json!({"expectedRevision":r,"order":7,"incident":"timeout","action":action});
    let msg = |channel: &str, id: &str| json!({"channel":channel,"reference":id,"text":format!("customer private {id}")});
    let first = cmd(
        7,
        json!({"kind":"open","contact":msg("email","a"),"priority":"urgent","calendar":{"open":540,"close":1020,"first":60,"solve":240,"holidays":[],"duty":[]}}),
    );
    for h in [web(), proxy()] {
        expect(&app, M::GET, &read, &h, Value::Null, 404).await;
    }
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &write.replace(ORG, OTHER),
            &keyed(h, "tenant-deny"),
            first.clone(),
            404,
        )
        .await;
    }
    for h in [scoped(), reader()] {
        expect(
            &app,
            M::POST,
            &write,
            &keyed(h, "denied"),
            first.clone(),
            403,
        )
        .await;
    }
    for h in [HeaderMap::new(), proxy_until(now() - 120)] {
        expect(
            &app,
            M::POST,
            &write,
            &keyed(h.clone(), "expired"),
            first.clone(),
            401,
        )
        .await;
        expect(&app, M::GET, &read, &h, Value::Null, 401).await;
    }
    let (one, two) = (keyed(web(), "same-case"), keyed(proxy(), "same-case"));
    let (a, b) = tokio::join!(
        expect(&app, M::POST, &write, &one, first.clone(), 200),
        expect(&app, M::POST, &write, &two, first.clone(), 200)
    );
    assert_eq!(a, b);
    assert_eq!(
        a,
        expect(
            &app,
            M::GET,
            &format!("{root}/operations/same-case"),
            &proxy(),
            Value::Null,
            200
        )
        .await
    );
    expect(
        &app,
        M::POST,
        &write,
        &keyed(web(), "same-case"),
        cmd(8, json!({"kind":"receive","contact":msg("phone","b")})),
        409,
    )
    .await;
    let mut rev = 8;
    macro_rules! act {
        ($action:expr,$status:expr) => {{
            let body = cmd(rev, $action);
            let key = format!("support-op-{rev}");
            let result = expect(
                &app,
                M::POST,
                &write,
                &keyed(web(), &key),
                body.clone(),
                $status,
            )
            .await;
            assert_eq!(
                result,
                expect(&app, M::POST, &write, &keyed(proxy(), &key), body, $status).await
            );
            if $status == 200 {
                rev += 1;
                assert_eq!(result["revision"], rev)
            }
            result
        }};
    }
    act!(json!({"kind":"receive","contact":msg("email","a")}), 409);
    act!(json!({"kind":"receive","contact":msg("phone","b")}), 200);
    act!(json!({"kind":"receive","contact":msg("chat","c")}), 200);
    let threads = expect(&app, M::GET, &read, &reader(), Value::Null, 200).await;
    assert_eq!(
        threads,
        expect(&app, M::GET, &read, &scoped(), Value::Null, 200).await
    );
    assert_eq!(threads.as_array().unwrap().len(), 1);
    assert_eq!(threads[0]["messages"].as_array().unwrap().len(), 3);
    assert!(!threads.to_string().contains("actor"));
    for get in [&reader as &dyn Fn() -> HeaderMap, &scoped] {
        expect(&app, M::GET, &root, &get(), Value::Null, 403).await;
        expect(
            &app,
            M::GET,
            &read.replace(ORG, OTHER),
            &get(),
            Value::Null,
            404,
        )
        .await;
        expect(
            &app,
            M::GET,
            &format!("{write}/8"),
            &get(),
            Value::Null,
            404,
        )
        .await;
    }
    let mut old = String::new();
    for n in 0..2 {
        if n == 1 {
            act!(json!({"kind":"reopen","contact":msg("phone","again")}), 200);
        }
        act!(
            json!({"kind":"reply","contact":msg("chat",&format!("wait{n}")),"wait":true}),
            200
        );
        act!(json!({"kind":"investigate","workflow":4}), 409);
        act!(
            json!({"kind":"receive","contact":msg("email",&format!("ok{n}"))}),
            200
        );
        pause_before_journal(
            &app,
            &write,
            "investigate",
            cmd(rev, json!({"kind":"investigate","workflow":4})),
        )
        .await;
        let stops = app.store.durable_collection("orbitLifecycle");
        let state = doc! {"issuer":ISSUER,"organization":ORG,"year":0_i64};
        stops
            .insert_one(doc! {"_id":&state,"records":{"mode":"paused","resumed":0_i64}})
            .await
            .unwrap();
        let denied = act!(json!({"kind":"investigate","workflow":4}), 409);
        assert_eq!(denied["error"], "company_paused");
        stops.delete_one(doc! {"_id":state}).await.unwrap();
        act!(json!({"kind":"investigate","workflow":4}), 200);
        act!(json!({"kind":"investigate","workflow":4}), 409);
        let jobs = pending_dispatches(&app, &actor).await.unwrap();
        assert_eq!(jobs.len(), 1);
        assert!(!jobs[0].values["brief"].contains("private"));
        act!(json!({"kind":"repair","cause":"reliability"}), 409);
        let report = DispatchReport {
            key: jobs[0].key.clone(),
            ticket: format!("fixture-{n}"),
            state: DispatchState::Completed,
            evidence: format!("guild:tenant:3:{}", "a".repeat(64)),
        };
        let receipt = record_dispatch(&app, &actor, report).await.unwrap();
        rev += 1;
        assert_eq!(receipt.revision, rev);
        assert_eq!(
            expect(&app, M::GET, &read, &reader(), Value::Null, 200).await[0]["resolved"],
            false
        );
        act!(
            json!({"kind":"confirm","signature":"ticket-completed"}),
            409
        );
        act!(json!({"kind":"repair","cause":"reliability"}), 200);
        let view = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
        let round = &view["support"]["cases"][0]["rounds"][n];
        let mut proof = STANDARD.encode(
            buyer
                .sign(round["remedies"][0]["payload"].as_str().unwrap().as_bytes())
                .as_ref(),
        );
        if n == 0 {
            act!(
                json!({"kind":"receive","contact":msg("phone","new-evidence")}),
                200
            );
            act!(json!({"kind":"confirm","signature":proof}), 409);
            act!(json!({"kind":"repair","cause":"reliability"}), 200);
            let changed = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
            proof = STANDARD.encode(
                buyer
                    .sign(
                        changed["support"]["cases"][0]["rounds"][n]["remedies"][1]["payload"]
                            .as_str()
                            .unwrap()
                            .as_bytes(),
                    )
                    .as_ref(),
            );
        }
        act!(json!({"kind":"confirm","signature":old}), 409);
        act!(json!({"kind":"confirm","signature":proof}), 200);
        old = proof;
        act!(json!({"kind":"learn","trial":"unobserved"}), 409);
    }
    act!(json!({"kind":"refund","payment":88}), 409);
    let end = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    assert_eq!(
        end,
        expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await
    );
    let rounds = &end["support"]["cases"][0]["rounds"];
    assert_eq!(rounds.as_array().unwrap().len(), 2);
    assert_eq!(rounds[0]["remedies"][0]["cause"], "reliability");
    assert!(rounds[1]["proposal"].is_string());
    assert_eq!(end["support"]["knowledge"], json!([]));
    assert_eq!(
        expect(&app, M::GET, &read, &reader(), Value::Null, 200).await[0]["resolved"],
        true
    );
    println!("SUPPORT_SNAPSHOT {}", end);
    // Same tenant, same incident label and channel, two completely independent buyer mandates.
    let mut terms = q["sales"]["quotes"][0]["terms"].clone();
    terms["customer"] = json!("another");
    terms["buyerSigner"] = json!("independent");
    terms["agreement"] = json!("other");
    expect(
        &app,
        M::POST,
        &sales,
        &keyed(web(), "second-proposal"),
        json!({"expectedRevision":rev,"action":{"kind":"propose","terms":terms}}),
        200,
    )
    .await;
    let snapshot = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    let payload = snapshot["sales"]["quotes"][1]["payload"]
        .as_str()
        .unwrap()
        .as_bytes();
    expect(&app,M::POST,&sales,&keyed(web(),"second-signed"),json!({"expectedRevision":rev+1,"action":{"kind":"execute","quote":rev+1,"seller":STANDARD.encode(seller.sign(payload).as_ref()),"buyer":STANDARD.encode(other.sign(payload).as_ref())}}),200).await;
    let mut second = first.clone();
    second["order"] = json!(rev + 2);
    second["expectedRevision"] = json!(rev + 2);
    second["action"]["contact"]["text"] = json!("private second complaint");
    expect(
        &app,
        M::POST,
        &write,
        &keyed(web(), "another-case"),
        second,
        200,
    )
    .await;
    let second_read = format!("{write}/{}", rev + 2);
    let other_reader = browser(&app, CHECK, Some("check".into()));
    let own = expect(&app, M::GET, &second_read, &other_reader, Value::Null, 200).await;
    assert_eq!(own[0]["messages"].as_array().unwrap().len(), 1);
    assert_eq!(own[0]["messages"][0]["text"], "private second complaint");
    expect(&app, M::GET, &read, &other_reader, Value::Null, 404).await;
    for h in [reader(), scoped()] {
        expect(&app, M::GET, &second_read, &h, Value::Null, 404).await;
    }
    println!(
        "SUPPORT_CUSTOMER {}",
        expect(&app, M::GET, &read, &scoped(), Value::Null, 200).await
    );
    *role.lock().unwrap() = "member";
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &write,
            &keyed(h, "same-case"),
            first.clone(),
            403,
        )
        .await;
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_consulting_two_signed_clients() {
    use crate::blueprint::{
        accounting_tests::{decide, prepare},
        consulting_tests::{charter, template},
        pending_dispatches, record_dispatch,
        settlement_tests::{allocate, chart, invoice, request, statement},
        DispatchReport, DispatchState, ENGAGEMENT_AT,
    };
    use crate::companies::{authorize, CompanyAction};
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use ring::signature::Ed25519KeyPair;
    let second = Ed25519KeyPair::from_pkcs8(
        Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
            .unwrap()
            .as_ref(),
    )
    .unwrap();
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let (app, _provider, _role, seller, buyer) = signed_support_at(Some(&second), uri).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let review = || browser(&app, REVIEWER, Some("review".into()));
    let other = || browser(&app, CHECK, Some("check".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    let client = || proxy_as(CHECK, now() + 60);
    let member = authorize(&app, &web(), &M::GET, ORG, CompanyAction::Manage)
        .await
        .unwrap();
    let path = annual_path(&app, "getOrbitConsulting", "commitOrbitConsulting", None).await;
    let view = format!("{path}?year=2027");
    let root = path.trim_end_matches("/consulting");
    let sales = format!("{root}/sales");
    let book = format!("{root}/accounting");
    let bank = format!("{root}/settlements");
    for h in [web(), proxy()] {
        expect(&app, M::GET, &view, &h, Value::Null, 403).await;
    }
    annual_foundation(&app, with_lifecycle(charter())).await;
    let mut delivery = crate::blueprint::improvement_tests::correction_flow();
    delivery["nodes"][0]["action"]["table"]["action"] = json!("project");
    publish_sales_flows_at(&app, root, 4, Some(delivery)).await;
    let controls = format!("{root}/controls");
    let permit = |action: &str, object: String, run: &Value, amount: u64| json!({"edition":4,"need":{"scope":action},"action":{"kind":"process","action":action,"grant":"planner","entries":[{"object":object,"amountMinor":amount,"run":run}]}});
    let mut rev = 8_i64;
    macro_rules! post {
        ($url:expr,$who:expr,$body:expr) => {{
            let mut input = $body;
            input["expectedRevision"] = json!(rev);
            let result = expect(
                &app,
                M::POST,
                $url,
                &keyed($who, &format!("consulting-source-{rev}")),
                input,
                200,
            )
            .await;
            rev += 1;
            assert_eq!(result["revision"], rev);
            result
        }};
    }
    macro_rules! sale{
        ($who:expr,$action:expr)=>{post!(&sales,$who,json!({"action":$action}))}
    }
    macro_rules! annual{
        ($url:expr,$who:expr,$action:expr)=>{post!($url,$who,json!({"year":2027,"edition":4,"action":$action}))}
    }
    post!(
        root,
        web(),
        json!({"change":{"kind":"draft","definition":template()}})
    );
    post!(root, web(), json!({"change":{"kind":"publish","draft":9}}));
    let chart_id = annual!(&book, review(), chart())["revision"].clone();
    let catalog = sale!(
        web(),
        json!({"kind":"publish","currency":"USD","source":"signed units","rates":[
      {"sku":"report","unit":"report","price":100,"floor":0,"taxBps":0,"discountLimitBps":0},
      {"sku":"advice","unit":"hour","price":80,"floor":0,"taxBps":0,"discountLimitBps":0}]})
    )["revision"]
        .clone();
    let sign = |k: &Ed25519KeyPair, v: &Value| {
        STANDARD.encode(k.sign(v.as_str().unwrap().as_bytes()).as_ref())
    };
    let at = now();
    let mut current = 0_i64;
    let mut cases = vec![];
    let cmd = |order: i64, revision: i64, action: Value| json!({"expectedRevision":revision,"year":2027,"edition":4,"order":order,"action":action});
    macro_rules! change {
        ($h:expr,$o:expr,$action:expr,$status:expr) => {{
            let result = expect(
                &app,
                M::POST,
                &path,
                &keyed($h, &format!("consulting-{current}")),
                cmd($o, current, $action),
                $status,
            )
            .await;
            if $status == 200 {
                current += 1;
                assert_eq!(result["revision"], current);
            }
            result
        }};
    }
    for (plan, sku, customer, who, key, advisor, price) in [
        (
            "milestone",
            "report",
            "buyer",
            "buyer-sign",
            &buyer,
            ACCOUNT,
            100_u64,
        ),
        (
            "hourly",
            "advice",
            "another",
            "independent",
            &second,
            CHECK,
            80,
        ),
    ] {
        let terms = json!({"agreement":plan,"kind":"initial","catalog":catalog,"policy":6,"customer":customer,"sellerSigner":"seller","buyerSigner":who,"scope":sku,"obligation":"private engagement","capacity":"one unit","delivery":at+10000,"expires":at+600,"lines":[{"sku":sku,"mode":"once","quantity":1,"periods":1,"discountBps":0}],"deliverables":[{"milestone":"final","item":"summary","standard":"approved outline","due":at+9000}]});
        sale!(web(), json!({"kind":"propose","terms":terms}));
        let snapshot = expect(&app, M::GET, root, &web(), Value::Null, 200).await;
        let quote = snapshot["sales"]["quotes"]
            .as_array()
            .unwrap()
            .last()
            .unwrap();
        assert_eq!(quote["total"], price);
        let payload = &quote["payload"];
        post!(
            &controls,
            web(),
            permit("quote", format!("offer-{rev}"), &quote["run"], price)
        );
        sale!(
            proxy(),
            json!({"kind":"execute","quote":quote["revision"],"seller":sign(&seller,payload),"buyer":sign(key,payload)})
        );
        let order = rev;
        let instance=post!(root,web(),json!({"change":{"kind":"create","version":10,"record":{"object":"consulting","values":{"order":order.to_string(),"plan":plan,"price":{"minor":price.to_string(),"currency":"USD"}}}}}))["instance"].as_str().unwrap().to_string();
        let open = |assignee: &str| json!({"kind":"open","instance":instance,"advisor":assignee,"plan":plan,"nda":format!("nda-{plan}"),"keepUntil":at+12000,"exception":if advisor==CHECK{"legalHold"}else{"none"}});
        if advisor == CHECK {
            change!(review(), order, open(ACCOUNT), 409);
        }
        change!(peer(), order, open(advisor), 200);
        let h = if advisor == CHECK { client() } else { web() };
        let note = json!({"kind":"note","fact":format!("secret-{plan}"),"attachment":format!("file-{plan}"),"conversation":format!("chat-{plan}")});
        let original = cmd(order, current, note.clone());
        let op = format!("consulting-{current}");
        let r = change!(h, order, note, 200);
        let h = if advisor == CHECK { other() } else { proxy() };
        assert_eq!(
            r,
            expect(&app, M::POST, &path, &keyed(h, &op), original.clone(), 200).await
        );
        let mut wrong = original.clone();
        wrong["action"]["fact"] = json!("wrong");
        expect(
            &app,
            M::POST,
            &path,
            &keyed(if advisor == CHECK { other() } else { proxy() }, &op),
            wrong,
            409,
        )
        .await;
        cases.push((order, instance, customer, price, key, op, original));
    }
    let fixed = cases[0].0;
    let hourly = cases[1].0;
    let read = async |h: HeaderMap| expect(&app, M::GET, &view, &h, Value::Null, 200).await;
    let a = read(web()).await;
    let b = read(other()).await;
    assert_eq!(a, read(proxy()).await);
    assert_eq!(b, read(client()).await);
    for (visible, own, denied) in [(&a, "milestone", "hourly"), (&b, "hourly", "milestone")] {
        assert_eq!(visible["projects"].as_array().unwrap().len(), 1);
        for prefix in ["secret", "file", "chat", "nda"] {
            assert!(visible.to_string().contains(&format!("{prefix}-{own}")));
            assert!(!visible.to_string().contains(&format!("{prefix}-{denied}")));
        }
    }
    for h in [peer(), review()] {
        assert!(!read(h).await.to_string().contains("secret-"));
    }
    for h in [web(), proxy()] {
        let raw = expect(&app, M::GET, root, &h, Value::Null, 200).await;
        assert!(!raw.to_string().contains("secret-"));
    }
    for h in [web(), proxy()] {
        expect(
            &app,
            M::GET,
            &view.replace(ORG, OTHER),
            &h,
            Value::Null,
            404,
        )
        .await;
    }
    let transfer = |who: &str| json!({"kind":"transfer","advisor":who,"handover":"handover-fixed"});
    change!(peer(), fixed, transfer(CHECK), 409);
    change!(
        peer(),
        fixed,
        transfer("80000000-0000-4000-8000-000000000009"),
        200
    );
    assert_eq!(read(web()).await["projects"], json!([]));
    assert!(!read(other()).await.to_string().contains("handover-fixed"));
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &path,
            &keyed(h, &cases[0].5),
            cases[0].6.clone(),
            403,
        )
        .await;
    }
    let start = now() + 1;
    let time = |reference: &str, sku: &str| json!({"kind":"log","reference":reference,"sku":sku,"start":start,"end":start+3600,"extra":true});
    change!(client(), hourly, time("future", "advice"), 409);
    let approve = |proof: Option<&str>| json!({"kind":"approveTime","reference":"hour_one","overtimeApproval":proof});
    ENGAGEMENT_AT
        .scope(start + 3601, async {
            change!(other(), hourly, time("wrong", "report"), 409);
            change!(client(), hourly, time("hour_one", "advice"), 200);
            change!(client(), hourly, time("hour_one", "advice"), 409);
            change!(other(), hourly, time("overlap", "advice"), 409);
            change!(other(), hourly, approve(Some("self")), 403);
            change!(review(), hourly, approve(None), 409);
            assert_eq!(read(other()).await["projects"][0]["approved"], 0);
        })
        .await;
    let close = json!({"kind":"close","method":"peerReview"});
    change!(peer(), hourly, close.clone(), 409);
    for (order, instance, party, minor, key, op, original) in cases {
        let deliver = |step: Value| json!({"kind":"deliver","order":order,"step":step});
        sale!(
            web(),
            deliver(
                json!({"kind":"reserve","item":"summary","resource":party,"calendar":"consulting","start":now(),"end":at+8000})
            )
        );
        let started = sale!(
            proxy(),
            deliver(json!({"kind":"start","item":"summary","workflow":8}))
        );
        post!(
            &controls,
            web(),
            permit(
                "project",
                format!("shipment-{order}-{}", rev - 1),
                &started["instance"],
                minor
            )
        );
        let jobs = pending_dispatches(&app, &member).await.unwrap();
        assert_eq!(jobs.len(), 1);
        assert!(!json!(jobs[0].values).to_string().contains("secret-"));
        let completed = record_dispatch(
            &app,
            &member,
            DispatchReport {
                key: jobs[0].key.clone(),
                ticket: format!("fixture-{order}"),
                state: DispatchState::Completed,
                evidence: format!("guild:studio:3:{order:064x}"),
            },
        )
        .await
        .unwrap();
        rev += 1;
        assert_eq!(completed.revision, rev);
        sale!(
            review(),
            deliver(json!({"kind":"inspect","item":"summary","evidence":"artifact-checked"}))
        );
        let snap = expect(&app, M::GET, root, &web(), Value::Null, 200).await;
        let acceptance = &snap["delivery"]["bookings"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["inspection"]["accept"];
        sale!(
            web(),
            deliver(
                json!({"kind":"respond","item":"summary","accepted":true,"signature":sign(key,acceptance)})
            )
        );
        sale!(
            web(),
            deliver(
                json!({"kind":"handover","serviceOwner":"service","documentation":"handover-reference"})
            )
        );
        let input = |event: &str, entry: Value| {
            let mut v = prepare(&instance, &format!("{event}-{order}"), 1, entry);
            v["input"]["version"] = json!(10);
            v["input"]["object"] = json!("consulting");
            v["input"]["chart"] = chart_id.clone();
            v
        };
        let mut entry = invoice();
        entry["gross"] = json!(minor);
        entry["periods"] = json!(1);
        entry["obligation"] = json!(format!("consulting-{order}"));
        if order == hourly {
            let premature = json!({"expectedRevision":rev,"year":2027,"edition":4,"action":input("sale",entry.clone())});
            expect(
                &app,
                M::POST,
                &book,
                &keyed(web(), "unapproved-time-invoice"),
                premature,
                409,
            )
            .await;
            ENGAGEMENT_AT
                .scope(start + 3601, async {
                    change!(peer(), hourly, approve(Some("OT-approval")), 200);
                    assert_eq!(read(client()).await["projects"][0]["approved"], 80);
                })
                .await;
        }
        annual!(&book, web(), input("sale", entry));
        let id = rev;
        annual!(&book, review(), decide(id));
        annual!(
            &book,
            web(),
            input("delivery", json!({"kind":"deliver","sale":id}))
        );
        annual!(&book, review(), decide(rev));
        let mut req = request("application");
        req["invoice"] = json!(id);
        req["party"] = json!(party);
        annual!(&bank, web(), req);
        let key = format!("incoming-{order}");
        let mut credit = statement(&key, minor);
        credit["line"]["order"] = json!(rev);
        credit["line"]["party"] = json!(party);
        annual!(&bank, proxy(), credit);
        annual!(&bank, web(), allocate(&key));
        change!(review(), order, close.clone(), 409);
        annual!(&book, review(), decide(rev));
        if order == hourly {
            let note = json!({"kind":"note","fact":"late","attachment":"internal","conversation":"pending"});
            pause_before_private_commit(
                &app,
                &path,
                "orbitConsulting",
                lifecycle_vote(&app, ORG, "2027 0 Pause".into()).await,
                client(),
                cmd(order, current, note),
            )
            .await;
            let replay = expect(
                &app,
                M::POST,
                &path,
                &keyed(other(), &op),
                original.clone(),
                200,
            )
            .await;
            assert_eq!(
                replay["revision"],
                original["expectedRevision"].as_i64().unwrap() + 1
            );
        }
        ENGAGEMENT_AT
            .scope(start + 3602, async {
                change!(peer(), order, close.clone(), 200);
            })
            .await;
    }
    let summary = read(review()).await;
    assert_eq!(summary["projects"][0]["proof"]["minor"], 100);
    assert_eq!(summary["projects"][1]["proof"]["minor"], 80);
    assert_eq!(summary, read(peer()).await);
    for h in [web(), proxy(), other(), client()] {
        let result = read(h).await;
        assert_eq!(result["projects"], json!([]));
        assert_eq!(result["methods"], json!(["peerReview"]));
    }
    change!(review(), fixed, json!({"kind":"dispose"}), 409);
    ENGAGEMENT_AT
        .scope(at + 12000, async {
            change!(peer(), hourly, json!({"kind":"dispose"}), 409);
            change!(review(), fixed, json!({"kind":"dispose"}), 200);
            let after = read(peer()).await;
            assert_eq!(after["projects"][0]["disposed"], true);
            assert_eq!(after["projects"][1]["disposed"], false);
            let private = app
                .store
                .durable_collection("orbitConsulting")
                .find_one(doc! {"_id.organization":ORG})
                .await
                .unwrap()
                .unwrap();
            let raw = private.to_string();
            for text in [
                "secret-milestone",
                "file-milestone",
                "chat-milestone",
                "handover-fixed",
                "nda-milestone",
            ] {
                assert!(!raw.contains(text));
            }
            assert!(raw.contains("secret-hourly"));
        })
        .await;
    println!("signed consulting receipt summaries {summary}");
    app.store.db.drop().await.unwrap();
}

async fn future_cycle(
    other: Option<&ring::signature::Ed25519KeyPair>,
) -> (App, MockServer, u64, Value) {
    use crate::blueprint::decision_tests::{row, table_graph};
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let (app, provider, role, seller, buyer) = signed_support(other).await;
    if other.is_some() {
        *role.lock().unwrap() = "admin";
    }
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let url = format!("{root}/sales");
    let mut graph = table_graph(json!([row("permit", "permit")]));
    graph["nodes"][0]["action"]["table"]["action"] = json!("quote");
    expect(
        &app,
        M::POST,
        &root,
        &keyed(web(), "draft"),
        flow_change(0, json!({"kind":"save","graph":graph})),
        200,
    )
    .await;
    expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "publish"),
        flow_change(1, json!({"kind":"publish","draft":1})),
        200,
    )
    .await;
    let rate = |sku: &str, price| json!({"sku":sku,"unit":"day","price":price,"floor":0,"taxBps":0,"discountLimitBps":0});
    let catalog = json!({"expectedRevision":2,"action":{"kind":"publish","source":"tariff","currency":"USD","rates":[rate("basic",10),rate("pro",20),rate("meter",3)]}});
    expect(&app, M::POST, &url, &keyed(web(), "rates"), catalog, 200).await;
    let line =
        |sku: &str| json!({"sku":sku,"mode":"recurring","quantity":1,"periods":15,"discountBps":0});
    let start = (now() / 86400 + 2) * 86400;
    let terms = json!({"agreement":"metered","kind":"initial","catalog":3,"policy":2,"customer":"buyer","sellerSigner":"seller","buyerSigner":"buyer-sign","scope":"service","obligation":"monthly access","capacity":"licensed","delivery":start+31*86400,"expires":start-600,"lines":[line("basic"),line("pro")],"subscription":{"start":start,"trialDays":1,"graceDays":2,"meterSku":"meter","retentionDays":30,"autoRenew":true}});
    let proposal = json!({"expectedRevision":3,"action":{"kind":"propose","terms":terms}});
    let mut bad = proposal.clone();
    bad["action"]["terms"]["lines"][1]["periods"] = json!(16);
    expect(&app, M::POST, &url, &keyed(proxy(), "overflow"), bad, 409).await;
    expect(
        &app,
        M::POST,
        &url,
        &keyed(proxy(), "proposal"),
        proposal,
        200,
    )
    .await;
    let snapshot = expect(&app, M::GET, &root, &web(), Value::Null, 200).await;
    assert_eq!(snapshot["subscriptions"], json!([]));
    let text = snapshot["sales"]["quotes"][0]["payload"]
        .as_str()
        .unwrap()
        .as_bytes();
    let signed = json!({"expectedRevision":4,"action":{"kind":"execute","quote":4,"seller":STANDARD.encode(seller.sign(text).as_ref()),"buyer":STANDARD.encode(buyer.sign(text).as_ref())}});
    expect(
        &app,
        M::POST,
        &url,
        &keyed(web(), "signed"),
        signed.clone(),
        200,
    )
    .await;
    (app, provider, start, signed)
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn software_buyer_scope_and_one_experiment_across_clients() {
    let key =
        ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let other = ring::signature::Ed25519KeyPair::from_pkcs8(key.as_ref()).unwrap();
    let (app, _p, _, _) = future_cycle(Some(&other)).await;
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let reader = || browser(&app, REVIEWER, Some("review".into()));
    let scoped = || proxy_as(REVIEWER, now() + 60);
    let write = format!("{root}/software");
    let read = format!("{write}/5");
    let flows: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    for (revision, action) in [
        (5, json!({"kind":"save","graph":flows[9]})),
        (6, json!({"kind":"publish","draft":6})),
    ] {
        expect(
            &app,
            M::POST,
            &root,
            &keyed(web(), &format!("flow-{revision}")),
            flow_change(revision, action),
            200,
        )
        .await;
    }
    let open = json!({"expectedRevision":7,"order":5,"incident":"access","action":{"kind":"open","contact":{"channel":"chat","reference":"request","text":"Slow search"},"priority":"urgent","calendar":{"open":0,"close":1440,"first":30,"solve":60,"holidays":[],"duty":[]}}});
    expect(
        &app,
        M::POST,
        &format!("{root}/support"),
        &keyed(web(), "source"),
        open,
        200,
    )
    .await;
    let proposal = json!({"expectedRevision":8,"step":{"kind":"propose","plan":{"order":5,"feedback":8,"sku":"basic","baseline":{"event":"before","requests":100,"failures":2},"hypothesis":"Reduce search errors","risk":"Load","workflow":7,"candidate":"1".repeat(64),"cohort":[5],"minimum":100,"maxErrorBps":100}}});
    for h in [reader(), scoped()] {
        expect(
            &app,
            M::POST,
            &write,
            &keyed(h, "deny"),
            proposal.clone(),
            403,
        )
        .await;
    }
    for h in [web(), proxy()] {
        expect(&app, M::GET, &read, &h, Value::Null, 404).await;
    }
    for h in [web(), proxy()] {
        expect(
            &app,
            M::POST,
            &write.replace(ORG, OTHER),
            &keyed(h, "foreign"),
            proposal.clone(),
            404,
        )
        .await;
    }
    pause_before_journal(&app, &write, "experiment", proposal.clone()).await;
    let states = app.store.durable_collection("orbitLifecycle");
    let id = doc! {"issuer":ISSUER,"organization":ORG,"year":0_i64};
    states
        .insert_one(doc! {"_id":&id,"records":{"mode":"paused","resumed":0_i64}})
        .await
        .unwrap();
    let blocked = expect(
        &app,
        M::POST,
        &write,
        &keyed(web(), "experiment"),
        proposal.clone(),
        409,
    )
    .await;
    assert_eq!(blocked["error"], "company_paused");
    states.delete_one(doc! {"_id":&id}).await.unwrap();
    let (one, two) = (keyed(proxy(), "experiment"), keyed(web(), "experiment"));
    let (a, b) = tokio::join!(
        expect(&app, M::POST, &write, &one, proposal.clone(), 200),
        expect(&app, M::POST, &write, &two, proposal.clone(), 200)
    );
    assert_eq!(a, b);
    assert_eq!(
        a,
        expect(
            &app,
            M::GET,
            &format!("{root}/operations/experiment"),
            &proxy(),
            Value::Null,
            200
        )
        .await
    );
    states
        .insert_one(doc! {"_id":&id,"records":{"mode":"paused","resumed":0_i64}})
        .await
        .unwrap();
    assert_eq!(
        a,
        expect(
            &app,
            M::POST,
            &write,
            &keyed(proxy(), "experiment"),
            proposal.clone(),
            200
        )
        .await
    );
    for step in [
        json!({"kind":"inspect","release":9,"test":"reviewed"}),
        json!({"kind":"decide","release":9,"adopt":true,"reason":"adopt"}),
    ] {
        let denied = expect(
            &app,
            M::POST,
            &write,
            &keyed(proxy(), "start"),
            json!({"expectedRevision":9,"step":step}),
            409,
        )
        .await;
        assert_eq!(denied["error"], "company_paused");
    }
    states.delete_one(doc! {"_id":id}).await.unwrap();
    let mut changed = proposal;
    changed["step"]["plan"]["minimum"] = json!(1);
    expect(
        &app,
        M::POST,
        &write,
        &keyed(web(), "experiment"),
        changed,
        409,
    )
    .await;
    let inspect =
        json!({"expectedRevision":9,"step":{"kind":"inspect","release":9,"test":"pending"}});
    expect(
        &app,
        M::POST,
        &write,
        &keyed(proxy(), "missing"),
        inspect,
        409,
    )
    .await;
    let view = expect(&app, M::GET, &root, &proxy(), Value::Null, 200).await;
    assert_eq!(
        view,
        expect(&app, M::GET, &root, &web(), Value::Null, 200).await
    );
    let row = &view["software"]["releases"][0];
    assert_eq!(row["run"], a["instance"]);
    assert_eq!(row["phase"], "proposed");
    assert_eq!(view["revision"], 9);
    let buyer = expect(&app, M::GET, &read, &reader(), Value::Null, 200).await;
    assert_eq!(
        buyer,
        expect(&app, M::GET, &read, &scoped(), Value::Null, 200).await
    );
    assert_eq!(
        buyer,
        json!({"order":5,"sku":null,"candidate":null,"entitled":false,"release":null,"renewed":false,"prior":null})
    );
    assert_eq!(buyer, view["software"]["assignments"][0]);
    expect(
        &app,
        M::GET,
        &read.replace(ORG, OTHER),
        &scoped(),
        Value::Null,
        404,
    )
    .await;
    expect(
        &app,
        M::GET,
        &read,
        &proxy_until(now() - 120),
        Value::Null,
        401,
    )
    .await;
    println!("SOFTWARE_BUYER {buyer}");
    println!("SOFTWARE_HTTP {view}");
    app.store.db.drop().await.unwrap();
}

// Two independent application routers on loopback. The browser grant, identity
// provider and both sets of signatures are synthetic. No Guild target is needed.
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_projected_work_replays_only_after_live_authorization() {
    let uri = funded_uri();
    let (app, provider, role, _, _, _) = bound(uri.clone()).await;
    let root = discovered_path(&app, "post", "commitOrbitBlueprint")
        .await
        .replace("{organization}", ORG);
    let list = discovered_path(&app, "get", "getCompanyDispatches")
        .await
        .replace("{organization}", ORG);
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let mut schema = graph();
    schema["objects"][0]["fields"][1] =
        json!({"key":"private","label":"Other","required":false,"fieldType":{"kind":"text"}});
    let mut flow =
        serde_json::from_str::<Value>(include_str!("blueprint_flows.json")).unwrap()[9].clone();
    flow["fields"] = json!([]);
    flow["nodes"][0]["action"]["parent"] = Value::Null;
    flow["nodes"][0]["action"]["blockers"] = json!([]);
    let mut source = Value::Null;
    for (i, change) in [
        json!({"kind":"draft","definition":schema}),
        json!({"kind":"publish","draft":1}),
        json!({"kind":"create","version":2,"record":{"object":"brief",
            "values":{"title":"Suggest tools, grant nothing","private":"unselected-131"}}}),
        json!({"kind":"flow","action":{"kind":"save","graph":flow}}),
        json!({"kind":"flow","action":{"kind":"publish","draft":4}}),
    ]
    .into_iter()
    .enumerate()
    {
        let receipt = expect(
            &app,
            M::POST,
            &root,
            &keyed(web(), &format!("seed-{i}")),
            json!({"expectedRevision":i,"change":change}),
            200,
        )
        .await;
        if i == 2 {
            source = receipt["instance"].clone();
        }
    }
    let cmd = json!({"expectedRevision":5,"change":{"kind":"requestWork","request":{
        "workflow":5,"key":"first","version":2,"source":source,"view":"pipeline",
        "fields":["title"],"output":"brief","skill":"read","skillVersion":"v2"
    }}});
    let first = MockServer::start(router(app.clone()).await.unwrap()).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let http =
        async |server: &MockServer, path: &str, headers: HeaderMap, body: &Value, status: u16| {
            let url = server.url.join(path).unwrap();
            let request = if body.is_null() {
                client.get(url)
            } else {
                client.post(url).json(body)
            };
            let response = request.headers(headers).send().await.unwrap();
            let actual = response.status().as_u16();
            let value = response.json::<Value>().await.unwrap();
            assert_eq!(actual, status, "{path} {value}");
            println!(
                "projected work {path} HTTP {actual} error={}",
                value["error"]
            );
            value
        };
    for (field, value, status) in [
        ("version", json!(1), 409),
        ("source", json!("ffffffffffffffffffffffff"), 404),
        ("fields", json!(["private"]), 422),
        ("tools", json!(["publish"]), 422),
    ] {
        let mut invalid = cmd.clone();
        invalid["change"]["request"][field] = value;
        for h in [web(), proxy()] {
            http(&first, &root, keyed(h, "project"), &invalid, status).await;
        }
    }
    for h in [web(), proxy()] {
        http(
            &first,
            &root.replace(ORG, OTHER),
            keyed(h, "project"),
            &cmd,
            404,
        )
        .await;
    }
    let before = http(&first, &root, web(), &Value::Null, 200).await;
    assert_eq!(before["revision"], 5);
    assert_eq!(before["workflows"]["runs"], json!([]));
    let saved = http(&first, &root, keyed(web(), "project"), &cmd, 200).await;
    assert_eq!(saved["revision"], 6);
    let original = http(&first, &list, proxy(), &Value::Null, 200).await;
    assert_eq!(original["pending"].as_array().unwrap().len(), 1);
    assert_eq!(original["pending"][0]["run"], saved["instance"]);
    let fields = &original["pending"][0]["values"];
    assert_eq!(fields.as_object().unwrap().len(), 1);
    let packet: Value = serde_json::from_str(fields["_work"].as_str().unwrap()).unwrap();
    assert_eq!(
        packet["source"]["values"],
        json!({"title":"Suggest tools, grant nothing"})
    );
    assert_eq!(packet["tools"], json!([]));
    assert!(!original.to_string().contains("unselected-131"));
    drop(first);

    let (peer, _, _) = channel_app(
        uri,
        app.store.db.name().into(),
        Default::default(),
        None,
        &provider,
    )
    .await;
    let rebuilt = MockServer::start(router(peer).await.unwrap()).await;
    for (permission, status) in [("member", 403), ("removed", 404), ("outage", 503)] {
        *role.lock().unwrap() = permission;
        for h in [web(), proxy()] {
            http(&rebuilt, &root, keyed(h, "project"), &cmd, status).await;
        }
        for h in [web(), proxy()] {
            http(&rebuilt, &list, h, &Value::Null, status).await;
        }
    }
    *role.lock().unwrap() = "editorial-team";
    for h in [
        browser(&app, REVIEWER, Some("review".into())),
        proxy_as(REVIEWER, now() + 60),
    ] {
        let other = http(&rebuilt, &list, h, &Value::Null, 200).await;
        assert_eq!(other["subject"], REVIEWER);
        assert_eq!(other["pending"], json!([]));
    }
    let mut changed = cmd.clone();
    changed["change"]["request"]["skillVersion"] = json!("v3");
    for h in [web(), proxy()] {
        let problem = http(&rebuilt, &root, keyed(h, "project"), &changed, 409).await;
        assert_eq!(problem["error"], "idempotency_conflict");
    }
    let assertion = keyed(proxy(), "project");
    assert_eq!(
        http(&rebuilt, &root, assertion.clone(), &cmd, 200).await,
        saved
    );
    http(&rebuilt, &root, assertion, &cmd, 401).await;
    assert_eq!(
        http(&rebuilt, &list, web(), &Value::Null, 200).await,
        original
    );
    let advance =
        json!({"expectedRevision":6,"change":{"kind":"advance","id":source,"transition":"review"}});
    http(&rebuilt, &root, keyed(proxy(), "advance"), &advance, 200).await;
    for h in [web(), proxy()] {
        assert_eq!(
            http(&rebuilt, &list, h, &Value::Null, 200).await["pending"],
            json!([])
        );
    }
    assert_eq!(
        http(&rebuilt, &root, keyed(web(), "project"), &cmd, 200).await,
        saved
    );
    let final_view = http(&rebuilt, &root, proxy(), &Value::Null, 200).await;
    assert_eq!(final_view["revision"], 7);
    let runs = final_view["workflows"]["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["id"], saved["instance"]);
    assert_eq!(runs[0]["work"]["request"], cmd["change"]["request"]);
    assert!(runs[0]["work"].get("artifact").is_none());
    println!("rebuilt same receipt {saved}, pending 1 -> 0 after source changed, revision 7");
    app.store.db.drop().await.unwrap();
}

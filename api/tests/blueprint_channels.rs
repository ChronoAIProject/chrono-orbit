use super::*;
use crate::blueprint::effect_tests::{Cut, Interruption, INTERRUPT};
use crate::blueprint::governance_tests::{document, R as REVIEWER};
use crate::blueprint::lifecycle_tests::{CHECK, TWO};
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
                    if role=="removed" || (org != ORG && org!=TWO) || !matches!(subject.as_str(), ACCOUNT|REVIEWER|CHECK|DESK_VISITOR|THIRD_HOLDER) {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    let revoked = role == "revoked" && subject == ACCOUNT;
                    let role = if revoked { "admin" } else { role };
                    Json(json!({"membership_id":"m","user_id":subject,"role":if subject==DESK_VISITOR {"viewer"}else if role=="editorial-team" || role=="sales-team" && (subject==ACCOUNT || subject==REVIEWER) {"admin"}else if subject!=ACCOUNT {"member"}else{role},"revoked_at":revoked.then_some("2026-01-01T00:00:00Z"),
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
async fn blueprint_replays_migrated_plan_fixtures_through_browser_and_proxy() {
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
        assert_eq!(
            request["input"],
            cases[0]["input"]["job"]["request"]["input"]
        );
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
        let scenario = json!({"definition":version["definition"],"sample":plan["sample"],
            "budgetMinor":5000,"estimatedMinor":3000,"stepLimit":8});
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
            ("reviewer", Value::Null, "invalid_schema"),
            ("qualification", json!(false), "invalid_schema"),
            ("requestedPermissions", json!(["write"]), "invalid_schema"),
            ("estimatedMinor", Value::Null, "cost_unknown"),
            ("stepLimit", json!(1), "timeout"),
            ("stepLimit", json!(8), "completed"),
        ] {
            let mut scenario = scenario.clone();
            scenario[field] = value;
            let preview = format!("{root}/preview");
            if result == "invalid_schema" {
                for headers in [admin.clone(), proxy()] {
                    let error =
                        expect(&app, M::POST, &preview, &headers, scenario.clone(), 422).await;
                    assert_eq!(error["problems"][0]["code"], result);
                }
                continue;
            }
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
    graph["nodes"][0]["action"]["table"]["action"] = json!("dispatch_data");
    graph["nodes"][0]["action"]["table"]["simulation"] = json!("local");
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
            ["prepared", "confirmed", "compensating", "reversed"][i]
        );
        println!("effect channels {i} {value}");
        println!("effect receipt {i} {saved}");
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
        let gov = annual_path(&app, "getOrbitGovernance", "commitOrbitGovernance").await;
        let controls = annual_path(&app, "getOrbitControls", "commitOrbitControls").await;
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
async fn annual_path(app: &App, get_id: &str, post_id: &str) -> String {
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
    path.replace("{organization}", ORG)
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
    graph["nodes"][0]["action"]["table"]["action"] = json!("dispatch_data");
    if !blind {
        graph["nodes"][0]["action"]["table"]["simulation"] = json!("local");
    }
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
    let (prepared, accepted, settle, _) = prepare_funded(&app, scenario == "blind", 0).await;
    if matches!(scenario, "blind" | "settled" | "race") {
        let send = call(&app, M::POST, &root, keyed(proxy(), "submit"), recover(4));
        let release = call(&app, M::POST, &budget, admin(), settle);
        let closed = match scenario {
            "settled" => {
                let closed = release.await;
                assert_eq!(send.await.0, 200);
                closed
            }
            "blind" => {
                assert_eq!(send.await.0, 409);
                release.await
            }
            _ => {
                // Block the caller after the local receipt, before recording its outcome.
                let mark = Arc::new(Interruption {
                    at: Cut::BeforeRecord,
                    reached: Default::default(),
                    resume: Default::default(),
                });
                let stop = INTERRUPT.scope(mark.clone(), send);
                tokio::pin!(stop);
                tokio::select! {
                    _=mark.reached.notified()=>release.await,
                    result=&mut stop=>panic!("effect ended before the receipt check: {:?}",result.0),
                    _=tokio::time::sleep(std::time::Duration::from_secs(15))=>panic!("receipt barrier not reached")
                }
            }
        };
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
        if scenario == "race" {
            assert_eq!(closed.0, 409);
            assert_eq!(sent, 1);
            assert_eq!(intent["phase"], "checking");
            assert_eq!(ledger["protectedEffects"], json!(["matching"]));
            assert_eq!(ledger["revision"], 4);
        } else {
            assert_eq!(closed.0, 200);
            assert_eq!(sent, 0);
            assert_eq!(ledger["receipts"][4]["balance"]["held"], 90);
            if scenario == "blind" {
                assert_eq!(intent["phase"], "frozen");
                assert_eq!(intent["attempts"], json!([]));
            } else {
                assert_eq!(intent["attempts"][0]["armed"], false);
            }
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
        Box::pin(pause_during_effect(Cut::BeforeSend)),
        Box::pin(pause_during_effect(Cut::BeforeCommit)),
        Box::pin(pause_during_effect(Cut::BeforeReply)),
    );
}

async fn pause_during_effect(at: Cut) {
    use tokio::time::{sleep, timeout, Duration};
    let (app, _provider, _, _, writes, _) = bound(funded_uri()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let root = format!("/api/v1/companies/{ORG}/blueprint");
    let budget = format!("/api/v1/companies/{ORG}/budget");
    let month = format!("{budget}?period=202701");
    let path = format!("{root}/lifecycle");
    let scope = "dispatch_data";
    let mut charter = crate::blueprint::lifecycle_tests::mandates();
    let mut rule = charter["controls"]["rules"][0].clone();
    rule["action"] = json!(scope);
    rule["separate"] = json!(false);
    rule["grants"] = json!([{"key":"operator","subject":ACCOUNT,"role":"handle","objects":["order"],"amountMinor":120,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":scope}}]);
    charter["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(rule);
    charter["articles"].as_array_mut().unwrap().push(json!({"key":scope,"action":scope,"level":"charter","text":"Local operation","source":"board","owner":ACCOUNT,"limit":"delegable","assembly":"council"}));
    annual_foundation(&app, charter).await;
    let motion = lifecycle_vote(&app, ORG, "2027 0 Pause".into()).await;
    let (prepared, accepted, settle, mut extra) = prepare_funded(&app, false, 7).await;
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
    assert_eq!(effect["phase"], "checking");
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
    sleep(Duration::from_secs(until.saturating_sub(now()) + 1)).await;
    let retry = recover(snapshot["revision"].as_i64().unwrap());
    for h in [web(), proxy()] {
        expect(&app, M::POST, &root, &keyed(h, "check"), retry.clone(), 200).await;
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
    annual_foundation(&app, crate::blueprint::lifecycle_tests::mandates()).await;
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
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_lifecycle_rejects_pair_actions_and_stops_new_work() {
    use crate::blueprint::lifecycle_tests::*;
    let (app, _p, role, _, _, _) = bound(
        std::env::var("TEST_MONGODB_STREAM_URI")
            .or_else(|_| std::env::var("TEST_MONGODB_URI"))
            .unwrap(),
    )
    .await;
    let path = annual_path(&app, "getOrbitLifecycle", "commitOrbitLifecycle").await;
    let url = format!("{path}?year=2027");
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let audit = || browser(&app, REVIEWER, Some("review".into()));
    let peer = || proxy_as(REVIEWER, now() + 60);
    let cmd = |rev: i64, action: Value| json!({"year":2027,"edition":4,"expectedRevision":rev,"action":action});
    for h in [web(), proxy()] {
        expect(&app, M::GET, &url, &h, Value::Null, 403).await;
    }
    annual_foundation(&app, mandates()).await;

    let executor = || browser(&app, CHECK, Some("check".into()));
    let relationship = format!("{path}/relationship?year=2027&counterparty={TWO}");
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
    foundation_for(&app, TWO, mandates()).await;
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
    let original = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    for directive in ["group", "split", "merge", "withdraw"] {
        let a = json!({"kind":"decide","motion":1,"directive":directive,"terms":{"peer":TWO,"source":"source","destination":"destination","permit":"shared","until":4102444800_u64}});
        save(0, a.clone(), executor(), 422).await;
        save(0, a, proxy(), 422).await;
    }
    assert_eq!(
        original,
        expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await
    );
    *role.lock().unwrap() = "removed";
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
    let pause = pass(ORG, "2027 0 Pause".into()).await;
    let decision = |motion: i64, d: &str| json!({"kind":"decide","motion":motion,"directive":d});
    let month = format!("{b}?period=202701");
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let late = crate::budget::BEFORE_POST.scope(
        race.clone(),
        call(&app, M::POST, &b, proxy(), reserve("late")),
    );
    let stop = async {
        race.0.notified().await;
        let r = save(0, decision(pause, "pause"), executor(), 200).await;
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
    assert_eq!(r, save(0, decision(pause, "pause"), executor(), 200).await);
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
 let e=expect(&app,M::POST,root,&keyed(web(),&format!("stop-{n}")),json!({"expectedRevision":7,"change":change}),409).await;
 assert_eq!(e["error"],"company_paused");
 }
    expect(&app, M::GET, &relationship, &proxy(), Value::Null, 404).await;
    let resume = pass(ORG, "2027 1 Resume".into()).await;
    save(1, decision(resume, "resume"), executor(), 200).await;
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
    let wind = pass(ORG, "2027 2 WindDown".into()).await;
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let inflight = crate::budget::BEFORE_GUARD.scope(
        race.clone(),
        call(&app, M::POST, &b, web(), reserve("late-exit")),
    );
    let stop = async {
        race.0.notified().await;
        save(2, decision(wind, "windDown"), executor(), 200).await;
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
        "wind-down r3, staged reserve HTTP {} {}, month r3 held 20",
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
    let protected = app.store.durable_collection("orbitBlueprints");
    let subject = doc! {"issuer":ISSUER,"organization":ORG};
    let stop = doc! {"id":19_i64,"edition":1_i64,"actor":ACCOUNT,"at":at as i64,
    "target":{"kind":"company"},"reason":"private_test"};
    assert_eq!(
        protected
            .update_one(
                doc! {"_id":&subject},
                doc! {"$push":{"controls.stops":stop}}
            )
            .await
            .unwrap()
            .modified_count,
        1
    );
    // A company stop suspends the officer's mandate too. A narrower stop
    // must block archive without denying access to the annual inventory.
    expect(&app, M::GET, &url, &web(), Value::Null, 403).await;
    assert_eq!(
        protected
            .update_one(
                doc! {"_id":&subject},
                doc! {"$set":{"controls.stops.0.target":{"kind":"flow","flow":"other"}}}
            )
            .await
            .unwrap()
            .modified_count,
        1
    );
    let held = expect(&app, M::GET, &url, &web(), Value::Null, 200).await;
    assert!(held["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["reason"] == "protected"));
    assert!(!held.to_string().contains("private_test"));
    assert_eq!(
        protected
            .update_one(
                doc! {"_id":&subject},
                doc! {"$set":{"controls.stops.0.reason":"redacted"}}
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
    let early = pass(ORG, "2027 3 Archive".into()).await;
    save(3, decision(early, "archive"), executor(), 409).await;
    let mut rev = 3;
    for k in ["drawings", "field_notes", "storage"] {
        let line = json!({"kind":"file","key":k,"category":k,"retain":k=="storage","owner":ACCOUNT,"source":format!("register_{k}"),"since":at-86400,"due":at+86400,"amount":0});
        save(rev, line, web(), 200).await;
        let ok = json!({"kind":"verify","key":k,"evidence":format!("local_{k}"),"retained":k=="storage"});
        let mut altered = ok.clone();
        altered["retained"] = json!(k != "storage");
        save(rev + 1, altered, peer(), 409).await;
        save(rev + 1, ok.clone(), proxy(), 403).await;
        save(rev + 1, ok, if rev == 3 { audit() } else { peer() }, 200).await;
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
    // Changing the reason cannot lift a stop.
    let locked = expect(&app, M::GET, &url, &proxy(), Value::Null, 200).await;
    assert!(locked["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["reason"] == "protected"));
    assert_eq!(
        save(rev, decision(close, "archive"), executor(), 409).await["error"],
        "lifecycle_pending"
    );
    // Remove the synthetic fixture only in this isolated test database, then exercise a clear book.
    assert_eq!(
        protected
            .update_one(
                doc! {"_id":&subject},
                doc! {"$pull":{"controls.stops":{"id":19_i64}}}
            )
            .await
            .unwrap()
            .modified_count,
        1
    );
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
    assert_eq!(view["inventory"].as_array().unwrap().len(), 3);
    assert_eq!(view["blockers"], json!([]));
    assert_eq!(view["inventory"][2]["retained"], true);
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

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI"]
async fn paused_record_creation_and_competing_replays_share_only_the_winning_receipt() {
    let uri = funded_uri();
    let (app, provider, ..) = bound(uri.clone()).await;
    let (replica, ..) = channel_app(
        uri,
        app.store.db.name().to_owned(),
        Default::default(),
        None,
        &provider,
    )
    .await;
    let path = format!("/api/v1/companies/{ORG}/blueprint");
    let admin = || browser(&app, ACCOUNT, Some("g".into()));
    for (index, change) in [
        json!({"kind":"draft","definition":graph()}),
        json!({"kind":"publish","draft":1}),
    ]
    .into_iter()
    .enumerate()
    {
        expect(
            &app,
            M::POST,
            &path,
            &keyed(admin(), &format!("init-{index}")),
            json!({"expectedRevision":index,"change":change}),
            200,
        )
        .await;
    }
    let send = json!({"expectedRevision":2,"change":{"kind":"create","version":2,"record":{"object":"brief","values":{"title":"tenant record"}}}});
    let gates = app.store.durable_collection("orbitLifecycle");
    let id = doc! {"issuer":ISSUER,"organization":ORG,"year":0_i64};
    let stop = doc! {"_id":id.clone(),"revision":1_i64,"records":{"mode":"paused","resumed":0_i64}};
    let transactional = crate::budget::transactional(&app.store.db).await.unwrap();
    assert!(transactional);
    pause_before_journal(&replica, &path, "send", send.clone()).await;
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
    let (first, second) = {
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
            println!("contended create: {code} {body}");
            assert_eq!(code, 200);
            body
        };
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::join!(winner, same)
        })
        .await
        .unwrap()
    };
    assert_eq!(first, second);
    gates.insert_one(stop).await.unwrap();
    assert_eq!(
        first,
        expect(
            &replica,
            M::POST,
            &path,
            &keyed(proxy(), "send"),
            send.clone(),
            200
        )
        .await
    );
    let snapshot = expect(&app, M::GET, &path, &admin(), Value::Null, 200).await;
    assert_eq!(snapshot["revision"], 3);
    assert_eq!(snapshot["views"][0]["rows"].as_array().unwrap().len(), 1);
    let mut changed = send;
    changed["change"]["record"]["values"]["title"] = json!("other");
    assert_eq!(
        expect(&app, M::POST, &path, &keyed(admin(), "send"), changed, 409).await["error"],
        "idempotency_conflict"
    );
    assert_eq!(
        first,
        expect(
            &app,
            M::GET,
            &format!("{path}/operations/send"),
            &proxy(),
            Value::Null,
            200
        )
        .await
    );
    app.store.db.drop().await.unwrap();
}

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

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI replica set"]
async fn controlled_work_is_shared_only_after_same_run_authorization() {
    use crate::blueprint::{
        controls_tests::{matrix, process},
        decision_tests::{row, table_graph},
    };
    let (app, _provider, role, _, _, _) = bound(funded_uri()).await;
    let web = || browser(&app, ACCOUNT, Some("g".into()));
    let review = || browser(&app, REVIEWER, Some("review".into()));
    let root = discovered_path(&app, "post", "commitOrbitBlueprint")
        .await
        .replace("{organization}", ORG);
    let gov = discovered_path(&app, "post", "commitOrbitGovernance")
        .await
        .replace("{organization}", ORG);
    let path = discovered_path(&app, "post", "commitOrbitControls")
        .await
        .replace("{organization}", ORG);
    let list = discovered_path(&app, "get", "getCompanyDispatches")
        .await
        .replace("{organization}", ORG);
    app.store.durable_collection("companyOpenings").insert_one(doc!{"issuer":ISSUER,"subject":ACCOUNT,"organizationId":ORG,"state":"created","requestId":OTHER}).await.unwrap();
    let mut doc = matrix();
    doc["controls"]["officers"] = json!([REVIEWER]);
    doc["controls"]["rules"][0]["grants"][2]["subject"] = json!(REVIEWER);
    for (i,(h,action)) in [
        (web(),json!({"kind":"convene","base":null,"opens":0,"closes":now()+600,"written":true,"proposal":{"kind":"charter","document":doc,"effectiveAt":0}})),
        (proxy(),json!({"kind":"vote","motion":1,"principal":ACCOUNT,"choice":"yes"})),
        (review(),json!({"kind":"review","motion":1,"evidence":"Independent"})),
        (proxy(),json!({"kind":"conclude","motion":1})),
    ].into_iter().enumerate(){
        expect(&app,M::POST,&gov,&keyed(h,&format!("motion-{i}")),json!({"expectedRevision":i,"action":action}),200).await;
    }
    let mut schema = graph();
    schema["objects"][0]["fields"][1] =
        json!({"key":"private","label":"Other","required":false,"fieldType":{"kind":"text"}});
    let mut flow =
        serde_json::from_str::<Value>(include_str!("blueprint_flows.json")).unwrap()[9].clone();
    flow["fields"] = json!([]);
    flow["nodes"][0]["action"]["parent"] = Value::Null;
    flow["nodes"][0]["action"]["blockers"] = json!([]);
    let mut gate = table_graph(json!([row("check", "permit")]))["nodes"][0].clone();
    gate["action"]["allow"] = flow["entry"].clone();
    for edge in ["deny", "evidence", "escalate", "expired", "timeout"] {
        gate["action"][edge] = json!("failure");
    }
    flow["entry"] = gate["key"].clone();
    flow["nodes"].as_array_mut().unwrap().push(gate);
    let mut source = Value::Null;
    for (i,change) in [
        json!({"kind":"draft","definition":schema}),
        json!({"kind":"publish","draft":5}),
        json!({"kind":"create","version":6,"record":{"object":"brief","values":{"title":"Inspect","private":"hidden"}}}),
        json!({"kind":"flow","action":{"kind":"save","graph":flow}}),
        json!({"kind":"flow","action":{"kind":"publish","draft":8}}),
    ].into_iter().enumerate(){
        let saved=expect(&app,M::POST,&root,&keyed(web(),&format!("seed-{i}")),json!({"expectedRevision":4+i,"change":change}),200).await;
        if i==2 {source=saved["instance"].clone();}
    }
    let cmd = json!({"expectedRevision":9,"change":{"kind":"requestWork","request":{"workflow":9,"key":"order-1","version":6,"source":source,"view":"pipeline","fields":["title"],"output":"brief","skill":"read","skillVersion":"v2"}}});
    for h in [web(), proxy()] {
        let mut bad = cmd.clone();
        bad["change"]["request"]["key"] = json!("out-of-scope");
        expect(&app, M::POST, &root, &keyed(h, "invalid"), bad, 422).await;
    }
    let saved = expect(
        &app,
        M::POST,
        &root,
        &keyed(proxy(), "work"),
        cmd.clone(),
        200,
    )
    .await;
    assert_eq!(
        expect(&app, M::POST, &root, &keyed(web(), "work"), cmd, 200).await,
        saved
    );
    let mut linked = process("maker", 1);
    linked["entries"][0]["run"] = saved["instance"].clone();
    let make = |rev: u32, action: &Value| json!({"expectedRevision":rev,"edition":4,"need":{"scope":"orders"},"action":action});
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "short"),
        make(10, &linked),
        409,
    )
    .await;
    linked["entries"][0]["amountMinor"] = json!(100);
    expect(
        &app,
        M::POST,
        &path,
        &keyed(web(), "handle"),
        make(10, &linked),
        200,
    )
    .await;
    for h in [web(), proxy()] {
        assert_eq!(
            expect(&app, M::GET, &list, &h, Value::Null, 200).await["pending"],
            json!([])
        );
    }
    linked["grant"] = json!("boss");
    expect(
        &app,
        M::POST,
        &path,
        &keyed(proxy_as(REVIEWER, now() + 60), "approve"),
        make(11, &linked),
        200,
    )
    .await;
    for h in [web(), proxy()] {
        let view = expect(&app, M::GET, &list, &h, Value::Null, 200).await;
        assert_eq!(view["pending"].as_array().unwrap().len(), 1);
        let job = &view["pending"][0];
        assert_eq!(job["run"], saved["instance"]);
        let packet: Value = serde_json::from_str(job["values"]["_work"].as_str().unwrap()).unwrap();
        assert_eq!(packet["source"]["values"], json!({"title":"Inspect"}));
        assert_eq!(packet["budgetMinor"], 100);
    }
    *role.lock().unwrap() = "editorial-team";
    assert_eq!(
        expect(&app, M::GET, &list, &review(), Value::Null, 200).await["pending"],
        json!([])
    );
    let stop =
        json!({"kind":"stop","target":{"kind":"flow","flow":"article"},"reason":"stop dispatch"});
    expect(
        &app,
        M::POST,
        &path,
        &keyed(review(), "stop"),
        make(12, &stop),
        200,
    )
    .await;
    for h in [web(), proxy()] {
        assert_eq!(
            expect(&app, M::GET, &list, &h, Value::Null, 200).await["pending"],
            json!([])
        );
    }
    app.store.db.drop().await.unwrap()
}

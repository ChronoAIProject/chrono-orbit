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
    use mongodb::{
        event::{command::CommandEvent, EventHandler},
        options::ClientOptions,
        Client,
    };
    let role = Arc::new(Mutex::new("admin"));
    let calls: Calls = Arc::default();
    let observed = calls.clone();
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
                let role = {
                    let mut current=role.lock().unwrap();
                    if *current=="last-admin-request" {
                        *current="member";
                        "admin"
                    } else { *current }
                };
                async move {
                    if org != ORG || subject != ACCOUNT {
                        return StatusCode::NOT_FOUND.into_response();
                    }
                    Json(json!({"membership_id":"m","user_id":ACCOUNT,"role":role,"revoked_at":null,
                        "scope_source":"role","allowed_service_ids":null,"effective_allowed_service_ids":[],
                        "created_at":"then"})).into_response()
                }
            }
        })).layer(axum::middleware::from_fn(move |req:Request<Body>,next:axum::middleware::Next|{
            observed.lock().unwrap().push((req.method().clone(),req.uri().path().to_owned()));
            next.run(req)
        }))).await;

    let mut env = settings();
    env.extend([
        ("NYXID_SERVICE_ID".into(), SERVICE.into()),
        ("NYXID_JWT_ISSUER".into(), ISSUER.into()),
        ("NYXID_JWT_AUDIENCE".into(), ORIGIN.into()),
        ("NYXID_JWKS_URL".into(), format!("{ISSUER}/keys")),
        ("MONGODB_URI".into(), uri),
        (
            "MONGODB_DATABASE".into(),
            format!("blueprint_channels_{}", ObjectId::new()),
        ),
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
    (app, provider, role, calls, writes, subscribed)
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
    let (app, _provider, _, calls, writes, _) =
        bound(std::env::var("TEST_MONGODB_URI").unwrap()).await;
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
        calls.lock().unwrap().clear();
        assert!(std::mem::take(&mut *writes.lock().unwrap())
            .iter()
            .any(|name| name == "orbitBlueprints"));
        for (field, value, result) in [
            ("stepLimit", json!(8), "completed"),
            ("budgetMinor", json!(2999), "over_budget"),
            ("reviewer", Value::Null, "reviewer_missing"),
            ("qualification", json!(false), "qualification_missing"),
            ("requestedPermissions", json!(["write"]), "scope_too_broad"),
            ("estimatedMinor", Value::Null, "cost_unknown"),
            ("stepLimit", json!(1), "timeout"),
        ] {
            let mut scenario = scenario.clone();
            scenario[field] = value;
            let preview = format!("{root}/preview");
            let answer = expect(&app, M::POST, &preview, &admin, scenario.clone(), 200).await;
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
        println!(
            "blueprint counts {}",
            json!({"version":id+2,"providerCalls":observed.len(),
            "unexpectedProviderCalls":unexpected,"businessWrites":business_writes,"replayWrites":writes.len(),"documentChanged":original!=after})
        );
    }
    app.store.db.drop().await.unwrap();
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
    for (id, status) in [(1, 200), (4, 403)] {
        commit(id - 1, proposal("blank", None, None)).await;
        commit(
            id,
            json!({"kind":"claimPlan","id":id,"claim":"0123456789abcdef01234567"}),
        )
        .await;
        let path = format!("{root}/plans/{id}?wait=true");
        assert_eq!(
            expect(&app, M::GET, &path, &proxy(), Value::Null, 400).await["error"],
            "immediate_read_required"
        );
        let receive = expect(&app, M::GET, &path, &admin, Value::Null, status);
        let complete = async {
            subscribed.notified().await;
            // Complete as the administrator, then revoke before the waiting browser reauthorizes.
            if status == 403 {
                *role.lock().unwrap() = "last-admin-request";
            }
            let receipt = commit(id + 1, answer(id as i64)).await;
            assert_eq!(receipt["revision"], id + 2);
        };
        let (work, ()) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::join!(receive, complete)
        })
        .await
        .unwrap();
        if status == 403 {
            println!("blueprint subscription rejected {work}");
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
    app.store.db.drop().await.unwrap();
}

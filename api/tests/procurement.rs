use super::*;
use staffing::uuid;
async fn transaction_replica(server: &MockServer, db: &str) -> App {
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    replica_at(server, db, uri).await
}
fn op(n: i64, who: &str, change: Value) -> Value {
    json!({"organizationId":A,"issuer":ISSUER,"subject":who,"requestId":uuid(300+n),"expectedRevision":n,"change":change})
}
fn vendor(id: &str, expiry: u64) -> Value {
    json!({"kind":"supplier","profile":{"id":id,"qualification":"licence-4","until":expiry,"related":false,"payee":"bank-ref-01"}})
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn procurement_requires_purchase_before_receipt() {
    let server = authority(Default::default()).await;
    let app = replica(&server, &format!("purchase_{}", ObjectId::new())).await;
    let h = login(&app, FOUNDER).await;
    chart::setup(&app, &h, A).await;
    let path = format!("{DIRECTORY}/{A}/procurement");
    let body = op(
        0,
        FOUNDER,
        json!({"kind":"invoice","order":"press","reference":"inv01","quantity":100,"unitMinor":10}),
    );
    let (status, _, v) = call(&app, M::POST, &path, h, body).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn procurement_exception_needs_its_own_decision_and_rolls_back_on_insufficient_budget() {
    let auth = Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    }));
    let server = authority(auth.clone()).await;
    let app = transaction_replica(&server, &format!("exception_{}", ObjectId::new())).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&app, GUEST).await;
    let (path, id) = prepare(&app, &h, &g).await;
    let expiry = now() + 600;
    let mut related = vendor("A", expiry);
    related["profile"]["related"] = json!(true);
    let update = op(3, FOUNDER, related);
    expect(&app, M::POST, &path, &h, update.clone(), 200).await;
    let mut conflict = update;
    conflict["change"]["profile"]["payee"] = json!("other");
    expect(
        &app,
        M::POST,
        &path,
        &proxy(FOUNDER, "account:read"),
        conflict,
        409,
    )
    .await;
    let mut single = quotes(expiry);
    single["need"]["quotes"].as_array_mut().unwrap().pop();
    single["need"]["quotes"][0]["version"] = json!(4);
    single["need"]["id"] = json!("urgent");
    single["need"]["exception"] = json!("disclosure-5");
    expect(&app, M::POST, &path, &h, op(4, FOUNDER, single), 200).await;
    let book = expect(&app, M::GET, &path, &g, Value::Null, 200).await;
    let q = &book["orders"][1]["approval"];
    assert_eq!(q["action"], "related_single_purchase");
    expect(
        &app,
        M::POST,
        &path,
        &g,
        op(
            5,
            GUEST,
            json!({"kind":"approve","order":"urgent","run":id}),
        ),
        403,
    )
    .await;
    expect(
        &app,
        M::POST,
        &path,
        &g,
        op(5, GUEST, json!({"kind":"approve","order":"press","run":id})),
        409,
    )
    .await;
    let id = decision(&app, &h, &g, q, 4).await;
    let e = expect(
        &app,
        M::POST,
        &path,
        &g,
        op(
            5,
            GUEST,
            json!({"kind":"approve","order":"urgent","run":id}),
        ),
        409,
    )
    .await;
    assert_eq!(e["error"], "budget_limit");
    assert_eq!(
        book,
        expect(&app, M::GET, &path, &g, Value::Null, 200).await
    );
    let b = expect(
        &app,
        M::GET,
        &format!("{DIRECTORY}/{A}/budget?period=202701"),
        &h,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(b["revision"], 1);
    let blue = expect(
        &app,
        M::GET,
        &format!("{DIRECTORY}/{A}/blueprint"),
        &h,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(blue["revision"], 8);
    println!("procurement-overlimit {e} {b}");
    app.store.db.drop().await.unwrap();
}

fn quotes(expiry: u64) -> Value {
    json!({"kind":"request","need":{"id":"press","item":"paper","quantity":100,"period":202701,"department":"sales","project":"annual","currency":"USD","quotes":[
 {"supplier":"A","version":1,"unitMinor":8,"freightMinor":5,"reference":"quote-A","until":expiry},
 {"supplier":"B","version":2,"unitMinor":9,"freightMinor":1,"reference":"quote-B","until":expiry}]}})
}
async fn flow(app: &App, h: &HeaderMap, revision: i64, action: Value) -> Value {
    let mut headers = h.clone();
    headers.insert(
        "idempotency-key",
        format!("flow-{revision}").parse().unwrap(),
    );
    expect(
        app,
        M::POST,
        &format!("{DIRECTORY}/{A}/blueprint"),
        &headers,
        json!({"expectedRevision":revision,"change":{"kind":"flow","action":action}}),
        200,
    )
    .await
}
async fn decision(
    app: &App,
    buyer: &HeaderMap,
    reviewer: &HeaderMap,
    q: &Value,
    old: i64,
) -> Value {
    use crate::blueprint::decision_tests::{review, table_graph};
    let mut rule = review(false, true, 1);
    rule["verdict"]["seats"] = json!([{"role":"purchasing","principal":GUEST}]);
    let mut graph = table_graph(json!([rule]));
    graph["key"] = q["action"].clone();
    graph["nodes"][0]["action"]["table"]["action"] = q["action"].clone();
    flow(app, buyer, old, json!({"kind":"save","graph":graph})).await;
    flow(app, buyer, old + 1, json!({"kind":"publish","draft":old+1})).await;
    run_decision(app, buyer, reviewer, q, old + 2, old + 2).await
}
async fn run_decision(
    app: &App,
    buyer: &HeaderMap,
    reviewer: &HeaderMap,
    q: &Value,
    revision: i64,
    version: i64,
) -> Value {
    let receipt=flow(app,buyer,revision,json!({"kind":"start","version":version,"trigger":"manual","key":q["key"],"input":{"amountMinor":q["amountMinor"],"values":{"brief":q["brief"]}}})).await;
    let path = format!("{DIRECTORY}/{A}/blueprint");
    let book = expect(app, M::GET, &path, buyer, Value::Null, 200).await;
    let binding = &book["workflows"]["runs"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["decisions"][0]["binding"];
    let id = &receipt["instance"];
    flow(app,reviewer,revision+1,json!({"kind":"signal","run":id,"activation":1,"key":"approved","signal":{"kind":"decide","reply":{"binding":binding,"seat":0,"approved":true}}})).await;
    id.clone()
}
pub(super) async fn prepare(app: &App, h: &HeaderMap, other: &HeaderMap) -> (String, Value) {
    chart::setup(app, h, A).await;
    let path = format!("{DIRECTORY}/{A}/procurement");
    let budget = format!("{DIRECTORY}/{A}/budget");
    let expiry = now() + 900;
    expect(app,M::POST,&budget,h,json!({"issuer":ISSUER,"subject":FOUNDER,"entry":{"period":202701,"key":"open","command":{"kind":"open","currency":"USD","limits":{"company":1100,"department":1100,"project":1100,"employee":1100,"root":1100}}}}),200).await;
    for (i, id) in ["A", "B"].iter().enumerate() {
        expect(
            app,
            M::POST,
            &path,
            h,
            op(i as i64, FOUNDER, vendor(id, expiry)),
            200,
        )
        .await;
    }
    let mut single = quotes(expiry);
    single["need"]["quotes"].as_array_mut().unwrap().pop();
    expect(app, M::POST, &path, h, op(2, FOUNDER, single), 403).await;
    expect(
        app,
        M::POST,
        &path,
        h,
        op(2, FOUNDER, quotes(now() - 1)),
        409,
    )
    .await;
    expect(app, M::POST, &path, h, op(2, FOUNDER, quotes(expiry)), 200).await;
    let book = expect(app, M::GET, &path, h, Value::Null, 200).await;
    assert_eq!(book["orders"][0]["need"]["quotes"][0]["supplier"], "B");
    let q = &book["orders"][0]["approval"];
    assert_eq!(q["amountMinor"], 1000);
    let id = decision(app, h, other, q, 0).await;
    (path, id)
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn procurement_partial_batches_reconcile_and_changed_payee_invalidates_match() {
    let auth = Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    }));
    let server = authority(auth.clone()).await;
    let db = format!("buy_{}", ObjectId::new());
    let app = transaction_replica(&server, &db).await;
    let other = transaction_replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&other, GUEST).await;
    let (path, id) = prepare(&app, &h, &g).await;
    let command = json!({"kind":"approve","order":"press","run":id});
    expect(
        &app,
        M::POST,
        &path,
        &h,
        op(3, FOUNDER, command.clone()),
        403,
    )
    .await;
    let issue = op(3, GUEST, command);
    let placed = expect(
        &other,
        M::POST,
        &path,
        &proxy(GUEST, "account:read"),
        issue.clone(),
        200,
    )
    .await;
    assert_eq!(placed["heldMinor"], 1000);
    assert_eq!(
        expect(&app, M::POST, &path, &g, issue.clone(), 200).await,
        placed
    );
    let monthly = format!("{DIRECTORY}/{A}/budget");
    expect(&app,M::POST,&monthly,&h,json!({"issuer":ISSUER,"subject":FOUNDER,"entry":{"period":202701,"key":"bypass","command":{"kind":"settle","reservation":placed["budget"][0]["entry"]["key"],"amount":0}}}),409).await;
    let arrival = |n| json!({"kind":"receive","order":"press","reference":format!("shipment-{n}"),"quantity":40,"accepted":40});
    expect(
        &app,
        M::POST,
        &path,
        &proxy(FOUNDER, "account:read"),
        op(4, FOUNDER, arrival(1)),
        403,
    )
    .await;
    for i in 4..=5 {
        expect(&app, M::POST, &path, &g, op(i, GUEST, arrival(i)), 200).await;
    }
    let invoice =
        json!({"kind":"invoice","order":"press","reference":"inv01","quantity":100,"unitMinor":10});
    let first = expect(
        &app,
        M::POST,
        &path,
        &h,
        op(6, FOUNDER, invoice.clone()),
        200,
    )
    .await;
    assert_eq!(first["matched"], 80);
    assert_eq!(first["payableMinor"], 800);
    expect(&other, M::POST, &path, &g, op(7, GUEST, invoice), 409).await;
    expect(
        &app,
        M::POST,
        &path,
        &h,
        op(7, FOUNDER, json!({"kind":"submitMatch","order":"press"})),
        200,
    )
    .await;
    let open = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    let approved = decision(&app, &h, &g, &open["orders"][0]["matchRequest"], 4).await;
    let check = json!({"kind":"approveMatch","order":"press","run":approved});
    expect(&app, M::POST, &path, &g, op(8, GUEST, check.clone()), 200).await;
    let mut v = vendor("B", now() + 600);
    v["profile"]["payee"] = json!("new-payee");
    expect(&app, M::POST, &path, &h, op(9, FOUNDER, v), 200).await;
    expect(&app, M::POST, &path, &g, op(10, GUEST, check), 409).await;
    let returns = op(
        10,
        GUEST,
        json!({"kind":"return","order":"press","quantity":5,"reference":"return01"}),
    );
    let mut rival = returns.clone();
    rival["requestId"] = json!(uuid(900));
    let (x, y) = tokio::join!(
        call(&app, M::POST, &path, g.clone(), returns),
        call(&other, M::POST, &path, proxy(GUEST, "account:read"), rival)
    );
    assert_eq!(u8::from(x.0 == 200) + u8::from(y.0 == 200), 1);
    let after = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    assert!(after["orders"][0]["matchRun"].is_null());
    assert_eq!(after["orders"][0]["heldMinor"], 950);
    let cancel = expect(
        &app,
        M::POST,
        &path,
        &h,
        op(
            11,
            FOUNDER,
            json!({"kind":"cancel","order":"press","reason":"cancel remainder"}),
        ),
        200,
    )
    .await;
    assert_eq!(cancel["heldMinor"], 750);
    assert_eq!(cancel["matched"], 75);
    let book = expect(
        &other,
        M::GET,
        &path,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        200,
    )
    .await;
    assert_eq!(
        book,
        expect(&app, M::GET, &path, &h, Value::Null, 200).await
    );
    let budget = expect(
        &app,
        M::GET,
        &format!("{monthly}?period=202701"),
        &h,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(
        budget["receipts"].as_array().unwrap().last().unwrap()["balance"],
        json!({"held":750,"spent":0,"available":350})
    );
    println!("procurement-journal {book}");
    println!("procurement-budget {budget}");
    expect(&app, M::GET, &path.replace(A, B), &h, Value::Null, 404).await;
    auth.lock().unwrap().revoked = true;
    expect(
        &app,
        M::GET,
        &path,
        &proxy(FOUNDER, "account:read"),
        Value::Null,
        404,
    )
    .await;
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn procurement_stale_transaction_snapshot_cannot_spend_after_revocation() {
    let server = authority(Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    })))
    .await;
    let app = transaction_replica(&server, &format!("guard_{}", ObjectId::new())).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&app, GUEST).await;
    let (path, id) = prepare(&app, &h, &g).await;
    let m = crate::companies::authorize(&app, &g, &M::POST, A, CompanyAction::Manage)
        .await
        .unwrap();
    let db = &app.store.db;
    let mut s = db.client().start_session().await.unwrap();
    s.start_transaction().await.unwrap();
    let d = db
        .collection::<mongodb::bson::Document>("orbitBlueprints")
        .find_one(doc! {"_id":{"issuer":ISSUER,"organization":A}})
        .session(&mut s)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(d.get_i64("revision").unwrap(), 4);
    flow(
        &app,
        &h,
        4,
        json!({"kind":"revoke","run":id,"activation":1}),
    )
    .await;
    let failed = crate::blueprint::guard_revision(&app, &m, &mut s, 4)
        .await
        .unwrap_err();
    println!("procurement-revoked {failed:?}");
    let _ = s.abort_transaction().await;
    expect(
        &app,
        M::POST,
        &path,
        &g,
        op(3, GUEST, json!({"kind":"approve","order":"press","run":id})),
        403,
    )
    .await;
    let b = expect(
        &app,
        M::GET,
        &format!("{DIRECTORY}/{A}/budget?period=202701"),
        &h,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(b["revision"], 1);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn procurement_pause_after_preflight_cannot_increase_reserved_funds() {
    let server = authority(Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    })))
    .await;
    let db = format!("late_buy_{}", ObjectId::new());
    let app = transaction_replica(&server, &db).await;
    let other = transaction_replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&other, GUEST).await;
    let (path, run) = prepare(&app, &h, &g).await;
    let monthly = format!("{DIRECTORY}/{A}/budget?period=202701");
    let before = expect(&app, M::GET, &monthly, &h, Value::Null, 200).await;
    let issue = op(
        3,
        GUEST,
        json!({"kind":"approve","order":"press","run":run}),
    );
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let late = crate::companies::procurement::BEFORE_PURCHASE.scope(
        race.clone(),
        call(&other, M::POST, &path, g.clone(), issue.clone()),
    );
    let gates = app.store.durable_collection("orbitLifecycle");
    let key = doc! {"issuer":ISSUER,"organization":A,"year":0_i64};
    let paused = doc! {"_id":&key,"revision":1_i64,"records":{"mode":"paused","resumed":0_i64}};
    tokio::pin!(late);
    tokio::select! {
        _ = race.0.notified()=>{},
        result = &mut late=>panic!("purchase finished before commit {result:?}"),
    }
    gates.insert_one(paused.clone()).await.unwrap();
    assert_eq!(
        before,
        expect(&app, M::GET, &monthly, &h, Value::Null, 200).await
    );
    race.1.notify_one();
    let (code, _, err) = late.await;
    assert_eq!(code, StatusCode::CONFLICT, "{err}");
    assert_eq!(err["error"], "company_paused");
    assert_eq!(
        expect(&app, M::GET, &path, &h, Value::Null, 200).await["revision"],
        3
    );
    assert_eq!(
        before,
        expect(&app, M::GET, &monthly, &h, Value::Null, 200).await
    );
    assert_eq!(
        gates.find_one(doc! {"_id":&key}).await.unwrap(),
        Some(paused)
    );
    gates
        .update_one(doc! {"_id":&key}, doc! {"$set":{"records.mode":"active"}})
        .await
        .unwrap();
    let original = expect(&other, M::POST, &path, &g, issue.clone(), 200).await;
    assert_eq!(original["heldMinor"], 1000);
    gates
        .update_one(doc! {"_id":&key}, doc! {"$set":{"records.mode":"paused"}})
        .await
        .unwrap();
    assert_eq!(original, expect(&app, M::POST, &path, &g, issue, 200).await);
    let arrive = op(
        4,
        GUEST,
        json!({"kind":"receive","order":"press","reference":"new-load","quantity":80,"accepted":80}),
    );
    let received = expect(&app, M::POST, &path, &g, arrive, 200).await;
    assert_eq!(received["heldMinor"], 1000);
    let cancel = op(
        5,
        FOUNDER,
        json!({"kind":"cancel","order":"press","reason":"cancel remainder"}),
    );
    let reduced = expect(&app, M::POST, &path, &h, cancel, 200).await;
    assert_eq!(reduced["heldMinor"], 800);
    let end = expect(&app, M::GET, &monthly, &h, Value::Null, 200).await;
    assert_eq!(
        end["receipts"].as_array().unwrap().last().unwrap()["balance"]["held"],
        800
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn procurement_late_request_cannot_commit_after_pause() {
    let server = authority(Default::default()).await;
    let db = format!("new_purchase_{}", ObjectId::new());
    let app = transaction_replica(&server, &db).await;
    let other = transaction_replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    chart::setup(&app, &h, A).await;
    let p = format!("{DIRECTORY}/{A}/procurement");
    let expires = now() + 900;
    for (n, name) in [(0, "A"), (1, "B")] {
        expect(
            &app,
            M::POST,
            &p,
            &h,
            op(n, FOUNDER, vendor(name, expires)),
            200,
        )
        .await;
    }
    pause_before_supply_write(
        &app,
        &other,
        &p,
        &h,
        op(2, FOUNDER, quotes(expires)),
        &crate::companies::procurement::BEFORE_PURCHASE,
    )
    .await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn procurement_supplier_expires_between_quotation_and_commit() {
    let server = authority(Default::default()).await;
    let db = format!("purchase_expiry_{}", ObjectId::new());
    let app = transaction_replica(&server, &db).await;
    let other = transaction_replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    chart::setup(&app, &h, A).await;
    let path = format!("{DIRECTORY}/{A}/procurement");
    let valid = now() + 900;
    expect(
        &app,
        M::POST,
        &path,
        &h,
        op(0, FOUNDER, vendor("A", valid)),
        200,
    )
    .await;
    let until = now() + 3;
    expect(
        &app,
        M::POST,
        &path,
        &h,
        op(1, FOUNDER, vendor("B", until)),
        200,
    )
    .await;
    let before = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    let input = op(2, FOUNDER, quotes(valid));
    let race = Arc::new((tokio::sync::Notify::new(), tokio::sync::Notify::new()));
    let late = crate::companies::procurement::BEFORE_PURCHASE.scope(
        race.clone(),
        call(
            &other,
            M::POST,
            &path,
            proxy(FOUNDER, "account:read"),
            input.clone(),
        ),
    );
    tokio::pin!(late);
    tokio::select! {
        _ = race.0.notified()=>{},
        result = &mut late=>panic!("qualification was not accepted before expiry {result:?}"),
    }
    let checked = now();
    assert!(checked < until);
    let deadline = std::time::UNIX_EPOCH + std::time::Duration::from_secs(until);
    tokio::time::sleep(
        deadline
            .duration_since(std::time::SystemTime::now())
            .unwrap_or_default(),
    )
    .await;
    let released = now();
    assert!(released >= until && released < valid);
    race.1.notify_one();
    let (status, _, _) = late.await;
    let after = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    println!("purchase qualification accepted={checked} supplier_until={until} quote_until={valid} released={released} status={status} revision={} -> {}",before["revision"],after["revision"]);
    assert_eq!(status, 409);
    assert_eq!(before, after);
    expect(&app, M::POST, &path, &h, input, 409).await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn procurement_single_source_needs_a_distinct_decision_on_the_identical_brief() {
    let server = authority(Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    })))
    .await;
    let db = format!("single_source_{}", ObjectId::new());
    let app = transaction_replica(&server, &db).await;
    let peer = transaction_replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&peer, GUEST).await;
    let (path, _) = prepare(&app, &h, &g).await;
    let mut single = quotes(now() + 900);
    let need = &mut single["need"];
    need["id"] = json!("sole");
    need["quotes"].as_array_mut().unwrap().remove(0);
    expect(
        &app,
        M::POST,
        &path,
        &h,
        op(3, FOUNDER, single.clone()),
        403,
    )
    .await;
    single["need"]["exception"] = json!("emergency-sale-1");
    expect(&app, M::POST, &path, &h, op(3, FOUNDER, single), 200).await;
    let book = expect(&peer, M::GET, &path, &g, Value::Null, 200).await;
    let bids = &book["orders"][0]["need"]["quotes"];
    assert_eq!(bids[0]["supplier"], "B");
    assert_eq!(
        bids[0]["unitMinor"].as_i64().unwrap() + bids[0]["freightMinor"].as_i64().unwrap(),
        10
    );
    assert_eq!(bids[1]["supplier"], "A");
    assert_eq!(
        bids[1]["unitMinor"].as_i64().unwrap() + bids[1]["freightMinor"].as_i64().unwrap(),
        13
    );
    let mandate = &book["orders"][1]["approval"];
    assert_eq!(mandate["action"], "single_purchase");
    assert_eq!(mandate["amountMinor"], 1000);
    // Same reviewer, key, amount and brief through the ordinary purchase table v2.
    let regular = run_decision(&app, &h, &g, mandate, 4, 2).await;
    let confirmation =
        |run: Value| op(4, GUEST, json!({"kind":"approve","order":"sole","run":run}));
    expect(&peer, M::POST, &path, &g, confirmation(regular), 403).await;
    assert_eq!(
        book,
        expect(&peer, M::GET, &path, &g, Value::Null, 200).await
    );
    let special = decision(&app, &h, &g, mandate, 6).await;
    let command = confirmation(special);
    let receipt = expect(
        &peer,
        M::POST,
        &path,
        &proxy(GUEST, "account:read"),
        command.clone(),
        200,
    )
    .await;
    assert_eq!(receipt["heldMinor"], 1000);
    assert_eq!(
        receipt,
        expect(&app, M::POST, &path, &g, command, 200).await
    );
    let saved = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    assert_eq!(saved["revision"], 5);
    assert_eq!(saved["orders"][1]["need"]["exception"], "emergency-sale-1");
    assert_eq!(saved["orders"][1]["signer"], GUEST);
    assert_eq!(saved["orders"][1]["approval"], *mandate);
    println!("sourcing B=9+1 A=8+5 no-exception=403 same-brief purchase=403 single_purchase={} held={} r{}",receipt["blueprintRevision"], receipt["heldMinor"],saved["revision"]);
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn procurement_replay_while_creating_the_same_request() {
    let server = authority(Default::default()).await;
    let db = format!("duplicate_{}", ObjectId::new());
    let app = transaction_replica(&server, &db).await;
    let other = transaction_replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    chart::setup(&app, &h, A).await;
    let path = format!("{DIRECTORY}/{A}/procurement");
    let valid = now() + 900;
    for (rev, supplier) in [(0, "A"), (1, "B")] {
        expect(
            &app,
            M::POST,
            &path,
            &h,
            op(rev, FOUNDER, vendor(supplier, valid)),
            200,
        )
        .await;
    }
    simultaneous_supply_retry(&app, &other, &path, &h, op(2, FOUNDER, quotes(valid))).await;
    app.store.db.drop().await.unwrap();
}

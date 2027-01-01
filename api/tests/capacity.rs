use super::staffing::uuid;
use super::*;

async fn seed(app: &App, year: i32) {
    let mut d = crate::blueprint::strategy_tests::capacity_seed(FOUNDER, year);
    d.insert("_id", doc! {"issuer":ISSUER,"organization":A});
    app.store
        .durable_collection("orbitBlueprints")
        .insert_one(d)
        .await
        .unwrap();
}
fn demand() -> Value {
    json!({"organizationId":A,"issuer":ISSUER,"subject":FOUNDER,"requestId":uuid(101),"expectedRevision":0,"planVersion":5,"edition":4,"publish":false,
    "schedule":{"resource":"press","unit":"cases","source":"inventory and sales V3","reason":"new forecast","start":"2027-01-01","freezeUntil":"2027-01-01","stock":20,
    "periods":[{"through":"2027-01-07","forecast":120,"wip":0,"material":90,"late":0,"equipment":70,"outage":0}],
    "orders":[{"id":"A1","due":"2027-01-07","quantity":120,"converted":120,"priority":1,"lateMinor":2,"outsideMinor":10}]}})
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn capacity_converted_demand_is_not_promised_twice() {
    let (_n, _g, app, _, h, _, _) = staffing::setup().await;
    seed(&app, 2027).await;
    let path = format!("{DIRECTORY}/{A}/capacity/2027");
    let (status, _, v) = call(&app, M::POST, &path, h, demand()).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(status, StatusCode::OK, "{v}");
    println!("capacity-preview {v}");
    let row = &v["balances"][0];
    assert_eq!(
        (
            row["demand"].as_u64(),
            row["promised"].as_u64(),
            row["gap"].as_u64()
        ),
        (Some(120), Some(90), Some(30))
    );
    assert_eq!(v["commitments"][0]["onTime"], 90);
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn capacity_reschedule_before_freeze_and_recover_the_exact_winner() {
    let auth = Arc::new(Mutex::new(Authority::default()));
    let (_n, _g, app, other, h, _, _) = staffing::setup_with(auth.clone()).await;
    let path = format!("{DIRECTORY}/{A}/capacity/2027");
    let delegated = || proxy(FOUNDER, "account:read");
    expect(&app, M::GET, &path, &HeaderMap::new(), Value::Null, 401).await;
    expect(&app, M::GET, &path, &h, Value::Null, 403).await;
    seed(&app, 2027).await;
    expect(
        &app,
        M::GET,
        &path.replace(A, B),
        &delegated(),
        Value::Null,
        404,
    )
    .await;
    let mut cmd = demand();
    cmd["publish"] = json!(true);
    for (ptr, value, code) in [
        ("/planVersion", json!(4), 409),
        ("/edition", json!(3), 409),
        ("/organizationId", json!(B), 403),
        ("/subject", json!(GUEST), 403),
        ("/schedule/periods/0/forecast", json!(100), 422),
        ("/schedule/orders/0/converted", json!(121), 422),
        ("/schedule/periods/0/outage", json!(71), 422),
    ] {
        let mut bad = cmd.clone();
        *bad.pointer_mut(ptr).unwrap() = value;
        expect(&app, M::POST, &path, &h, bad, code).await;
    }
    let mut alt = cmd.clone();
    alt["requestId"] = json!(uuid(102));
    let (one, two) = futures_util::future::join(
        call(&app, M::POST, &path, h.clone(), cmd.clone()),
        call(&other, M::POST, &path, delegated(), alt.clone()),
    )
    .await;
    let mut status = [one.0.as_u16(), two.0.as_u16()];
    status.sort();
    assert_eq!(status, [200, 409]);
    let (mut winner, receipt) = if one.0 == StatusCode::OK {
        (cmd, one.2)
    } else {
        (alt, two.2)
    };
    let get = expect(&other, M::GET, &path, &delegated(), Value::Null, 200).await;
    assert_eq!(get["history"], json!([receipt]));
    assert_eq!(get, expect(&app, M::GET, &path, &h, Value::Null, 200).await);
    let original = winner.clone();
    winner["schedule"]["reason"] = json!("supplier disruption");
    expect(&app, M::POST, &path, &h, winner.clone(), 409).await;
    winner["requestId"] = json!(uuid(103));
    winner["expectedRevision"] = json!(1);
    winner["schedule"]["periods"][0]["late"] = json!(40);
    winner["schedule"]["periods"].as_array_mut().unwrap().push(json!({"through":"2027-01-10","forecast":0,"wip":10,"material":40,"late":0,"equipment":40,"outage":0}));
    winner["schedule"]["freezeUntil"] = json!("2027-01-07");
    let revised = expect(&other, M::POST, &path, &delegated(), winner.clone(), 200).await;
    println!("capacity-before {receipt}");
    println!("capacity-replan {revised}");
    assert_eq!(revised["affected"], json!(["A1"]));
    let c = &revised["commitments"][0];
    assert_eq!(c["onTime"], 70);
    assert_eq!(c["lateMinor"], 300);
    assert_eq!(c["outsideMinor"], 500);
    assert_eq!(c["completeBy"], "2027-01-10");
    assert_eq!(c["remaining"], 0);
    assert_eq!(revised["balances"][1]["backlog"], 50);
    winner["requestId"] = json!(uuid(104));
    winner["expectedRevision"] = json!(2);
    winner["schedule"]["periods"][0]["outage"] = json!(25);
    expect(&app, M::POST, &path, &h, winner.clone(), 409).await;
    winner["publish"] = json!(false);
    let preview = expect(&app, M::POST, &path, &h, winner, 200).await;
    println!("capacity-frozen {preview}");
    assert_eq!(preview["frozen"], true);
    assert_eq!(preview["commitments"][0]["remaining"], 5);
    assert_eq!(
        expect(&other, M::POST, &path, &delegated(), original.clone(), 200).await,
        receipt
    );
    let token = delegated();
    assert_eq!(
        expect(&app, M::GET, &path, &token, Value::Null, 200).await["revision"],
        2
    );
    expect(&app, M::GET, &path, &token, Value::Null, 401).await;
    auth.lock().unwrap().revoked = true;
    expect(&other, M::POST, &path, &delegated(), original, 404).await;
    expect(&app, M::GET, &path, &h, Value::Null, 404).await;
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn capacity_hours_union_excludes_leave_wrong_skill_and_stale_publication() {
    use chrono::{DateTime, Datelike, Utc};
    use departments::{PEER, WS};
    use staffing::*;
    let (_n, _g, app, _, h, p, _) = setup().await;
    let start = DateTime::<Utc>::from_timestamp(now() as i64 + 3600, 0).unwrap();
    let start = if start.ordinal()
        == start
            .with_month(12)
            .unwrap()
            .with_day(31)
            .unwrap()
            .ordinal()
    {
        start + chrono::Duration::hours(24)
    } else {
        start
    };
    let year = start.year();
    seed(&app, year).await;
    let path = format!("{DIRECTORY}/{A}/capacity/{year}");
    let mut req = demand();
    let s = &mut req["schedule"];
    s["unit"] = json!("min");
    s["stock"] = json!(0);
    s["service"] = json!({"workspaceId":WS,"skill":"review","version":"1"});
    s["start"] = json!(format!("{year}-01-01"));
    s["freezeUntil"] = s["start"].clone();
    s["periods"][0] = json!({"through":format!("{year}-12-31"),"forecast":120,"wip":0,"equipment":0,"material":0,"late":0,"outage":0});
    s["orders"][0]["due"] = s["periods"][0]["through"].clone();
    let time = |m| {
        (start + chrono::Duration::minutes(m))
            .format("%Y-%m-%dT%H:%M")
            .to_string()
    };
    let shift = |a, b| json!({"kind":"duty","order":{"kind":"shift","appointment":uuid(3),"zone":"UTC","start":time(a),"end":time(b)}});
    let mut t = trial("desk", PEER);
    t["validUntil"] = json!(now() + 3 * 86400);
    for (i,change) in [approve("desk",1),t,hire(2,50),onboard(3),shift(0,120),shift(60,180),json!({"kind":"duty","order":{"kind":"leave","appointment":uuid(3),"start":time(60),"end":time(90)}})].into_iter().enumerate(){
 write(&app,&h,&p,i as i64,change,200).await;
 }
    expect(
        &app,
        M::POST,
        &path,
        &proxy(FOUNDER, "account:read"),
        req.clone(),
        403,
    )
    .await;
    let mut missing = req.clone();
    missing["schedule"]["service"]["version"] = json!("2");
    assert_eq!(
        expect(&app, M::POST, &path, &h, missing, 200).await["balances"][0]["capacity"],
        0
    );
    let result = expect(&app, M::POST, &path, &h, req.clone(), 200).await;
    assert_eq!(result["balances"][0]["capacity"], 75);
    req["publish"] = json!(true);
    req["staffingRevision"] = json!(6);
    expect(&app, M::POST, &path, &h, req.clone(), 409).await;
    req["staffingRevision"] = json!(7);
    let r = expect(&app, M::POST, &path, &h, req.clone(), 200).await;
    println!("capacity-service {r}");
    assert_eq!(r["staffingRevision"], 7);
    assert_eq!(
        expect(
            &app,
            M::GET,
            &path,
            &proxy(FOUNDER, "account:read"),
            Value::Null,
            200
        )
        .await["history"][0],
        r
    );
    app.store.db.drop().await.unwrap();
}

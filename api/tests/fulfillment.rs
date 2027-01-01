use super::*;
#[test]
fn operations_issued_cannot_exceed_a_lot_or_a_rolling_promise() {
    use crate::operations_policy::issue;
    assert!(!issue(4, 0, 3, 0, 5, 5));
    assert!(!issue(1, 0, 3, 2, 5, 2));
    assert!(!issue(1, 0, 3, u32::MAX, u32::MAX, u32::MAX));
    assert!(issue(2, 0, 2, 2, 4, 4));
}

async fn purchase_and_plan(app: &App, h: &HeaderMap, g: &HeaderMap) -> String {
    let (po, run) = procurement::prepare(app, h, g).await;
    expect(
        app,
        M::POST,
        &po,
        g,
        action(
            3,
            GUEST,
            json!({"kind":"approve","order":"press","run":run}),
        ),
        200,
    )
    .await;
    for (n, lot) in [(4, "lot-a"), (5, "lot-b")] {
        expect(
            app,
            M::POST,
            &po,
            g,
            action(
                n,
                GUEST,
                json!({"kind":"receive","order":"press","reference":lot,"quantity":2,"accepted":2}),
            ),
            200,
        )
        .await;
    }
    let bill=expect(app,M::POST,&po,h,action(6,FOUNDER,json!({"kind":"invoice","order":"press","reference":"inv-1","quantity":4,"unitMinor":10})),200).await;
    assert_eq!(bill["payableMinor"], 40);
    println!("fulfillment-invoice {bill}");
    use crate::blueprint::{
        controls_tests::OWNER,
        governance_tests::R,
        strategy_tests::{mandate, plan},
    };
    let bind = |v: Value| {
        serde_json::from_str::<Value>(&v.to_string().replace(OWNER, FOUNDER).replace(R, GUEST))
            .unwrap()
    };
    app.store.durable_collection("companyOpenings").insert_one(doc!{"issuer":ISSUER,"subject":FOUNDER,"organizationId":A,"state":"created","requestId":OTHER}).await.unwrap();
    let path = format!("{DIRECTORY}/{A}/blueprint");
    let mut charter = mandate();
    let finance = crate::blueprint::accounting_tests::rules();
    charter["articles"]
        .as_array_mut()
        .unwrap()
        .push(finance["articles"][5].clone());
    charter["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(finance["controls"]["rules"][0].clone());
    for (n, actor, command) in [
        (
            4,
            h,
            json!({"kind":"convene","base":null,"opens":0,"closes":now()+600,"written":true,"proposal":{"kind":"charter","document":bind(charter),"effectiveAt":0}}),
        ),
        (
            5,
            h,
            json!({"kind":"vote","motion":5,"principal":FOUNDER,"choice":"yes"}),
        ),
        (
            6,
            g,
            json!({"kind":"review","motion":5,"evidence":"Synthetic review"}),
        ),
        (7, h, json!({"kind":"conclude","motion":5})),
    ] {
        let mut headers = actor.clone();
        headers.insert("idempotency-key", format!("mandate-{n}").parse().unwrap());
        expect(
            app,
            M::POST,
            &format!("{path}/governance"),
            &headers,
            json!({"expectedRevision":n,"action":command}),
            200,
        )
        .await;
    }
    let mut draft = bind(plan());
    draft["expectedRevision"] = json!(8);
    draft["edition"] = json!(8);
    draft["plan"]["demand"] = json!(4);
    let mut headers = h.clone();
    headers.insert("idempotency-key", "annual".parse().unwrap());
    expect(
        app,
        M::POST,
        &format!("{path}/strategy"),
        &headers,
        draft,
        200,
    )
    .await;
    po
}
async fn order(app: &App, h: &HeaderMap, outside: bool) -> String {
    let mut fields = [
        "order",
        "customer",
        "material",
        "product",
        "line",
        "supplier",
        "year",
        "route",
        "processing_minor",
        "mode",
        "evidence",
    ]
    .map(|k| json!({"key":k,"label":k,"required":true,"fieldType":{"kind":"text"}}))
    .to_vec();
    fields.push(json!({"key":"unit_price","label":"price","required":true,"fieldType":{"kind":"money","currency":"USD"}}));
    fields.push(json!({"key":"order_total","label":"total","required":true,"fieldType":{"kind":"money","currency":"USD"}}));
    let graph = json!({"objects":[{"key":"fulfillment","label":"Order","initial":"pending","fields":fields,
        "states":[{"key":"pending","terminal":false},{"key":"active","terminal":false},{"key":"revoked","terminal":true}],
        "transitions":[{"key":"activate","from":"pending","to":"active","when":{"kind":"always"}},{"key":"cancel","from":"active","to":"revoked","when":{"kind":"always"}}]}],
        "edges":[],"views":[{"key":"orders","object":"fulfillment","columns":["order"],"countByState":true}]});
    design(app, h, 9, json!({"kind":"draft","definition":graph})).await;
    design(app, h, 10, json!({"kind":"publish","draft":10})).await;
    let mode = if outside { "outside" } else { "make" };
    let values = json!({"order":"A1","product":"press","material":"paper","line":"L1","route":"1","unit_price":{"minor":"30","currency":"USD"},"order_total":{"minor":"120","currency":"USD"},"processing_minor":"2","supplier":"B","year":"2027","customer":"X","mode":mode,"evidence":"exercise"});
    let v = design(
        app,
        h,
        11,
        json!({"kind":"create","version":11,"record":{"object":"fulfillment","values":values}}),
    )
    .await;
    let id = v["instance"].as_str().unwrap();
    design(
        app,
        h,
        12,
        json!({"kind":"advance","id":id,"transition":"activate"}),
    )
    .await;
    id.into()
}
async fn schedule(app: &App, h: &HeaderMap, n: i64) {
    let mut cmd = json!({"organizationId":A,"issuer":ISSUER,"subject":FOUNDER,"requestId":uuid(501+n),"expectedRevision":n,"planVersion":9,"edition":8,"publish":true,
    "schedule":{"resource":"press","unit":"cases","source":"inventory and sales","reason":"limited material","start":"2027-01-01","freezeUntil":"2027-01-01","stock":0,
    "periods":[{"through":"2027-01-07","forecast":4,"wip":0,"material":2,"late":0,"equipment":4,"outage":0}],
    "orders":[{"id":"A1","due":"2027-01-07","quantity":4,"converted":4,"priority":1,"lateMinor":2,"outsideMinor":10}]}});
    if n == 2 {
        cmd["schedule"]["stock"] = json!(1);
        cmd["schedule"]["periods"][0]["wip"] = json!(1);
    }
    if n == 1 {
        cmd["schedule"]["reason"] = json!("replenished");
        cmd["schedule"]["periods"].as_array_mut().unwrap().push(json!({"through":"2027-01-10","forecast":0,"wip":0,"material":2,"late":0,"equipment":2,"outage":0}));
    }
    let row = expect(
        app,
        M::POST,
        &format!("{DIRECTORY}/{A}/capacity/2027"),
        h,
        cmd,
        200,
    )
    .await;
    println!("fulfillment-plan {row}");
    assert_eq!(
        row["commitments"][0]["remaining"],
        if n == 0 { 2 } else { 0 }
    );
}
async fn journal(app: &App, h: &HeaderMap, g: &HeaderMap, id: &str, path: &str) {
    use crate::blueprint::accounting_tests::{decide, settings};
    let root = format!("{DIRECTORY}/{A}/blueprint/accounting");
    let send = |n: i64, actor: &HeaderMap, action: Value| {
        let mut headers = actor.clone();
        headers.insert("idempotency-key", format!("journal-{n}").parse().unwrap());
        let url = &root;
        async move {
            expect(
                app,
                M::POST,
                url,
                &headers,
                json!({"year":2027,"expectedRevision":n,"edition":8,"action":action}),
                200,
            )
            .await
        }
    };
    send(13, g, settings(0)).await;
    for (n, event, entry) in [
        (
            14,
            "sale",
            json!({"kind":"sale","field":"order_total","gross":120,"currency":"USD","discount":0,"numerator":1,"denominator":1,"periods":1,"obligation":"distribution","prepaid":false}),
        ),
        (16, "delivery", json!({"kind":"deliver","sale":15})),
        (18, "return", json!({"kind":"return","sale":15,"amount":60})),
        (20, "cash", json!({"kind":"collect","sale":15,"amount":30})),
    ] {
        let v = json!({"kind":"prepare","input":{"event":event,"month":1,"object":"fulfillment","center":"ops","chart":14,"version":11,"instance":id,"evidence":format!("voucher-{event}"),"entry":entry}});
        send(n, h, v).await;
        if n == 14 {
            assert!(expect(app, M::GET, path, h, Value::Null, 200).await["posting"].is_null());
        }
        send(n + 1, g, decide(n + 1)).await;
        if n == 16 {
            let mismatch = expect(app, M::GET, path, h, Value::Null, 200).await;
            assert_eq!(mismatch["recognizedDeltaMinor"], -60);
            println!("fulfillment-mismatch {mismatch}");
        }
    }
}
async fn fulfill(outside: bool) {
    let state = Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    }));
    let server = authority(state.clone()).await;
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let db = format!("fulfill_{}", ObjectId::new());
    let app = replica_at(&server, &db, uri.clone()).await;
    let peer = replica_at(&server, &db, uri).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&app, GUEST).await;
    let po = purchase_and_plan(&app, &h, &g).await;
    let id = order(&app, &h, outside).await;
    schedule(&app, &h, 0).await;
    let mut b = Floor::new(&app, &h, &g);
    b.change(false,json!({"kind":"route","product":"press","material":"paper","steps":["begin"],"critical":[]}),200).await;
    let start = |batch: &str, lot: &str, revision| json!({"kind":"startLot","batch":batch,"instance":id,"schedule":revision,"purchase":"press","lot":lot,"quantity":2,"record":format!("issued-{batch}")});
    b.change(false, start("A", "fake", 1), 409).await;
    let p = format!("{DIRECTORY}/{A}/operations");
    let original = action(b.rev, FOUNDER, start("A", "lot-a", 1));
    let mut second = original.clone();
    second["requestId"] = json!(uuid(998));
    let (one, two) = tokio::join!(
        call(&app, M::POST, &p, h.clone(), original),
        call(&peer, M::POST, &p, proxy(FOUNDER, "account:read"), second)
    );
    let (first, loser) = if one.0 == 200 { (one, two) } else { (two, one) };
    println!("fulfillment-race {} {}", first.0, loser.0);
    assert_eq!(first.0, 200);
    assert!(matches!(loser.0.as_u16(), 409 | 503));
    b.rev += 1;
    let first = first.2;
    let mut reuse = first["input"].clone();
    reuse["change"]["batch"] = json!("new-key-content");
    expect(&peer, M::POST, &p, &h, reuse, 409).await;
    let check = expect(&peer, M::GET, &p, &h, Value::Null, 200).await;
    assert_eq!(check["revision"], 2);
    let mut lost = first["input"].clone();
    lost["requestId"] = if first["input"]["requestId"] == uuid(998) {
        json!(uuid(701))
    } else {
        json!(uuid(998))
    };
    expect(&peer, M::POST, &p, &h, lost, 409).await;
    assert_eq!(check["production"]["batches"].as_array().unwrap().len(), 1);
    b.change(false, start("B", "lot-b", 1), 409).await;
    schedule(&app, &h, 1).await;
    b.change(false, start("B", "lot-b", 1), 409).await;
    b.change(false, start("B", "lot-a", 2), 409).await;
    b.change(false, start("B", "lot-b", 2), 200).await;
    expect(
        &app,
        M::POST,
        &po,
        &g,
        action(
            7,
            GUEST,
            json!({"kind":"return","order":"press","quantity":1,"reference":"return01"}),
        ),
        409,
    )
    .await;
    assert_eq!(
        first,
        expect(&app, M::POST, &p, &h, first["input"].clone(), 200).await
    );
    let path = format!("{p}/fulfillment/{id}");
    let order = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    assert_eq!(order["issued"], 4);
    assert_eq!(order["plan"]["delayMinor"], 12);
    assert!(first.get("allocation").is_none());
    expect(&app, M::GET, &path, &g, Value::Null, 403).await;
    expect(&app, M::GET, &path.replace(A, B), &h, Value::Null, 404).await;
    let plant = expect(&app, M::GET, &p, &g, Value::Null, 200).await;
    assert!(plant["history"][1].get("allocation").is_none());
    assert_eq!(order["lots"][0]["awaitingOutsideProof"], outside);
    let mut ordinary = begin("C", 1, "paper", 2);
    ordinary["lot"] = json!("lot-a");
    b.change(false, ordinary, 409).await;
    for (batch, serials) in [("A", ["a1", "a2"]), ("B", ["b1", "b2"])] {
        let step = json!({"kind":"perform","batch":batch,"step":"begin","work":null,"record":format!("print-{batch}")});
        if batch == "B" {
            let stop=b.change(true,json!({"kind":"stop","line":"L1","reason":"heat","owner":FOUNDER,"record":"heat-alert"}),200).await;
            let case = &stop["input"]["requestId"];
            b.change(false, step.clone(), 409).await;
            b.change(
                false,
                json!({"kind":"repair","case":case,"record":"repair"}),
                200,
            )
            .await;
            b.change(
                true,
                json!({"kind":"retest","case":case,"record":"test","passed":true}),
                200,
            )
            .await;
            b.change(
                true,
                json!({"kind":"resume","case":case,"record":"piece"}),
                200,
            )
            .await;
        }
        b.change(false, step, 200).await;
        let proof = json!({"kind":"outsideProof","batch":batch,"supplier":"B","record":format!("arrival-{batch}")});
        if outside {
            b.change(true, inspection(batch, 2, 0, 0), 409).await;
            b.change(false, proof.clone(), 409).await;
            expect(
                &app,
                M::POST,
                &p,
                &proxy(GUEST, "account:read"),
                action(b.rev, GUEST, proof.clone()),
                403,
            )
            .await;
            b.change(true, proof, 200).await;
        } else {
            b.change(true, proof, 409).await;
        }
        b.change(true, inspection(batch, 2, 0, 0), 200).await;
        b.change(false, intake(batch, &serials), 200).await;
    }
    b.change(false, reserve("a1", "A1", "Y"), 409).await;
    b.change(false, reserve("a1", "other", "X"), 409).await;
    b.change(
        false,
        json!({"kind":"transfer","serial":"b2","destination":"west","record":"truck"}),
        200,
    )
    .await;
    b.change(
        true,
        json!({"kind":"arrive","serial":"b2","destination":"west","record":"west"}),
        200,
    )
    .await;
    for serial in ["a1", "a2", "b1", "b2"] {
        if serial == "b1" {
            b.change(
                true,
                json!({"kind":"return","waybill":"w-a1","warehouse":"east","record":"refund-a1"}),
                200,
            )
            .await;
            b.change(
                true,
                json!({"kind":"recall","batch":"A","reason":"defect","record":"defect-a"}),
                200,
            )
            .await;
            b.change(false, reserve("a1", "A1", "X"), 409).await;
            let recall = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
            assert_eq!(recall["lots"][0]["outstandingRecall"], 1);
            assert_eq!(recall["delivered"], 0);
            println!("fulfillment-recall {recall}");
        }
        if serial == "b1" {
            let replace = json!({"kind":"exchange","waybill":"w-a1","serial":"b1","replacement":"w-b1","record":"exchange-b1"});
            b.change(false, replace, 200).await;
            b.change(false,json!({"kind":"exchange","waybill":"w-a1","serial":"b2","replacement":"w-b2","record":"exchange-b2"}),409).await;
        } else {
            b.change(false, reserve(serial, "A1", "X"), 200).await;
        }
        let w = format!("w-{serial}");
        if serial != "b1" {
            b.change(
                false,
                json!({"kind":"ship","serial":serial,"order":"A1","waybill":w}),
                200,
            )
            .await;
        }
        b.change(true,json!({"kind":"trace","waybill":w,"serial":serial,"order":"A1","record":format!("carrier-{serial}")}),200).await;
        b.change(
            true,
            json!({"kind":"sign","waybill":w,"record":format!("pod-{serial}")}),
            200,
        )
        .await;
        if serial == "a1" {
            let partial = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
            assert_eq!(partial["delivered"], 1);
            assert_eq!(partial["open"], 3);
            assert!(partial["posting"].is_null());
        }
    }
    b.change(
        true,
        json!({"kind":"return","waybill":"w-a2","warehouse":"east","record":"recall-a2"}),
        200,
    )
    .await;
    journal(&app, &h, &g, &id, &path).await;
    let view = b.read().await;
    assert_eq!(view["stock"]["recalls"][0]["affectedOrders"], json!(["A1"]));
    let row = expect(&app, M::GET, &path, &h, Value::Null, 200).await;
    assert_eq!(
        row,
        expect(
            &app,
            M::GET,
            &path,
            &proxy(FOUNDER, "account:read"),
            Value::Null,
            200
        )
        .await
    );
    assert_eq!(row["revision"], b.rev);
    for (key, value) in [
        ("issued", 4),
        ("rawRemaining", 0),
        ("delivered", 2),
        ("open", 2),
        ("costMinor", 48),
        ("deliveryValueMinor", 60),
        ("marginMinor", 12),
        ("matched", 4),
        ("payableMinor", 40),
        ("recognizedDeltaMinor", 0),
    ] {
        assert_eq!(row[key], value, "{key}");
    }
    assert_eq!(
        row["rawLots"],
        json!([{"lot":"lot-a","accepted":2,"issued":2,"remaining":0},{"lot":"lot-b","accepted":2,"issued":2,"remaining":0}])
    );
    assert_eq!(row["posting"]["receivable"], 30);
    assert_eq!(row["posting"]["cash"], 30);
    assert_eq!(row["posting"]["returned"], 60);
    assert_eq!(row["lots"][0]["returned"], 2);
    assert_eq!(row["lots"][0]["outstandingRecall"], 0);
    assert_eq!(row["lots"][1]["delivered"], 2);
    assert_eq!(row["lots"][1]["replacements"], json!({"b1":"w-a1"}));
    assert_eq!(row["exercise"], true);
    assert_eq!(row["externalConfirmed"], false);
    if outside {
        println!("fulfillment-plant {view}");
        println!("fulfillment-order {row}");
    } else {
        println!("fulfillment-made {row}");
    }
    for (revoked, unavailable, status) in [(false, true, 503), (true, false, 404)] {
        {
            let mut source = state.lock().unwrap();
            source.revoked = revoked;
            source.unavailable = unavailable;
        }
        let mut observed = vec![];
        for delegated in [false, true] {
            let auth = || {
                if delegated {
                    proxy(FOUNDER, "account:read")
                } else {
                    h.clone()
                }
            };
            observed.push(expect(&peer, M::GET, &path, &auth(), Value::Null, status).await);
            expect(&peer, M::POST, &p, &auth(), first["input"].clone(), status).await;
        }
        assert_eq!(observed[0], observed[1]);
    }
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or TEST_MONGODB_URI replica set"]
async fn operations_fulfillment_make() {
    fulfill(false).await;
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or TEST_MONGODB_URI replica set"]
async fn operations_fulfillment_outside() {
    fulfill(true).await;
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or TEST_MONGODB_URI replica set"]
async fn operations_fulfillment_stock_and_wip_are_not_fresh_capacity() {
    let server = authority(Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    })))
    .await;
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let app = replica_at(&server, &format!("supply_{}", ObjectId::new()), uri).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&app, GUEST).await;
    let po = purchase_and_plan(&app, &h, &g).await;
    let id = order(&app, &h, false).await;
    for n in 0..3 {
        schedule(&app, &h, n).await;
    }
    let mut b = Floor::new(&app, &h, &g);
    b.change(false,json!({"kind":"route","product":"press","material":"paper","steps":["begin"],"critical":[]}),200).await;
    let start = |lot: &str| json!({"kind":"startLot","batch":lot,"instance":id,"schedule":3,"purchase":"press","lot":lot,"quantity":2,"record":format!("issued-{lot}")});
    b.change(false, start("lot-a"), 200).await;
    b.change(false, start("lot-b"), 409).await;
    expect(
        &app,
        M::POST,
        &po,
        &g,
        action(
            7,
            GUEST,
            json!({"kind":"return","order":"press","quantity":1,"reference":"ambiguous-return"}),
        ),
        200,
    )
    .await;
    let row = expect(
        &app,
        M::GET,
        &format!("{DIRECTORY}/{A}/operations/fulfillment/{id}"),
        &h,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(row["rawRemaining"], 1);
    assert_eq!(row["supplierReturned"], 1);
    assert!(row["rawLots"][1]["remaining"].is_null());
    assert_eq!(row["plan"]["productionLimit"], 2);
    app.store.db.drop().await.unwrap();
}

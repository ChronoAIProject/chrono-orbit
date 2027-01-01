#[path = "fulfillment.rs"]
mod fulfillment;
use super::*;
use staffing::uuid;

fn intake(batch: &str, serials: &[&str]) -> Value {
    json!({"kind":"intake","batch":batch,"warehouse":"east","serials":serials,"until":now()+3600,"record":format!("in-{batch}")})
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_no_stock_without_certified_output() {
    let (_n, app, _, h, _, path) = setup().await;
    let (status, _, v) = call(
        &app,
        M::POST,
        &path,
        h,
        action(0, FOUNDER, intake("X", &["01"])),
    )
    .await;
    app.store.db.drop().await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
}
fn route(critical: bool) -> Value {
    let steps = if critical { vec!["begin"] } else { vec![] };
    json!({"kind":"route","product":"paper","material":"pulp","steps":["begin"],"critical":steps})
}
fn begin(batch: &str, route: i64, material: &str, quantity: u32) -> Value {
    json!({"kind":"begin","batch":batch,"route":route,"material":material,"lot":"M-2","line":"L1","quantity":quantity,"record":format!("issue-{batch}")})
}
fn inspection(batch: &str, accepted: u32, rework: u32, scrap: u32) -> Value {
    json!({"kind":"inspect","batch":batch,"accepted":accepted,"rework":rework,"scrap":scrap,"record":format!("qa-{batch}")})
}
struct Floor<'a> {
    app: &'a App,
    h: &'a HeaderMap,
    g: &'a HeaderMap,
    rev: i64,
}
impl<'a> Floor<'a> {
    fn new(app: &'a App, h: &'a HeaderMap, g: &'a HeaderMap) -> Self {
        Self { app, h, g, rev: 0 }
    }
    async fn change(&mut self, peer: bool, change: Value, status: u16) -> Value {
        let (subject, h) = if peer {
            (GUEST, self.g)
        } else {
            (FOUNDER, self.h)
        };
        let cmd = action(self.rev, subject, change);
        println!("operations-input {}", cmd["change"]);
        let v = expect(
            self.app,
            M::POST,
            &format!("{DIRECTORY}/{A}/operations"),
            h,
            cmd.clone(),
            status,
        )
        .await;
        if status == 200 {
            self.rev += 1;
            assert_eq!(v["revision"], self.rev);
            assert_eq!(v["input"], cmd);
        }
        v
    }
    async fn read(&self) -> Value {
        let p = format!("{DIRECTORY}/{A}/operations");
        let v = expect(self.app, M::GET, &p, self.h, Value::Null, 200).await;
        assert_eq!(v["revision"], self.rev);
        assert_eq!(
            v,
            expect(
                self.app,
                M::GET,
                &p,
                &proxy(FOUNDER, "account:read"),
                Value::Null,
                200
            )
            .await
        );
        v
    }
}
pub(super) async fn reviewed_batch(app: &App, h: &HeaderMap, done: &Value) {
    let g = login(app, GUEST).await;
    let mut book = Floor::new(app, h, &g);
    book.change(false, route(true), 200).await;
    book.change(false, begin("other", 1, "pulp", 1), 200).await;
    book.change(false, begin("synthetic", 1, "pulp", 100), 200)
        .await;
    book.change(false, route(false), 200).await;
    let mut report = json!({"kind":"perform","batch":"other","step":"begin","record":"press","work":done["key"]});
    book.change(false, report.clone(), 409).await;
    report["batch"] = json!("synthetic");
    let mut missing = report.clone();
    missing["work"] = Value::Null;
    book.change(false, missing, 409).await;
    book.change(false, report, 200).await;
    let qa = inspection("synthetic", 92, 5, 3);
    book.change(true, qa.clone(), 409).await;
    let witness =
        json!({"kind":"witness","step":"begin","batch":"synthetic","record":"instrument"});
    book.change(false, witness.clone(), 409).await;
    book.change(true, witness, 200).await;
    book.change(false, qa.clone(), 409).await;
    book.change(true, inspection("synthetic", 93, 5, 3), 409)
        .await;
    book.change(true, qa, 200).await;
    let view = book.read().await;
    let b = &view["production"]["batches"][1];
    assert_eq!(b["route"], 1);
    assert_eq!(b["steps"][0]["work"]["ticket"], done["ticket"]);
    assert_eq!(b["steps"][0]["work"]["resultDigest"], done["resultDigest"]);
    assert_eq!(b["inspection"]["accepted"], 92);
    println!("operations-journal {view}");
}
#[test]
fn operations_never_count_an_overflow_or_stale_material() {
    use crate::operations_policy::*;
    assert!(!balance(1, u32::MAX, 1, 1, true, true, false));
    assert!(!material(false, true, true, true, 100, 100));
    for i in 0..64 {
        let b = |j| i & (1 << j) != 0;
        assert_eq!(resume(b(0), b(1), b(2), b(3), b(4), b(5)), i == 63);
    }
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_substitution_and_incident_require_distinct_personal_evidence() {
    let (_n, app, other, h, g, p) = setup().await;
    let mut b = Floor::new(&app, &h, &g);
    expect(&app, M::GET, &p, &HeaderMap::new(), Value::Null, 401).await;
    expect(&app, M::GET, &p.replace(A, B), &h, Value::Null, 404).await;
    expect(&app, M::POST, &p, &g, action(0, FOUNDER, route(false)), 403).await;
    let first = b.change(false, route(false), 200).await;
    b.change(false, begin("roll", 1, "recycled", 100), 409)
        .await;
    let sub = json!({"kind":"substitute","route":1,"material":"recycled","until":now()+600,"record":"ticket"});
    b.change(true, sub, 200).await;
    b.change(true, begin("roll", 1, "recycled", 100), 409).await;
    b.change(false, begin("roll", 1, "recycled", 100), 200)
        .await;
    let stop = b
        .change(
            true,
            json!({"kind":"stop","line":"L1","reason":"heat","owner":FOUNDER,"record":"sensor-1"}),
            200,
        )
        .await;
    let case = &stop["input"]["requestId"];
    let report =
        json!({"kind":"perform","batch":"roll","step":"begin","work":null,"record":"print"});
    b.change(false, report.clone(), 409).await;
    let repair = json!({"kind":"repair","case":case,"record":"fix"});
    b.change(true, repair.clone(), 409).await;
    b.change(false, repair, 200).await;
    let start = json!({"kind":"resume","case":case,"record":"piece"});
    b.change(true, start.clone(), 409).await;
    let test = json!({"kind":"retest","case":case,"record":"read-2","passed":true});
    b.change(false, test.clone(), 409).await;
    b.change(
        true,
        json!({"kind":"retest","case":case,"record":"fail","passed":false}),
        200,
    )
    .await;
    b.change(true, test.clone(), 409).await;
    b.change(
        false,
        json!({"kind":"repair","case":case,"record":"fix-again"}),
        200,
    )
    .await;
    b.change(true, test, 200).await;
    expect(
        &app,
        M::POST,
        &p,
        &proxy(GUEST, "account:read"),
        action(b.rev, GUEST, start.clone()),
        403,
    )
    .await;
    b.change(true, start, 200).await;
    b.change(false, report, 200).await;
    b.change(true, inspection("roll", 92, 5, 3), 200).await;
    assert_eq!(
        first,
        expect(&other, M::POST, &p, &h, first["input"].clone(), 200).await
    );
    expect(
        &other,
        M::POST,
        &p,
        &h,
        action(0, FOUNDER, route(true)),
        409,
    )
    .await;
    let view = b.read().await;
    assert_eq!(view["production"]["stops"][0]["first"], "piece");
    assert_eq!(view["production"]["batches"][0]["substitute"], "ticket");
    println!("operations-stops {view}");
    app.store.db.drop().await.unwrap();
}
fn action(version: i64, subject: &str, change: Value) -> Value {
    json!({"issuer":ISSUER,"organizationId":A,"subject":subject,"requestId":uuid(700+version),"expectedRevision":version,"change":change})
}
async fn setup() -> (MockServer, App, App, HeaderMap, HeaderMap, String) {
    let server = authority(Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    })))
    .await;
    let db = format!("operations_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let other = replica(&server, &db).await;
    let first = login(&app, FOUNDER).await;
    let second = login(&other, GUEST).await;
    chart::setup(&app, &first, A).await;
    (
        server,
        app,
        other,
        first,
        second,
        format!("{DIRECTORY}/{A}/operations"),
    )
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_reject_release_before_inspection() {
    let (_n, app, _, h, _, path) = setup().await;
    let (status,_,v)=call(&app,M::POST,&path,h,action(0,FOUNDER,json!({"kind":"inspect","batch":"lot","accepted":92,"rework":5,"scrap":3,"record":"qa-1"}))).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
}

fn reserve(serial: &str, order: &str, customer: &str) -> Value {
    json!({"kind":"reserve","serial":serial,"order":order,"customer":customer})
}
impl Floor<'_> {
    async fn release(&mut self, ids: &[&str]) {
        self.change(false, route(false), 200).await;
        let good = ids.len() as u32;
        self.change(false, begin("P", 1, "pulp", good + 2), 200)
            .await;
        self.change(
            false,
            json!({"kind":"perform","batch":"P","step":"begin","record":"step","work":null}),
            200,
        )
        .await;
        self.change(true, inspection("P", good, 1, 1), 200).await;
        let mut rejected = ids.to_vec();
        rejected.push("overflow");
        self.change(false, intake("P", &rejected), 409).await;
        self.change(false, intake("P", ids), 200).await;
    }
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_one_last_unit_two_clients_and_one_transfer() {
    let (_n, app, peer, h, g, p) = setup().await;
    let mut b = Floor::new(&app, &h, &g);
    b.release(&["only"]).await;
    b.change(
        false,
        json!({"kind":"transfer","serial":"only","destination":"west","record":"truck"}),
        200,
    )
    .await;
    let v = b.read().await;
    assert_eq!(v["balances"][0]["inTransit"], 1);
    assert_eq!(v["balances"][0]["available"], 0);
    b.change(false, reserve("only", "order-a", "X"), 409).await;
    b.change(
        false,
        json!({"kind":"arrive","serial":"only","destination":"east","record":"received"}),
        409,
    )
    .await;
    b.change(
        false,
        json!({"kind":"arrive","serial":"only","destination":"west","record":"received"}),
        200,
    )
    .await;
    let one = action(b.rev, FOUNDER, reserve("only", "order-a", "X"));
    let mut two = action(b.rev, GUEST, reserve("only", "order-b", "Y"));
    two["requestId"] = json!(uuid(900));
    let (x, y) = tokio::join!(
        call(&app, M::POST, &p, h.clone(), one),
        call(&peer, M::POST, &p, g.clone(), two)
    );
    assert!(matches!(
        (x.0.as_u16(), y.0.as_u16()),
        (200, 409) | (409, 200)
    ));
    b.rev += 1;
    let v = b.read().await;
    assert_eq!(v["balances"][0]["warehouse"], "west");
    assert_eq!(v["balances"][0]["reserved"], 1);
    assert_eq!(v["balances"][0]["available"], 0);
    println!("operations-race {} {} {}", x.0, y.0, v["balances"]);
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_undelivered_waybill_retries_partial_returns_and_recall() {
    let (_n, app, other, h, g, p) = setup().await;
    let mut b = Floor::new(&app, &h, &g);
    b.release(&["s1", "s2", "s3", "s4", "s5", "s6"]).await;
    for (serial, order, customer, accepted) in [
        ("s1", "one", "A", true),
        ("s2", "one", "A", false),
        ("s3", "one", "A", true),
        ("s4", "two", "B", true),
        ("s5", "three", "C", true),
    ] {
        b.change(false, reserve(serial, order, customer), 200).await;
        let w = format!("way-{serial}");
        let sent = b
            .change(
                false,
                json!({"kind":"ship","serial":serial,"order":order,"waybill":w}),
                200,
            )
            .await;
        let check = json!({"kind":"trace","waybill":w,"serial":serial,"order":order,"record":format!("carrier-{serial}")});
        if serial == "s1" {
            assert_eq!(
                sent,
                expect(&other, M::POST, &p, &h, sent["input"].clone(), 200).await
            );
            b.change(
                false,
                json!({"kind":"ship","serial":serial,"order":order,"waybill":"second"}),
                409,
            )
            .await;
            b.change(false, check.clone(), 409).await;
            let mut wrong = check.clone();
            wrong["order"] = json!("forged");
            b.change(true, wrong, 409).await;
            b.change(
                true,
                json!({"kind":"sign","waybill":w,"record":"premature"}),
                409,
            )
            .await;
            let open = b.read().await;
            assert_eq!(open["stock"]["waybills"].as_array().unwrap().len(), 1);
            assert!(open["stock"]["waybills"][0]["carrier"].is_null());
            println!("operations-pending {}", open["stock"]["waybills"]);
        }
        b.change(true, check, 200).await;
        let kind = if accepted { "sign" } else { "refuse" };
        let received = b
            .change(
                true,
                json!({"kind":kind,"waybill":w,"record":format!("pod-{serial}")}),
                200,
            )
            .await;
        assert_eq!(
            received,
            expect(&other, M::POST, &p, &g, received["input"].clone(), 200).await
        );
        b.change(
            true,
            json!({"kind":"sign","waybill":w,"record":"duplicate"}),
            409,
        )
        .await;
        if !accepted || serial == "s1" {
            b.change(true,json!({"kind":"return","waybill":w,"warehouse":"west","record":format!("return-{serial}")}),200).await;
            b.change(false, reserve(serial, "new", "D"), 409).await;
        }
    }
    b.change(
        false,
        json!({"kind":"dispose","serial":"s2","record":"destroyed"}),
        200,
    )
    .await;
    b.change(
        false,
        json!({"kind":"count","warehouse":"east","observed":0,"record":"count-east"}),
        200,
    )
    .await;
    b.change(
        false,
        json!({"kind":"recall","batch":"P","reason":"risk","record":"notice"}),
        200,
    )
    .await;
    b.change(false, reserve("s6", "new", "D"), 409).await;
    let v = b.read().await;
    assert_eq!(
        v["stock"]["recalls"][0]["customers"],
        json!(["A", "B", "C"])
    );
    for bill in v["stock"]["waybills"].as_array().unwrap() {
        assert_eq!(bill["batch"], "P");
        assert_eq!(bill["signed"].is_null(), bill["serial"] == "s2");
    }
    let rows = &v["balances"];
    assert_eq!(rows[0]["delivered"], 3);
    assert_eq!(rows[0]["quarantined"], 1);
    assert_eq!(rows[0]["inTransit"], 0);
    assert_eq!(rows[1]["quarantined"], 1);
    assert_eq!(rows[1]["scrapped"], 1);
    assert_eq!(
        v["stock"]["recalls"][0]["affectedOrders"],
        json!(["one", "three", "two"])
    );
    assert_eq!(v["stock"]["counts"][0]["book"], 1);
    println!("operations-stock {v}");
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_unregistered_facility_cannot_be_booked() {
    let (_n, app, _, h, _, path) = setup().await;
    let mut raw = json!({"kind":"book","asset":"press","batch":"future","start":now(),"end":now()+600,"record":"shift"});
    expect(
        &app,
        M::POST,
        &path,
        &h,
        action(0, FOUNDER, raw.clone()),
        422,
    )
    .await;
    raw["credential"] = json!("registration");
    let (status, _, v) = call(&app, M::POST, &path, h, action(0, FOUNDER, raw)).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
}

fn facility_graph() -> Value {
    let model = |object: &str, names: &[&str]| {
        let mut fields = names
            .iter()
            .map(|k| json!({"key":k,"label":k,"required":true,"fieldType":{"kind":"text"}}))
            .collect::<Vec<_>>();
        fields.push(json!({"key":"expires","label":"expiry","required":true,"fieldType":{"kind":"dateTime"}}));
        if object == "facility" {
            fields.push(json!({"key":"cost","label":"initial","required":true,"fieldType":{"kind":"money","currency":"USD"}}));
        }
        json!({"key":object,"label":object,"initial":"pending","fields":fields,
 "states":[{"key":"pending","terminal":false},{"key":"active","terminal":false},{"key":"revoked","terminal":true}],
 "transitions":[{"key":"activate","from":"pending","to":"active","when":{"kind":"always"}},{"key":"cancel","from":"active","to":"revoked","when":{"kind":"always"}}]})
    };
    json!({"objects":[model("facility",&["line","product","region","response","report","licence","qualification","interval_days"]),
 model("certificate",&["operator","region","qualification"]),model("trainee",&["operator","region","qualification"])],"edges":[{"key":"requires_credential","from":"facility","to":"certificate","maxTargets":4}],"views":[{"key":"equipment","object":"facility","columns":["line"],"countByState":true}]})
}
async fn design(app: &App, h: &HeaderMap, revision: i64, change: Value) -> Value {
    let mut headers = h.clone();
    headers.insert(
        "idempotency-key",
        format!("plant-{revision}").parse().unwrap(),
    );
    expect(
        app,
        M::POST,
        &format!("{DIRECTORY}/{A}/blueprint"),
        &headers,
        json!({"expectedRevision":revision,"change":change}),
        200,
    )
    .await
}
async fn instance(app: &App, h: &HeaderMap, n: i64, object: &str, values: Value) -> Value {
    let v = design(
        app,
        h,
        n,
        json!({"kind":"create","version":2,"record":{"object":object,"values":values}}),
    )
    .await;
    let id = v["instance"].clone();
    design(
        app,
        h,
        n + 1,
        json!({"kind":"advance","id":id,"transition":"activate"}),
    )
    .await;
    id
}
#[test]
fn operations_closed_open_windows_and_expiry_boundaries() {
    use crate::operations_policy::*;
    assert!(overlap(2, 8, 1, 3));
    assert!(!overlap(2, 8, 8, 10));
    assert!(ready(99, 100, 101, false, false, true, true));
    assert!(!ready(100, 100, 101, false, false, true, true));
    assert!(!ready(100, 110, 100, false, false, true, true));
    assert!(!ready(99, 100, 101, false, false, false, true));
    assert_eq!(total_cost(i64::MAX, 1), None);
    assert_eq!(total_cost(60, -1), None);
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or TEST_MONGODB_URI replica set"]
async fn operations_assets_use_activated_template_licence_and_independent_credentials() {
    let server = authority(Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    })))
    .await;
    let db = format!("facility_{}", ObjectId::new());
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let app = replica_at(&server, &db, uri).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&app, GUEST).await;
    chart::setup(&app, &h, A).await;
    let p = format!("{DIRECTORY}/{A}/operations");
    let mut b = Floor::new(&app, &h, &g);
    design(
        &app,
        &h,
        0,
        json!({"kind":"draft","definition":facility_graph()}),
    )
    .await;
    design(&app, &h, 1, json!({"kind":"publish","draft":1})).await;
    let expires = "2080-01-01T00:00:00Z";
    let asset=instance(&app,&h,2,"facility",json!({"line":"L1","product":"paper","qualification":"electric","region":"R1","response":"protect","report":"R1 form","licence":"A1","expires":expires,"interval_days":"30","cost":{"minor":"900","currency":"USD"}})).await;
    let cert = |operator: &str| json!({"operator":operator,"qualification":"electric","region":"R1","expires":expires});
    let op = instance(&app, &g, 4, "certificate", cert(FOUNDER)).await;
    let qa = instance(&app, &h, 6, "certificate", cert(GUEST)).await;
    let expired=instance(&app,&h,8,"facility",json!({"line":"L0","product":"wood","qualification":"electric","region":"R1","response":"protect","report":"R1 form","licence":"old","expires":"2020-01-01T00:00:00Z","interval_days":"30","cost":{"minor":"900","currency":"USD"}})).await;
    let accept = |id: &Value| json!({"kind":"acceptAsset","asset":id,"owner":FOUNDER,"location":"east","record":"accept-1"});
    b.change(false, accept(&expired), 409).await;
    b.change(false, accept(&asset), 200).await;
    let t = now();
    let slot = |start, end, record: &str| json!({"kind":"book","asset":asset,"batch":"P","start":start,"end":end,"credential":op,"record":record});
    let trainee = instance(&app, &g, 10, "trainee", cert(FOUNDER)).await;
    let mut fake = slot(t, t + 600, "shift-1");
    fake["credential"] = trainee;
    b.change(false, fake, 409).await;
    b.change(false, slot(t, t + 600, "shift-1"), 200).await;
    b.change(false, slot(t + 300, t + 720, "shift-2"), 409)
        .await;
    b.change(false, slot(t + 600, t + 720, "shift-2"), 200)
        .await;
    b.change(false, route(false), 200).await;
    b.change(false, begin("x", 4, "pulp", 2), 409).await;
    b.change(true, begin("P", 4, "pulp", 2), 409).await;
    let begun = b.change(false, begin("P", 4, "pulp", 2), 200).await;
    b.change(
        true,
        json!({"kind":"hazard","asset":asset,"record":"heat","reason":"smoke"}),
        200,
    )
    .await;
    let status = b.read().await;
    assert_eq!(status["notices"][0]["blocked"], true);
    let report =
        json!({"kind":"perform","batch":"P","step":"begin","record":"press-1","work":null});
    b.change(false, report.clone(), 409).await;
    let restart = json!({"kind":"restart","asset":asset,"record":"first"});
    b.change(true, restart.clone(), 409).await;
    let repair = |id: &str| json!({"kind":"maintain","asset":asset,"costMinor":20,"record":id});
    b.change(false, repair("fix-1"), 200).await;
    let test = |id: &Value, passed, r: &str| json!({"kind":"checkAsset","asset":asset,"credential":id,"passed":passed,"record":r});
    b.change(false, test(&op, true, "self"), 409).await;
    expect(
        &app,
        M::POST,
        &p,
        &proxy(GUEST, "account:read"),
        action(b.rev, GUEST, test(&qa, true, "proxy")),
        403,
    )
    .await;
    b.change(true, test(&qa, false, "failed"), 200).await;
    b.change(true, restart.clone(), 409).await;
    b.change(false, repair("fix-2"), 200).await;
    b.change(true, test(&qa, true, "passed"), 200).await;
    b.change(true, restart, 200).await;
    let status = b.read().await;
    assert_eq!(status["notices"][0]["blocked"], false);
    design(
        &app,
        &g,
        12,
        json!({"kind":"advance","id":op,"transition":"cancel"}),
    )
    .await;
    b.change(false, report, 409).await;
    let stopped = b.read().await;
    assert_eq!(stopped["notices"][0]["blocked"], true);
    println!("operations-revoked {}", stopped["notices"]);
    b.change(
        true,
        json!({"kind":"handover","asset":asset,"owner":GUEST,"location":"west","record":"signed"}),
        409,
    )
    .await;
    b.change(
        false,
        json!({"kind":"offer","asset":asset,"owner":GUEST,"location":"west","record":"offer"}),
        200,
    )
    .await;
    assert_eq!(
        begun,
        expect(&app, M::POST, &p, &h, begun["input"].clone(), 200).await
    );
    b.change(
        true,
        json!({"kind":"handover","asset":asset,"owner":GUEST,"location":"west","record":"signed"}),
        200,
    )
    .await;
    let retire = json!({"kind":"retire","asset":asset,"residualMinor":50,"erasure":"erase","recovery":"deactivate","destination":"recycler","record":"scrap"});
    b.change(false, retire.clone(), 422).await;
    b.change(true, retire, 200).await;
    b.change(false, slot(t + 720, t + 800, "late"), 409).await;
    let v = b.read().await;
    let card = &v["facilities"]["cards"][0];
    assert_eq!(card["costMinor"], 940);
    assert_eq!(card["bookings"][0]["cancelled"], true);
    assert_eq!(card["disposal"]["residualMinor"], 50);
    assert_eq!(card["disposal"]["custodian"], GUEST);
    assert_eq!(v["facilities"]["incidents"][0]["report"], "R1 form");
    assert_eq!(v["facilities"]["incidents"][0]["resolution"], "first");
    assert_eq!(v["notices"][0]["blocked"], true);
    let view = expect(
        &app,
        M::GET,
        &format!("{DIRECTORY}/{A}/blueprint"),
        &h,
        Value::Null,
        200,
    )
    .await;
    assert_eq!(view["revision"], 13);
    println!("operations-asset {v}");
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_fulfillment_needs_a_real_receipt_even_when_the_lot_name_matches() {
    let (_n, app, _, h, _, p) = setup().await;
    let (status,_,v)=call(&app,M::POST,&p,h,action(0,FOUNDER,json!({"kind":"startLot","batch":"order","instance":"same","schedule":1,"purchase":"po","lot":"same","quantity":2,"record":"picked"}))).await;
    app.store.db.drop().await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{v}");
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_recall_covers_reserved_and_in_transit_without_accepting_a_sale() {
    let (_n, app, _, h, g, _) = setup().await;
    let mut b = Floor::new(&app, &h, &g);
    b.release(&["in-flight", "allocated"]).await;
    b.change(false, reserve("in-flight", "order1", "first"), 200)
        .await;
    b.change(false, reserve("allocated", "order2", "second"), 200)
        .await;
    b.change(
        false,
        json!({"kind":"ship","serial":"in-flight","order":"order1","waybill":"way"}),
        200,
    )
    .await;
    b.change(true,json!({"kind":"trace","serial":"in-flight","order":"order1","waybill":"way","record":"carrier"}),200).await;
    b.change(
        true,
        json!({"kind":"recall","batch":"P","reason":"unsafe","record":"stop"}),
        200,
    )
    .await;
    b.change(
        true,
        json!({"kind":"sign","waybill":"way","record":"accept"}),
        409,
    )
    .await;
    b.change(
        false,
        json!({"kind":"ship","serial":"allocated","order":"order2","waybill":"way2"}),
        409,
    )
    .await;
    b.change(
        true,
        json!({"kind":"refuse","waybill":"way","record":"refused"}),
        200,
    )
    .await;
    b.change(
        true,
        json!({"kind":"return","waybill":"way","warehouse":"west","record":"returned"}),
        200,
    )
    .await;
    let v = b.read().await;
    assert_eq!(
        v["stock"]["recalls"][0]["affectedOrders"],
        json!(["order1", "order2"])
    );
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn operations_paused_keeps_receipts_but_cannot_issue_or_reserve() {
    let (_n, app, _, h, _, path) = setup().await;
    let make = action(0, FOUNDER, route(false));
    let initial = expect(&app, M::POST, &path, &h, make.clone(), 200).await;
    app.store.durable_collection("orbitLifecycle").insert_one(doc!{"_id":{"issuer":ISSUER,"organization":A,"year":0_i64},"records":{"mode":"paused","resumed":0_i64}}).await.unwrap();
    assert_eq!(initial, expect(&app, M::POST, &path, &h, make, 200).await);
    for change in [
        begin("lot", 1, "pulp", 10),
        json!({"kind":"startLot","batch":"order","instance":"same","schedule":1,"purchase":"po","lot":"same","quantity":2,"record":"picked"}),
        json!({"kind":"exchange","waybill":"previous","serial":"refused","replacement":"next","record":"exchange"}),
        reserve("one", "order", "buyer"),
    ] {
        let e = expect(&app, M::POST, &path, &h, action(1, FOUNDER, change), 409).await;
        assert_eq!(e["error"], "company_paused");
    }
    let buy = json!({"issuer":ISSUER,"organizationId":A,"subject":FOUNDER,"requestId":uuid(900),"expectedRevision":0,"change":{"kind":"approve","order":"lot","run":"one"}});
    let e = expect(
        &app,
        M::POST,
        &format!("{DIRECTORY}/{A}/procurement"),
        &h,
        buy,
        409,
    )
    .await;
    assert_eq!(e["error"], "company_paused");
    app.store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn operations_late_issue_cannot_commit_after_pause() {
    let server = authority(Arc::new(Mutex::new(Authority {
        peer_admin: true,
        ..Default::default()
    })))
    .await;
    let db = format!("late_operations_{}", ObjectId::new());
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let app = replica_at(&server, &db, uri.clone()).await;
    let other = replica_at(&server, &db, uri).await;
    let h = login(&app, FOUNDER).await;
    let g = login(&other, GUEST).await;
    chart::setup(&app, &h, A).await;
    let p = format!("{DIRECTORY}/{A}/operations");
    let mut floor = Floor::new(&app, &h, &g);
    floor.change(false, route(false), 200).await;
    pause_before_supply_write(
        &app,
        &other,
        &p,
        &h,
        action(1, FOUNDER, begin("P", 1, "pulp", 3)),
        &crate::companies::operations::BEFORE_OPERATIONS,
    )
    .await;
    floor.rev = 2;
    floor
        .change(
            false,
            json!({"kind":"perform","batch":"P","step":"begin","record":"step","work":null}),
            200,
        )
        .await;
    floor.change(true, inspection("P", 1, 1, 1), 200).await;
    floor.change(false, intake("P", &["item"]), 200).await;
    pause_before_supply_write(
        &app,
        &other,
        &p,
        &h,
        action(5, FOUNDER, reserve("item", "new", "customer")),
        &crate::companies::operations::BEFORE_OPERATIONS,
    )
    .await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn operations_replay_while_opening_the_same_batch() {
    let server = authority(Default::default()).await;
    let db = format!("opening_{}", ObjectId::new());
    let uri = std::env::var("TEST_MONGODB_STREAM_URI")
        .or_else(|_| std::env::var("TEST_MONGODB_URI"))
        .unwrap();
    let app = replica_at(&server, &db, uri.clone()).await;
    let other = replica_at(&server, &db, uri).await;
    let h = login(&app, FOUNDER).await;
    chart::setup(&app, &h, A).await;
    let p = format!("{DIRECTORY}/{A}/operations");
    expect(&app, M::POST, &p, &h, action(0, FOUNDER, route(false)), 200).await;
    simultaneous_supply_retry(
        &app,
        &other,
        &p,
        &h,
        action(1, FOUNDER, begin("P", 1, "pulp", 3)),
    )
    .await;
    app.store.db.drop().await.unwrap();
}

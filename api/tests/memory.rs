use super::departments::{PEER, THIRD, WS};
use super::staffing::{approve, hire, onboard, setup_with, trial, uuid, write};
use super::*;

fn route(agent: &str) -> String {
    format!("{DIRECTORY}/{A}/workspaces/{WS}/agents/{agent}/memory")
}
fn access(n: i64) -> Value {
    json!({"appointment":uuid(n),"profileVersion":1,"project":null,"customer":null})
}
fn query(scope: Value, term: &str) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"access":scope,"term":term,"package":null})
}
fn save(n: i64, scope: Value, change: Value) -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":uuid(100+n),"expectedRevision":n,"access":scope,"change":change})
}
fn remember(scope: &str, note: &str) -> Value {
    json!({"kind":"record","scope":scope,"entry":{"text":note,"source":"case-17","progress":"checked","until":now()+1800,"transfer":scope!="personal"}})
}
pub(super) async fn profile(app: &App, agent: &str) {
    app.store.durable_collection("employeeProfiles").insert_one(doc!{"_id":{"issuer":ISSUER,"organizationId":A,"workspaceId":WS,"agentId":agent},
       "revision":2_i64,"receipts":[{"version":1_i64,"revision":1_i64,"edit":{"change":{"kind":"publish"}}},{"version":1_i64,"revision":2_i64,"edit":{"change":{"kind":"snapshot"}}}]}).await.unwrap();
}
async fn seed(app: &App, h: &HeaderMap, p: &str) {
    for (i, c) in [
        approve("desk", 2),
        trial("desk", PEER),
        hire(2, 50),
        onboard(3),
        trial("desk", THIRD),
        hire(5, 50),
        onboard(6),
    ]
    .into_iter()
    .enumerate()
    {
        write(app, h, p, i as i64, c, 200).await;
    }
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn memory_requires_live_scope_and_never_releases_customer_or_retired_material() {
    let auth = Arc::new(Mutex::new(Authority::default()));
    let (_n, _g, app, other, h, p, state) = setup_with(auth.clone()).await;
    seed(&app, &h, &p).await;
    let root = route(PEER);
    let read = format!("{root}/context");
    let alt = format!("{}/context", route(THIRD));
    let base = access(3);
    let find = query(base.clone(), "internal");
    expect(&app, M::POST, &read, &h, find.clone(), 409).await;
    profile(&app, PEER).await;
    profile(&app, THIRD).await;
    let mut customer = base.clone();
    customer["customer"] = json!("other");
    expect(&app, M::POST, &read, &h, query(customer.clone(), ""), 403).await;
    expect(
        &app,
        M::PUT,
        &root,
        &h,
        save(0, customer, remember("company", "not allowed")),
        403,
    )
    .await;
    expect(
        &app,
        M::POST,
        &read,
        &proxy(FOUNDER, "account:read"),
        find.clone(),
        403,
    )
    .await;
    for (i, scope) in ["personal", "position", "company"].into_iter().enumerate() {
        expect(
            &app,
            M::PUT,
            &root,
            &h,
            save(
                i as i64,
                base.clone(),
                remember(scope, &format!("internal-{scope}")),
            ),
            200,
        )
        .await;
    }
    let first = expect(&app, M::POST, &read, &h, find.clone(), 200).await;
    assert_eq!(first["facts"].as_array().unwrap().len(), 3);
    let second = login(&other, FOUNDER).await;
    let other_user = expect(
        &other,
        M::POST,
        &alt,
        &second,
        query(access(6), "internal"),
        200,
    )
    .await;
    assert_eq!(other_user["facts"].as_array().unwrap().len(), 2);
    assert!(!other_user.to_string().contains("internal-personal"));
    let mut project = base.clone();
    project["project"] = json!(OTHER);
    let member = query(project.clone(), "");
    expect(&app, M::POST, &read, &h, member.clone(), 403).await;
    let grant = json!({"kind":"grant","until":now()+1200,"evidence":"internal-17"});
    expect(
        &app,
        M::PUT,
        &root,
        &h,
        save(3, project.clone(), grant),
        200,
    )
    .await;
    expect(
        &app,
        M::PUT,
        &root,
        &h,
        save(4, project.clone(), remember("project", "project-only")),
        200,
    )
    .await;
    let scoped = expect(&app, M::POST, &read, &h, member.clone(), 200).await;
    assert_eq!(scoped["facts"].as_array().unwrap().len(), 1);
    let mut other_project = project.clone();
    other_project["project"] = json!(REQUEST);
    expect(
        &app,
        M::POST,
        &read,
        &h,
        query(other_project, "project-only"),
        403,
    )
    .await;
    expect(
        &app,
        M::PUT,
        &root,
        &proxy(FOUNDER, "account:read"),
        save(5, project, json!({"kind":"revoke"})),
        200,
    )
    .await;
    expect(&app, M::POST, &read, &h, member, 403).await;
    let stale = save(
        6,
        base.clone(),
        json!({"kind":"withdraw","id":uuid(102),"version":2}),
    );
    expect(&app, M::PUT, &root, &h, stale, 409).await;
    state.lock().unwrap().offline = true;
    expect(&app, M::POST, &read, &h, find.clone(), 409).await;
    state.lock().unwrap().offline = false;
    write(
        &app,
        &h,
        &p,
        7,
        json!({"kind":"duty","order":{"kind":"transfer","appointment":uuid(3),"items":[]}}),
        200,
    )
    .await;
    expect(&app, M::POST, &read, &h, find, 403).await;
    auth.lock().unwrap().revoked = true;
    let denied = call(&other, M::POST, &alt, second, query(access(6), "internal")).await;
    assert!(!denied.0.is_success() && !denied.2.to_string().contains("internal-"));
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn memory_competing_corrections_and_explicit_transfer_do_not_resurrect_old_text() {
    let (_n, _g, app, other, h, p, _) = setup_with(Default::default()).await;
    seed(&app, &h, &p).await;
    profile(&app, PEER).await;
    profile(&app, THIRD).await;
    let second = login(&other, FOUNDER).await;
    let root = route(PEER);
    let read = format!("{root}/context");
    let base = access(3);
    let find = query(base.clone(), "");
    let initial = save(0, base.clone(), remember("position", "initial"));
    let receipt = expect(&app, M::PUT, &root, &h, initial.clone(), 200).await;
    assert_eq!(
        expect(&other, M::PUT, &root, &second, initial, 200).await,
        receipt
    );
    expect(
        &app,
        M::PUT,
        &root,
        &h,
        save(0, base.clone(), remember("position", "forged")),
        409,
    )
    .await;
    let correction = |s: &str| {
        save(
            1,
            base.clone(),
            json!({"kind":"correct","id":uuid(100),"version":1,"entry":remember("position",s)["entry"]}),
        )
    };
    let mut b = correction("updated-B");
    b["requestId"] = json!(uuid(201));
    let (l, r) = futures_util::future::join(
        call(&app, M::PUT, &root, h.clone(), correction("updated-A")),
        call(&other, M::PUT, &root, second, b),
    )
    .await;
    let mut codes = [l.0.as_u16(), r.0.as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    let v = expect(&app, M::POST, &read, &h, find.clone(), 200).await;
    assert_eq!(v["facts"][0]["version"], 2);
    assert_eq!(v["audit"].as_array().unwrap().len(), 2);
    assert!(!v.to_string().contains("initial"));
    expect(
        &app,
        M::PUT,
        &root,
        &h,
        save(2, base.clone(), remember("personal", "private")),
        200,
    )
    .await;
    let export = save(3, base.clone(), json!({"kind":"export"}));
    expect(&app, M::PUT, &root, &h, export, 200).await;
    let mut import = query(base.clone(), "");
    import["package"] = json!(uuid(103));
    let v = expect(&app, M::POST, &read, &h, import.clone(), 200).await;
    assert_eq!(v["facts"].as_array().unwrap().len(), 1);
    assert_eq!(v["facts"][0]["entry"]["progress"], "checked");
    assert_eq!(v["privateSession"], "unavailable");
    import["access"] = access(6);
    let alt = format!("{}/context", route(THIRD));
    expect(&app, M::POST, &alt, &h, import.clone(), 403).await;
    write(&app,&h,&p,7,json!({"kind":"duty","order":{"kind":"transfer","appointment":uuid(3),"items":[{"category":"knowledge","reference":uuid(103)}]}}),200).await;
    for (i, order) in [
        json!({"kind":"assign","case":uuid(8),"item":0,"recipient":FOUNDER}),
        json!({"kind":"accept","case":uuid(8),"item":0,"evidence":"received"}),
    ]
    .into_iter()
    .enumerate()
    {
        write(
            &app,
            &h,
            &p,
            8 + i as i64,
            json!({"kind":"duty","order":order}),
            200,
        )
        .await;
    }
    let v = expect(&app, M::POST, &alt, &h, import.clone(), 200).await;
    assert_eq!(v["facts"].as_array().unwrap().len(), 1);
    assert!(!v.to_string().contains("private\""));
    let withdraw = save(
        4,
        access(6),
        json!({"kind":"withdraw","id":uuid(100),"version":2}),
    );
    expect(
        &app,
        M::PUT,
        &route(THIRD),
        &proxy(FOUNDER, "account:read"),
        withdraw,
        200,
    )
    .await;
    let blank = expect(&app, M::POST, &alt, &h, import, 200).await;
    assert_eq!(blank["facts"], json!([]));
    assert_eq!(blank["excluded"], 1);
    assert!(!blank.to_string().contains("updated-"));
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn memory_rechecks_publication_time_and_browser_proxy_conflicts() {
    let (_n, _g, app, other, h, p, _) = setup_with(Default::default()).await;
    seed(&app, &h, &p).await;
    profile(&app, PEER).await;
    let root = route(PEER);
    let read = format!("{root}/context");
    let base = access(3);
    let q = query(base.clone(), "");
    let head = expect(&app, M::GET, &root, &h, Value::Null, 200).await;
    assert_eq!(head["revision"], 0);
    assert!(head.get("facts").is_none());
    let mut wrong = q.clone();
    wrong["subject"] = json!(GUEST);
    expect(&app, M::POST, &read, &h, wrong, 403).await;
    let mut expired = remember("personal", "expired");
    expired["entry"]["until"] = json!(now());
    expect(&app, M::PUT, &root, &h, save(0, base.clone(), expired), 422).await;
    let mut private = remember("personal", "private");
    private["entry"]["transfer"] = json!(true);
    expect(&app, M::PUT, &root, &h, save(0, base.clone(), private), 422).await;
    for i in 0..2 {
        expect(
            &app,
            M::PUT,
            &root,
            &h,
            save(i, base.clone(), remember("company", &format!("row-{i}"))),
            200,
        )
        .await;
    }
    let withdrawal = |n: i64| {
        let mut v = save(
            2,
            base.clone(),
            json!({"kind":"withdraw","id":uuid(100+n),"version":1+n}),
        );
        v["requestId"] = json!(uuid(200 + n));
        v
    };
    let (l, r) = futures_util::future::join(
        call(&app, M::PUT, &root, h.clone(), withdrawal(0)),
        call(
            &other,
            M::PUT,
            &root,
            proxy(FOUNDER, "account:read"),
            withdrawal(1),
        ),
    )
    .await;
    let mut codes = [l.0.as_u16(), r.0.as_u16()];
    codes.sort();
    assert_eq!(codes, [200, 409]);
    let response = expect(&app, M::POST, &read, &h, q.clone(), 200).await;
    assert_eq!(response["revision"], 3);
    assert_eq!(response["facts"].as_array().unwrap().len(), 1);
    let survivor = if l.0.is_success() { "row-1" } else { "row-0" };
    assert_eq!(response["facts"][0]["entry"]["text"], survivor);
    let ledger = app.store.durable_collection("companyMemory");
    ledger
        .update_one(doc! {}, doc! {"$set":{"items.$[active].entry.until":0_i64}})
        .array_filters(vec![doc! {"active.entry":{"$ne":null}}])
        .await
        .unwrap();
    let v = expect(&app, M::POST, &read, &h, query(base, survivor), 200).await;
    assert_eq!(v["facts"], json!([]));
    assert_eq!(v["audit"], json!([]));
    app.store
        .durable_collection("employeeProfiles")
        .update_one(
            doc! {},
            doc! {"$set":{"receipts.0.edit.change.kind":"snapshot"}},
        )
        .await
        .unwrap();
    expect(&app, M::POST, &read, &h, q, 409).await;
    app.store.db.drop().await.unwrap();
}

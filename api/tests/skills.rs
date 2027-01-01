use super::departments::{PEER, THIRD, WS};
use super::*;

// Offline digest vectors. No archive is opened and the input bytes have no authority.
fn pin() -> Value {
    json!({"guid":B,"name":"sum","version":"1.0","isDeprecated":false,"dependsOn":[],
        "skillHash":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        "integrity":"sha256-ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=","packageBase64":"YWJj"})
}
fn check() -> Value {
    json!({"issuer":ISSUER,"subject":FOUNDER,"requestId":REQUEST,"profileVersion":1,
        "items":[],"packages":[pin()],"requiredServices":[{"serviceId":C,"endpointId":OTHER}]})
}
fn dependency(mut p: Value, depth: i32) -> Value {
    let m = p.as_object_mut().unwrap();
    m.retain(|k, _| matches!(k.as_str(), "guid" | "name" | "version" | "skillHash"));
    p["ref"] = json!(format!("{}@1.0", p["name"].as_str().unwrap()));
    p["depth"] = json!(depth);
    p
}
fn graph() -> Value {
    let mut first = pin();
    first["guid"] = json!(A);
    first["name"] = json!("base");
    let mut second = pin();
    second["guid"] = json!(C);
    second["name"] = json!("helper");
    second["dependsOn"] = json!(["base@1.0"]);
    let mut root = pin();
    root["isDeprecated"] = json!(true);
    root["dependsOn"] = json!([format!("{A}@1.0"), "helper@1.0"]);
    let mut q = check();
    q["items"] = json!([dependency(first.clone(), 1), dependency(second.clone(), 0)]);
    q["packages"] = json!([first, second, root]);
    q
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn skills_offline_check_is_scoped_and_grants_nothing() {
    let server = authority(Default::default()).await;
    let db = format!("skill_test_{}", ObjectId::new());
    let app = replica(&server, &db).await;
    let other = replica(&server, &db).await;
    let h = login(&app, FOUNDER).await;
    chart::setup(&app, &h, A).await;
    chart::setup(&app, &h, B).await;
    super::memory::profile(&app, PEER).await;
    let p = format!("{DIRECTORY}/{A}/workspaces/{WS}/agents/{PEER}/skills/check");
    let check_on =
        |org: &str, id: &str| format!("{DIRECTORY}/{org}/workspaces/{WS}/agents/{id}/skills/check");
    let proxy_h = proxy(FOUNDER, "account:read");
    expect(&app, M::POST, &p, &HeaderMap::new(), check(), 401).await;
    expect(&app, M::POST, &p, &login(&app, GUEST).await, check(), 403).await;
    for path in [check_on(B, PEER), check_on(A, THIRD)] {
        expect(&app, M::POST, &path, &h, check(), 409).await;
    }
    let mut stale = check();
    stale["profileVersion"] = json!(2);
    expect(&other, M::POST, &p, &proxy_h, stale, 409).await;
    let mut wrong = check();
    wrong["subject"] = json!(GUEST);
    expect(&app, M::POST, &p, &h, wrong, 422).await;
    let mut extra = check();
    extra["activate"] = json!(true);
    expect(&app, M::POST, &p, &h, extra, 422).await;
    let grant = app.store.durable_collection("employeeKeys");
    let before = grant.count_documents(doc! {}).await.unwrap();
    let v = expect(&app, M::POST, &p, &h, graph(), 200).await;
    assert_eq!(v["activated"], false);
    assert_eq!(v["packages"][2]["isDeprecated"], true);
    assert_eq!(v["requiredServices"], check()["requiredServices"]);
    assert_eq!(
        v["blockers"],
        json!([
            "catalog",
            "license",
            "withdrawal",
            "compatibility",
            "permission",
            "trial"
        ])
    );
    assert!(!v.to_string().contains("YWJj"));
    assert_eq!(
        expect(
            &other,
            M::POST,
            &p,
            &proxy(FOUNDER, "account:read"),
            graph(),
            200
        )
        .await,
        v
    );
    assert_eq!(grant.count_documents(doc! {}).await.unwrap(), before);
    app.store.db.drop().await.unwrap();
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn skills_reject_drift_cycles_conflicts_and_an_incomplete_closure() {
    let server = authority(Default::default()).await;
    let app = replica(&server, &format!("skill_test_{}", ObjectId::new())).await;
    let h = login(&app, FOUNDER).await;
    chart::setup(&app, &h, A).await;
    super::memory::profile(&app, PEER).await;
    let p = format!("{DIRECTORY}/{A}/workspaces/{WS}/agents/{PEER}/skills/check");
    for (path, value) in [
        ("/packages/0/dependsOn", json!(["sum@1.0"])),
        ("/packages/1/dependsOn", json!(["base@1.1"])),
        ("/packages/1/dependsOn", json!([])),
        ("/packages/2/dependsOn", json!(["base@1.0"])),
        ("/items/0/depth", json!(0)),
        ("/items/1/ref", json!("helper@latest")),
        ("/items/1/skillHash", json!("unknown")),
        ("/packages/2/name", json!("helper")),
        ("/packages/2/guid", json!(A)),
        (
            "/packages/2/dependsOn",
            json!(["helper@1.0", format!("{C}@1.0")]),
        ),
    ] {
        let mut v = graph();
        *v.pointer_mut(path).unwrap() = value;
        expect(&app, M::POST, &p, &h, v, 422).await;
    }
    for version in [
        "", "1.", ".2", "0.01", "latest", "1.0.0", "1.2-beta", "01.2", "@stable",
    ] {
        let mut v = check();
        v["packages"][0]["version"] = json!(version);
        expect(&app, M::POST, &p, &h, v, 422).await;
    }
    for key in ["skillHash", "integrity", "packageBase64"] {
        let mut v = check();
        v["packages"][0][key] = json!("eHl6");
        assert_eq!(
            expect(&app, M::POST, &p, &h, v, 422).await["error"],
            "skill_integrity"
        );
    }
    let mut v = graph();
    v["packages"][0]["packageBase64"] = json!("eHl6");
    assert_eq!(
        expect(&app, M::POST, &p, &h, v, 422).await["error"],
        "skill_integrity"
    );
    for version in ["1.0", "1.1", "1.0"] {
        let mut v = check();
        v["packages"][0]["version"] = json!(version);
        let result = expect(&app, M::POST, &p, &h, v, 200).await;
        assert_eq!(result["packages"][0]["version"], version);
        assert_eq!(result["activated"], false);
    }
    app.store.db.drop().await.unwrap();
}

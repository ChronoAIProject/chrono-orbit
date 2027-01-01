use super::*;

#[test]
fn consulting_hourly_independence_and_windows() {
    assert!(policy::consulting_time(
        true,
        true,
        true,
        true,
        (200, 3800),
        3800
    ));
    assert!(!policy::consulting_time(
        true,
        true,
        true,
        true,
        (200, 3801),
        3801
    ));
    assert!(!policy::consulting_time(
        true,
        true,
        true,
        true,
        (200, 199),
        200
    ));
    assert!(!policy::consulting_time(
        true,
        false,
        true,
        true,
        (0, 3600),
        3600
    ));
    assert!(!policy::consulting_free((0, 3600), (3599, 7199)));
    assert!(policy::consulting_free((0, 3600), (3600, 7200)));
    assert!(!policy::consulting_separate(false, true, false));
    assert!(!policy::consulting_visible(true, true, true, 10, 10));
    assert!(!policy::consulting_bill(true, true, true, false, 100, 100));
    assert!(!policy::consulting_bill(true, true, false, false, 101, 100));
    assert!(!policy::consulting_close(
        true, true, true, false, 100, 100, 100
    ));
    assert!(!policy::consulting_close(
        true, true, true, true, 99, 100, 100
    ));
}

pub(crate) fn charter() -> Value {
    let mut d = settlement_tests::rules();
    for (name, objects) in [
        ("quote", json!(["offer-13", "offer-17"])),
        ("project", json!(["shipment-15-21", "shipment-19-36"])),
    ] {
        let mut article = d["articles"][5].clone();
        for k in ["key", "action"] {
            article[k] = json!(name)
        }
        d["articles"].as_array_mut().unwrap().push(article);
        let mut rule = strategy_tests::mandate()["controls"]["rules"][0].clone();
        rule["action"] = json!(name);
        rule["grants"][0]["need"]["scope"] = json!(name);
        rule["grants"][0]["objects"] = objects;
        d["controls"]["rules"].as_array_mut().unwrap().push(rule);
    }
    let mut article = d["articles"][5].clone();
    article["key"] = json!("consulting");
    article["action"] = json!("consulting");
    d["articles"].as_array_mut().unwrap().push(article);
    let mut rule = d["controls"]["rules"][0].clone();
    rule["action"] = json!("consulting");
    let grant = |key: &str, subject: &str, role: &str| json!({"key":key,"subject":subject,"role":role,"objects":["2027"],"amountMinor":0,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":"consulting"}});
    rule["grants"] = json!([
        grant("partner", governance_tests::R, "approve"),
        grant("first", controls_tests::OWNER, "handle"),
        grant("second", settlement_tests::CHECK, "handle"),
        grant(
            "replacement",
            "80000000-0000-4000-8000-000000000009",
            "handle"
        )
    ]);
    d["controls"]["rules"].as_array_mut().unwrap().push(rule);
    d
}
pub(crate) fn template() -> Value {
    json!({"objects":[{
        "key":"consulting","label":"Engagement","initial":"active",
        "fields":[
            {"key":"order","label":"Signed order","required":true,"fieldType":{"kind":"text"}},
            {"key":"plan","label":"Plan","required":true,"fieldType":{"kind":"text"}},
            {"key":"price","label":"Ceiling","required":true,"fieldType":{"kind":"money","currency":"USD"}}
        ],
        "states":[{"key":"active","terminal":false},{"key":"archived","terminal":true}],
        "transitions":[{"key":"archive","from":"active","to":"archived","when":{"kind":"fieldPresent","field":"order"}}]
    }],"edges":[],"views":[{"key":"projects","object":"consulting","columns":["order","plan","price"],"countByState":true}]})
}

#[test]
fn consulting_name_does_not_take_over_an_unrelated_template() {
    use accounting_tests::{apply, prepare, sale, settings};
    use controls_tests::OWNER;
    use governance_tests::{founded, R};
    let mut w = founded(accounting_tests::rules());
    let mut definition = template();
    definition["objects"][0]["fields"] = json!([{"key":"price","label":"Amount","required":true,"fieldType":{"kind":"money","currency":"USD"}}]);
    definition["objects"][0]["transitions"][0]["when"]["field"] = json!("price");
    definition["views"][0]["columns"] = json!(["price"]);
    for c in [
        json!({"kind":"draft","definition":definition}),
        json!({"kind":"publish","draft":5}),
        json!({"kind":"create","version":6,"record":{"object":"consulting","values":{"price":{"minor":"1200","currency":"USD"}}}}),
    ] {
        w.apply(
            OWNER,
            serde_json::from_value(json!({"expectedRevision":w.revision,"change":c})).unwrap(),
        )
        .unwrap();
    }
    apply(&mut w, R, settings(0)).unwrap();
    let mut input = prepare(&w.instances[0].id, "existing", 1, sale());
    input["input"]["object"] = json!("consulting");
    let id = apply(&mut w, OWNER, input).unwrap().revision;
    check_consulting(&w, 2027, id, true, None).unwrap();
}

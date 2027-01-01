use super::*;
use controls_tests::OWNER;
use governance_tests::R;
pub(crate) fn mandates() -> Value {
    let mut draft = strategy_tests::mandate();
    {
        let name = "privacy";
        draft["articles"].as_array_mut().unwrap().push(json!({"key":name,"action":name,"level":"charter","text":"Privacy authority","source":"board","owner":OWNER,"limit":"delegable","assembly":"council"}));
        let mut rule = draft["controls"]["rules"][0].clone();
        rule["action"] = json!(name);
        let grant = |key: &str, who: &str, role: &str| json!({"key":key,"subject":who,"role":role,"objects":["2027"],"amountMinor":9,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":name}});
        rule["grants"] = json!([
            grant("maker", OWNER, "handle"),
            grant("audit", R, "review"),
            grant("officer", R, "approve")
        ]);
        draft["controls"]["rules"]
            .as_array_mut()
            .unwrap()
            .push(rule);
    }
    draft
}

pub(crate) fn collect(field: &str, value: &str, at: u64, external: bool) -> Value {
    let mut places = vec![
        "original",
        "template",
        "context",
        "log",
        "backup",
        "attachment",
        "knowledge",
    ];
    if external {
        places.push("external")
    }
    json!({"kind":"collect","terms":{"field":field,"purpose":"shipping","basis":"consent","region":"SG","classification":"restricted","locations":places,"until":at+86400,"retainUntil":0},"value":value})
}

#[test]
fn privacy_expiration_and_hold_are_half_open() {
    assert!(policy::personal_copy(true, false, false, true, 99, 100));
    assert!(!policy::personal_copy(true, false, false, true, 100, 100));
    assert!(!policy::dispose_field(true, true, false, 100, 100));
    assert!(!policy::dispose_field(true, false, false, 99, 100));
    assert!(policy::dispose_field(true, false, false, 100, 100));
    assert!(!policy::cleared_field(true, true, false));
    assert!(!policy::license_permits(
        true, true, true, true, true, 100, 100
    ));
    assert!(!policy::restore_field(true, true, false, true, false));
}

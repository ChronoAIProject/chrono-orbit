use super::*;
use controls_tests::OWNER;
use governance_tests::R;
pub(crate) fn mandates() -> Value {
    let mut draft = strategy_tests::mandate();
    {
        let name = "incident";
        draft["articles"].as_array_mut().unwrap().push(json!({"key":name,"action":name,"level":"charter","text":"Incident authority","source":"board","owner":OWNER,"limit":"delegable","assembly":"council"}));
        let mut rule = draft["controls"]["rules"][0].clone();
        rule["action"] = json!(name);
        let grant = |key: &str, who: &str, role: &str| json!({"key":key,"subject":who,"role":role,"objects":["2027"],"amountMinor":9,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":name}});
        rule["grants"] = json!([
            grant("maker", OWNER, "handle"),
            grant("audit", R, "review"),
            grant("officer", R, "approve"),
            grant("deputy", settlement_tests::CHECK, "handle")
        ]);
        draft["controls"]["rules"]
            .as_array_mut()
            .unwrap()
            .push(rule);
    }
    for scope in ["simulate_order", "simulate_publish", "simulate_blind"] {
        draft["articles"].as_array_mut().unwrap().push(json!({"key":scope,"action":scope,"level":"charter","text":"Synthetic incident drills","source":"board","owner":OWNER,"limit":"delegable","assembly":"council"}));
        let mut rule = draft["controls"]["rules"][0].clone();
        rule["action"] = json!(scope);
        rule["grants"] = json!([{"key":"operator","subject":OWNER,"role":"handle","objects":["bad","lost","down","blocked"],"amountMinor":120,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":scope}}]);
        draft["controls"]["rules"]
            .as_array_mut()
            .unwrap()
            .push(rule);
    }
    draft
}

#[test]
fn incident_shift_restarts_only_after_closure() {
    assert_eq!(policy::incident_restart(false, 1200, 1500), (false, 1200));
    assert_eq!(policy::incident_restart(false, 1200, 950), (false, 950));
    assert_eq!(policy::incident_restart(true, 1200, 1500), (true, 1500));
    assert!(policy::incident_actor(true, true, true, false));
    assert!(policy::incident_actor(true, true, false, true));
    assert!(!policy::incident_actor(false, true, true, false));
    assert!(!policy::incident_actor(true, false, false, true));
    assert!(!policy::incident_actor(true, true, false, false));
}

#[test]
fn incident_early_health_or_original_publication_cannot_close() {
    assert!(policy::incident_window(100, 110, 110));
    assert!(!policy::incident_window(100, 111, 110));
    assert!(!policy::incident_review(
        false, true, true, true, true, 120, 110
    ));
    assert!(!policy::recovered_effect(true, false, true, true));
    assert!(!policy::recovered_effect(false, true, true, false));
    assert!(policy::recovered_effect(false, true, true, true));
    assert!(!policy::response_take(false, true, true, true, true));
    assert!(policy::response_stop(true, true, true));
    assert!(!policy::response_stop(true, true, false));
}

use super::*;
use controls_tests::OWNER;
use governance_tests::R;
pub(crate) fn mandates() -> Value {
    let mut draft = strategy_tests::mandate();
    for name in ["integrity", "confidence"] {
        draft["articles"].as_array_mut().unwrap().push(json!({"key":name,"action":name,"level":"charter","text":"Risk and control assessment","source":"board","owner":OWNER,"limit":"delegable","assembly":"council"}));
        let mut rule = draft["controls"]["rules"][0].clone();
        rule["action"] = json!(name);
        let grant = |key: &str, who: &str, role: &str| json!({"key":key,"subject":who,"role":role,"objects":["2027","2027:report","2027:conflict","2027:gift","2027:thirdParty"],"amountMinor":9,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":name}});
        rule["grants"] = if name == "integrity" {
            json!([
                grant("maker", OWNER, "handle"),
                grant("selfcheck", OWNER, "review"),
                grant("auditor", R, "review"),
                grant("officer", R, "approve")
            ])
        } else {
            json!([
                grant("intake", settlement_tests::CHECK, "handle"),
                grant("recipient", R, "review")
            ])
        };
        draft["controls"]["rules"]
            .as_array_mut()
            .unwrap()
            .push(rule);
    }
    draft
}
pub(crate) fn obligation(at: u64) -> Value {
    json!({"kind":"register","obligation":{"key":"breach","region":"SG","business":"delivery","source":"standard 12","from":at-1,"until":at+86400,"position":"safety officer","control":"check recipients","cycle":3600,"impact":5,"likelihood":4,"evidence":"board register"}})
}

pub(crate) fn check_expiry(data: Value, at: u64) {
    let mut risk = serde_json::from_value::<ControlRisk>(data).unwrap();
    assert_eq!(risk.state(at + 599), RiskState::Closed);
    assert_eq!(risk.state(at + 600), RiskState::Reassess);
    assert!(!policy::treatment_allowed(
        true, true, true, true, false, false
    ));
    risk.decisions.last_mut().unwrap().until = at + 7200;
    let evidence = risk.audits[0].repairs.last().unwrap().stamp.at;
    assert_eq!(risk.state(evidence + 3599), RiskState::Closed);
    assert_eq!(risk.state(evidence + 3600), RiskState::Escalate);
    println!("integrity acceptance [599,600] closed -> reassess; evidence [3599,3600] closed -> escalate");
}

#[test]
fn integrity_mandate_requires_personal_scope_and_uncertain_is_never_a_pass() {
    let mut draft = mandates();
    draft["controls"]["rules"][1]["grants"][0]["need"]["scope"] = json!("other");
    let workspace = governance_tests::founded(draft);
    let check = |who, role, year, at| {
        workspace
            .annual_duty(
                who,
                "admin",
                AnnualDuty {
                    role: Some(role),
                    year,
                    amount: 0,
                    at,
                    action: "integrity",
                },
            )
            .is_ok()
    };
    assert!(!check(OWNER, DutyRole::Handle, 2027, 111));
    assert!(check(R, DutyRole::Review, 2027, 111));
    assert!(!check(R, DutyRole::Review, 2027, 4102444800));
    assert!(!check(R, DutyRole::Review, 2028, 111));
    assert_eq!(policy::treatment_state(false, true, true, true, true), 0);
    assert!(!policy::control_effective(
        false, true, true, true, true, true, true
    ));
    assert!(!policy::confidential_recipient(true, true, false, true));
    assert!(!policy::obligation_period(5, 1, 111, 119, 119, 1));
    assert!(!policy::obligation_period(5, 0, 111, 119, 111, 1));
    assert!(!policy::obligation_period(5, 5, 111, 119, 111, 9));
    assert!(policy::obligation_period(5, 5, 111, 119, 111, 8));
}

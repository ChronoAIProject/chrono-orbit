use super::*;
use controls_tests::OWNER;
use governance_tests::R;
pub(crate) fn mandates() -> Value {
    let mut draft = strategy_tests::mandate();
    {
        let name = "regulated";
        draft["articles"].as_array_mut().unwrap().push(json!({"key":name,"action":name,"level":"charter","text":"Regulated authority","source":"board","owner":OWNER,"limit":"delegable","assembly":"council"}));
        let mut rule = draft["controls"]["rules"][0].clone();
        rule["action"] = json!(name);
        let grant = |key: &str, who: &str, role: &str| json!({"key":key,"subject":who,"role":role,"objects":["2027"],"amountMinor":9,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":name}});
        rule["grants"] = json!([
            grant("applicant", OWNER, "handle"),
            grant("registrar", R, "review"),
            grant("professional", settlement_tests::CHECK, "approve")
        ]);
        draft["controls"]["rules"]
            .as_array_mut()
            .unwrap()
            .push(rule);
    }
    let mut pending = draft["controls"]["rules"][1].clone();
    pending["action"] = json!("booking");
    pending["grants"] = json!([{"key":"booker","subject":OWNER,"role":"handle","objects":[REF,SECOND,THIRD],"amountMinor":0,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":"booking"}}]);
    let mut article = draft["articles"][6].clone();
    article["key"] = json!("booking");
    article["action"] = json!("booking");
    draft["articles"].as_array_mut().unwrap().push(article);
    draft["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(pending);
    let mut sign = draft["controls"]["rules"][1].clone();
    sign["action"] = json!("sign");
    sign["obligation"] = json!("signature");
    sign["grants"] = json!([{"key":"applicant","subject":OWNER,"role":"handle","objects":[REF,SECOND],"amountMinor":0,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":"sign"}}]);
    draft["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(sign);
    draft
}

pub(crate) const REF: &str = "2027:80000000-0000-4000-8000-000000000051";
pub(crate) const THIRD: &str = "2027:80000000-0000-4000-8000-000000000053";
pub(crate) const SECOND: &str = "2027:80000000-0000-4000-8000-000000000052";
pub(crate) fn intake(reference: &str, number: &str, region: &str, version: i64, at: u64) -> Value {
    json!({"kind":"open","request":{"reference":reference,"number":number,"region":region,"version":version,"level":3,"consent":true,"consentUntil":at+7200,"material":"classified_case"}})
}
pub(crate) fn region(name: &str, qualification: &str, threshold: u8, keep: u64) -> Value {
    json!({"kind":"publish","rule":{"region":name,"qualification":qualification,"source":"Synthetic internal test only","flowVersion":6,"escalateAt":threshold,"retentionSeconds":keep,"renewalSeconds":1}})
}
#[test]
fn service_expiry_and_release_boundaries() {
    assert!(!policy::license_current(true, true, false, 10, 20, 20));
    assert!(!policy::license_current(true, true, true, 10, 19, 20));
    assert!(!policy::service_release(true, true, 20, 21));
    assert!(policy::service_release(true, true, 21, 21));
    assert!(!policy::service_live(false, false, 2, 2, false, 200, 1));
    assert!(policy::service_live(false, false, 2, 3, false, 200, 1));
    assert!(!policy::service_live(false, false, 2, 3, true, 200, 200));
    assert!(!policy::professional_sign(true, true, true, false));
    assert!(!policy::case_job(true, true, true, false, true, true));
    assert!(!policy::service_proof(true, false, true, true, true, true));
}

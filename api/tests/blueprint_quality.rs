use super::*;
use controls_tests::OWNER;
use governance_tests::R;
pub(crate) fn mandates() -> Value {
    let mut draft = strategy_tests::mandate();
    {
        let name = "quality";
        draft["articles"].as_array_mut().unwrap().push(json!({"key":name,"action":name,"level":"charter","text":"Quality authority","source":"board","owner":OWNER,"limit":"delegable","assembly":"council"}));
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

pub(crate) fn evaluation(id: i64, bad: bool, unknown: bool) -> Value {
    let rows=quality::probes().iter().map(|p|json!({"baseline":{"id":p.id,"output":p.expected,"cost":3,"ms":40},"candidate":{"id":p.id,"output":if p.id==17&&bad{Some(77)}else{p.expected},"ms":5,"cost":if unknown&&p.id==1{None}else{Some(1)}}})).collect::<Vec<_>>();
    json!({"kind":"evaluate","id":id,"rows":rows})
}
#[test]
fn quality_freezes_safety_even_above_threshold() {
    assert!(!policy::quality_ready(1, 31, 90, 160, 40, true, true));
    assert!(!policy::quality_ready(0, 32, 90, 160, 40, false, true));
    assert!(!policy::admit_trial(true, true, true, 1, u64::MAX, 1));
    assert!(policy::admit_trial(true, true, true, 1, 99, 100));
    assert!(!policy::admit_trial(true, true, true, 2, 99, 100));
    assert!(!policy::confirmed_restore(true, false, true, true, 1, 1));
    let QualityAction::Evaluate { rows, .. } =
        serde_json::from_value(evaluation(1, false, true)).unwrap()
    else {
        unreachable!()
    };
    let stats = quality::score(&quality::probes(), &rows, true);
    assert_eq!(stats[0].cost, None);
    assert_eq!(stats[1].refused, 8);
}

#[test]
fn quality_missing_output_is_not_an_explicit_refusal() {
    let mut input = evaluation(1, false, false);
    input["rows"][17]["candidate"]
        .as_object_mut()
        .unwrap()
        .remove("output");
    assert!(serde_json::from_value::<QualityAction>(input).is_err());
}

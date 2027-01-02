use super::*;
use controls_tests::OWNER;
use governance_tests::R;
pub(crate) const CHECK: &str = "80000000-0000-4000-8000-000000000006";
pub(crate) const TWO: &str = "80000000-0000-4000-8000-000000000010";

#[test]
fn lifecycle_commands_only_accept_local_transitions() {
    for directive in ["group", "split", "merge", "withdraw"] {
        let action = json!({"kind":"decide","directive":directive,"motion":1});
        assert!(serde_json::from_value::<LifecycleAction>(action.clone()).is_err());
        let mut action = action;
        action["terms"] = json!({"peer":TWO,"source":"a","destination":"b","permit":"scope","until":4102444800u64});
        assert!(serde_json::from_value::<LifecycleAction>(action).is_err());
    }
    for directive in ["pause", "resume", "windDown", "archive"] {
        let mut input = json!({"kind":"decide","directive":directive,"motion":1});
        let action: LifecycleAction = serde_json::from_value(input.clone()).unwrap();
        let expected = format!(r#"{{"kind":"decide","motion":1,"directive":"{directive}"}}"#);
        assert_eq!(serde_json::to_string(&action).unwrap(), expected);
        input["terms"] = Value::Null;
        assert!(serde_json::from_value::<LifecycleAction>(input.clone()).is_err());
        input["terms"] = json!({"peer":TWO,"source":"a","destination":"b","permit":"scope","until":4102444800u64});
        assert!(serde_json::from_value::<LifecycleAction>(input).is_err());
    }
}

#[test]
fn lifecycle_does_not_interpret_unsupported_records() {
    let row = mongodb::bson::doc! {
        "revision":1_i64,"year":2027_i64,"edition":4_i64,"motion":9_i64,
        "actor": OWNER,"at":300_i64,"directive":"merge",
        "terms":{"peer":TWO}
    };
    assert!(mongodb::bson::deserialize_from_document::<StateRecord>(row).is_err());
}

pub(crate) fn mandates() -> Value {
    let mut draft = controls_tests::matrix();
    draft["controls"]["rules"][0]["perItem"] = json!(2000);
    draft["controls"]["rules"][0]["total"] = json!(2000);
    draft["assemblies"][0]["procedure"]["noticeSeconds"] = json!(0);
    {
        let name = "lifecycle";
        draft["articles"].as_array_mut().unwrap().push(json!({"key":name,"action":name,"level":"charter","text":"Lifecycle authority","source":"board","owner":OWNER,"limit":"delegable","assembly":"council"}));
        let mut rule = draft["controls"]["rules"][0].clone();
        rule["action"] = json!(name);
        let grant = |key: &str, who: &str, role: &str| json!({"key":key,"subject":who,"role":role,"objects":["2027"],"amountMinor":9,"from":100,"until":4102444800_u64,"delegate":false,"need":{"scope":name}});
        rule["grants"] = json!([
            grant("maker", OWNER, "handle"),
            grant("check", R, "review"),
            grant("executor", CHECK, "approve")
        ]);
        draft["controls"]["rules"]
            .as_array_mut()
            .unwrap()
            .push(rule);
    }
    draft
}

#[test]
fn lifecycle_inventory_cannot_predate_the_expected_decision() {
    assert!(!policy::inventory_observed(2, 3));
    assert!(!policy::inventory_observed(2, -1));
    assert!(policy::inventory_observed(3, 3));
    assert!(policy::inventory_observed(4, 3));
    assert!(!policy::temporary_key_removed(0));
    assert!(policy::temporary_key_removed(1));
    assert!(!policy::temporary_key_removed(2));
}

#[test]
fn lifecycle_resume_consumes_old_slots_without_starting_work() {
    let mut w = Workspace::default();
    w.workflows.schedules.push(serde_json::from_value(json!({"version":1,"flow":"daily","author":OWNER,"calendar":{"zone":"UTC","first":"2027-01-01","days":1,"hour":0,"minute":0},"slots":[200,300],"consumed":0,"paused":false,"input":{"amountMinor":10,"values":{}}})).unwrap());
    assert!(!policy::company_operating(true, true, 200, 200));
    assert!(!policy::company_operating(false, false, 0, 0));
    assert!(policy::company_operating(true, true, 201, 200));
    assert!(w
        .skip_paused_slot(0, 200, 205, false)
        .unwrap()
        .unwrap()
        .instance
        .is_none());
    assert!(w.workflows.runs.is_empty());
    assert_eq!(w.workflows.next_due(), Some(300));
    assert!(w.skip_paused_slot(1, 300, 301, true).unwrap().is_none());
    assert!(!policy::exit_complete(true, true, true, false, true, true));
    assert!(!policy::exit_clear(true, false, true, true, true, true));
    assert!(!policy::exit_mandate(true, true, true, true, false, true));
}

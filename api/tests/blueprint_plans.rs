use super::*;
use crate::blueprint::tests::graph;

pub(crate) fn proposal(mode: &str, base: Option<i64>, instruction: Option<&str>) -> Value {
    json!({"kind":"requestPlan","request":{"mode":mode,"synthetic":true,"base":base,"instruction":instruction,
        "input":{"mission":"为三类客户提供咨询","product":"咨询报告","customers":"企业、学校、社区"}}})
}

fn command(revision: i64, change: Value) -> Command {
    serde_json::from_value(json!({"expectedRevision":revision,"change":change})).unwrap()
}

#[test]
fn unsupported_inputs_cannot_create_a_version_or_claim_model_authorship() {
    let mut workspace = Workspace::default();
    for (mode, base, note) in [
        ("dialogue", None, Some("增加复核")),
        ("template", None, None),
        ("blank", Some(5), None),
    ] {
        assert!(workspace
            .apply("a", command(0, proposal(mode, base, note)))
            .is_err());
    }
    let mut bad = proposal("blank", None, None);
    bad["request"]["input"]["field name"] = json!("invalid identifier");
    assert!(matches!(
        workspace.apply("a", command(0, bad)),
        Err(Failure::Invalid(_))
    ));
    let mut forged = proposal("blank", None, None);
    forged["request"]["answer"] = json!({"model":"fabricated"});
    assert!(serde_json::from_value::<Change>(forged).is_err());
    assert!(workspace.versions.is_empty());
    assert_eq!(workspace.revision, 0);
}

const CLAIM: &str = "0123456789abcdef01234567";
pub(crate) fn answer(id: i64) -> Value {
    json!({"kind":"completePlan","id":id,"claim":CLAIM,"model":"test-fixture",
    "usage":{"turns":1,"tools":0,"inputTokens":1,"outputTokens":1},"outline":{
        "definition":graph(), "sampleJson":json!({"object":"brief","values":{"title":"合成样例"}}).to_string(),
        "assumptions":["成本待验证"]
    }})
}
fn generate(w: &mut Workspace, author: &str, change: Value) -> i64 {
    let id = w
        .apply(author, command(w.revision, change))
        .unwrap()
        .revision;
    assert!(w.work("other", id).is_err());
    let claim = json!({"kind":"claimPlan","id":id,"claim":CLAIM});
    assert!(w
        .apply("other", command(w.revision, claim.clone()))
        .is_err());
    w.apply(author, command(w.revision, claim.clone())).unwrap();
    assert!(matches!(
        w.apply(author, command(w.revision, claim)),
        Err(Failure::Conflict("plan_claimed"))
    ));
    let before = serde_json::to_value(&w).unwrap();
    let mut invalid = answer(id);
    invalid["outline"]["definition"]["objects"] = json!([]);
    assert!(w.apply(author, command(w.revision, invalid)).is_err());
    for sample in [
        "{",
        r#"{"object":"brief","values":{}}"#,
        r#"{"object":"other","values":{"title":"X"}}"#,
    ] {
        let mut invalid = answer(id);
        invalid["outline"]["sampleJson"] = json!(sample);
        assert!(matches!(
            w.apply(author, command(w.revision, invalid)),
            Err(Failure::Invalid(_))
        ));
    }
    let mut invalid = answer(id);
    invalid["claim"] = json!("not mine");
    assert!(w.apply(author, command(w.revision, invalid)).is_err());
    assert_eq!(serde_json::to_value(&w).unwrap(), before);
    let version = w
        .apply(author, command(w.revision, answer(id)))
        .unwrap()
        .revision;
    assert_eq!(w.work(author, id).unwrap().job.result, Some(version));
    assert!(w.apply(author, command(w.revision, answer(id))).is_err());
    version
}

#[test]
fn three_paths_preserve_the_seed_and_trace_dialogue_and_edits() {
    let mut w = Workspace::default();
    generate(&mut w, "a", proposal("blank", None, None));
    let seed = serde_json::to_value(w.version(3).unwrap()).unwrap();
    w.apply(
        "b",
        command(3, json!({"kind":"draft","definition":graph()})),
    )
    .unwrap();
    generate(&mut w, "a", proposal("template", Some(4), None));
    let template = w.version(7).unwrap();
    assert_eq!(template.definition.objects.len(), 1);
    assert_eq!(template.definition.objects[0].key, "brief");
    generate(&mut w, "c", proposal("dialogue", Some(7), Some("增加复核")));
    let revised = w.version(10).unwrap();
    assert_eq!(revised.author, "c");
    let plan = revised.plan.as_ref().unwrap();
    assert_eq!(plan.request.base, Some(7));
    assert_eq!(plan.outline.definition, revised.definition);
    assert_eq!(plan.request.input["customers"], "企业、学校、社区");
    assert_eq!(plan.model, "test-fixture");
    assert_eq!(revised.definition.objects.len(), 1);
    let mut edit = serde_json::to_value(&revised.definition).unwrap();
    edit["objects"][0]["label"] = json!("人工调整");
    w.apply(
        "editor",
        command(10, json!({"kind":"edit","base":10,"definition":edit})),
    )
    .unwrap();
    assert_eq!(w.version(11).unwrap().parent, Some(10));
    assert_eq!(
        w.version(11).unwrap().plan.as_ref().unwrap().request.base,
        Some(7)
    );
    w.apply(
        "publisher",
        command(11, json!({"kind":"publish","draft":11})),
    )
    .unwrap();
    assert_eq!(
        w.published().unwrap().definition.objects[0].label,
        "人工调整"
    );
    assert_eq!(serde_json::to_value(w.version(3).unwrap()).unwrap(), seed);
    let mut invalid = answer(1);
    invalid["outline"]["purchase"] = json!(true);
    assert!(serde_json::from_value::<Change>(invalid).is_err());
    let before = serde_json::to_value(&w).unwrap();
    assert!(w
        .apply("c", command(12, proposal("dialogue", Some(12), Some(""))))
        .is_err());
    assert_eq!(serde_json::to_value(&w).unwrap(), before);
}

#[test]
fn stale_claim_changed_source_and_manual_revisions_cannot_overwrite_history() {
    let mut w = Workspace::default();
    let mut req = proposal("blank", None, None);
    req["request"]["synthetic"] = json!(false);
    assert!(w.apply("a", command(0, req)).is_err());
    let first = generate(&mut w, "a", proposal("blank", None, None));
    let before = serde_json::to_value(w.version(first).unwrap()).unwrap();
    let mut revised = before["plan"]["outline"].clone();
    revised["assumptions"] = json!(["人工填写的假设"]);
    revised["definition"]["objects"][0]["states"][1]["terminal"] = json!(false);
    revised["definition"]["objects"][0]["states"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"checked","terminal":true}));
    revised["definition"]["objects"][0]["transitions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"verify","from":"delivered","to":"checked","when":{"kind":"always"}}));
    w.apply(
        "b",
        command(
            3,
            json!({"kind":"revisePlan","base":first,"outline":revised}),
        ),
    )
    .unwrap();
    let edited = w.version(4).unwrap();
    assert_eq!(edited.author, "b");
    assert_eq!(edited.parent, Some(first));
    assert_eq!(edited.definition.objects[0].transitions.len(), 2);
    assert_eq!(edited.plan.as_ref().unwrap().generator, "a");
    assert_eq!(
        edited.plan.as_ref().unwrap().outline.assumptions,
        ["人工填写的假设"]
    );
    assert_eq!(
        serde_json::to_value(w.version(first).unwrap()).unwrap(),
        before
    );
    let bad = json!({"kind":"edit","base":4,"definition":before["definition"]});
    assert!(matches!(
        w.apply("a", command(4, bad)),
        Err(Failure::Conflict("plan_object_changed"))
    ));
    w.apply("a", command(4, proposal("template", Some(4), None)))
        .unwrap();
    assert_eq!(
        serde_json::to_value(w.clone().snapshot("a")).unwrap()["pendingPlans"],
        json!([5])
    );
    assert_eq!(
        serde_json::to_value(w.clone().snapshot("b")).unwrap()["pendingPlans"],
        json!([])
    );
    w.apply(
        "a",
        command(5, json!({"kind":"claimPlan","id":5,"claim":CLAIM})),
    )
    .unwrap();
    let mut tool = answer(5);
    tool["usage"]["tools"] = json!(1);
    assert!(matches!(
        w.apply("a", command(6, tool)),
        Err(Failure::Invalid(_))
    ));
    w.apply("b", command(6, json!({"kind":"publish","draft":4})))
        .unwrap();
    let saved = serde_json::to_value(&w).unwrap();
    assert!(matches!(
        w.apply("a", command(7, answer(5))),
        Err(Failure::Conflict("plan_changed"))
    ));
    assert_eq!(serde_json::to_value(&w).unwrap(), saved);
}

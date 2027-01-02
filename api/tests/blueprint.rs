use super::*;
use crate::store::Store;
use axum::{
    body::{to_bytes, Body},
    http::Request,
};
use tower::ServiceExt;

fn snapshot(workspace: &Workspace) -> Value {
    serde_json::to_value(workspace.clone().snapshot("a")).unwrap()
}

pub(crate) fn graph() -> Value {
    json!({
        "objects": [{
            "key":"brief","label":"运营简报","initial":"proposed",
            "fields":[
                {"key":"title","label":"标题","required":true,"fieldType":{"kind":"text"}},
                {"key":"parent","label":"原稿","required":false,"fieldType":{"kind":"reference","object":"brief"}}
            ],
            "states":[{"key":"proposed","terminal":false},{"key":"delivered","terminal":true}],
            "transitions":[{"key":"review","from":"proposed","to":"delivered","when":{"kind":"fieldPresent","field":"title"}}]
        }],
        "edges":[
            {"key":"quotes","from":"brief","to":"brief","maxTargets":2},
            {"key":"replaces","from":"brief","to":"brief","maxTargets":1}
        ],
        "views":[{"key":"pipeline","object":"brief","columns":["title"],"countByState":true}]
    })
}

fn draft(expected: i64, graph: Value) -> Command {
    serde_json::from_value(
        json!({"expectedRevision":expected,"change":{"kind":"draft","definition":graph}}),
    )
    .unwrap()
}

fn publish(expected: i64) -> Command {
    Command {
        expected_revision: expected,
        change: Change::Publish { draft: expected },
    }
}

fn entry(expected: i64, version: i64, title: &str) -> Command {
    serde_json::from_value(json!({"expectedRevision":expected,"change":{
        "kind":"create","version":version,"record":{"object":"brief","values":{"title":title}}
    }}))
    .unwrap()
}

#[test]
fn typed_transition_rules_require_every_field_on_the_original_publication() {
    let mut definition = graph();
    definition["objects"][0]["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "key":"stage","label":"Stage","required":false,
            "fieldType":{"kind":"choice","options":["green","amber","red"]}
        }));
    definition["objects"][0]["fields"][0]["required"] = json!(false);
    let rule = json!({"kind":"choiceIn","field":"stage","options":["green","amber"]});
    let present = json!({"kind":"fieldPresent","field":"title"});
    let path = "/objects/0/transitions/0/when";
    *definition.pointer_mut(path).unwrap() = json!({"kind":"allOf","rules":[present,rule]});
    let mut w = Workspace::default();
    for bad in [
        json!([]),
        json!([rule, rule]),
        json!([{"kind":"fieldPresent","field":"other"}]),
        json!([{"kind":"choiceIn","field":"title","options":["green"]}]),
        json!([{"kind":"choiceIn","field":"stage","options":[]}]),
        json!([{"kind":"choiceIn","field":"stage","options":["red","red"]}]),
        json!([{"kind":"choiceIn","field":"stage","options":["unknown"]}]),
    ] {
        let mut broken = definition.clone();
        broken.pointer_mut(path).unwrap()["rules"] = bad;
        let Err(Failure::Invalid(errors)) = w.apply("a", draft(0, broken)) else {
            panic!()
        };
        assert!(errors.contains(&issue(path, "invalid_transition")));
        assert_eq!(w.revision, 0);
    }
    for bad in [
        json!({"kind":"always"}),
        json!({"kind":"allOf","rules":[present]}),
        json!({"kind":"fieldPresent","field":"title","code":"true"}),
        json!({"kind":"choiceIn","field":"stage","options":[true]}),
    ] {
        let mut broken = definition.clone();
        broken.pointer_mut(path).unwrap()["rules"] = json!([bad]);
        assert!(serde_json::from_value::<Definition>(broken).is_err());
    }
    w.apply("a", draft(0, definition.clone())).unwrap();
    w.apply("a", publish(1)).unwrap();
    let mut pending = Vec::new();
    for (values, allowed) in [
        (json!({"stage":"green","title":"A"}), true),
        (json!({"stage":"amber","title":"B"}), true),
        (json!({"stage":"red","title":"C"}), false),
        (json!({"stage":"green"}), false),
        (json!({"title":"D"}), false),
    ] {
        let record = json!({"object":"brief","values":values});
        let pre: Scenario = serde_json::from_value(json!({"definition":definition,"sample":record,
            "budgetMinor":1,"estimatedMinor":1,"stepLimit":2}))
        .unwrap();
        let result = preview::simulate(pre).unwrap();
        assert_eq!(
            result.status,
            if allowed { "completed" } else { "rejected" }
        );
        let cmd: Command = serde_json::from_value(json!({"expectedRevision":w.revision,
            "change":{"kind":"create","version":2,"record":record}}))
        .unwrap();
        pending.push((w.apply("a", cmd).unwrap().instance.unwrap(), allowed));
    }
    definition.pointer_mut(path).unwrap()["rules"][1]["options"] = json!(["red"]);
    w.apply("a", draft(w.revision, definition)).unwrap();
    w.apply("a", publish(w.revision)).unwrap();
    let mut w: Workspace =
        mongodb::bson::deserialize_from_document(mongodb::bson::serialize_to_document(&w).unwrap())
            .unwrap();
    for (id, allowed) in pending {
        let before = snapshot(&w);
        let result = w.apply(
            "a",
            Command {
                expected_revision: w.revision,
                change: Change::Advance {
                    id,
                    transition: "review".into(),
                },
            },
        );
        if allowed {
            assert_eq!(result.unwrap().version, 2);
        } else {
            assert!(matches!(result, Err(Failure::Invalid(_))));
            assert_eq!(snapshot(&w), before);
        }
    }
}

#[test]
fn reference_state_requires_the_current_unique_target_in_the_same_publication() {
    let mut d = graph();
    let mut source = d["objects"][0].clone();
    source["key"] = json!("source");
    source["fields"] = json!([source["fields"][0]]);
    source["states"][1]["terminal"] = json!(false);
    source["states"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"removed","terminal":true}));
    source["transitions"].as_array_mut().unwrap().push(json!({
        "key":"withdraw","from":"delivered","to":"removed","when":{"kind":"always"}
    }));
    d["objects"].as_array_mut().unwrap().push(source);
    d["objects"][0]["fields"][1]["fieldType"]["object"] = json!("source");
    let path = "/objects/0/transitions/0/when";
    let check = json!({"kind":"referenceStateIn","field":"parent","states":["delivered"]});
    *d.pointer_mut(path).unwrap() = json!({"kind":"allOf","rules":[check]});
    let mut dependent = d["objects"][0].clone();
    dependent["key"] = json!("dependent");
    dependent["fields"][1]["fieldType"]["object"] = json!("brief");
    dependent["transitions"][0]["when"]["rules"][0]["recheckEntry"] = json!(true);
    d["objects"].as_array_mut().unwrap().push(dependent);
    let mut w = Workspace::default();
    for (field, states) in [
        ("title", json!(["delivered"])),
        ("parent", json!([])),
        ("parent", json!(["delivered", "delivered"])),
        ("parent", json!(["unknown"])),
    ] {
        let mut invalid = d.clone();
        let rule = &mut invalid.pointer_mut(path).unwrap()["rules"][0];
        rule["field"] = json!(field);
        rule["states"] = states;
        let Err(Failure::Invalid(problems)) = w.apply("a", draft(0, invalid)) else {
            panic!()
        };
        assert!(problems.contains(&issue(path, "invalid_transition")));
    }
    w.apply("a", draft(0, d.clone())).unwrap();
    w.apply("a", publish(1)).unwrap();
    let create = |w: &mut Workspace, record: Value| {
        let cmd = serde_json::from_value(json!({"expectedRevision":w.revision,
            "change":{"kind":"create","version":2,"record":record}}))
        .unwrap();
        w.apply("a", cmd).unwrap().instance.unwrap()
    };
    let root = create(&mut w, json!({"object":"source","values":{"title":"A"}}));
    let record = json!({"object":"brief","values":{"title":"B","parent":root}});
    let sample = serde_json::from_value(json!({"definition":d,"sample":record,
        "budgetMinor":1,"estimatedMinor":1,"stepLimit":2}))
    .unwrap();
    let preview = preview::simulate(sample).unwrap();
    assert_eq!(preview.status, "rejected");
    assert_eq!(preview.problems[0].code, "missing_sample_target");
    let first = create(&mut w, record.clone());
    let second = create(&mut w, record);
    let absent = create(&mut w, json!({"object":"brief","values":{"title":"C"}}));
    let advance = |w: &mut Workspace, id: &str, name: &str| {
        w.apply(
            "a",
            Command {
                expected_revision: w.revision,
                change: Change::Advance {
                    id: id.into(),
                    transition: name.into(),
                },
            },
        )
    };
    let rejected = |w: &mut Workspace, id: &str| {
        let before = snapshot(w);
        assert!(matches!(advance(w, id, "review"), Err(Failure::Invalid(_))));
        assert_eq!(snapshot(w), before);
    };
    rejected(&mut w, &absent);
    rejected(&mut w, &first);
    advance(&mut w, &root, "review").unwrap();
    let mut w: Workspace =
        mongodb::bson::deserialize_from_document(mongodb::bson::serialize_to_document(&w).unwrap())
            .unwrap();
    for fault in ["missing", "duplicate", "paused", "version", "object"] {
        let mut broken = w.clone();
        match fault {
            "missing" => {
                broken.instances.remove(0);
            }
            "duplicate" => broken.instances.push(broken.instances[0].clone()),
            "paused" => broken.templates.paused.push(root.clone()),
            "version" => broken.instances[0].version += 1,
            "object" => broken.instances[0].record.object = "brief".into(),
            _ => unreachable!(),
        }
        rejected(&mut broken, &first);
    }
    advance(&mut w, &first, "review").unwrap();
    let last = create(
        &mut w,
        json!({"object":"dependent","values":{"title":"D","parent":first}}),
    );
    advance(&mut w.clone(), &last, "review").unwrap();
    for fault in ["missing", "step", "state", "paused"] {
        let mut broken = w.clone();
        match fault {
            "missing" => broken.instances[1].history.clear(),
            "step" => broken.instances[1].history[0].transition = "other".into(),
            "state" => broken.instances[1].history[0].state = "other".into(),
            "paused" => broken.templates.paused.push(root.clone()),
            _ => unreachable!(),
        }
        rejected(&mut broken, &last);
    }
    advance(&mut w, &root, "withdraw").unwrap();
    rejected(&mut w, &second);
    rejected(&mut w, &last);
    assert_eq!(w.instances[1].state, "delivered");
    assert_eq!(w.instances[1].history.len(), 1);
}

#[test]
fn invalid_graphs_report_the_offending_positions_before_any_publication() {
    let mut model = graph();
    model["objects"] = json!([]);
    let mut w = Workspace::default();
    let Err(Failure::Invalid(problems)) = w.apply("owner", draft(0, model)) else {
        panic!()
    };
    assert!(problems.contains(&issue("/objects", "empty_graph")));
    let mut model = graph();
    model["edges"][1]["key"] = json!("quotes");
    model["edges"][1]["to"] = json!("missing");
    model["objects"][0]["transitions"][0]["when"]["field"] = json!("absent");
    let Err(Failure::Invalid(problems)) = w.apply("owner", draft(0, model)) else {
        panic!()
    };
    for problem in [
        issue("/edges/1/key", "duplicate_identifier"),
        issue("/edges/1/to", "unknown_object"),
        issue("/objects/0/transitions/0/when", "invalid_transition"),
    ] {
        assert!(problems.contains(&problem), "{problems:?}");
    }
    let mut invalid = graph();
    invalid["objects"][0]["transitions"][0]["when"] = json!({"kind":"script","source":"test"});
    let bytes = Bytes::from(
        json!({"expectedRevision":0,"change":{"kind":"import","definition":invalid}}).to_string(),
    );
    let mut h = HeaderMap::new();
    h.insert("content-type", "application/json".parse().unwrap());
    let Err(Failure::Invalid(problems)) = parse::<Command>(&h, &bytes) else {
        panic!()
    };
    assert_eq!(
        problems[0].path,
        "/change/definition/objects/0/transitions/0/when/kind"
    );
    assert_eq!(w.revision, 0);
    assert!(w.versions.is_empty());
}

#[test]
fn import_rejects_identity_history_and_code_even_on_parameterless_variants() {
    let mut headers = HeaderMap::new();
    headers.insert("content-type", "application/json".parse().unwrap());
    for (pointer, extra, value) in [
        ("", "accounts", json!([{"id":"private"}])),
        ("", "credentials", json!({"token":"fake"})),
        ("", "instances", json!([{"title":"customer"}])),
        ("/objects/0", "history", json!([{"state":"approved"}])),
        (
            "/objects/0/fields/0/fieldType",
            "customers",
            json!(["private"]),
        ),
        ("/objects/0/transitions/0/when", "script", json!("anything")),
    ] {
        let mut definition = graph();
        definition["objects"][0]["transitions"][0]["when"] = json!({"kind":"always"});
        definition.pointer_mut(pointer).unwrap()[extra] = value;
        let input =
            json!({"expectedRevision":0,"change":{"kind":"import","definition":definition}});
        let result = parse::<Command>(&headers, &Bytes::from(input.to_string()));
        assert!(
            matches!(result, Err(Failure::Invalid(_))),
            "{pointer}/{extra}"
        );
    }
}

#[test]
fn required_and_unknown_values_and_duplicate_or_excess_links_are_rejected_together() {
    let model = serde_json::from_value(graph()).unwrap();
    let a = instance_id();
    let b = instance_id();
    let input = serde_json::from_value(json!({"object":"brief","values":{"a/b~":true},"links":[
        {"edge":"quotes","target":a},{"edge":"quotes","target":a},
        {"edge":"replaces","target":a},{"edge":"replaces","target":b},
        {"edge":"unknown","target":b}
    ]}))
    .unwrap();
    assert_eq!(
        record(&model, &input).unwrap_err(),
        vec![
            issue("/values/a~1b~0", "unknown_field"),
            issue("/values/title", "required_field"),
            issue("/links/1", "invalid_edge_target"),
            issue("/links/3", "invalid_edge_target"),
            issue("/links/4/edge", "unknown_edge"),
        ]
    );
}

#[test]
fn publication_requires_the_latest_draft_and_never_rewrites_version_lineage() {
    let mut workspace = Workspace::default();
    assert!(matches!(
        workspace.apply("author", entry(0, 0, "first")),
        Err(Failure::Conflict("not_published"))
    ));
    workspace.apply("first", draft(0, graph())).unwrap();
    let mut revised = graph();
    revised["objects"][0]["label"] = json!("别名");
    workspace
        .apply("second", draft(1, revised.clone()))
        .unwrap();
    let before = snapshot(&workspace);
    let stale = Command {
        expected_revision: 2,
        change: Change::Publish { draft: 1 },
    };
    assert!(matches!(
        workspace.apply("third", stale),
        Err(Failure::Conflict("draft_changed"))
    ));
    assert_eq!(snapshot(&workspace), before);
    let receipt = workspace.apply("third", publish(2)).unwrap();
    assert_eq!(receipt.version, 3);
    assert_eq!(workspace.versions[0].author, "first");
    assert_eq!(workspace.versions[1].author, "second");
    let publication = workspace.published().unwrap();
    assert_eq!(publication.author, "third");
    assert_eq!(publication.draft, Some(2));
    assert_eq!(publication.namespace, workspace.versions[1].namespace);
    assert_eq!(
        serde_json::to_value(&publication.definition).unwrap(),
        revised
    );
    let before = snapshot(&workspace);
    assert!(matches!(
        workspace.apply("fourth", publish(3)),
        Err(Failure::Conflict("draft_changed"))
    ));
    assert_eq!(snapshot(&workspace), before);
}

#[test]
fn each_field_kind_accepts_canonical_values_and_locates_invalid_data() {
    let mut model = graph();
    model["objects"][0]["fields"] = json!([
        {"key":"title","label":"Title","required":true,"fieldType":{"kind":"text"}},
        {"key":"cost","label":"Cost","required":true,"fieldType":{"kind":"money","currency":"CNY"}},
        {"key":"at","label":"At","required":true,"fieldType":{"kind":"dateTime"}},
        {"key":"tier","label":"Tier","required":true,"fieldType":{"kind":"choice","options":["a","b"]}},
        {"key":"name","label":"Name","required":true,"fieldType":{"kind":"localized","languages":["en","zh"]}},
        {"key":"parent","label":"Parent","required":true,"fieldType":{"kind":"reference","object":"brief"}},
        {"key":"file","label":"File","required":true,"fieldType":{"kind":"attachment","media":["text/plain"],"maxBytes":8}}
    ]);
    let model: Definition = serde_json::from_value(model).unwrap();
    assert!(validate(&model).is_empty());
    let valid = json!({"object":"brief","values":{
        "title":"Synthetic","cost":{"currency":"CNY","minor":"10000000000000000000"},
        "at":"2026-11-30T10:10:00+08:00","tier":"b","name":{"en":"Brief","zh":"简报"},
        "parent":"0123456789abcdef01234567","file":{"media":"text/plain","text":"sample"}
    }});
    let input = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(record(&model, &input).unwrap().1.len(), 1);
    for (key, value) in [
        ("cost", json!({"currency":"USD","minor":"1"})),
        ("cost", json!({"currency":"CNY","minor":"1.5"})),
        ("cost", json!({"currency":"CNY","minor":1.1})),
        ("at", json!("2026-11-30T10:10:00")),
        ("at", json!("2026-02-30T10:00:00Z")),
        ("tier", json!("c")),
        ("title", json!(" ")),
        ("name", json!({"en":"Brief"})),
        ("parent", json!("foreign")),
        ("file", json!({"media":"text/html","text":"bad"})),
        ("file", json!({"media":"text/plain","text":"123456789"})),
        ("file", json!({"media":"text/plain","text":"三字长"})),
        ("file", json!({"media":"text/plain","text":"a\0b"})),
        (
            "file",
            json!({"media":"text/plain","text":"ok","url":"https://example.com"}),
        ),
    ] {
        let mut data = valid.clone();
        data["values"][key] = value;
        let errors = record(&model, &serde_json::from_value(data).unwrap()).unwrap_err();
        assert_eq!(errors[0].path, format!("/values/{key}"));
    }
}

#[test]
fn published_snapshot_survives_rejected_edits_and_old_instances_finish_on_the_old_graph() {
    let mut w = Workspace::default();
    w.apply("owner", draft(0, graph())).unwrap();
    w.apply("owner", publish(1)).unwrap();
    let first = w
        .apply("owner", entry(2, 2, "private"))
        .unwrap()
        .instance
        .unwrap();
    assert_eq!(snapshot(&w)["views"][0]["counts"]["proposed"], 1);
    let before = snapshot(&w);
    assert!(matches!(
        w.apply("owner", draft(2, graph())),
        Err(Failure::Conflict(_))
    ));
    assert!(matches!(
        w.apply("owner", entry(3, 2, "")),
        Err(Failure::Invalid(_))
    ));
    assert_eq!(snapshot(&w), before);
    let mut next = graph();
    next["objects"][0]["states"][1]["key"] = json!("archived");
    next["objects"][0]["transitions"][0]["to"] = json!("archived");
    w.apply("owner", draft(3, next)).unwrap();
    assert_eq!(w.published().unwrap().revision, 2);
    w.apply("owner", publish(4)).unwrap();
    assert!(matches!(
        w.apply("owner", entry(5, 2, "stale")),
        Err(Failure::Conflict(_))
    ));
    let change = Change::Advance {
        id: first,
        transition: "review".into(),
    };
    w.apply(
        "owner",
        Command {
            expected_revision: 5,
            change: change.clone(),
        },
    )
    .unwrap();
    assert_eq!(w.instances[0].state, "delivered");
    assert!(w
        .apply(
            "owner",
            Command {
                expected_revision: 6,
                change
            }
        )
        .is_err());
    let second = w
        .apply("owner", entry(6, 5, "new"))
        .unwrap()
        .instance
        .unwrap();
    w.apply(
        "owner",
        Command {
            expected_revision: 7,
            change: Change::Advance {
                id: second,
                transition: "review".into(),
            },
        },
    )
    .unwrap();
    assert_eq!(w.instances[1].state, "archived");
    assert_eq!(snapshot(&w)["views"][0]["counts"], json!({"archived":1}));
}

pub(crate) fn scenario() -> Value {
    json!({"definition":graph(),"sample":{"object":"brief","values":{"title":"synthetic"}},
        "budgetMinor":500,"estimatedMinor":500,"reviewer":"independent","qualification":true,
        "requestedPermissions":["read"],"allowedPermissions":["read"],"stepLimit":3})
}

#[test]
fn simulation_rejects_unrepresentable_costs_and_invalid_limits_at_the_input() {
    for (key, value) in [
        ("budgetMinor", json!(9_007_199_254_740_992u64)),
        ("estimatedMinor", json!(9_007_199_254_740_992u64)),
        ("stepLimit", json!(0)),
        ("stepLimit", json!(65)),
    ] {
        let mut input = scenario();
        input[key] = value;
        let Err(Failure::Invalid(problems)) =
            preview::simulate(serde_json::from_value(input).unwrap())
        else {
            panic!("{key}")
        };
        assert_eq!(problems[0].path, format!("/{key}"));
    }
}

#[test]
fn simulation_replays_without_writes_and_reports_resource_or_step_boundaries() {
    let run = |input| {
        serde_json::to_value(preview::simulate(serde_json::from_value(input).unwrap()).unwrap())
            .unwrap()
    };
    let ok = run(scenario());
    assert_eq!(ok, run(scenario()));
    println!("blueprint completed {ok}");
    assert_eq!(ok["status"], "completed");
    assert_eq!(ok["trace"], json!(["proposed", "delivered"]));
    for (field, value, code) in [
        ("estimatedMinor", json!(501), "over_budget"),
        ("estimatedMinor", Value::Null, "cost_unknown"),
        ("reviewer", Value::Null, "reviewer_missing"),
        ("qualification", json!(false), "qualification_missing"),
        ("requestedPermissions", json!(["send"]), "scope_too_broad"),
    ] {
        let mut input = scenario();
        input[field] = value;
        let rejected = run(input.clone());
        assert_eq!(rejected, run(input));
        assert_eq!(rejected["status"], "rejected");
        assert_eq!(rejected["problems"][0]["code"], code);
        assert_eq!(rejected["problems"][0]["path"], format!("/{field}"));
    }
    let mut input = scenario();
    input["definition"]["objects"][0]["transitions"]
        .as_array_mut()
        .unwrap()
        .insert(
            0,
            json!({"key":"wait","from":"proposed","to":"proposed","when":{"kind":"always"}}),
        );
    let timeout = run(input.clone());
    assert_eq!(timeout["status"], "timeout");
    assert_eq!(timeout["trace"].as_array().unwrap().len(), 4);
    assert_eq!(timeout, run(input));
    println!("blueprint timeout {timeout}");
}

#[tokio::test]
async fn nyxid_catalog_and_router_expose_the_same_protected_blueprint_operations() {
    let config: Value = serde_json::from_str(include_str!("../../app.config.json")).unwrap();
    let app = crate::Application::new(config, &crate::Settings::new())
        .await
        .unwrap();
    let routes = crate::router(app).await.unwrap();
    let response = routes
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/nyxid/openapi.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let spec: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap();
    let root = "/api/v1/companies/{organization}/blueprint";
    assert_eq!(
        spec["paths"][root]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["$ref"],
        "#/components/schemas/BlueprintSnapshot"
    );
    assert!(
        spec["components"]["schemas"]["BlueprintSnapshot"]["properties"]["operations"].is_null()
    );
    // The subscription and regulated-service steps must never share an OpenAPI definition.
    let schemas = &spec["components"]["schemas"];
    assert!(schemas["ServiceStep"]["oneOf"].is_array());
    assert!(schemas["RegulatedStep"]["enum"]
        .as_array()
        .unwrap()
        .contains(&json!("withdraw")));
    assert!(schemas["ServiceEvent"]["properties"]["step"].is_object());
    assert!(schemas["RegulatedEvent"]["properties"]["operation"].is_object());
    for (tail, method, operation) in [
        ("", "get", "getOrbitBlueprint"),
        ("", "post", "commitOrbitBlueprint"),
        ("/preview", "post", "previewOrbitBlueprint"),
        ("/flows/preview", "post", "previewOrbitFlow"),
        ("/desk", "get", "getOrbitDesk"),
        ("/software", "post", "commitOrbitSoftware"),
        ("/software/{order}", "get", "getOrbitSoftware"),
        ("/support", "post", "commitOrbitSupport"),
        ("/support/{order}", "get", "getOrbitSupport"),
        ("/sales", "post", "commitOrbitSales"),
        ("/editorial", "get", "getOrbitEditorial"),
        ("/editorial", "post", "commitOrbitEditorial"),
        ("/consulting", "get", "getOrbitConsulting"),
        ("/consulting", "post", "commitOrbitConsulting"),
        ("/regulated", "get", "getOrbitRegulated"),
        ("/regulated", "post", "commitOrbitRegulated"),
        ("/lifecycle", "get", "getOrbitLifecycle"),
        ("/lifecycle/relationship", "get", "getOrbitRelationship"),
        ("/lifecycle", "post", "commitOrbitLifecycle"),
        ("/incident", "get", "getOrbitIncident"),
        ("/incident", "post", "commitOrbitIncident"),
        ("/quality", "get", "getOrbitQuality"),
        ("/quality", "post", "commitOrbitQuality"),
        ("/privacy", "get", "getOrbitPrivacy"),
        ("/privacy", "post", "commitOrbitPrivacy"),
        ("/integrity", "get", "getOrbitIntegrity"),
        ("/integrity", "post", "commitOrbitIntegrity"),
        ("/improvement", "get", "getOrbitImprovement"),
        ("/improvement", "post", "commitOrbitImprovement"),
        ("/improvement/preview", "post", "previewOrbitImprovement"),
        ("/settlements", "get", "getOrbitSettlements"),
        ("/settlements", "post", "commitOrbitSettlements"),
        ("/accounting", "get", "getOrbitAccounting"),
        ("/accounting", "post", "commitOrbitAccounting"),
        ("/strategy", "get", "getOrbitStrategy"),
        ("/strategy", "post", "commitOrbitStrategy"),
        ("/strategy/preview", "post", "previewOrbitStrategy"),
        ("/controls", "get", "getOrbitControls"),
        ("/controls", "post", "commitOrbitControls"),
        ("/governance", "get", "getOrbitGovernance"),
        ("/governance", "post", "commitOrbitGovernance"),
        ("/upgrades/preview", "post", "previewOrbitUpgrade"),
        ("/operations/{key}", "get", "getOrbitBlueprintReceipt"),
        ("/plans/{id}", "get", "getOrbitPlan"),
    ] {
        let path = format!("{root}{tail}");
        assert_eq!(spec["paths"][&path][method]["operationId"], operation);
        let uri = path
            .replace("{organization}", "10000000-0000-4000-8000-000000000001")
            .replace("{order}", "1")
            .replace("{id}", "1")
            .replace("{key}", "test-key");
        let req = Request::builder()
            .method(method.to_ascii_uppercase().as_str())
            .uri(uri)
            .body(Body::empty())
            .unwrap();
        let response = routes.clone().oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn two_mongo_clients_reconcile_races_and_reject_foreign_targets() {
    let database = format!("blueprint_test_{}", instance_id());
    let env = crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        ("MONGODB_DATABASE".into(), database),
    ]);
    let store = Store::new(&env).await.unwrap();
    let peer = Store::new(&env).await.unwrap();
    let a = Ledger {
        store: &store,
        issuer: "https://issuer.test",
        organization: "org-a",
        author: "admin",
    };
    let b = Ledger { store: &peer, ..a };
    let (one, two) = tokio::join!(
        a.commit("draft", draft(0, graph())),
        b.commit("draft", draft(0, graph()))
    );
    assert_eq!(one.unwrap(), two.unwrap());
    assert!(matches!(
        a.commit("draft", draft(1, graph())).await,
        Err(Failure::Conflict("idempotency_conflict"))
    ));
    let (one, two) = tokio::join!(
        a.commit("publish-a", publish(1)),
        b.commit("publish-b", publish(1))
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    assert!(matches!(
        one.err().or_else(|| two.err()),
        Some(Failure::Conflict("revision_conflict"))
    ));
    let created = a
        .commit("first", entry(2, 2, "Synthetic customer"))
        .await
        .unwrap();
    let reopened = Store::new(&env).await.unwrap();
    let c = Ledger {
        store: &reopened,
        ..a
    };
    assert_eq!(
        c.commit("first", entry(2, 2, "Synthetic customer"))
            .await
            .unwrap(),
        created
    );
    let source = c.load().await.unwrap();
    assert_eq!(source.revision, 3);
    let exported = source.published().unwrap().definition.clone();
    let other = Ledger {
        organization: "org-b",
        author: "other-admin",
        ..b
    };
    other
        .commit(
            "draft",
            Command {
                expected_revision: 0,
                change: Change::Import {
                    definition: exported.clone(),
                },
            },
        )
        .await
        .unwrap();
    other.commit("publish", publish(1)).await.unwrap();
    let imported = other.load().await.unwrap();
    assert_ne!(
        imported.published().unwrap().namespace,
        source.published().unwrap().namespace
    );
    assert_eq!(imported.published().unwrap().definition, exported);
    assert!(imported.instances.is_empty());
    assert!(imported
        .operations
        .iter()
        .all(|op| op.author == "other-admin"));
    assert_eq!(imported.versions.len(), 2);
    assert!(imported.versions.iter().all(|v| v.author == "other-admin"));
    println!(
        "blueprint import source={:?} target={:?} target_instances={} target_receipts={}",
        source.published().unwrap(),
        imported.published().unwrap(),
        imported.instances.len(),
        imported.operations.len()
    );
    assert!(!snapshot(&imported)
        .to_string()
        .contains("Synthetic customer"));
    let mut linked = entry(2, 2, "new");
    if let Change::Create { ref mut record, .. } = linked.change {
        let target = created.instance.unwrap();
        record.values.insert("parent".into(), json!(target));
        record.links.push(Link {
            edge: "quotes".into(),
            target,
        });
    }
    let Err(Failure::Invalid(issues)) = other.commit("foreign", linked.clone()).await else {
        panic!()
    };
    assert_eq!(issues.len(), 2);
    assert_eq!(other.load().await.unwrap().revision, 2);
    linked.expected_revision = 3;
    a.commit("linked", linked.clone()).await.unwrap();
    let storage = store.durable_collection("orbitBlueprints");
    let indexes = storage.list_index_names().await.unwrap();
    let collections = store.db.list_collection_names().await.unwrap();
    // Change the schema on the same connection, after publishing a different one.
    let mut extended = graph();
    let mut article = extended["objects"][0].clone();
    article["key"] = json!("article");
    article["label"] = json!("Article");
    article["states"][1]["key"] = json!("distributed");
    article["transitions"][0]["to"] = json!("distributed");
    extended["objects"].as_array_mut().unwrap().push(article);
    extended["edges"][0]["from"] = json!("article");
    extended["edges"][1]["from"] = json!("article");
    extended["views"][0]["object"] = json!("article");
    a.commit("extend", draft(4, extended)).await.unwrap();
    b.commit("release", publish(5)).await.unwrap();
    let id = b
        .commit("reference", entry(6, 6, "Current"))
        .await
        .unwrap()
        .instance
        .unwrap();
    linked.expected_revision = 7;
    let Change::Create { version, record } = &mut linked.change else {
        panic!()
    };
    *version = 6;
    record.object = "article".into();
    let mut invalid = linked.clone();
    let Change::Create { record, .. } = &mut invalid.change else {
        panic!()
    };
    record.values.remove("title");
    let Err(Failure::Invalid(issues)) = b.commit("required", invalid).await else {
        panic!()
    };
    assert_eq!(issues, [issue("/values/title", "required_field")]);
    let Err(Failure::Invalid(issues)) = b.commit("old", linked.clone()).await else {
        panic!()
    };
    assert_eq!(
        issues,
        [
            issue("/values/parent", "unavailable_reference"),
            issue("/links/0/target", "unavailable_reference")
        ]
    );
    let Change::Create { record, .. } = &mut linked.change else {
        panic!()
    };
    record.values.insert("parent".into(), json!(id));
    record.links[0].target = id.clone();
    record.links.push(Link {
        edge: "replaces".into(),
        target: id,
    });
    let article = b.commit("article", linked).await.unwrap().instance.unwrap();
    c.commit(
        "distribute",
        Command {
            expected_revision: 8,
            change: Change::Advance {
                id: article,
                transition: "review".into(),
            },
        },
    )
    .await
    .unwrap();
    let actual = snapshot(&a.load().await.unwrap());
    assert_eq!(actual["revision"], 9);
    assert_eq!(actual["published"], 6);
    assert_eq!(actual["views"][0]["counts"], json!({"distributed":1}));
    assert_eq!(
        actual["instances"][3]["record"]["links"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(storage.list_index_names().await.unwrap(), indexes);
    assert_eq!(store.db.list_collection_names().await.unwrap(), collections);
    println!("blueprint dynamic collections={collections:?} indexes={indexes:?} snapshot={actual}");
    let other_issuer = Ledger {
        issuer: "https://other.test",
        ..a
    };
    assert_eq!(other_issuer.load().await.unwrap().revision, 0);
    assert_eq!(
        store.db.list_collection_names().await.unwrap(),
        ["orbitBlueprints"]
    );
    store.db.drop().await.unwrap();
}

use super::tests::graph;
use super::*;

fn change(w: &mut Workspace, value: Value) -> Outcome<Receipt> {
    let command =
        serde_json::from_value(json!({"expectedRevision":w.revision,"change":value})).unwrap();
    w.apply("admin", command)
}
fn template(w: &mut Workspace, value: Value) -> Outcome<Receipt> {
    change(w, json!({"kind":"template","action":value}))
}
fn setup(n: usize) -> Workspace {
    let mut w = Workspace::default();
    let mut g = graph();
    g["roles"] = json!(["writer", "reviewer"]);
    template(
        &mut w,
        json!({"kind":"import","source":"editorial","release":"1","definition":g}),
    )
    .unwrap();
    change(&mut w, json!({"kind":"publish","draft":1})).unwrap();
    g["objects"][0]["label"] = json!("our team");
    change(&mut w, json!({"kind":"edit","base":2,"definition":g})).unwrap();
    change(&mut w, json!({"kind":"publish","draft":3})).unwrap();
    for i in 0..n {
        change(&mut w,json!({"kind":"create","version":4,"record":{"object":"brief","values":{"title":format!("original{i}")}}})).unwrap();
    }
    w
}
fn incoming() -> Value {
    let mut next = graph();
    next["roles"] = json!(["writer", "reviewer"]);
    next["objects"][0]["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({"key":"owner","label":"Owner","required":true,"fieldType":{"kind":"text"}}));
    next
}
fn candidate(w: &mut Workspace, next: Value, modes: &[&str]) -> Value {
    let target = template(
        w,
        json!({"kind":"import","source":"editorial","release":"2","definition":next}),
    )
    .unwrap()
    .version;
    let choices = w
        .instances
        .iter()
        .zip(modes)
        .map(|(r, mode)| {
            if *mode == "map" {
                json!({"id":r.id,"disposition":mode,"state":r.state,"fill":{"owner":"synthetic"}})
            } else {
                json!({"id":r.id,"disposition":mode})
            }
        })
        .collect::<Vec<_>>();
    json!({"base":1,"local":4,"target":target,"choices":choices})
}
fn preview(w: &Workspace, plan: &Value) -> UpgradeReport {
    w.upgrade_report(&serde_json::from_value(plan.clone()).unwrap())
        .unwrap()
}
fn stage(w: &mut Workspace, plan: &Value) -> i64 {
    template(w, json!({"kind":"stage","plan":plan}))
        .unwrap()
        .revision
}
#[test]
fn direct_edit_uses_its_actual_parent_without_reclassifying_an_external_change() {
    let mut w = Workspace::default();
    change(&mut w, json!({"kind":"import","definition":graph()})).unwrap();
    change(&mut w, json!({"kind":"publish","draft":1})).unwrap();
    let mut local = graph();
    local["objects"][0]["label"] = json!("local");
    change(&mut w, json!({"kind":"edit","base":2,"definition":local})).unwrap();
    change(&mut w, json!({"kind":"publish","draft":3})).unwrap();
    local["objects"][0]["label"] = json!("next");
    for (input, conflict) in [
        (json!({"kind":"edit","base":2,"definition":local}), true),
        (json!({"kind":"import","definition":local}), true),
        (json!({"kind":"edit","base":4,"definition":local}), false),
    ] {
        let target = change(&mut w, input).unwrap().version;
        let p = json!({"base":1,"local":4,"target":target,"choices":[]});
        let r = preview(&w, &p);
        assert_eq!(
            r.problems.iter().any(|e| e.code == "override_conflict"),
            conflict
        );
        if !conflict {
            assert!(r.problems.is_empty());
            assert_eq!(r.definition.objects[0].label, "next");
            let fake = json!({"base":4,"local":4,"target":target,"choices":[]});
            assert!(w
                .upgrade_report(&serde_json::from_value(fake).unwrap())
                .is_err());
        }
    }
}

#[test]
fn conflict_counts_missing_fields_referenced_roles_and_silent_state_jumps() {
    let mut w = setup(2);
    let mut next = incoming();
    next["objects"][0]["label"] = json!("upstream");
    let mut p = candidate(&mut w, next, &["map", "map"]);
    p["choices"][0]["fill"] = json!({});
    p["choices"][1]["state"] = json!("delivered");
    let r = preview(&w, &p);
    let mut false_base = p.clone();
    false_base["base"] = json!(4);
    assert!(w
        .upgrade_report(&serde_json::from_value(false_base).unwrap())
        .is_err());
    assert_eq!(r.affected, 2);
    for code in [
        "override_conflict",
        "required_field",
        "state_mapping_required",
    ] {
        assert!(r.problems.iter().any(|err| err.code == code), "{r:?}")
    }
    let before = serde_json::to_value(&w).unwrap();
    assert!(template(&mut w, json!({"kind":"stage","plan":p})).is_err());
    assert_eq!(before, serde_json::to_value(&w).unwrap());
    println!("conflict {}", serde_json::to_string(&r).unwrap());
    let mut w = setup(1);
    let graphs: Value = serde_json::from_str(include_str!("blueprint_flows.json")).unwrap();
    let save = change(
        &mut w,
        json!({"kind":"flow","action":{"kind":"save","graph":graphs[9]}}),
    )
    .unwrap();
    let published = change(
        &mut w,
        json!({"kind":"flow","action":{"kind":"publish","draft":save.version}}),
    )
    .unwrap();
    change(&mut w,json!({"kind":"flow","action":{"kind":"start","version":published.version,"key":"brief","trigger":"manual","input":{"amountMinor":1,"values":{"brief":"test"}}}})).unwrap();
    let mut next = incoming();
    next["roles"] = json!(["reviewer"]);
    let p = candidate(&mut w, next, &["keep"]);
    let report = preview(&w, &p);
    assert_eq!(report.affected, 1);
    assert_eq!(report.problems[0].runs, [w.workflows.runs[0].id.clone()]);
    assert!(template(&mut w, json!({"kind":"stage","plan":p})).is_err());
    println!("role {}", serde_json::to_string(&report).unwrap());
}
#[test]
fn legacy_reader_then_new_writes_resume_partial_fill_verify_and_contract() {
    let mut w = setup(4);
    let mut legacy = serde_json::to_value(&w).unwrap();
    legacy.as_object_mut().unwrap().remove("templates");
    legacy.as_object_mut().unwrap().remove("workflows");
    for v in legacy["versions"].as_array_mut().unwrap() {
        v["definition"].as_object_mut().unwrap().remove("roles");
    }
    let reader: Workspace = serde_json::from_value(legacy).unwrap();
    assert_eq!(reader.published().unwrap().revision, 4);
    assert_eq!(reader.instances, w.instances);
    let p = candidate(&mut w, incoming(), &["map", "map", "keep", "pause"]);
    let r = preview(&w, &p);
    assert!(r.problems.is_empty(), "{r:?}");
    assert_eq!(r.definition.objects[0].label, "our team");
    let ids = w.instances.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    let job = stage(&mut w, &p);
    assert_eq!(w.published().unwrap().revision, 4);
    let new = template(&mut w, json!({"kind":"activate","job":job}))
        .unwrap()
        .version;
    change(&mut w,json!({"kind":"create","version":new,"record":{"object":"brief","values":{"title":"fresh","owner":"publisher"}}})).unwrap();
    assert!(matches!(
        template(&mut w, json!({"kind":"rollback","job":job})),
        Err(Failure::Conflict("forward_repair_only"))
    ));
    template(
        &mut w,
        json!({"kind":"backfill","job":job,"offset":0,"batch":1}),
    )
    .unwrap();
    assert!(template(&mut w, json!({"kind":"finish","job":job})).is_err());
    let stored = mongodb::bson::serialize_to_document(&w).unwrap();
    let mut results = vec![];
    for _ in 0..2 {
        let mut restored: Workspace =
            mongodb::bson::deserialize_from_document(stored.clone()).unwrap();
        assert!(template(
            &mut restored,
            json!({"kind":"backfill","job":job,"offset":0,"batch":1})
        )
        .is_err());
        template(
            &mut restored,
            json!({"kind":"backfill","job":job,"offset":1,"batch":1}),
        )
        .unwrap();
        template(&mut restored, json!({"kind":"finish","job":job})).unwrap();
        results.push(serde_json::to_value(&restored).unwrap());
        w = restored;
    }
    assert_eq!(results[0], results[1]);
    assert_eq!(
        w.instances.iter().map(|r| r.version).collect::<Vec<_>>(),
        [new, new, 4, 4, new]
    );
    assert_eq!(w.instances.len(), 5);
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(id, &w.instances[i].id);
        assert_eq!(w.instances[i].state, "proposed");
        assert_eq!(
            w.instances[i].record.values["title"],
            format!("original{i}")
        )
    }
    let step = |id: &str| json!({"kind":"advance","id":id,"transition":"review"});
    assert!(matches!(
        change(&mut w, step(&ids[3])),
        Err(Failure::Conflict("migration_paused"))
    ));
    template(&mut w, json!({"kind":"resume","instance":ids[3]})).unwrap();
    change(&mut w, step(&ids[3])).unwrap();
    println!("verified {}", serde_json::to_string(&w.templates).unwrap());
}
#[test]
fn rollback_republishes_previous_definition_and_retires_without_rewriting_versions() {
    let mut w = setup(2);
    let p = candidate(&mut w, incoming(), &["map", "keep"]);
    let old = serde_json::to_value(&w.versions).unwrap();
    let job = stage(&mut w, &p);
    template(&mut w, json!({"kind":"activate","job":job})).unwrap();
    template(
        &mut w,
        json!({"kind":"backfill","job":job,"offset":0,"batch":1}),
    )
    .unwrap();
    let r = template(&mut w, json!({"kind":"rollback","job":job})).unwrap();
    assert_eq!(
        w.published().unwrap().definition,
        w.version(4).unwrap().definition
    );
    assert!(w.instances.iter().all(|i| i.version == r.revision));
    assert_eq!(&serde_json::to_value(&w.versions[..5]).unwrap(), &old);
    let fork = template(&mut w, json!({"kind":"fork","version":4})).unwrap();
    assert_eq!(w.version(fork.revision).unwrap().parent, Some(4));
    template(&mut w, json!({"kind":"deprecate","version":fork.version})).unwrap();
    assert!(change(&mut w, json!({"kind":"publish","draft":fork.version})).is_err());
    println!("rollback {}", serde_json::to_string(&w.templates).unwrap());
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn upgrade_keeps_other_company_identical_and_replays_one_batch_twice() {
    let env = crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("blueprint_upgrade_{}", instance_id()),
        ),
    ]);
    let store = crate::store::Store::new(&env).await.unwrap();
    let first = Ledger {
        store: &store,
        issuer: "https://issuer.example",
        organization: "a",
        author: "admin",
    };
    let second = Ledger {
        organization: "b",
        ..first
    };
    let cmd = |rev: i64, value: Value| {
        serde_json::from_value::<Command>(json!({"expectedRevision":rev,"change":value})).unwrap()
    };
    let template = |rev, value: Value| cmd(rev, json!({"kind":"template","action":value}));
    for tenant in [&first, &second] {
        tenant.commit("import",template(0,json!({"kind":"import","source":"editorial","release":"1","definition":graph()}))).await.unwrap();
        tenant
            .commit("publish", cmd(1, json!({"kind":"publish","draft":1})))
            .await
            .unwrap();
        tenant.commit("create",cmd(2,json!({"kind":"create","version":2,"record":{"object":"brief","values":{"title":"original"}}}))).await.unwrap();
    }
    let before = mongodb::bson::serialize_to_vec(&second.load().await.unwrap()).unwrap();
    let id = first.load().await.unwrap().instances[0].id.clone();
    first
        .commit(
            "import2",
            template(
                3,
                json!({"kind":"import","source":"editorial","release":"2","definition":incoming()}),
            ),
        )
        .await
        .unwrap();
    let plan = json!({"base":1,"local":2,"target":4,"choices":[{"id":id,"disposition":"map","state":"proposed","fill":{"owner":"approved"}}]});
    first
        .commit("stage", template(4, json!({"kind":"stage","plan":plan})))
        .await
        .unwrap();
    first
        .commit("active", template(5, json!({"kind":"activate","job":5})))
        .await
        .unwrap();
    let fill = template(6, json!({"kind":"backfill","offset":0,"batch":1,"job":5}));
    let one = first.commit("batch", fill.clone()).await.unwrap();
    let after = mongodb::bson::serialize_to_vec(&first.load().await.unwrap()).unwrap();
    for _ in 0..2 {
        assert_eq!(first.commit("batch", fill.clone()).await.unwrap(), one);
        assert_eq!(
            after,
            mongodb::bson::serialize_to_vec(&first.load().await.unwrap()).unwrap()
        );
    }
    first
        .commit("finish", template(7, json!({"kind":"finish","job":5})))
        .await
        .unwrap();
    assert_eq!(
        before,
        mongodb::bson::serialize_to_vec(&second.load().await.unwrap()).unwrap()
    );
    let w = first.load().await.unwrap();
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct LegacyDefinition {
        objects: Vec<BlueprintObject>,
        edges: Vec<Edge>,
        views: Vec<View>,
    }
    let raw = store
        .durable_collection("orbitBlueprints")
        .find_one(mongodb::bson::doc! {"_id.organization":"a"})
        .await
        .unwrap()
        .unwrap();
    let versions = raw.get_array("versions").unwrap();
    let last = versions.last().unwrap().as_document().unwrap();
    let legacy: LegacyDefinition =
        mongodb::bson::deserialize_from_document(last.get_document("definition").unwrap().clone())
            .unwrap();
    let current = &w.published().unwrap().definition;
    assert_eq!(legacy.objects, current.objects);
    assert_eq!(legacy.edges, current.edges);
    assert_eq!(legacy.views, current.views);
    assert_eq!(current.roles, ["writer", "reviewer"]);
    assert!(last.get_array("roles").is_ok());
    assert_eq!(w.instances[0].version, 6);
    assert_eq!(w.instances[0].record.values["owner"], "approved");
    println!(
        "tenant A {} tenant B unchanged bytes {}",
        serde_json::to_string(&w.instances).unwrap(),
        before.len()
    );
    store.db.drop().await.unwrap();
}

#[test]
fn field_rename_preserves_values_and_latest_template_is_the_next_ancestor() {
    let mut w = setup(1);
    let mut next = incoming();
    next["objects"][0]["fields"][0]["key"] = json!("heading");
    next["objects"][0]["transitions"][0]["when"]["field"] = json!("heading");
    next["views"][0]["columns"][0] = json!("heading");
    let mut p = candidate(&mut w, next.clone(), &["map"]);
    p["choices"][0]["rename"] = json!({"title":"heading"});
    let job = stage(&mut w, &p);
    let v = template(&mut w, json!({"kind":"activate","job":job}))
        .unwrap()
        .version;
    template(
        &mut w,
        json!({"kind":"backfill","job":job,"offset":0,"batch":1}),
    )
    .unwrap();
    template(&mut w, json!({"kind":"finish","job":job})).unwrap();
    assert_eq!(w.instances[0].record.values["heading"], "original0");
    let previous = p["target"].clone();
    next["objects"][0]["fields"][0]["label"] = json!("updated");
    let target = template(
        &mut w,
        json!({"kind":"import","source":"editorial","release":"3","definition":next}),
    )
    .unwrap()
    .version;
    let p = json!({"local":v,"base":previous,"target":target,"choices":[{"id":w.instances[0].id,"disposition":"keep"}]});
    let report = preview(&w, &p);
    assert!(report.problems.is_empty());
    assert_eq!(report.definition.objects[0].label, "our team");
    assert_eq!(report.definition.objects[0].fields[0].label, "updated");
}

#[test]
fn retired_commands_cannot_bypass_staged_migration() {
    let mut w = setup(1);
    let plan = candidate(&mut w, incoming(), &["map"]);
    stage(&mut w, &plan);
    let before = serde_json::to_value(&w).unwrap();
    for kind in [
        "market",
        "editorial",
        "software",
        "support",
        "sales",
        "desk",
        "consulting",
        "regulated",
        "journal",
        "settlement",
        "improvement",
        "strategy",
        "incident",
        "privacy",
        "quality",
        "integrity",
        "reporting",
    ] {
        for action in [
            json!({"kind":"capture","instance":w.instances[0].id}),
            json!({"kind":"consent","customer":"alpha","channel":"mail","purpose":"marketing","evidence":"optout","until":null}),
        ] {
            let cmd = json!({"expectedRevision":w.revision,"change":{"kind":kind,"action":action}});
            assert!(serde_json::from_value::<Command>(cmd).is_err(), "{kind}");
        }
    }
    assert_eq!(before, serde_json::to_value(w).unwrap());
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_prevents_stale_whole_document_writers_and_preserves_prior_receipts() {
    use crate::store::Store;
    use mongodb::bson::{self, doc, oid::ObjectId, Document};
    #[derive(serde::Deserialize, serde::Serialize)]
    struct Previous {
        revision: i64,
        versions: Vec<Version>,
        instances: Vec<Instance>,
        operations: Vec<Operation>,
    }
    let db = Store::new(&crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("blueprint_compat_{}", ObjectId::new().to_hex()),
        ),
    ]))
    .await
    .unwrap();
    let ledger = Ledger {
        store: &db,
        issuer: "https://issuer.example",
        organization: "org",
        author: "maker",
    };
    let store = db.durable_collection("orbitBlueprints");
    let id = doc! {"issuer":ledger.issuer,"organization":ledger.organization};
    let before = Previous {
        revision: 1,
        versions: vec![],
        instances: vec![],
        operations: vec![Operation {
            author: "maker".into(),
            key: "old".into(),
            fingerprint: "old-input".into(),
            receipt: Receipt {
                revision: 1,
                version: 1,
                instance: None,
            },
        }],
    };
    let mut old = bson::serialize_to_document(&before).unwrap();
    old.insert("_id", id.clone());
    store.insert_one(old.clone()).await.unwrap();
    assert_eq!(
        ledger
            .load()
            .await
            .unwrap()
            .replay("maker", "old", "old-input")
            .unwrap()
            .unwrap()
            .revision,
        1
    );
    let draft = serde_json::from_value::<Command>(
        json!({"expectedRevision":1,"change":{"kind":"draft","definition":graph()}}),
    )
    .unwrap();
    let saved = ledger.commit("new", draft.clone()).await.unwrap();
    let filter = doc! {"_id":id.clone()};
    let raw = store.find_one(filter.clone()).await.unwrap().unwrap();
    if let Ok(prev) = bson::deserialize_from_document::<Previous>(raw.clone()) {
        let unsafe_write = bson::serialize_to_document(&prev).unwrap();
        db.db.drop().await.unwrap();
        assert!(
            unsafe_write.contains_key("market"),
            "old revision {} was accepted and market would be dropped",
            prev.revision
        );
    }
    let result = store
        .replace_one(doc! {"_id":id,"revision":1_i64}, old)
        .await
        .unwrap();
    assert_eq!(result.matched_count, 0);
    assert_eq!(ledger.commit("new", draft.clone()).await.unwrap(), saved);
    assert!(ledger
        .load()
        .await
        .unwrap()
        .operation("maker", "old")
        .is_some());
    store
        .update_one(
            filter.clone(),
            doc! {"$set":{"futureModule":{"entries":[1]}}},
        )
        .await
        .unwrap();
    let future: Document = store.find_one(filter.clone()).await.unwrap().unwrap();
    assert!(matches!(ledger.load().await, Err(Failure::Unavailable)));
    assert!(matches!(
        ledger.commit("future", draft).await,
        Err(Failure::Unavailable)
    ));
    assert_eq!(store.find_one(filter).await.unwrap().unwrap(), future);
    db.db.drop().await.unwrap();
}

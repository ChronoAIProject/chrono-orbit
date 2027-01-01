use super::*;

pub(crate) fn table_graph(rows: Value) -> Value {
    json!({"key":"policy","entry":"rule","fields":["brief"],"triggers":["manual"],
    "limits":{"depth":4,"starts":16,"budgetMinor":5000},
    "nodes":[
      {"key":"rule","costMinor":0,"action":{"kind":"decision","allow":"ok","deny":"stop","evidence":"stop","escalate":"stop","expired":"stop","timeout":"stop","table":{"action":"order","seconds":120,"validUntil":4102444800u64,"rows":rows}}},
      {"key":"ok","costMinor":0,"action":{"kind":"exit","ok":true}},
      {"key":"stop","costMinor":0,"action":{"kind":"exit","ok":false}}
    ]})
}
pub(crate) fn row(key: &str, kind: &str) -> Value {
    json!({"key":key,"priority":10,"minimum":0,"conditions":[],"verdict":{"kind":kind}})
}
fn sample(graph: Value, amount: u64, facts: Value) -> FlowRun {
    let sample=serde_json::from_value(json!({"graph":graph,"input":{"amountMinor":amount,"values":{"brief":"sample"},"facts":facts},"events":[],"at":100})).unwrap();
    let run = FlowBook::default().simulate_flow(sample).unwrap();
    println!("input {:?}, trace {:?}", run.input, run.decisions);
    run
}
#[test]
fn conflict_gaps_and_boundaries() {
    let mut a = row("low", "permit");
    let mut b = row("high", "evidence");
    a["ceiling"] = json!(100);
    b["minimum"] = json!(100);
    let g = table_graph(json!([a, b]));
    println!("decision snapshot {g}");
    assert_eq!(
        sample(table_graph(json!([a])), 100, json!({})).decisions[0].reason,
        "no_match"
    );
    let mut overlap = row("default", "deny");
    assert_eq!(
        sample(table_graph(json!([a, overlap])), 99, json!({})).decisions[0].reason,
        "ambiguous_priority"
    );
    overlap["priority"] = json!(9);
    let run = sample(table_graph(json!([a, overlap])), 99, json!({}));
    assert_eq!(run.decisions[0].hits, ["low", "default"]);
    assert_eq!(run.result, Some(true));
    for (amount, selected) in [(99, "low"), (100, "high"), (101, "high")] {
        assert_eq!(
            sample(g.clone(), amount, json!({})).decisions[0]
                .selected
                .as_deref(),
            Some(selected)
        )
    }
    for (test, facts) in [
        (json!({"kind":"missing"}), json!({})),
        (json!({"kind":"null"}), json!({"risk":null})),
        (json!({"kind":"equal","value":"low"}), json!({"risk":"low"})),
    ] {
        a["conditions"] = json!([{"field":"risk","test":test}]);
        assert_eq!(
            sample(table_graph(json!([a])), 99, facts).result,
            Some(true)
        );
        assert_eq!(
            sample(table_graph(json!([a])), 99, json!({"risk":"high"})).result,
            Some(false)
        );
    }
}

pub(crate) fn review(serial: bool, veto: bool, quorum: u32) -> Value {
    let mut r = row("review", "deny");
    r["verdict"] = json!({"kind":"review","serial":serial,"veto":veto,"quorum":quorum,
 "seats":[{"role":"finance","principal":"one","delegate":{"subject":"sub","start":110,"until":150}},{"role":"operations","principal":"two"}]});
    r
}
pub(super) fn launch(graph: Value) -> FlowBook {
    let mut book = FlowBook::default();
    for (i,act) in [
 json!({"kind":"save","graph":graph}),
 json!({"kind":"publish","draft":1}),
 json!({"kind":"start","trigger":"manual","version":2,"key":"original","input":{"amountMinor":100,"values":{"brief":"sample"}}})
 ].into_iter().enumerate(){
  let mut r=Receipt{revision:i as i64+1,version:0,instance:None};
  book.change("applicant",serde_json::from_value(act).unwrap(),&mut r,100).unwrap()
 }
    book
}
fn submit(book: &mut FlowBook, now: u64, author: &str, seat: u32, approved: bool) -> Outcome<()> {
    let r = &mut book.runs[0];
    let binding = r.decisions[0].binding.clone();
    let reply = DecisionReply {
        binding,
        seat,
        approved,
    };
    r.wake(
        &book.versions,
        now,
        author,
        1,
        format!("{author}-{now}"),
        Signal::Decide { reply },
    )
}

#[test]
fn serial_parallel_veto_recusal_and_delegation() {
    let mut book = launch(table_graph(json!([review(true, false, 2)])));
    assert!(submit(&mut book, 101, "two", 1, true).is_err());
    assert!(submit(&mut book, 102, "unassigned", 0, true).is_err());
    assert!(submit(&mut book, 103, "applicant", 0, true).is_err());
    assert!(submit(&mut book, 109, "sub", 0, true).is_err());
    assert!(submit(&mut book, 150, "sub", 0, true).is_err());
    submit(&mut book, 110, "sub", 0, true).unwrap();
    assert!(submit(&mut book, 111, "one", 0, true).is_err());
    assert!(submit(&mut book.clone(), 150, "two", 1, true).is_err());
    submit(&mut book, 149, "two", 1, true).unwrap();
    let r = &book.runs[0];
    assert_eq!(r.result, Some(true));
    assert!(r.permitted(&book.versions, 149));
    assert!(!r.permitted(&book.versions, 150));
    println!("serial delegated {:?}", r.decisions);
    assert!(submit(&mut book, 149, "two", 1, true).is_err());
    let mut parallel = launch(table_graph(json!([review(false, false, 1)])));
    submit(&mut parallel, 105, "two", 1, true).unwrap();
    assert_eq!(parallel.runs[0].result, Some(true));
    let mut veto = launch(table_graph(json!([review(false, true, 2)])));
    submit(&mut veto, 106, "two", 1, false).unwrap();
    assert_eq!(veto.runs[0].decisions[0].reason, "veto");
    let mut r = review(false, true, 2);
    r["verdict"]["seats"][0]["principal"] = json!("applicant");
    let recused = launch(table_graph(json!([r])));
    assert_eq!(recused.runs[0].decisions[0].reason, "no_reviewer");
    println!("no eligible quorum {:?}", recused.runs[0].decisions);
}

#[test]
fn every_restricted_change_fails_and_old_rule_cannot_revive() {
    let mut book = launch(table_graph(json!([review(false, false, 1)])));
    let run = &mut book.runs[0];
    let binding = serde_json::to_value(&run.decisions[0].binding).unwrap();
    for key in [
        "run",
        "subject",
        "object",
        "action",
        "digest",
        "amountMinor",
        "deadline",
        "version",
        "step",
        "activation",
    ] {
        let mut altered = binding.clone();
        altered[key] = if altered[key].is_string() {
            json!("altered")
        } else {
            json!(999)
        };
        let reply = DecisionReply {
            binding: serde_json::from_value(altered).unwrap(),
            seat: 0,
            approved: true,
        };
        let err = run
            .wake(
                &book.versions,
                101,
                "one",
                1,
                "k".into(),
                Signal::Decide { reply },
            )
            .unwrap_err();
        println!("binding {key} rejected {err:?}");
        assert!(matches!(err, Failure::Conflict("invalid_approval")));
        assert!(run.decisions[0].answers.is_empty());
    }
    submit(&mut book, 111, "one", 0, true).unwrap();
    let run = &book.runs[0];
    let mut altered = run.clone();
    altered.input.values.insert("brief".into(), "new".into());
    assert!(!altered.permitted(&book.versions, 111));
    assert!(!run.permitted(&book.versions, 220));
    let mut revoked = run.clone();
    revoked
        .revoke_decision(&book.versions, 1, "admin", 113)
        .unwrap();
    assert!(!revoked.permitted(&book.versions, 114));
    assert!(revoked
        .revoke_decision(&book.versions, 1, "admin", 115)
        .is_err());
    let original = book.versions[1].clone();
    let mut changed = original.clone();
    changed.revision = 4;
    changed.graph = serde_json::from_value(table_graph(json!([row("block", "deny")]))).unwrap();
    book.versions.push(changed);
    book.versions.push(FlowVersion {
        revision: 6,
        ..original
    });
    assert!(!run.permitted(&book.versions, 112));
}

#[test]
fn timeouts_remain_distinct_when_worker_returns_late() {
    for (until, reason) in [(130, "authority_expired"), (230, "unanswered")] {
        let mut g = table_graph(json!([review(false, true, 2)]));
        g["nodes"][0]["action"]["table"]["validUntil"] = json!(until);
        let mut book = launch(g);
        let mut revoked = book.runs[0].clone();
        revoked
            .revoke_decision(&book.versions, 1, "admin", 111)
            .unwrap();
        assert_eq!(revoked.result, Some(false));
        assert!(submit(&mut book, 250, "one", 0, true).is_err());
        book.runs[0].expire(&book.versions, 250).unwrap();
        assert_eq!(book.runs[0].decisions[0].reason, reason);
        println!("{reason} {:?}", book.runs[0].trace);
    }
}

pub(crate) async fn start_for_other(app: &App, issuer: &str, org: &str) -> String {
    let scope = Ledger {
        store: &app.store,
        issuer,
        organization: org,
        author: "applicant",
    };
    let cmd = json!({"expectedRevision":2,"change":{"kind":"flow","action":{"kind":"start","version":2,"key":"invoice","input":{"amountMinor":100,"values":{"brief":"sample"}},"trigger":"manual"}}});
    scope
        .commit("seed", serde_json::from_value(cmd).unwrap())
        .await
        .unwrap()
        .instance
        .unwrap()
}

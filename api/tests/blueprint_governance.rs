use super::*;
const A: &str = "80000000-0000-4000-8000-000000000001";
const B: &str = "80000000-0000-4000-8000-000000000002";
const C: &str = "80000000-0000-4000-8000-000000000003";
pub(crate) const R: &str = "80000000-0000-4000-8000-000000000024";
const P: &str = "80000000-0000-4000-8000-000000000005";
pub(crate) fn document(size: usize) -> Value {
    let holdings = [
        json!({"subject":A,"units":60,"class":"ordinary"}),
        json!({"subject":B,"units":30,"class":"ordinary"}),
        json!({"subject":C,"units":10,"class":"special"}),
    ];
    let articles=["amend","issue","transfer","publish"].map(|action|json!({"key":action,"level":"charter","action":action,"text":"Board required","source":"founding terms","owner":A,"limit":"reserved","assembly":"council"}));
    let mut draft = json!({"purpose":"Synthetic","scope":"Books","jurisdiction":"SG","legalBasis":"Synthetic example only","reviewer":R,"holdings":&holdings[..size],
        "assemblies":[{"key":"council","convener":A,"seats":&[A,B,C][..size],"procedure":{"weighted":true,"numerator":2,"denominator":3,"quorum":1,"noticeSeconds":2,"countWindowSeconds":60,"written":true,"proxy":true}}],"articles":articles});
    draft["articles"].as_array_mut().unwrap().push(json!({"key":"qualified","level":"statute","action":"sign","text":"Qualified decision required","source":"Restricted by law","owner":R,"limit":"qualified"}));
    draft
}
fn propose(proposal: Value, base: Option<i64>, opens: u64, closes: u64) -> Value {
    json!({"kind":"convene","base":base,"opens":opens,"closes":closes,"written":true,"proposal":proposal})
}
fn founding(doc: Value) -> Value {
    propose(
        json!({"kind":"charter","document":doc,"effectiveAt":0}),
        None,
        100,
        130,
    )
}
fn cast(id: i64, principal: &str, choice: &str) -> Value {
    json!({"kind":"vote","motion":id,"principal":principal,"choice":choice})
}
fn finish(id: i64) -> Value {
    json!({"kind":"conclude","motion":id})
}
fn review(id: i64) -> Value {
    json!({"kind":"review","motion":id,"evidence":"independent review record"})
}
fn act(w: &mut Workspace, actor: &str, at: u64, action: Value) -> Outcome<Receipt> {
    w.govern(
        actor,
        actor == A,
        GovernanceCommand {
            expected_revision: w.revision,
            action: serde_json::from_value(action).unwrap(),
        },
        at,
    )
}
pub(super) fn founded(doc: Value) -> Workspace {
    let mut w = Workspace::default();
    let holders = doc["holdings"].as_array().unwrap().clone();
    act(&mut w, A, 100, founding(doc)).unwrap();
    for h in holders {
        let actor = h["subject"].as_str().unwrap();
        act(&mut w, actor, 101, cast(1, actor, "yes")).unwrap();
    }
    assert!(act(&mut w, A, 102, finish(1)).is_err());
    assert!(act(&mut w, A, 102, review(1)).is_err());
    act(&mut w, R, 102, review(1)).unwrap();
    act(&mut w, A, 103, finish(1)).unwrap();
    w
}

#[test]
fn founding_uses_the_proposed_count_window_without_delegating_initial_consent() {
    for seconds in [17, 900] {
        let mut doc = document(2);
        doc["assemblies"][0]["procedure"]["countWindowSeconds"] = json!(seconds);
        let mut w = Workspace::default();
        act(&mut w, A, 100, founding(doc)).unwrap();
        let p = &w.governance.motions[0].procedure;
        assert_eq!(p.count_window_seconds, seconds);
        assert_eq!(p.quorum, 2);
        assert!(!p.proxy);
    }
}
#[test]
fn missing_law_lower_override_and_ineligible_creation_fail_before_publication() {
    let mut w = Workspace::default();
    assert!(act(&mut w, B, 100, founding(document(2))).is_err());
    for field in ["jurisdiction", "legalBasis", "reviewer"] {
        let mut draft = document(3);
        draft[field] = json!("");
        assert!(act(&mut w, A, 100, founding(draft)).is_err())
    }
    let mut draft = document(3);
    draft["articles"].as_array_mut().unwrap().push(json!({"key":"bypass","action":"amend","text":"Local waiver","source":"Department","owner":A,"limit":"delegable","level":"department","assembly":"council"}));
    let Failure::Invalid(problems) = act(&mut w, A, 100, founding(draft)).unwrap_err() else {
        panic!()
    };
    assert_eq!(problems[0].path, "/action/proposal/document/articles/0");
    assert_eq!(problems[1].path, "/action/proposal/document/articles/5");
    println!("upper and lower {problems:?}");
    assert_eq!(w.revision, 0);
    for n in 1..=3 {
        let g = founded(document(n)).governance;
        assert!(g.effective(102).is_none());
        assert_eq!(g.effective(103).unwrap().charter.holdings.len(), n);
    }
}

fn publish() -> Value {
    json!({"kind":"mandate","action":"publish","text":"Release version 1","executor":P})
}
fn meeting(w: &mut Workspace, proposal: Value) -> i64 {
    let head = w.governance.editions.last().unwrap().version;
    act(w, A, 110, propose(proposal, Some(head), 112, 130))
        .unwrap()
        .version
}
fn council(w: &mut Workspace, id: i64, actors: &[&str]) {
    for actor in actors {
        act(w, actor, 113, cast(id, actor, "yes")).unwrap();
    }
}
#[test]
fn old_amendment_rules_apply_until_the_authorized_effective_second() {
    let mut w = founded(document(3));
    let mut proposed = document(3);
    proposed["assemblies"][0]["procedure"]["numerator"] = json!(1);
    let proposal = json!({"kind":"charter","document":proposed,"effectiveAt":150});
    let original = w.governance.editions[0].clone();
    assert!(act(
        &mut w,
        B,
        110,
        propose(proposal.clone(), Some(original.version), 112, 130)
    )
    .is_err());
    let id = meeting(&mut w, proposal.clone());
    act(&mut w, R, 111, review(id)).unwrap();
    council(&mut w, id, &[A]);
    act(&mut w, A, 130, finish(id)).unwrap();
    assert!(
        !w.governance.motions[1]
            .outcome
            .as_ref()
            .unwrap()
            .count
            .passed
    );
    assert_eq!(w.governance.editions.len(), 1);
    let id = act(
        &mut w,
        A,
        131,
        propose(proposal, Some(original.version), 133, 144),
    )
    .unwrap()
    .version;
    for actor in [A, C] {
        act(&mut w, actor, 134, cast(id, actor, "yes")).unwrap();
    }
    act(&mut w, R, 135, review(id)).unwrap();
    act(&mut w, A, 144, finish(id)).unwrap();
    assert_eq!(w.governance.effective(149), Some(&original));
    let current = w.governance.effective(150).unwrap();
    assert_eq!(current.published_at, 144);
    assert_eq!(current.charter.assemblies[0].procedure.numerator, 1);
    assert_eq!(w.governance.motions[2].procedure.numerator, 2);
    println!(
        "old rules retained; effective {} version {} published {}",
        current.effective_at, current.version, current.published_at
    );
    assert!(act(
        &mut w,
        A,
        145,
        propose(publish(), Some(original.version), 155, 180)
    )
    .is_err());
}
#[test]
fn threshold_recusal_special_veto_and_exactly_one_unsigned_report() {
    for (votes, veto, pass) in [
        (vec![(A, "yes")], false, false),
        (vec![(A, "yes"), (C, "yes")], false, true),
        (vec![(A, "yes"), (B, "recuse")], false, true),
        (vec![(A, "yes"), (B, "yes"), (C, "no")], true, false),
        (
            vec![(A, "recuse"), (B, "recuse"), (C, "recuse")],
            false,
            false,
        ),
    ] {
        let mut draft = document(3);
        if veto {
            draft["assemblies"][0]["procedure"]["vetoClass"] = json!("special")
        }
        let mut w = founded(draft);
        let id = meeting(&mut w, publish());
        for (who, choice) in votes {
            act(&mut w, who, 112, cast(id, who, choice)).unwrap();
            assert!(act(&mut w, who, 113, cast(id, who, choice)).is_err())
        }
        act(&mut w, A, 130, finish(id)).unwrap();
        assert!(act(&mut w, A, 131, finish(id)).is_err());
        let r = w.governance.motions[1].outcome.as_ref().unwrap();
        assert_eq!(r.count.passed, pass);
        assert_eq!(r.task.is_some(), pass);
        println!("ballot {:?}", r.count);
        let report = json!({"kind":"report","motion":id,"evidence":"Receipt reference"});
        assert!(act(&mut w, A, 131, report.clone()).is_err());
        assert_eq!(act(&mut w, P, 131, report.clone()).is_ok(), pass);
        assert!(act(&mut w, P, 132, report).is_err());
        if pass {
            let task = w.governance.motions[1]
                .outcome
                .as_ref()
                .unwrap()
                .task
                .as_ref()
                .unwrap();
            assert!(!task.signature_verified);
            assert_eq!(task.id, id);
            assert_eq!(task.report.as_ref().unwrap().actor, P);
        }
    }
}
#[test]
fn withdrawal_deadline_proxy_replay_and_replacement_text() {
    let mut w = founded(document(3));
    let head = w.governance.editions[0].version;
    assert!(act(&mut w, A, 110, propose(publish(), Some(head), 111, 130)).is_err());
    let id = meeting(&mut w, publish());
    assert!(act(&mut w, A, 111, cast(id, A, "yes")).is_err());
    let delegate = json!({"kind":"delegate","motion":id,"agent":P,"until":120});
    assert!(act(&mut w, C, 111, delegate).is_err());
    let delegate = json!({"kind":"delegate","motion":id,"agent":R,"until":120});
    act(&mut w, C, 111, delegate.clone()).unwrap();
    assert!(act(&mut w, R, 119, cast(id, C, "recuse")).is_err());
    assert!(act(&mut w, A, 111, delegate).is_err());
    assert!(act(&mut w.clone(), R, 120, cast(id, C, "yes")).is_err());
    assert!(act(&mut w, P, 119, cast(id, C, "yes")).is_err()); // executor cannot approve by proxy
    act(&mut w, A, 119, cast(id, A, "yes")).unwrap();
    act(&mut w, A, 121, json!({"kind":"withdraw","motion":id})).unwrap();
    assert!(act(&mut w, A, 130, finish(id)).is_err());
    let mut next = publish();
    next["text"] = json!("Release version 2");
    let updated = act(&mut w, A, 131, propose(next, Some(head), 134, 160))
        .unwrap()
        .version;
    assert_ne!(id, updated);
    assert!(w.governance.motions.last().unwrap().votes.is_empty());
    act(
        &mut w,
        C,
        132,
        json!({"kind":"delegate","motion":updated,"agent":R,"until":145}),
    )
    .unwrap();
    assert!(act(&mut w.clone(), R, 145, cast(updated, C, "yes")).is_err());
    act(&mut w, R, 144, cast(updated, C, "yes")).unwrap();
    assert!(act(&mut w, C, 145, cast(updated, C, "yes")).is_err());
    assert!(act(&mut w, B, 160, cast(updated, B, "yes")).is_err());
}
#[test]
fn issuance_dilution_and_transfer_preserve_record_date_and_units() {
    let mut w = founded(document(3));
    let stale = meeting(&mut w, publish());
    let id = meeting(&mut w, json!({"kind":"issue","to":C,"units":20}));
    council(&mut w, id, &[A, C]);
    act(&mut w, A, 130, finish(id)).unwrap();
    assert!(act(&mut w, A, 131, finish(stale)).is_err());
    let e = w.governance.effective(130).unwrap();
    assert_eq!(e.charter.equity().unwrap(), 120);
    let base = Some(e.version);
    assert!(act(
        &mut w,
        A,
        131,
        propose(
            json!({"kind":"transfer","from":A,"to":B,"units":61}),
            base,
            134,
            150
        )
    )
    .is_err());
    let transfer = act(
        &mut w,
        A,
        131,
        propose(
            json!({"kind":"transfer","from":A,"to":B,"units":10}),
            base,
            134,
            150,
        ),
    )
    .unwrap()
    .version;
    for who in [A, B] {
        act(&mut w, who, 134, cast(transfer, who, "yes")).unwrap();
    }
    act(&mut w, A, 150, finish(transfer)).unwrap();
    for (date, weights) in [
        (129, [60, 30, 10]),
        (130, [60, 30, 30]),
        (150, [50, 40, 30]),
    ] {
        let e = w.governance.effective(date).unwrap();
        let holdings = e
            .charter
            .holdings
            .iter()
            .map(|h| h.units)
            .collect::<Vec<_>>();
        println!("effective {date} {holdings:?}");
        assert_eq!(holdings, weights);
        assert_eq!(
            e.charter.equity().unwrap(),
            weights.into_iter().sum::<u32>()
        );
    }
    assert_eq!(w.governance.motions[2].electorate[2].weight, 10);
    assert_eq!(w.governance.motions[3].electorate[2].weight, 30);
}

#[test]
fn no_implicit_jurisdiction_or_bypass_via_renamed_capital_motion() {
    let mut draft = document(1);
    draft["jurisdiction"] = json!("ZZ");
    assert!(act(&mut Workspace::default(), A, 100, founding(draft)).is_err());
    let mut w = founded(document(3));
    let base = Some(w.governance.editions[0].version);
    for action in ["unknown", "sign", "issue", "transfer", "amend"] {
        let mut p = publish();
        p["action"] = json!(action);
        assert!(act(&mut w, A, 110, propose(p, base, 112, 130)).is_err());
    }
    let id = meeting(&mut w, publish());
    assert!(act(&mut w, A, 191, finish(id)).is_err());
}
#[test]
fn headcount_tie_quorum_written_and_unanimity_are_driven_by_the_old_rule() {
    for (q, n, d, votes, passed) in [
        (3, 1, 2, 2, false),
        (1, 1, 1, 2, false),
        (2, 2, 3, 2, true),
        (1, 1, 2, 1, false),
    ] {
        let mut draft = document(3);
        let rule = &mut draft["assemblies"][0]["procedure"];
        rule["quorum"] = json!(q);
        rule["numerator"] = json!(n);
        rule["denominator"] = json!(d);
        rule["weighted"] = json!(false);
        rule["written"] = json!(false);
        let mut w = founded(draft);
        let base = Some(w.governance.editions[0].version);
        let mut request = propose(publish(), base, 112, 130);
        assert!(act(&mut w, A, 110, request.clone()).is_err());
        request["written"] = json!(false);
        let id = act(&mut w, A, 110, request).unwrap().version;
        council(&mut w, id, &[A, B][..votes]);
        if votes == 1 {
            act(&mut w, C, 115, cast(id, C, "no")).unwrap();
        }
        act(&mut w, A, 130, finish(id)).unwrap();
        assert_eq!(
            w.governance.motions[1]
                .outcome
                .as_ref()
                .unwrap()
                .count
                .passed,
            passed
        )
    }
}

#[test]
fn amendment_cannot_erase_a_statute_to_self_authorize() {
    let mut w = founded(document(3));
    let base = w.governance.editions[0].version;
    let mut next = document(3);
    next["articles"][4]["limit"] = json!("reserved");
    next["articles"][4]["assembly"] = json!("council");
    let amended = propose(
        json!({"kind":"charter","document":next,"effectiveAt":0}),
        Some(base),
        112,
        140,
    );
    assert!(matches!(
        act(&mut w, A, 110, amended),
        Err(Failure::Conflict("statute_unconfirmed"))
    ));
    assert_eq!(w.governance.motions.len(), 1);
}

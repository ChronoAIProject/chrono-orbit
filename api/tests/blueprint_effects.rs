use super::*;
use crate::{identity::now, store::Store};
use decision_tests::{launch, row, table_graph};
use std::sync::Arc;
use tokio::sync::Notify;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cut {
    BeforeJournal,
    JournalStaged,
    JournalContended,
    BeforeSend,
    BeforeCommit,
    BeforeReply,
    BeforeRecord,
    AfterRecord,
}

pub(crate) struct Interruption {
    pub at: Cut,
    pub reached: Notify,
    pub resume: Notify,
}
tokio::task_local! {
    pub(crate) static INTERRUPT: Arc<Interruption>;
}
pub(super) async fn checkpoint(at: Cut) {
    if let Ok(stop) = INTERRUPT.try_with(Arc::clone) {
        if stop.at == at {
            stop.reached.notify_one();
            stop.resume.notified().await;
        }
    }
}

fn graph(action: &str) -> Value {
    let mut g = table_graph(json!([row("auto", "permit")]));
    g["nodes"][0]["action"]["table"]["action"] = json!(action);
    g["nodes"][0]["action"]["table"]["seconds"] = json!(3600);
    g
}
fn request(b: &mut FlowBook, request: EffectRequest, generation: i64, at: u64) -> Outcome<Receipt> {
    let mut receipt = Receipt {
        revision: generation,
        version: 0,
        instance: None,
    };
    b.effect_request("applicant", request, &mut receipt, at)?;
    Ok(receipt)
}
fn prepare(run: &str) -> EffectRequest {
    EffectRequest::Prepare {
        run: run.into(),
        key: "invoice-1".into(),
        owner: "finance".into(),
        funding: None,
    }
}
fn recover() -> EffectRequest {
    EffectRequest::Recover {
        key: "invoice-1".into(),
    }
}
fn setup(action: &str) -> FlowBook {
    let mut b = launch(graph(action));
    let run = b.runs[0].id.clone();
    request(&mut b, prepare(&run), 4, 101).unwrap();
    b
}
#[test]
fn original_requires_a_known_local_delivery_mode() {
    assert_eq!(policy::local_delivery_transaction(true, None), None);
    for cluster in [false, true] {
        assert_eq!(
            policy::local_delivery_transaction(true, Some(cluster)),
            Some(cluster)
        );
    }
    assert_eq!(policy::local_delivery_transaction(false, None), Some(false));
}
#[test]
fn no_contract_expired_lease_and_revoked_before_execution() {
    for name in ["simulate_order", "simulate_publish", "simulate_blind"] {
        let mut retired = setup(name);
        assert_eq!(retired.effects[0].phase, EffectPhase::Frozen);
        assert!(request(&mut retired, recover(), 5, 102).is_err());
        assert!(retired.effects[0].attempts.is_empty());
    }
    let mut unknown = setup("payment");
    assert_eq!(unknown.effects[0].phase, EffectPhase::Frozen);
    assert!(request(&mut unknown, recover(), 5, 102).is_err());
    println!("no contract {:?}", unknown.effects[0]);
    let mut b = setup("simulate_effect");
    let run = b.runs[0].id.clone();
    request(&mut b, prepare(&run), 5, 101).unwrap();
    assert_eq!(b.effects.len(), 1);
    for (key, owner) in [("invoice-1", "someone_else"), ("other", "finance")] {
        let q = EffectRequest::Prepare {
            run: run.clone(),
            key: key.into(),
            owner: owner.into(),
            funding: None,
        };
        assert!(request(&mut b, q, 6, 102).is_err())
    }
    request(&mut b, recover(), 6, 103).unwrap();
    let lease = b.effects[0].attempts[0].clone();
    assert!(request(&mut b, recover(), 7, 132).is_err());
    request(&mut b, recover(), 7, 133).unwrap();
    assert!(b
        .advance_effect("invoice-1", &lease, Observation::Absent, 133)
        .is_err());
    let next = b.effects[0].attempts[1].clone();
    b.runs[0]
        .revoke_decision(&b.versions, 1, "other_admin", 134)
        .unwrap();
    assert!(b
        .advance_effect("invoice-1", &next, Observation::Absent, 134)
        .is_err());
    assert!(!b.effects[0].attempts[1].armed);
    println!("revocation stopped send {:?}", b.effects[0]);
}

async fn store() -> Store {
    Store::new(&crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("effect_test_{}", instance_id()),
        ),
    ]))
    .await
    .unwrap()
}
fn scope<'a>(store: &'a Store, organization: &'a str) -> Ledger<'a> {
    Ledger {
        store,
        organization,
        issuer: "https://issuer.test",
        author: "applicant",
    }
}
fn command(expected_revision: i64, request: EffectRequest) -> Command {
    Command {
        expected_revision,
        change: Change::Flow {
            action: FlowAction::Effect { request },
        },
    }
}
async fn seed(scope: &Ledger<'_>, action: &str) {
    for (i,action) in [
 json!({"kind":"save","graph":graph(action)}),
 json!({"kind":"publish","draft":1}),
 json!({"kind":"start","trigger":"manual","version":2,"key":"original","input":{"amountMinor":100,"values":{"brief":"sample"}}})
 ].into_iter().enumerate(){
    let cmd=serde_json::from_value(json!({"expectedRevision":i,"change":{"kind":"flow","action":action}})).unwrap();
    scope.commit(&format!("init-{i}"),cmd).await.unwrap();
 }
    let run = scope.load().await.unwrap().workflows.runs[0].id.clone();
    scope
        .commit("prepare", command(3, prepare(&run)))
        .await
        .unwrap();
}
async fn item(s: &Ledger<'_>) -> EffectIntent {
    s.load().await.unwrap().workflows.effects.remove(0)
}
async fn claim(s: &Ledger<'_>, at: u64) -> (EffectIntent, Attempt) {
    let key = instance_id();
    s.transact(&key, key.as_bytes(), |w| {
        w.revision += 1;
        request(&mut w.workflows, recover(), w.revision, at)
    })
    .await
    .unwrap();
    let e = item(s).await;
    let lease = e.attempts.last().unwrap().clone();
    (e, lease)
}
async fn count(s: &Ledger<'_>) -> u64 {
    s.store
        .durable_collection("orbitSyntheticDeliveries")
        .count_documents(mongodb::bson::doc! {"_id.organization":s.organization})
        .await
        .unwrap()
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn four_interruptions_two_recoveries_each_one_effect() {
    let store = store().await;
    for (idx, cut) in [
        "before_send",
        "lost_response",
        "proved_before_record",
        "lost_record_reply",
    ]
    .into_iter()
    .enumerate()
    {
        let s = scope(&store, cut);
        seed(&s, "simulate_effect").await;
        let t = now() - 120;
        let original_cmd = command(4, recover());
        let wire = serde_json::to_vec(&original_cmd).unwrap();
        let accepted = s
            .transact("execute", &wire, |w| {
                w.revision += 1;
                request(&mut w.workflows, recover(), w.revision, t)
            })
            .await
            .unwrap();
        let intent = item(&s).await;
        let lease = intent.attempts[0].clone();
        assert!(s.probe_effect(&intent).await.unwrap().is_none());
        s.effect_transition(&intent, &lease, Observation::Absent, || t + 1)
            .await
            .unwrap();
        if idx > 0 {
            s.simulate_delivery(&intent, &lease, || t + 2)
                .await
                .unwrap();
        }
        if idx >= 2 {
            let p = s.probe_effect(&intent).await.unwrap().unwrap();
            if idx == 3 {
                s.effect_transition(&intent, &lease, Observation::Found(Box::new(p)), || t + 3)
                    .await
                    .unwrap();
            }
        }
        assert_eq!(count(&s).await, u64::from(idx != 0));
        let version = s.load().await.unwrap().revision;
        let recovery = command(version, recover());
        for pass in 1..=2 {
            assert_eq!(
                s.commit("execute", original_cmd.clone()).await.unwrap(),
                accepted
            );
            if idx != 3 {
                s.commit("reconcile", recovery.clone()).await.unwrap();
            }
            let current = item(&s).await;
            assert_eq!(current.phase, EffectPhase::Confirmed);
            assert_eq!(current.proofs.len(), 1);
            assert_eq!(count(&s).await, 1);
            let authority = s.probe_effect(&current).await.unwrap().unwrap();
            assert_eq!(current.proofs[0], authority);
            println!(
                "{cut} recovery={pass} delivered={} {:?}",
                count(&s).await,
                current
            );
        }
        let old = s
            .effect_transition(
                &intent,
                &lease,
                Observation::Found(Box::new(item(&s).await.proofs[0].clone())),
                now,
            )
            .await;
        if idx == 3 {
            assert!(old.is_ok());
        } else {
            assert!(old.is_err());
        }
        assert!(scope(&store, "other")
            .probe_effect(&intent)
            .await
            .unwrap()
            .is_none());
    }
    store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blind_loss_and_failed_compensation_never_release_or_claim_success() {
    let store = store().await;
    store
        .db
        .create_collection("orbitSyntheticDeliveries")
        .validator(mongodb::bson::doc! {"step":"original"})
        .await
        .unwrap();
    let s = scope(&store, "blind");
    seed(&s, "simulate_blind").await;
    for i in 0..2 {
        assert!(matches!(
            s.commit("execute", command(4, recover())).await,
            Err(Failure::Conflict("effect_unavailable"))
        ));
        let v = s.load().await.unwrap().revision;
        assert!(s
            .commit(&format!("fresh-{i}"), command(v, recover()))
            .await
            .is_err());
        let e = item(&s).await;
        assert_eq!(e.phase, EffectPhase::Frozen);
        assert!(e.proofs.is_empty());
        assert!(e.attempts.is_empty());
        assert_eq!(count(&s).await, 0);
        println!("blind {i} {:?}", e);
    }
    let s = scope(&store, "failed");
    seed(&s, "simulate_effect").await;
    s.commit("execute", command(4, recover())).await.unwrap();
    let prior = item(&s).await;
    s.commit(
        "undo",
        command(
            7,
            EffectRequest::Compensate {
                key: "invoice-1".into(),
                reason: "duplicate".into(),
            },
        ),
    )
    .await
    .unwrap();
    let (intent, lease) = claim(&s, now()).await;
    assert!(matches!(
        s.drive_effect(&intent, &lease).await,
        Err(Failure::Unavailable)
    ));
    let e = item(&s).await;
    assert_eq!(e.phase, EffectPhase::Compensating);
    assert_eq!(e.proofs, prior.proofs);
    assert_eq!(e.binding.amount_minor, 100);
    assert_eq!(count(&s).await, 1);
    println!("provider refused compensation {:?}", e);
    store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn append_reversal_or_irreversible_correction_original_remains() {
    let store = store().await;
    for (action, phase, step) in [
        (
            "simulate_publish",
            EffectPhase::Corrected,
            EffectStep::Correction,
        ),
        (
            "simulate_effect",
            EffectPhase::Reversed,
            EffectStep::Reversal,
        ),
    ] {
        let s = scope(&store, action);
        seed(&s, "simulate_effect").await;
        s.commit("execute", command(4, recover())).await.unwrap();
        if step == EffectStep::Correction {
            // Restore a confirmed legacy receipt. New requests cannot select this provider.
            let saved = store.durable_collection("orbitBlueprints").update_one(
                mongodb::bson::doc!{"_id":s.tenant(),"workflows.effects.0.phase":"confirmed"},
                mongodb::bson::doc!{"$set":{"workflows.effects.0.provider":"syntheticPublication","workflows.effects.0.proofs.0.provider":"syntheticPublication"}}
            ).await.unwrap();
            assert_eq!(saved.modified_count, 1);
        }
        let original = item(&s).await.proofs.remove(0);
        s.commit(
            "undo",
            command(
                7,
                EffectRequest::Compensate {
                    key: "invoice-1".into(),
                    reason: "wrong quantity".into(),
                },
            ),
        )
        .await
        .unwrap();
        for _ in 0..2 {
            s.commit("repair", command(8, recover())).await.unwrap();
        }
        let verified = item(&s).await;
        assert_eq!(verified.phase, phase);
        assert_eq!(verified.proofs.len(), 2);
        assert_eq!(verified.proofs[0], original);
        assert_eq!(verified.proofs[1].step, step);
        assert_eq!(
            verified.proofs[1].previous.as_ref(),
            Some(&original.reference)
        );
        assert_eq!(count(&s).await, 2);
        println!("correction history {:?}", verified);
    }
    store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn revocation_racing_send_fences_delivery_and_rejects_unverified_proof() {
    let store = store().await;
    let s = scope(&store, "revoked");
    seed(&s, "simulate_effect").await;
    let (intent, lease) = claim(&s, now()).await;
    let revoke = Command {
        expected_revision: 5,
        change: Change::Flow {
            action: FlowAction::Revoke {
                run: intent.binding.run.clone(),
                activation: 1,
            },
        },
    };
    let (revoked, armed) = tokio::join!(
        s.commit("revoke", revoke),
        s.effect_transition(&intent, &lease, Observation::Absent, now)
    );
    assert_ne!(revoked.is_ok(), armed.is_ok());
    if armed.is_ok() {
        let revoke = Command {
            expected_revision: 6,
            change: Change::Flow {
                action: FlowAction::Revoke {
                    run: intent.binding.run.clone(),
                    activation: 1,
                },
            },
        };
        s.commit("revoke-after-arm", revoke).await.unwrap();
    }
    assert!(s.simulate_delivery(&intent, &lease, now).await.is_err());
    assert_eq!(count(&s).await, 0);
    println!("race revoked={revoked:?} armed={armed:?} deliveries=0");
    let s = scope(&store, "mismatch");
    seed(&s, "simulate_effect").await;
    let (intent, lease) = claim(&s, now()).await;
    s.effect_transition(&intent, &lease, Observation::Absent, now)
        .await
        .unwrap();
    s.simulate_delivery(&intent, &lease, now).await.unwrap();
    let mut p = s.probe_effect(&intent).await.unwrap().unwrap();
    p.binding.amount_minor += 1;
    assert!(s
        .effect_transition(&intent, &lease, Observation::Found(Box::new(p)), now)
        .await
        .is_err());
    assert!(item(&s).await.proofs.is_empty());
    assert_eq!(count(&s).await, 1);
    store.db.drop().await.unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn stop_fences_before_arm_and_delivery_but_never_blocks_a_service_proof() {
    let store = store().await;
    for cut in 0..3 {
        let org = format!("stop-{cut}");
        let s = scope(&store, &org);
        seed(&s, "simulate_effect").await;
        let (intent, lease) = claim(&s, now()).await;
        if cut > 0 {
            s.effect_transition(&intent, &lease, Observation::Absent, now)
                .await
                .unwrap();
        }
        if cut == 2 {
            s.simulate_delivery(&intent, &lease, now).await.unwrap();
        }
        s.transact("stop", b"freeze", |w| {
            w.revision += 1;
            w.controls.stops.push(StopOrder {
                id: w.revision,
                edition: 1,
                actor: "officer".into(),
                at: now(),
                target: StopTarget::Company,
                reason: "incident".into(),
                recovery: None,
            });
            Ok(Receipt {
                revision: w.revision,
                version: 1,
                instance: None,
            })
        })
        .await
        .unwrap();
        if cut == 0 {
            assert!(s.drive_effect(&intent, &lease).await.is_err());
            assert!(!item(&s).await.attempts[0].armed)
        } else if cut == 1 {
            assert!(s.simulate_delivery(&intent, &lease, now).await.is_err());
        } else {
            s.drive_effect(&intent, &lease).await.unwrap();
            assert_eq!(item(&s).await.phase, EffectPhase::Confirmed);
        }
        let found = count(&s).await;
        assert_eq!(found, u64::from(cut == 2));
        let result = item(&s).await;
        assert_eq!(result.proofs.len() as u64, found);
        println!("stop {cut} deliveries {found} proofs {:?}", result.proofs)
    }
    store.db.drop().await.unwrap()
}

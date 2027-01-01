use super::*;
use crate::{identity::now, store::Store};
use accounting_tests::{apply, decide, post, prepare, source};
use controls_tests::OWNER;
use governance_tests::{founded, R};
pub(crate) const CHECK: &str = "80000000-0000-4000-8000-000000000006";
pub(crate) fn rules() -> Value {
    let mut d = accounting_tests::rules();
    for name in ["settlement", "simulate_bank"] {
        let mut article = d["articles"][5].clone();
        for k in ["key", "action"] {
            article[k] = json!(name)
        }
        d["articles"].as_array_mut().unwrap().push(article);
        let mut r = d["controls"]["rules"][0].clone();
        r["action"] = json!(name);
        for g in r["grants"].as_array_mut().unwrap() {
            g["need"]["scope"] = json!(name)
        }
        d["controls"]["rules"].as_array_mut().unwrap().push(r)
    }
    d
}
pub(crate) fn chart() -> Value {
    let mut c = accounting_tests::settings(0);
    c["settings"]["charges"] = json!({"payable":"210","supplier":"501","reimbursement":"502","wages":"503","incentive":"504","payrollPolicy":"statutory review","incentivePolicy":"performance incentive"});
    c
}
pub(crate) fn invoice() -> Value {
    let mut invoice = accounting_tests::sale();
    invoice["prepaid"] = json!(false);
    invoice["gross"] = json!(1000);
    invoice
}
pub(crate) fn expense(category: &str) -> Value {
    json!({"kind":"charge","currency":"USD","gross":1000,"field":"price","category":category,"beneficiary":"supplier","account":"ref1","document":"business-receipt","contract":"contract1"})
}
pub(crate) fn request(route: &str) -> Value {
    json!({"kind":"request","invoice":9,"account":"ref1","party":"supplier","due":"2027-01-01","route":route})
}
pub(crate) fn statement(reference: &str, amount: u64) -> Value {
    json!({"kind":"import","line":{"reference":reference,"order":11,"party":"supplier","account":"ref1","month":1,"currency":"USD","amount":amount}})
}
pub(crate) fn allocate(reference: &str) -> Value {
    json!({"kind":"apply","reference":reference})
}
fn init(entry: Value) -> Workspace {
    init_with(rules(), entry)
}
fn init_with(d: Value, entry: Value) -> Workspace {
    let mut w = founded(d);
    for c in source("USD", 1000) {
        w.apply(
            OWNER,
            serde_json::from_value(json!({"expectedRevision":w.revision,"change":c})).unwrap(),
        )
        .unwrap();
    }
    apply(&mut w, R, chart()).unwrap();
    let id = w.instances[0].id.clone();
    post(&mut w, prepare(&id, "invoice", 1, entry));
    w
}
fn cmd(rev: i64, a: Value) -> SettlementCommand {
    serde_json::from_value(json!({"year":2027,"edition":4,"expectedRevision":rev,"action":a}))
        .unwrap()
}
fn step(w: &mut Workspace, actor: &str, a: Value) -> Outcome<Receipt> {
    w.settle(actor, "member", cmd(w.revision, a), 120, None)
}
fn due(w: &Workspace) -> DueItem {
    w.settlements[0]
        .balances(&w.journals[0], "2027-02-01".parse().unwrap())
        .unwrap()
        .remove(0)
}
fn clear(w: &mut Workspace, key: &str) {
    let id = step(w, OWNER, allocate(key)).unwrap().revision;
    assert!(apply(w, OWNER, decide(id)).is_err());
    apply(w, R, decide(id)).unwrap();
    assert!(step(w, OWNER, allocate(key)).is_err())
}
#[test]
fn receivable_is_not_settled_by_import_or_an_unrelated_credit() {
    let mut w = init(invoice());
    step(&mut w, OWNER, request("application")).unwrap();
    assert_eq!(due(&w).days, 31);
    assert!(due(&w).collection);
    for (event, n, open) in [("part", 600, 400), ("balance", 400, 0)] {
        let before = due(&w).open;
        let line = statement(event, n);
        step(&mut w, OWNER, line.clone()).unwrap();
        for _ in 0..2 {
            assert!(step(&mut w, OWNER, line.clone()).is_err())
        }
        assert_eq!(due(&w).open, before);
        clear(&mut w, event);
        assert_eq!(due(&w).open, open);
        assert_eq!(w.journals[0].schedule(9).unwrap().receivable, open);
        println!("receivable {}", serde_json::to_string(&due(&w)).unwrap());
    }
    assert_eq!(w.journals[0].schedule(9).unwrap().cash, 1000);
    let mut unmatched = statement("unknown", 10);
    unmatched["line"]["account"] = json!("other");
    step(&mut w, OWNER, unmatched).unwrap();
    assert!(step(&mut w, OWNER, allocate("unknown")).is_err());
    assert_eq!(due(&w).state, "disputed");
    assert!(w.bank_pending(2027, 1));
    assert!(apply(
        &mut w,
        R,
        json!({"kind":"close","month":1,"evidence":"reconcile"})
    )
    .is_err());
}
pub(crate) fn approve() -> Value {
    json!({"kind":"approve","order":11,"party":"supplier","account":"ref1","evidence":"signed invoice"})
}
pub(crate) fn send() -> Value {
    json!({"kind":"send","month":1,"order":11,"party":"supplier","account":"ref1"})
}
#[test]
fn self_approval_account_changes_duplicate_expenses_and_statutory_pay_are_not_payments() {
    for (kind, code) in [("expense", "502"), ("payroll", "503"), ("incentive", "504")] {
        let mut w = init(expense(kind));
        let id = w.instances[0].id.clone();
        assert_eq!(w.journals[0].vouchers[0].lines[0].account, code);
        assert!(matches!(
            apply(&mut w, OWNER, prepare(&id, "another", 1, expense(kind))),
            Err(Failure::Conflict("journal_duplicate"))
        ));
        if kind == "payroll" {
            assert!(step(&mut w, OWNER, request("syntheticDebit")).is_err())
        }
        step(
            &mut w,
            OWNER,
            request(if kind == "expense" {
                "syntheticDebit"
            } else {
                "application"
            }),
        )
        .unwrap();
        assert!(step(&mut w, OWNER, approve()).is_err());
        step(&mut w, R, approve()).unwrap();
        let mut changed = send();
        changed["account"] = json!("new");
        assert!(step(&mut w, OWNER, changed).is_err());
        if kind != "expense" {
            assert!(step(&mut w, OWNER, send()).is_err())
        }
        assert_eq!(due(&w).open, 1000);
        assert_eq!(due(&w).state, "approved");
        let fake = prepare(
            &id,
            "fake",
            1,
            json!({"kind":"payout","charge":9,"amount":1000}),
        );
        assert!(apply(&mut w, OWNER, fake).is_err())
    }
}
#[test]
fn additional_review_and_separate_simulator_authority_are_mandatory() {
    for action in ["settlement", "simulate_bank"] {
        let mut d = rules();
        let rules = d["controls"]["rules"].as_array_mut().unwrap();
        let r = rules.iter_mut().find(|r| r["action"] == action).unwrap();
        r["review"] = json!(true);
        let mut w = init_with(d, expense("supplier"));
        step(&mut w, OWNER, request("syntheticDebit")).unwrap();
        step(&mut w, R, approve()).unwrap();
        assert!(step(&mut w, OWNER, send()).is_err());
        assert!(step(&mut w, R, approve()).is_err());
        step(&mut w, CHECK, approve()).unwrap();
        step(&mut w, OWNER, send()).unwrap();
        assert_eq!(due(&w).state, "sent");
    }
    let mut d = rules();
    d["controls"]["rules"].as_array_mut().unwrap().pop();
    let mut w = init_with(d, expense("supplier"));
    step(&mut w, OWNER, request("syntheticDebit")).unwrap();
    step(&mut w, R, approve()).unwrap();
    assert!(step(&mut w, OWNER, send()).is_err());
    assert!(w.settlements[0].orders[0].sent.is_none());
    assert!(w.settlements[0].statements.is_empty());
    assert_eq!(due(&w).open, 1000);
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn blueprint_bank_debit_lost_ack_only_original_probe_then_reconcile_bounce_or_refund() {
    let env = crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("settlement_{}", instance_id()),
        ),
    ]);
    let store = Store::new(&env).await.unwrap();
    for (route, state) in [
        ("syntheticDebit", "cleared"),
        ("syntheticBounce", "bounced"),
        ("syntheticRefund", "refunded"),
    ] {
        let l = Ledger {
            store: &store,
            issuer: "test",
            organization: route,
            author: OWNER,
        };
        let mut w = init(expense("incentive"));
        step(&mut w, OWNER, request(route)).unwrap();
        step(&mut w, R, approve()).unwrap();
        l.transact("seed", b"local", |row| {
            *row = w;
            Ok(Receipt {
                revision: 12,
                version: 11,
                instance: None,
            })
        })
        .await
        .unwrap();
        let submit = || {
            l.transact_fresh("original", b"synthetic transfer", true, |row| {
                row.settle(OWNER, "member", cmd(12, send()), now(), None)
            })
        };
        let (a, b) = tokio::join!(submit(), submit());
        let (a, b) = (a.unwrap(), b.unwrap());
        assert_eq!(a.0, b.0);
        assert_ne!(a.1, b.1);
        let mut frozen = l.load().await.unwrap();
        assert!(step(&mut frozen, OWNER, send()).is_err());
        let probe = json!({"kind":"probe","order":11});
        assert!(step(&mut frozen, CHECK, probe.clone()).is_err());
        assert!(l.bank_proof(11).await.unwrap().is_none());
        l.simulate_bank(11, 13).await.unwrap();
        // Drop the simulator response. Recovery reloads intent and queries the scoped bank result only.
        for _ in 0..2 {
            assert!(!submit().await.unwrap().1)
        }
        let mut w = l.load().await.unwrap();
        assert_eq!(due(&w).state, "sent");
        let proof = l.bank_proof(11).await.unwrap().unwrap();
        let mut wrong = proof.clone();
        wrong.lines[0].data.amount += 1;
        assert!(w
            .settle(CHECK, "member", cmd(13, probe.clone()), now(), Some(wrong))
            .is_err());
        let mut wrong = proof.clone();
        wrong.order.account = "changed".into();
        assert!(w
            .settle(CHECK, "member", cmd(13, probe.clone()), now(), Some(wrong))
            .is_err());
        assert!(w
            .settle(
                R,
                "member",
                cmd(13, probe.clone()),
                now(),
                Some(proof.clone())
            )
            .is_err());
        w.settle(CHECK, "member", cmd(13, probe), now(), Some(proof))
            .unwrap();
        assert_eq!(due(&w).open, 1000);
        assert_eq!(due(&w).state, "bankConfirmed");
        clear(&mut w, "bank:11:debit");
        assert_eq!(due(&w).open, 0);
        if state != "cleared" {
            assert_eq!(due(&w).state, "reversalPending");
            assert_eq!(due(&w).expected_out, 1000);
            assert!(w.bank_pending(2027, 1));
            clear(&mut w, "bank:11:return")
        }
        assert_eq!(due(&w).state, state);
        let (trial, dr, cr) = w.journals[0].trial_balance().unwrap();
        assert_eq!(dr, cr);
        let ap = trial.iter().find(|t| t.account == "210").unwrap();
        assert_eq!(ap.credit - ap.debit, due(&w).open);
        println!(
            "bank proof {route} {}",
            serde_json::to_string(&(due(&w), trial, &w.settlements)).unwrap()
        );
    }
    assert_eq!(
        store
            .durable_collection("orbitSyntheticBank")
            .count_documents(mongodb::bson::doc! {})
            .await
            .unwrap(),
        3
    );
    store.db.drop().await.unwrap()
}

#[test]
fn support_matches_only_the_same_claim_approval_and_outgoing_posting() {
    for route in ["syntheticRefund", "syntheticDebit", "syntheticBounce"] {
        let mut entry = expense("expense");
        entry["document"] = json!("support-7");
        let mut w = init(entry);
        step(&mut w, OWNER, request(route)).unwrap();
        let resolve = |w: &Workspace| {
            w.check_refund(11, 7, "supplier", "contract1", "USD", 1000)
                .unwrap()
                .1
        };
        assert!(w
            .check_refund(11, 7, "another", "contract1", "USD", 1000)
            .is_none());
        assert!(w
            .check_refund(11, 8, "supplier", "contract1", "USD", 1000)
            .is_none());
        assert!(w
            .check_refund(11, 7, "supplier", "other", "USD", 1000)
            .is_none());
        assert!(!resolve(&w).approved);
        step(&mut w, R, approve()).unwrap();
        assert!(resolve(&w).approved && !resolve(&w).paid);
        step(&mut w, OWNER, send()).unwrap();
        assert!(!resolve(&w).confirmed);
        let order = w.settlements[0].orders[0].clone();
        let proof = BankProof {
            lines: order.simulated_lines().unwrap(),
            order,
        };
        w.settle(
            CHECK,
            "member",
            cmd(13, json!({"kind":"probe","order":11})),
            120,
            Some(proof),
        )
        .unwrap();
        assert!(resolve(&w).confirmed && !resolve(&w).posted);
        clear(&mut w, "bank:11:debit");
        let status = resolve(&w);
        assert!(status.synthetic && status.posted && !status.paid);
        assert_eq!(status.reversed, route != "syntheticDebit");
        println!("support refund {route} {status:?}")
    }
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_STREAM_URI or replica set TEST_MONGODB_URI"]
async fn blueprint_bank_does_not_insert_after_pause_wins() {
    use super::effect_tests::{Cut, Interruption, INTERRUPT};
    use mongodb::bson::doc;
    use std::sync::Arc;
    let env = crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_STREAM_URI")
                .or_else(|_| std::env::var("TEST_MONGODB_URI"))
                .unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("bank_pause_{}", instance_id()),
        ),
    ]);
    let store = Store::new(&env).await.unwrap();
    let l = Ledger {
        store: &store,
        issuer: "test",
        organization: "scope",
        author: OWNER,
    };
    let mut w = init(expense("incentive"));
    step(&mut w, OWNER, request("syntheticDebit")).unwrap();
    step(&mut w, R, approve()).unwrap();
    l.transact("seed", b"local", |row| {
        *row = w;
        Ok(Receipt {
            revision: 12,
            version: 11,
            instance: None,
        })
    })
    .await
    .unwrap();
    let submit = || {
        l.transact_fresh("original", b"synthetic transfer", true, |row| {
            row.settle(OWNER, "member", cmd(12, send()), now(), None)
        })
    };
    let (original, fresh) = submit().await.unwrap();
    assert!(fresh && l.operating(None).await.unwrap());
    let gate = Arc::new(Interruption {
        at: Cut::BeforeSend,
        reached: Default::default(),
        resume: Default::default(),
    });
    let send = INTERRUPT.scope(gate.clone(), l.simulate_bank(11, original.revision));
    let pause = async {
        gate.reached.notified().await;
        store
            .durable_collection("orbitLifecycle")
            .insert_one(doc! {
              "_id":{"issuer":"test","organization":"scope","year":0_i64},
              "revision":1_i64,"records":{"mode":"paused","resumed":0_i64}
            })
            .await
            .unwrap();
        assert!(!l.operating(None).await.unwrap());
        assert!(l.bank_proof(11).await.unwrap().is_none());
        gate.resume.notify_one();
    };
    let (result, _) = tokio::join!(send, pause);
    let proof = l.bank_proof(11).await.unwrap();
    let recovered = submit().await.unwrap();
    let booked = l.load().await.unwrap();
    println!(
        "pause before bank insert: status={result:?}, inserted={}, replay={}, fresh={}, open={}",
        proof.is_some(),
        recovered.0.revision,
        recovered.1,
        due(&booked).open
    );
    store.db.drop().await.unwrap();
    assert!(proof.is_none());
    assert!(matches!(
        result,
        Err(Failure::Auth(crate::ApiError(_, "company_paused")))
    ));
    assert_eq!(recovered, (original, false));
    assert_eq!(due(&booked).open, 1000);
}

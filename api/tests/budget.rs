use super::{BudgetCommand::*, *};

fn entry(key: &str, command: BudgetCommand) -> BudgetEntry {
    BudgetEntry {
        period: 202701,
        key: key.into(),
        command,
    }
}
fn opening(limits: [i64; 5]) -> BudgetEntry {
    let [company, department, project, employee, root] = limits;
    entry(
        "plan",
        Open {
            currency: "USD".into(),
            limits: BudgetLimits {
                company,
                department,
                project,
                employee,
                root,
            },
        },
    )
}
fn reserve(key: &str, amount: i64) -> BudgetEntry {
    entry(
        key,
        Reserve {
            amount,
            scope: BudgetScope {
                department: "news".into(),
                project: "weekly".into(),
                employee: "author".into(),
                root: "brief".into(),
            },
        },
    )
}
fn append(book: &mut BudgetBook, entry: BudgetEntry) -> BudgetBalance {
    let r = book.prepare("manager", &entry).unwrap();
    book.revision = r.revision;
    let result = r.balance.clone();
    book.receipts.push(r);
    result
}

#[test]
fn budget_only_confirmed_standalone_allows_a_plain_reservation() {
    assert!(!policy::reserve_transaction(true, false));
    assert!(policy::reserve_transaction(true, true));
    assert!(policy::reserve_transaction(false, false));
    assert!(policy::reserve_transaction(false, true));
}

#[test]
fn budget_all_five_limits_apply_to_sibling_orders() {
    for i in 0..5 {
        let mut caps = [500; 5];
        caps[i] = 100;
        let mut book = BudgetBook::default();
        append(&mut book, opening(caps));
        append(&mut book, reserve("child-1", 70));
        let mut next = reserve("child-2", 31);
        if let Reserve { scope, .. } = &mut next.command {
            if i != 1 {
                scope.department = "regional".into()
            }
            if i != 2 {
                scope.project = "next".into()
            }
            if i != 3 {
                scope.employee = "assistant".into()
            }
            if i != 4 {
                scope.root = "other".into()
            }
        }
        assert_eq!(
            book.prepare("manager", &next).unwrap_err().1,
            "budget_limit",
            "dimension {i}"
        );
        if let Reserve { amount, .. } = &mut next.command {
            *amount = 30;
        }
        assert_eq!(append(&mut book, next).held, 100);
    }
}

#[test]
fn budget_usage_is_not_a_charge_and_overage_is_not_erased() {
    let mut book = BudgetBook::default();
    assert!(book.prepare("m", &opening([0; 5])).is_err());
    append(&mut book, opening([100; 5]));
    assert!(book.prepare("m", &reserve("r", 0)).is_err());
    append(&mut book, reserve("r", 70));
    for unit in ["tokens", "seconds"] {
        let balance = append(
            &mut book,
            entry(
                unit,
                Usage {
                    reservation: "r".into(),
                    unit: unit.into(),
                    backend: None,
                    quantity: 45,
                },
            ),
        );
        assert_eq!(
            (balance.held, balance.spent, balance.available),
            (70, 0, 30)
        );
    }
    let invoice = Settle {
        reservation: "r".into(),
        amount: 120,
        rate: None,
    };
    let balance = append(&mut book, entry("invoice", invoice.clone()));
    assert_eq!(
        (balance.held, balance.spent, balance.available),
        (0, 120, -20)
    );
    assert!(book.prepare("m", &entry("duplicate", invoice)).is_err());
    assert!(book.prepare("m", &reserve("next", 1)).is_err());
    let credit = |amount| Refund {
        invoice: "invoice".into(),
        amount,
    };
    assert_eq!(append(&mut book, entry("credit", credit(35))).available, 15);
    assert!(book.prepare("m", &entry("extra", credit(86))).is_err());
    assert_eq!(append(&mut book, entry("final", credit(85))).available, 100);
}

#[test]
fn budget_capacity_leaves_room_to_close_pending_work() {
    assert!(!policy::room(2047, 1, false, false));
    assert!(policy::room(2047, 1, false, true));
    assert!(!policy::room(2047, 0, true, false));
    assert!(policy::room(2046, 0, true, false));
    assert!(policy::post(i64::MAX, i64::MAX, 0, 1, 0).is_none());
    assert!(policy::post(100, 1, 0, -2, 0).is_none());
    assert!(policy::post(100, 100, 0, -100, 0).is_some());
    assert!(key("issuer", "a", 202713).is_err());
    assert!(key("issuer", "a", 202700).is_err());
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn budget_two_replicas_share_one_journal_and_recover_lost_receipts() {
    let env = Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("orbit_budget_test_{}", mongodb::bson::oid::ObjectId::new()),
        ),
    ]);
    let a = store::Store::new(&env).await.unwrap();
    let b = store::Store::new(&env).await.unwrap();
    let first = a.durable_collection("companyBudgets");
    let second = b.durable_collection("companyBudgets");
    let id = key("issuer", "a", 202701).unwrap();
    apply(&first, &id, "manager", &opening([100; 5]), None)
        .await
        .unwrap();
    let (x, y) = (reserve("x", 70), reserve("y", 70));
    let (rx, ry) = tokio::join!(
        apply(&first, &id, "manager", &x, None),
        apply(&second, &id, "manager", &y, None)
    );
    let (accepted, other) = match (rx, ry) {
        (Ok(v), Err(e)) | (Err(e), Ok(v)) => (v, e),
        pair => panic!("one winner required, got {pair:?}"),
    };
    assert_eq!(other.0, StatusCode::CONFLICT);
    let key_won = accepted.entry.key.clone();
    let settle = entry(
        "bill",
        Settle {
            reservation: key_won.clone(),
            rate: None,
            amount: 45,
        },
    );
    let bill = apply(&second, &id, "manager", &settle, None).await.unwrap();
    assert_eq!(
        bill.balance,
        BudgetBalance {
            held: 0,
            spent: 45,
            available: 55
        }
    );
    assert_eq!(
        apply(&first, &id, "manager", &settle, None).await.unwrap(),
        bill
    );
    assert_eq!(
        apply(&first, &id, "manager", &accepted.entry, None)
            .await
            .unwrap(),
        accepted
    );
    for (actor, same_key) in [
        ("manager", reserve(&key_won, 71)),
        ("other", accepted.entry.clone()),
    ] {
        assert_eq!(
            apply(&second, &id, actor, &same_key, None)
                .await
                .unwrap_err()
                .0,
            StatusCode::CONFLICT
        );
    }
    let book = load(&first, &id).await.unwrap();
    assert_eq!((book.revision, book.receipts.len()), (3, 3));
    for tenant in [
        key("issuer", "b", 202701),
        key("other", "a", 202701),
        key("issuer", "a", 202702),
    ] {
        assert_eq!(load(&second, &tenant.unwrap()).await.unwrap().revision, 0);
    }
    a.db.drop().await.unwrap();
}

#[test]
fn budget_conversion_requires_consistent_evidence_and_an_unlocked_hold() {
    let mut book = BudgetBook::default();
    append(&mut book, opening([100; 5]));
    append(&mut book, reserve("hold", 70));
    let mut rate = BudgetRate {
        period: 202702,
        currency: "SGD".into(),
        original: 81,
        numerator: 3,
        denominator: 2,
        source: "bank-a".into(),
    };
    let bill = |rate: &BudgetRate| {
        entry(
            "bill",
            Settle {
                reservation: "hold".into(),
                amount: 122,
                rate: Some(rate.clone()),
            },
        )
    };
    book.protected_effects.push("hold".into());
    assert_eq!(
        book.prepare("m", &bill(&rate)).unwrap_err().1,
        "budget_effect_pending"
    );
    book.protected_effects.clear();
    for invalid in [
        BudgetRate {
            period: 202612,
            ..rate.clone()
        },
        BudgetRate {
            period: 202713,
            ..rate.clone()
        },
        BudgetRate {
            currency: "USD".into(),
            ..rate.clone()
        },
        BudgetRate {
            original: 9_007_199_254_740_992,
            ..rate.clone()
        },
        BudgetRate {
            source: "".into(),
            ..rate.clone()
        },
        BudgetRate {
            denominator: 0,
            ..rate.clone()
        },
    ] {
        assert!(book.prepare("m", &bill(&invalid)).is_err());
    }
    append(&mut book, bill(&rate));
    assert!(book
        .prepare(
            "m",
            &entry(
                "late",
                Quote {
                    reservation: "hold".into(),
                    backend: "late".into(),
                    amount: 1
                }
            )
        )
        .is_err());
    rate.numerator = 2;
    for invalid in [
        BudgetRate {
            original: 90,
            ..rate.clone()
        },
        BudgetRate {
            currency: "EUR".into(),
            ..rate.clone()
        },
        BudgetRate {
            period: 202701,
            ..rate.clone()
        },
    ] {
        assert!(book
            .prepare(
                "m",
                &entry(
                    "rewrite",
                    Revalue {
                        invoice: "bill".into(),
                        previous: "bill".into(),
                        rate: invalid
                    }
                )
            )
            .is_err());
    }
}

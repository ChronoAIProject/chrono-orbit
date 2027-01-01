use super::*;
#[test]
fn half_open_subscription_and_event_boundaries() {
    let window = [10, 20, 30, 40];
    for (at, state) in [
        (9, 1),
        (10, 2),
        (19, 2),
        (20, 3),
        (29, 3),
        (30, 5),
        (39, 5),
        (40, 6),
    ] {
        assert_eq!(
            policy::service_access(true, false, false, at, window),
            state
        );
    }
    assert_eq!(policy::service_access(true, false, true, 30, window), 4);
    assert_eq!(policy::service_access(true, true, true, 30, window), 7);
    assert_eq!(policy::service_access(false, false, true, 30, window), 0);
    assert!(policy::usage_event(20, 45, 20, 40, 1, false));
    assert!(!policy::usage_event(20, 45, 20, 40, 1, true));
    assert!(!policy::usage_event(40, 45, 20, 40, 1, false));
}

pub(super) fn priced(rules: Value) -> (Workspace, String, u64) {
    use crate::blueprint::{
        accounting_tests as acc,
        controls_tests::OWNER,
        governance_tests::{founded, R},
    };
    let mut w = founded(rules);
    for change in acc::source("USD", 450) {
        w.apply(
            OWNER,
            serde_json::from_value(json!({"expectedRevision":w.revision,"change":change})).unwrap(),
        )
        .unwrap();
    }
    acc::apply(&mut w, R, acc::settings(0)).unwrap();
    let id = w.instances[0].id.clone();
    let start = 1798761600u64;
    let rate = |sku: &str, price| json!({"sku":sku,"unit":"day","floor":0,"price":price,"taxBps":0,"discountLimitBps":0});
    let line =
        |sku: &str| json!({"sku":sku,"mode":"recurring","periods":15,"quantity":1,"discountBps":0});
    let terms:QuoteTerms=serde_json::from_value(json!({"agreement":"plan","kind":"initial","catalog":1,"policy":2,"customer":"buyer","sellerSigner":"a","buyerSigner":"b","scope":"service","obligation":"one cycle","capacity":"reserved","delivery":start+33*DAY,"expires":start-500,"lines":[line("standard"),line("plus")],"subscription":{"start":start,"trialDays":1,"graceDays":2,"meterSku":"meter","retentionDays":15,"autoRenew":false}})).unwrap();
    let card:RateCard=serde_json::from_value(json!({"revision":1,"actor":OWNER,"currency":"USD","source":"rates","rates":[rate("standard",10),rate("plus",20),rate("meter",3)]})).unwrap();
    let mut invalid = terms.clone();
    invalid.lines[0].periods += 3;
    assert!(invalid.cycle(&card).is_err());
    let amounts = terms
        .lines
        .iter()
        .zip(&card.rates)
        .map(|(l, r)| r.price(l).unwrap())
        .collect();
    w.sales.catalogs.push(card);
    w.sales.quotes.push(QuoteRecord {
        revision: 2,
        actor: OWNER.into(),
        at: start - 700,
        terms,
        currency: "USD".into(),
        amounts,
        total: 450,
        elevated: false,
        basis: None,
        run: "quote".into(),
        payload: "pricing fixture".into(),
    });
    let stub = |subject: &str| SignatureProof {
        subject: subject.into(),
        public_key: "fixture".into(),
        signature: "fixture".into(),
        start: 0,
        until: start,
    };
    w.sales.orders.push(OrderRecord {
        revision: 3,
        quote: 2,
        actor: OWNER.into(),
        at: start - 600,
        seller: stub("a"),
        buyer: stub("b"),
        affected_runs: vec![],
        affected_tickets: vec![],
    });
    (w, id, start)
}
#[test]
fn subscription_posts_only_exact_daily_terms_and_late_adjustments() {
    use crate::blueprint::{accounting_tests as acc, controls_tests::OWNER, governance_tests::R};
    let (mut w, id, start) = priced(acc::rules());
    let status = |w: &Workspace, day: u64| w.service_status(3, start + day * DAY).unwrap();
    let v = status(&w, 0);
    assert_eq!(
        (v.base, v.periods[0].amount, v.periods[1].amount),
        (450, 150, 300)
    );
    assert_eq!(v.periods[0].until, v.periods[1].from);
    assert_eq!(v.status, AccessState::Trial);
    assert!(!v.renewal_consent);
    assert_eq!(status(&w, 1).status, AccessState::Grace);
    assert_eq!(status(&w, 3).status, AccessState::Suspended);
    assert!(!w.support_live(3, start - 1));
    assert!(w.support_live(3, start));
    assert!(w.support_live(3, start + DAY));
    assert!(!w.support_live(3, start + 3 * DAY));
    assert!(!w.support_live(3, start + 31 * DAY));
    let mut sale = acc::sale();
    sale["gross"] = json!(450);
    sale["periods"] = json!(1);
    sale["prepaid"] = json!(false);
    sale["obligation"] = json!(v.obligation);
    let sale_id = acc::post(&mut w, acc::prepare(&id, "bill", 1, sale));
    assert_eq!(status(&w, 5).status, AccessState::Suspended);
    acc::post(
        &mut w,
        acc::prepare(
            &id,
            "paid",
            1,
            json!({"kind":"collect","sale":sale_id,"amount":450}),
        ),
    );
    assert_eq!(status(&w, 5).status, AccessState::Active);
    assert_eq!(status(&w, 15).current_sku.as_deref(), Some("standard"));
    assert_eq!(status(&w, 16).current_sku.as_deref(), Some("plus"));
    let mut reversed = w.clone();
    acc::post(
        &mut reversed,
        acc::prepare(
            &id,
            "reversal",
            1,
            json!({"kind":"reverse","original":sale_id+2}),
        ),
    );
    assert_eq!(status(&reversed, 5).status, AccessState::Suspended);
    assert!(w.support_live(3, start + 5 * DAY));
    assert!(!reversed.support_live(3, start + 5 * DAY));
    acc::post(
        &mut w,
        acc::prepare(
            &id,
            "fulfilled",
            1,
            json!({"kind":"deliver","sale":sale_id}),
        ),
    );
    acc::post(
        &mut w,
        acc::prepare(
            &id,
            "returned",
            1,
            json!({"kind":"return","sale":sale_id,"amount":10}),
        ),
    );
    let v = status(&w, 20);
    assert!(v.paid && v.refunded);
    assert_eq!(w.journals[0].schedule(sale_id).unwrap().cash, 440);
    let usage = |id: &str, units| ServiceStep::Usage {
        event: id.into(),
        occurred: start + 10 * DAY,
        units,
        evidence: "meter".into(),
    };
    let mut r = w.revision;
    let mut act = |w: &mut Workspace, day: u64, actor: &str, step| {
        let result = w.service_step(3, step, actor, r + 1, start + day * DAY);
        if result.is_ok() {
            r += 1;
        }
        result
    };
    act(&mut w, 15, OWNER, usage("reading", 5)).unwrap();
    act(
        &mut w,
        16,
        OWNER,
        ServiceStep::Dispute {
            evidence: "question".into(),
        },
    )
    .unwrap();
    assert_eq!(status(&w, 16).status, AccessState::Review);
    assert!(act(
        &mut w,
        17,
        OWNER,
        ServiceStep::Resolve {
            evidence: "self".into()
        }
    )
    .is_err());
    act(
        &mut w,
        18,
        R,
        ServiceStep::Resolve {
            evidence: "reviewed".into(),
        },
    )
    .unwrap();
    act(
        &mut w,
        19,
        OWNER,
        ServiceStep::Cancel {
            evidence: "signed request".into(),
        },
    )
    .unwrap();
    assert_eq!(status(&w, 30).status, AccessState::Active);
    assert!(act(&mut w, 30, OWNER, ServiceStep::Seal).is_err());
    assert_eq!(status(&w, 31).status, AccessState::Ended);
    act(&mut w, 31, OWNER, ServiceStep::Seal).unwrap();
    assert!(act(&mut w, 32, OWNER, usage("reading", 5)).is_err());
    act(&mut w, 33, OWNER, usage("late", 2)).unwrap();
    assert_eq!(status(&w, 33).unbilled, 6);
    act(&mut w, 34, OWNER, ServiceStep::Seal).unwrap();
    let amounts: Vec<_> = w
        .services
        .iter()
        .filter(|e| matches!(e.step, ServiceStep::Seal))
        .map(|e| e.amount)
        .collect();
    assert_eq!(amounts, vec![15, 6]);
    act(
        &mut w,
        35,
        OWNER,
        ServiceStep::Archive {
            export: "delivery receipt".into(),
            retention: "hold 15 days".into(),
        },
    )
    .unwrap();
    assert!(act(&mut w, 36, OWNER, usage("after", 1)).is_err());
    assert!(status(&w, 36).archived);
}

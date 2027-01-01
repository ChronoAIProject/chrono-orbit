use super::*;
use crate::blueprint::{accounting_tests as acc, controls_tests::OWNER, governance_tests::R};
use crate::store::Store;

fn act(w: &mut Workspace, actor: &str, at: u64, step: Value) -> Outcome<Receipt> {
    let cmd = serde_json::from_value(json!({"expectedRevision":w.revision,"step":step})).unwrap();
    w.change_software(actor, cmd, at)
}
fn report(w: &mut Workspace, at: u64) {
    let run = w.workflows.runs.last().unwrap();
    assert!(!w.send_allowed(run, at));
    let cmd = json!({"edition":4,"expectedRevision":w.revision,"need":{"scope":"correct"},"action":{"kind":"process","action":"correct","grant":"maker","entries":[{"object":run.key,"amountMinor":0,"run":run.id}]}});
    w.control(
        OWNER,
        "admin",
        serde_json::from_value(cmd).unwrap(),
        DutyFacts {
            chart: None,
            staffing: None,
            present: true,
        },
        at,
    )
    .unwrap();
    let run = w.workflows.runs.last().unwrap();
    assert!(w.send_allowed(run, at) && run.permitted(&w.workflows.versions, at));
    let r = w.releases.last().unwrap();
    w.record_guild(
        OWNER,
        true,
        DispatchReport {
            key: r.dispatch.clone(),
            ticket: format!("ticket-{}", r.opened.revision),
            state: DispatchState::Completed,
            evidence: format!("guild:demo:1:{}", "7".repeat(64)),
        },
        at,
    )
    .unwrap();
}

#[test]
fn exact_threshold_or_unknown() {
    assert!(policy::healthy_sample(100, 1, 100));
    assert!(!policy::release_comparison(100, 1, 100, 0, false));
    assert!(!policy::release_comparison(100, 0, 100, 1, true));
    assert!(!policy::release_comparison(0, 0, 100, 0, true));
    assert!(policy::release_comparison(100, 1, 1000, 10, true));
    assert!(!policy::healthy_sample(99, 1, 100));
    assert!(!policy::healthy_sample(0, 0, 0));
    assert!(!policy::healthy_sample(u32::MAX, u32::MAX, 9999));
    assert!(!policy::version_visible(false, true, false, true));
    assert!(!policy::version_visible(true, false, true, false));
    assert_eq!(policy::recovery_seconds(100, 99, true, true, true), None);
    assert!(!policy::promote_build(
        true, true, true, 100, 100, false, true
    ));
    assert!(!policy::promote_build(
        true, true, true, 100, 100, true, false
    ));
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn same_workflow_promote_stop_rollback_notify_recover_and_reconcile() {
    let mut charter = acc::rules();
    let control = crate::blueprint::improvement_tests::mandates();
    charter["articles"].as_array_mut().unwrap().push(
        control["articles"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone(),
    );
    let mut rule = control["controls"]["rules"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    rule["grants"][0]["objects"] = json!(["experiment-12", "experiment-19", "experiment-23"]);
    charter["controls"]["rules"]
        .as_array_mut()
        .unwrap()
        .push(rule);
    let (mut w, id, start) = super::super::tests::priced(charter);
    let store = Store::new(&crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("software_{}", instance_id()),
        ),
    ]))
    .await
    .unwrap();
    let db = Ledger {
        store: &store,
        author: OWNER,
        issuer: "issuer",
        organization: "org",
    };
    let trust = Signatories(vec![]);
    let contact = |w: &mut Workspace, at, action: Value| {
        w.support_change(&db,&trust,serde_json::from_value(json!({"expectedRevision":w.revision,"order":3,"incident":"search","action":action})).unwrap(),at).unwrap().revision
    };
    let feedback = contact(
        &mut w,
        start,
        json!({"kind":"open","priority":"urgent","calendar":{"open":0,"close":1440,"first":60,"solve":120,"duty":[],"holidays":[]},"contact":{"channel":"chat","reference":"source","text":"Slow search"}}),
    );
    let mut flow = crate::blueprint::improvement_tests::correction_flow();
    flow["nodes"][1]["action"]["goal"] = json!("Verify the candidate named in brief");
    let draft = w.revision + 1;
    for action in [
        json!({"kind":"save","graph":flow}),
        json!({"kind":"publish","draft":draft}),
    ] {
        w.apply(
            OWNER,
            serde_json::from_value(
                json!({"expectedRevision":w.revision,"change":{"kind":"flow","action":action}}),
            )
            .unwrap(),
        )
        .unwrap();
    }
    let version = w.revision;
    let propose = |candidate: &str, source| json!({"kind":"propose","plan":{"feedback":source,"workflow":version,"order":3,"sku":"standard","candidate":candidate.repeat(64),"cohort":[3],"baseline":{"event":format!("before_{candidate}"),"requests":100,"failures":2},"hypothesis":"Reduce search errors","risk":"Overload","minimum":100,"maxErrorBps":100}});
    let inspect =
        |release| json!({"kind":"inspect","release":release,"test":format!("suite-{release}")});
    let observe = |release, event: &str, requests, failures| json!({"kind":"observe","release":release,"order":3,"event":event,"requests":requests,"failures":failures});
    let decide = |release, adopt| json!({"kind":"decide","release":release,"adopt":adopt,"reason":"Latency review"});
    assert!(act(&mut w, OWNER, start, propose("a", feedback - 1)).is_err());
    let mut empty = propose("a", feedback);
    empty["plan"]["baseline"]["requests"] = json!(0);
    assert!(act(&mut w, OWNER, start, empty).is_err());
    let a = act(&mut w, OWNER, start, propose("a", feedback))
        .unwrap()
        .revision;
    assert!(act(&mut w, R, start, inspect(a)).is_err());
    assert!(act(&mut w, R, start, decide(a, true)).is_err());
    report(&mut w, start + 1);
    assert!(act(&mut w, OWNER, start + 2, inspect(a)).is_err());
    let mut bad = w.clone();
    bad.workflows.runs.last_mut().unwrap().reports[0].evidence = "unverified".into();
    assert!(act(&mut bad, R, start + 2, inspect(a)).is_err());
    act(&mut w, R, start + 2, inspect(a)).unwrap();
    assert_eq!(w.available_build(3, start + 2).unwrap().release, Some(a));
    assert!(act(&mut w, R, start + 3, decide(a, true)).is_err());
    act(&mut w, OWNER, start + 3, observe(a, "first", 99, 0)).unwrap();
    assert!(act(&mut w, R, start + 4, decide(a, true)).is_err());
    assert!(act(&mut w, R, start + 4, observe(a, "first", 1, 0)).is_err());
    let mut single = w.clone();
    act(&mut single, OWNER, start + 4, observe(a, "last", 1, 0)).unwrap();
    assert!(act(&mut single, R, start + 5, decide(a, true)).is_err());
    assert!(act(&mut w, R, start + 4, observe(a, "before_a", 1, 0)).is_err());
    act(&mut w, R, start + 4, observe(a, "last", 1, 0)).unwrap();
    assert!(act(&mut w, OWNER, start + 5, decide(a, true)).is_err());
    let mut revoked = w.clone();
    revoked.controls = ControlBook::default();
    assert!(act(&mut revoked, R, start + 5, decide(a, true)).is_err());
    act(&mut w, R, start + 5, decide(a, true)).unwrap();
    assert_eq!(w.available_build(3, start + DAY).unwrap().release, Some(a));
    assert_eq!(w.available_build(3, start + 3 * DAY).unwrap().release, None);
    let b = act(&mut w, OWNER, start + 6, propose("b", feedback))
        .unwrap()
        .revision;
    report(&mut w, start + 7);
    act(&mut w, R, start + 8, decide(b, false)).unwrap();
    assert!(act(&mut w, R, start + 8, inspect(b)).is_err());
    let c = act(&mut w, OWNER, start + 9, propose("c", feedback))
        .unwrap()
        .revision;
    report(&mut w, start + 10);
    act(&mut w, R, start + 11, inspect(c)).unwrap();
    // Persist the full pre-fault fixture. A dropped reply must not duplicate the incident.
    db.transact("canary", b"fixture", |dst| {
        *dst = w.clone();
        Ok(Receipt {
            revision: dst.revision,
            version: c,
            instance: Some(dst.releases[2].run.clone()),
        })
    })
    .await
    .unwrap();
    let fault_sample = observe(c, "bad", 100, 2);
    let key = "outage";
    let source = serde_json::to_vec(&fault_sample).unwrap();
    let applied = db
        .transact(key, &source, |dst| {
            act(dst, OWNER, start + 12, fault_sample)
        })
        .await
        .unwrap();
    let replay = db
        .transact(key, &source, |_| panic!("fault was already committed"))
        .await
        .unwrap();
    assert_eq!(applied, replay);
    w = db.load().await.unwrap();
    let fault = applied.revision;
    assert_eq!(
        w.releases[2].incident.as_ref().unwrap().fault.mark.revision,
        fault
    );
    let other = Ledger {
        organization: "different",
        ..db
    };
    assert!(other.load().await.unwrap().releases.is_empty());
    assert_eq!(w.available_build(3, start + 12).unwrap().release, Some(a));
    assert!(act(&mut w, R, start + 13, decide(c, true)).is_err());
    assert!(act(&mut w, R, start + 13, propose("d", feedback)).is_err());
    let recover =
        |name: &str| json!({"kind":"recover","release":c,"event":name,"requests":100,"failures":0});
    assert!(act(&mut w, OWNER, start + 13, recover("bad")).is_err());
    let mut missing = w.clone();
    missing.releases[2].incident.as_mut().unwrap().rollback = None;
    missing.releases[0].phase = RolloutPhase::Stopped;
    assert!(act(&mut missing, OWNER, start + 52, recover("healthy")).is_err());
    act(&mut w, OWNER, start + 52, recover("healthy")).unwrap();
    let review = json!({"kind":"review","release":c,"correction":"Cap concurrent queries"});
    assert!(act(&mut w, R, start + 53, review.clone()).is_err());
    let reply = |reference: String| json!({"kind":"reply","wait":false,"contact":{"channel":"chat","reference":reference,"text":"Search restored"}});
    let link = |contact| json!({"kind":"followUp","release":c,"order":3,"contact":contact});
    let wrong = contact(&mut w, start + 54, reply("other".into()));
    assert!(act(&mut w, R, start + 54, link(wrong)).is_err());
    let reference = format!("outage-{fault}-3");
    let right = contact(&mut w, start + 55, reply(reference.clone()));
    act(&mut w, OWNER, start + 56, link(right)).unwrap();
    assert!(act(&mut w, OWNER, start + 57, review.clone()).is_err());
    act(&mut w, R, start + 57, review).unwrap();
    let incident = w.releases[2].incident.as_ref().unwrap();
    assert_eq!(
        incident.seconds,
        Some(incident.recovery.as_ref().unwrap().mark.at - incident.fault.mark.at)
    );
    assert_eq!(incident.seconds, Some(40));
    let mut sale = acc::sale();
    sale["gross"] = json!(450);
    sale["periods"] = json!(1);
    sale["prepaid"] = json!(false);
    sale["obligation"] = json!("subscription-3");
    let bill = acc::post(&mut w, acc::prepare(&id, "invoice", 1, sale));
    acc::post(
        &mut w,
        acc::prepare(
            &id,
            "paid",
            1,
            json!({"kind":"collect","sale":bill,"amount":450}),
        ),
    );
    acc::post(
        &mut w,
        acc::prepare(&id, "delivery", 1, json!({"kind":"deliver","sale":bill})),
    );
    let mut credit = acc::prepare(
        &id,
        "incident",
        1,
        json!({"kind":"return","sale":bill,"amount":10}),
    );
    credit["input"]["evidence"] = json!(reference);
    let voucher = acc::post(&mut w, credit);
    let at = start + 4 * DAY;
    assert!(w.incident_credit("stranger", at, fault, 3).is_none());
    assert!(w.incident_credit(OWNER, at, fault + 1, 3).is_none());
    assert_eq!(
        w.incident_credit(OWNER, at, fault, 3).unwrap().voucher,
        voucher
    );
    assert_eq!(w.journals[0].schedule(bill).unwrap().cash, 440);
    assert_eq!(w.available_build(3, at).unwrap().release, Some(a));
    assert_eq!(
        w.available_build(3, start + 16 * DAY).unwrap().release,
        None
    );
    let mut outside = w.clone();
    let mut quote = outside.sales.quotes[0].clone();
    quote.revision = 51;
    quote.terms.agreement = "separate".into();
    let mut other_order = outside.sales.orders[0].clone();
    other_order.revision = 52;
    other_order.quote = 51;
    outside.sales.quotes.push(quote);
    outside.sales.orders.push(other_order);
    assert_eq!(
        outside.available_build(52, start + 58).unwrap().release,
        Some(a)
    );
    let incident = outside.releases[2].incident.take().unwrap();
    outside.releases[2].phase = RolloutPhase::Canary;
    assert_eq!(
        outside.available_build(3, start + 58).unwrap().release,
        Some(c)
    );
    assert_eq!(
        outside.available_build(52, start + 58).unwrap().release,
        Some(a)
    );
    assert_eq!(incident.notices.len(), 1);
    let view = w.clone().software_view(OWNER, at);
    assert_eq!(view.credits.len(), 1);
    println!("SOFTWARE_VIEW {}", serde_json::to_string(&view).unwrap());
    println!(
        "SOFTWARE_SNAPSHOT {}",
        serde_json::to_string(&w.clone().snapshot(OWNER)).unwrap()
    );
    acc::post(
        &mut w,
        acc::prepare(
            &id,
            "reverse",
            1,
            json!({"kind":"reverse","original":voucher}),
        ),
    );
    assert!(w.incident_credit(OWNER, at, fault, 3).is_none());
    store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn signed_renewal_has_a_distinct_cycle_and_no_inherited_payment() {
    use crate::blueprint::decision_tests::{row, table_graph};
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let key = || {
        let der = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        Ed25519KeyPair::from_pkcs8(der.as_ref()).unwrap()
    };
    let (seller, buyer) = (key(), key());
    let grant = |party: &str, subject: &str, k: &Ed25519KeyPair| json!({"issuer":"test","organization":"org","party":party,"subject":subject,"publicKey":STANDARD.encode(k.public_key().as_ref()),"start":1,"until":4102444800u64});
    let settings = crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("renew_{}", instance_id()),
        ),
        (
            "ORBIT_CONTRACT_SIGNERS".into(),
            json!([grant("org", "a", &seller), grant("buyer", "b", &buyer)]).to_string(),
        ),
    ]);
    let trust = Signatories::read(&settings).unwrap();
    let store = Store::new(&settings).await.unwrap();
    let db = Ledger {
        store: &store,
        author: OWNER,
        issuer: "test",
        organization: "org",
    };
    let (old, _, start) = super::super::tests::priced(acc::rules());
    let mut w = Workspace {
        revision: 3,
        sales: old.sales,
        ..Workspace::default()
    };
    let end = start + 31 * DAY;
    let mut review = row("review", "deny");
    review["verdict"] = json!({"kind":"review","serial":false,"veto":true,"quorum":1,"seats":[{"role":"finance","principal":R}]});
    let mut graph = table_graph(json!([review]));
    graph["nodes"][0]["action"]["table"]["action"] = json!("quote");
    let flow = |w: &mut Workspace, subject: &str, at: u64, action: Value| {
        let mut r = Receipt {
            revision: w.revision + 1,
            version: 0,
            instance: None,
        };
        w.workflows
            .change(subject, serde_json::from_value(action).unwrap(), &mut r, at)
            .unwrap();
        w.revision = r.revision;
    };
    flow(&mut w, OWNER, start, json!({"kind":"save","graph":graph}));
    flow(&mut w, OWNER, start, json!({"kind":"publish","draft":4}));
    let sign = |w: &mut Workspace, at, action: Value| {
        w.sales_change(
            &db,
            &trust,
            serde_json::from_value(json!({"expectedRevision":w.revision,"action":action})).unwrap(),
            at,
        )
    };
    let mut next = w.sales.quotes[0].terms.clone();
    next.policy = 5;
    next.kind = QuoteKind::Renew;
    next.replaces = Some(2);
    next.expires = end + 600;
    next.delivery = end + 33 * DAY;
    let cycle = next.subscription.as_mut().unwrap();
    cycle.start = end + DAY;
    cycle.auto_renew = true;
    sign(&mut w, end - 10, json!({"kind":"propose","terms":next})).unwrap();
    let run = w.workflows.runs.last().unwrap();
    let approval = json!({"kind":"signal","run":run.id,"activation":1,"key":"vote","signal":{"kind":"decide","reply":{"binding":run.decisions[0].binding,"seat":0,"approved":true}}});
    let payload = w.sales.quotes.last().unwrap().payload.as_bytes();
    let body = json!({"kind":"execute","quote":6,"seller":STANDARD.encode(seller.sign(payload).as_ref()),"buyer":STANDARD.encode(buyer.sign(payload).as_ref())});
    assert!(sign(&mut w, end - 8, body.clone()).is_err());
    flow(&mut w, R, end - 7, approval);
    assert!(sign(&mut w, end - 1, body.clone()).is_err());
    let new = sign(&mut w, end, body).unwrap().revision;
    assert!(!w.available_build(3, end).unwrap().entitled);
    let linked = w.available_build(new, end).unwrap();
    assert_eq!(linked.prior, Some(3));
    assert!(linked.renewed && !linked.entitled);
    assert!(w.available_build(new, end + DAY).unwrap().entitled);
    sign(
        &mut w,
        end + DAY,
        json!({"kind":"subscription","order":new,"step":{"kind":"cancel","evidence":"request"}}),
    )
    .unwrap();
    let period = w.service_status(new, end + DAY).unwrap();
    assert!(period.entitled() && period.canceled && !period.renewal_consent && !period.paid);
    assert_ne!(
        period.obligation,
        w.service_status(3, end).unwrap().obligation
    );
    assert!(!w.available_build(new, end + 4 * DAY).unwrap().entitled);
    println!(
        "SOFTWARE_RENEW {} {}",
        serde_json::to_string(&linked).unwrap(),
        serde_json::to_string(&period).unwrap()
    );
    store.db.drop().await.unwrap();
}

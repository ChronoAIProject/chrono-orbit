use super::*;

fn at(s: &str) -> u64 {
    s.parse::<DateTime<chrono::Utc>>().unwrap().timestamp() as u64
}

#[test]
fn support_holiday_extra_shift_wait_and_once_per_deadline() {
    let fri = at("2027-01-01T16:30:00Z");
    let sun = at("2027-01-03T09:30:00Z");
    let tue = at("2027-01-05T09:15:00Z");
    let cal = DutyCalendar {
        open: 540,
        close: 1020,
        first: 60,
        solve: 120,
        holidays: BTreeSet::from(["2027-01-04".into()]),
        duty: BTreeSet::from(["2027-01-03".into()]),
    };
    cal.validate().unwrap();
    let mut c = SupportCase {
        order: 7,
        incident: "slow".into(),
        priority: Priority::Urgent,
        calendar: cal,
        owner: "team".into(),
        rounds: vec![],
    };
    let msg = |id: &str| Contact {
        channel: SupportChannel::Chat,
        reference: id.into(),
        text: "private".into(),
    };
    c.contact(
        SupportAction::Open {
            calendar: c.calendar.clone(),
            priority: c.priority,
            contact: msg("in"),
        },
        "x",
        1,
        fri,
    )
    .unwrap();
    let mut w = Workspace {
        revision: 1,
        support: vec![c],
        ..Default::default()
    };
    assert_eq!(w.next_wake(), Some(sun));
    assert!(w.fire_once(1, sun, sun - 1).is_err());
    w.fire_once(1, sun, sun).unwrap();
    assert!(w.fire_once(1, sun, sun).is_err());
    assert!(w.fire_once(2, sun, sun).is_err());
    w.support[0]
        .contact(
            SupportAction::Reply {
                contact: msg("out"),
                wait: true,
            },
            "x",
            3,
            sun + 900,
        )
        .unwrap();
    assert_eq!(w.next_wake(), None);
    w.support[0]
        .contact(
            SupportAction::Receive {
                contact: msg("again"),
            },
            "x",
            4,
            tue,
        )
        .unwrap();
    assert_eq!(w.next_wake(), Some(tue + 2700));
    w.fire_once(2, tue + 2700, tue + 2701).unwrap();
    assert!(w.next_wake().is_none());
    assert_eq!(w.support[0].rounds[0].escalations.len(), 2);
    println!("SLA {}", serde_json::to_string(&w.support).unwrap());
}
#[test]
fn support_false_completion_refunds_and_unstudied_claims() {
    assert!(!policy::support_resolved(false, true, true, false, false));
    assert!(!policy::repair_ready(
        true, true, true, false, true, false, false
    ));
    assert!(!policy::customer_paid(true, true, true, true, true, false));
    assert!(!policy::customer_paid(true, true, true, true, false, true));
    assert!(!policy::customer_paid(
        true, false, true, true, false, false
    ));
    assert!(!policy::customer_paid(
        true, true, false, true, false, false
    ));
    assert!(policy::customer_paid(true, true, true, true, false, false));
    assert!(!policy::support_learning(
        true, true, true, true, false, true, true
    ));
}

#[test]
fn support_knowledge_requires_the_bound_study_and_actual_owner() {
    use crate::blueprint::{controls_tests::OWNER, governance_tests::R, improvement_tests::*};
    let mut w = configured();
    let mut launch = launch_cmd(200);
    launch["action"]["order"]["cause"] = json!("support-6");
    act(&mut w, launch, OWNER, 200).unwrap();
    let calendar = DutyCalendar {
        open: 0,
        close: 1440,
        first: 45,
        solve: 120,
        holidays: BTreeSet::new(),
        duty: BTreeSet::new(),
    };
    let mut round = SupportRound::begin(&calendar, 6, 150).unwrap();
    round.proposal = Some("support-6".into());
    round.related = Some(5);
    round.remedies.push(Remedy {
        cause: RootCause::Billing,
        ticket: "private".into(),
        payload: "private".into(),
        contact_revision: 7,
        at: 170,
        by: "admin".into(),
    });
    round.confirmation = Some(Confirmation {
        at: 180,
        actor: "admin".into(),
        proof: SignatureProof {
            subject: "private".into(),
            public_key: "fixture".into(),
            signature: "fixture".into(),
            start: 1,
            until: 300,
        },
    });
    let mut c = SupportCase {
        order: 3,
        incident: "private".into(),
        owner: OWNER.into(),
        priority: Priority::Normal,
        rounds: vec![SupportRound::begin(&calendar, 5, 130).unwrap(), round],
        calendar,
    };
    let learn =
        |w: &Workspace, c: &SupportCase, who: &str| w.support_lesson(c, who, "fix_one".into(), 210);
    assert!(learn(&w, &c, OWNER).is_err());
    deliver(&mut w, DispatchState::Completed);
    assert!(learn(&w, &c, OWNER).is_err());
    act(&mut w, study_cmd("fix_one", 10, 204, 10, "adopt"), R, 209).unwrap();
    assert!(learn(&w, &c, R).is_err());
    let lesson = learn(&w, &c, OWNER).unwrap();
    c.rounds[1].proposal = Some("other".into());
    assert!(learn(&w, &c, OWNER).is_err());
    c.rounds[1].proposal = Some("support-6".into());
    c.rounds[1].lesson = Some(lesson);
    w.support.push(c);
    let view = w.support_view(OWNER, 210);
    assert_eq!(
        serde_json::to_value(&view.knowledge).unwrap(),
        json!(["billing"])
    );
    println!(
        "support study {} {}",
        serde_json::to_string(&view.knowledge).unwrap(),
        serde_json::to_string(&view.cases[0].rounds[1].lesson).unwrap()
    )
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn support_two_restarted_clock_clients_persist_both_breaches_once() {
    use crate::store::Store;
    use mongodb::bson::doc;
    let settings = crate::Settings::from([
        (
            "MONGODB_URI".into(),
            std::env::var("TEST_MONGODB_URI").unwrap(),
        ),
        (
            "MONGODB_DATABASE".into(),
            format!("support_{}", instance_id()),
        ),
    ]);
    let first = Store::new(&settings).await.unwrap();
    let second = Store::new(&settings).await.unwrap();
    let a = Ledger {
        store: &first,
        issuer: "issuer",
        organization: "org-a",
        author: "orbit:clock",
    };
    let b = Ledger {
        store: &second,
        ..a
    };
    let opened = at("2027-01-01T10:00:00Z");
    let due = opened + 3600;
    let cal = DutyCalendar {
        open: 540,
        close: 1020,
        first: 60,
        solve: 60,
        holidays: BTreeSet::new(),
        duty: BTreeSet::new(),
    };
    a.transact("seed", b"before restart", |w| {
        let r = SupportRound::begin(&cal, 1, opened)?;
        w.support.push(SupportCase {
            order: 7,
            owner: "team".into(),
            incident: "slow".into(),
            priority: Priority::Urgent,
            calendar: cal,
            rounds: vec![r],
        });
        w.revision = 1;
        Ok(Receipt {
            revision: 1,
            version: 7,
            instance: None,
        })
    })
    .await
    .unwrap();
    let rows = second.durable_collection("orbitBlueprints");
    let before = rows.find_one(doc! {}).await.unwrap().unwrap();
    assert_eq!(before.get_i64("wakeAt").unwrap(), due as i64);
    let key = format!("clock-1-{due}");
    let fire = |w: &mut Workspace| w.fire_once(1, due, due + 30);
    let (x, y) = tokio::join!(
        a.transact_fresh(&key, key.as_bytes(), false, fire),
        b.transact_fresh(&key, key.as_bytes(), false, fire)
    );
    let (x, y) = (x.unwrap(), y.unwrap());
    assert_eq!(x.0, y.0);
    assert_ne!(x.1, y.1);
    assert!(
        !b.transact_fresh(&key, key.as_bytes(), false, fire)
            .await
            .unwrap()
            .1
    );
    let saved = a.load().await.unwrap();
    let e = &saved.support[0].rounds[0].escalations;
    assert_eq!(e.len(), 2);
    assert_ne!(e[0].first, e[1].first);
    assert_eq!(saved.revision, 2);
    assert!(!rows
        .find_one(doc! {})
        .await
        .unwrap()
        .unwrap()
        .contains_key("wakeAt"));
    println!("support wake {:?}", e);
    first.db.drop().await.unwrap();
}

#[test]
fn support_contacts_claims_and_recurrence_are_scoped() {
    assert!(!policy::service_contact(
        true,
        false,
        true,
        1,
        true,
        true,
        (true, false, false)
    ));
    assert!(!policy::service_contact(
        true,
        false,
        true,
        1,
        true,
        true,
        (false, true, false)
    ));
    assert!(!policy::service_contact(
        true,
        false,
        true,
        1,
        true,
        true,
        (false, false, true)
    ));
    assert!(!policy::service_contact(
        true,
        false,
        true,
        8193,
        true,
        true,
        (false, false, false)
    ));
    assert!(!policy::service_contact(
        true,
        false,
        true,
        1,
        false,
        true,
        (false, true, true)
    ));
    assert!(policy::service_contact(
        true,
        false,
        true,
        8192,
        true,
        true,
        (false, true, true)
    ));
    assert!(!policy::claim_matches(
        true, true, true, true, 1001, 1000, true
    ));
    assert!(!policy::claim_matches(
        true, false, true, true, 1000, 1000, true
    ));
    assert!(!policy::support_reader(true, true, true, true, 10, 30, 30));
    assert!(!policy::support_reader(true, true, false, true, 10, 30, 10));
    assert!(!policy::repeat_incident(false, true, true, true, true));
    assert!(!policy::repeat_incident(true, true, true, false, true));
    assert!(policy::repeat_incident(true, true, true, true, true));
    assert!(!policy::service_window(540, 599, 10, 60, 0));
    assert!(!policy::service_window(540, 600, 61, 60, 0));
    assert!(!policy::support_start(false, false, false, false, false));
    assert!(!policy::support_start(true, false, false, true, false));
    assert!(policy::support_start(true, false, false, true, true));
}

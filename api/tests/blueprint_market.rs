use super::*;

#[test]
fn market_rounding_conserves_credits() {
    for count in 1..=10000 {
        let (portion, remainder) = policy::campaign_share(count).unwrap();
        assert_eq!(portion * count + remainder, 10000);
        assert!(remainder < count)
    }
    assert_eq!(policy::campaign_share(0), None);
    assert_eq!(policy::conversion_bps(0, 0), None);
}

fn setup() -> Workspace {
    let mut w = Workspace::default();
    for change in [
        json!({"kind":"draft","definition":tests::graph()}),
        json!({"kind":"publish","draft":1}),
    ].into_iter().chain((1..=4).map(|i| json!({"kind":"create","version":2,"record":{"object":"brief","values":{"title":format!("interview-{i}")}}}))) {
        w.apply("maker",serde_json::from_value(json!({"expectedRevision":w.revision,"change":change})).unwrap()).unwrap();
    }
    w
}
fn post(w: &mut Workspace, at: u64, action: Value) -> Outcome<i64> {
    let revision = w.revision + 1;
    let mut r = Receipt {
        revision,
        version: revision,
        instance: None,
    };
    w.market_change("maker", serde_json::from_value(action).unwrap(), &mut r, at)?;
    w.revision = revision;
    Ok(revision)
}
fn book(w: &Workspace) -> Value {
    serde_json::to_value(&w.market).unwrap()
}
fn capture(w: &mut Workspace, index: usize, campaign: Option<&str>) -> Outcome<i64> {
    let instance = w.instances[index].id.clone();
    post(
        w,
        10 + index as u64,
        json!({"kind":"capture","instance":instance,"customer":"alpha","segment":"studio","evidence":"interview","owner":"maker","due":120,"campaign":campaign}),
    )
}
fn advance(stage: &str, owner: &str) -> Value {
    json!({"kind":"advance","customer":"alpha","stage":stage,"owner":owner,"due":100,"evidence":"decision"})
}
fn queue(customer: &str, purpose: &str) -> Value {
    json!({"kind":"queue","customer":customer,"purpose":purpose,"channel":"mail"})
}
fn consent(purpose: &str) -> Value {
    json!({"kind":"consent","customer":"alpha","channel":"mail","purpose":purpose,"until":40,"evidence":"explicit"})
}
fn report() -> Value {
    json!({"kind":"measure","from":10,"until":31})
}
fn split(w: &Workspace) -> Value {
    json!({"kind":"separate","customer":"alpha","target":"beta","instance":w.instances[0].id,"evidence":"correction","owner":"sales","due":100})
}
#[test]
fn market_separation_revokes_both_sides_without_losing_evidence() {
    let mut a = setup();
    let mut other = setup();
    capture(&mut other, 0, None).unwrap();
    let independent = book(&other);
    for i in 0..3 {
        capture(&mut a, i, Some("spring")).unwrap();
    }
    assert!(capture(&mut a, 2, Some("other")).is_err());
    assert_eq!(book(&a)["customers"].as_array().unwrap().len(), 1);
    let original = book(&a)["customers"][0]["sources"][0].clone();
    post(&mut a, 15, consent("marketing")).unwrap();
    post(&mut a, 16, queue("alpha", "marketing")).unwrap();
    let correction = split(&a);
    post(&mut a, 17, correction.clone()).unwrap();
    assert!(post(&mut a, 18, correction).is_err());
    for customer in ["alpha", "beta"] {
        assert!(
            post(&mut a, 18, queue(customer, "marketing")).is_err(),
            "{customer}"
        );
    }
    let result = book(&a);
    assert_eq!(
        result["customers"][0]["sources"].as_array().unwrap().len(),
        2
    );
    assert_eq!(result["customers"][1]["sources"][0], original);
    assert_eq!(
        result["customers"][0]["messages"][0]["status"],
        "suppressed"
    );
    assert_eq!(result["customers"][0]["permissions"][0]["until"], 40);
    assert_eq!(result["corrections"][0]["target"], "beta");
    assert_eq!(book(&other), independent);
}
#[test]
fn market_service_and_marketing_are_independent_even_at_loss_and_expiry() {
    let mut w = setup();
    capture(&mut w, 0, None).unwrap();
    post(&mut w, 15, consent("marketing")).unwrap();
    assert!(post(&mut w, 16, queue("alpha", "service")).is_err());
    post(&mut w, 17, consent("service")).unwrap();
    let q = post(&mut w, 18, queue("alpha", "service")).unwrap();
    post(&mut w, 19, queue("alpha", "marketing")).unwrap();
    post(&mut w, 20, advance("lost", "maker")).unwrap();
    assert!(post(&mut w, 20, queue("alpha", "marketing")).is_err());
    let send = |id| json!({"kind":"simulate","customer":"alpha","queued":id});
    post(&mut w, 21, send(q)).unwrap();
    let next = post(&mut w, 39, queue("alpha", "service")).unwrap();
    assert!(post(&mut w, 40, send(next)).is_err());
    assert!(post(&mut w, 40, queue("alpha", "service")).is_err());
    let messages = &book(&w)["customers"][0]["messages"];
    assert_eq!(messages[0]["status"], "simulated");
    assert_eq!(messages[1]["status"], "suppressed");
    assert!(!policy::capture_source(
        true,
        true,
        true,
        true,
        9_007_199_254_740_992,
        0
    ));
}
#[test]
fn market_first_qualification_uses_unique_campaigns_and_fixed_half_open_cohort() {
    let mut w = setup();
    for (i, c) in [Some("a"), Some("a"), Some("b"), None]
        .into_iter()
        .enumerate()
    {
        capture(&mut w, i, c).unwrap();
    }
    assert!(post(&mut w, 14, advance("handoff", "ops")).is_err());
    let first = post(&mut w, 15, advance("qualified", "maker")).unwrap();
    assert!(post(&mut w, 16, advance("handoff", "maker")).is_err());
    for (i, (stage, owner)) in [
        ("handoff", "ops"),
        ("lost", "ops"),
        ("nurture", "ops"),
        ("qualified", "ops"),
    ]
    .into_iter()
    .enumerate()
    {
        post(&mut w, 17 + i as u64, advance(stage, owner)).unwrap();
    }
    assert!(post(&mut w, 29, report()).is_err());
    post(&mut w, 30, report()).unwrap();
    post(&mut w, 31, report()).unwrap();
    let reports = &book(&w)["reports"];
    assert_eq!(reports[0]["credits"], reports[1]["credits"]);
    assert_eq!(reports[0]["cohort"], json!(["alpha"]));
    assert_eq!(reports[0]["converted"], 1);
    assert_eq!(reports[0]["conversionBps"], 10000);
    let credits = reports[0]["credits"].as_array().unwrap();
    assert_eq!(
        credits
            .iter()
            .map(|c| c["basisPoints"].as_u64().unwrap())
            .sum::<u64>(),
        10000
    );
    assert!(credits.iter().all(|c| c["qualification"] == first));
    assert_eq!(credits.iter().filter(|c| c["campaign"] == "a").count(), 1);
    assert_eq!(
        credits
            .iter()
            .filter(|c| c["campaign"].is_null())
            .map(|c| c["basisPoints"].as_u64().unwrap())
            .sum::<u64>(),
        3334
    );
    for (i, (from, until, rate)) in [(10, 15, json!(0)), (11, 31, Value::Null)]
        .into_iter()
        .enumerate()
    {
        post(
            &mut w,
            32,
            json!({"kind":"measure","from":from,"until":until}),
        )
        .unwrap();
        assert_eq!(book(&w)["reports"][2 + i]["conversionBps"], rate);
    }
}
#[test]
fn market_removed_only_eligible_source_does_not_credit_a_late_campaign() {
    let mut w = setup();
    capture(&mut w, 0, Some("a")).unwrap();
    post(&mut w, 11, advance("qualified", "maker")).unwrap();
    capture(&mut w, 2, Some("late")).unwrap();
    let correction = split(&w);
    post(&mut w, 13, correction).unwrap();
    post(&mut w, 30, report()).unwrap();
    let r = &book(&w)["reports"][0];
    assert_eq!(r["conversionBps"], 5000);
    assert!(r["credits"][0]["campaign"].is_null());
    assert_eq!(r["credits"][0]["basisPoints"], 10000);
}

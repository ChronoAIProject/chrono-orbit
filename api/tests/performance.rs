use super::departments::{PEER, THIRD};
use super::staffing::{approve, cmd, hire, onboard, setup_with, trial, uuid, write};
use super::*;

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn performance_promotion_requires_new_skill_and_live_qualification() {
    let (_n, _g, app, other, h, p, state) = setup_with(Default::default()).await;
    seed(&app, &h, &p).await;
    write(&app, &h, &p, 7, period(), 200).await;
    write(&app, &h, &p, 8, assess(3, 0), 200).await;
    write(
        &app,
        &h,
        &p,
        9,
        review(json!({"kind":"develop","result":uuid(9),"points":0,"plan":"editor"})),
        200,
    )
    .await;
    let mut job = approve("editor", 1);
    job["position"]["skills"][0]["version"] = json!("2");
    write(&app, &h, &p, 10, job, 200).await;
    let mut low = trial("editor", PEER);
    low["answers"] = json!([0, 0]);
    write(&app, &h, &p, 11, low, 200).await;
    let promote = |id| {
        review(json!({"kind":"nominate","track":"promotion","result":uuid(9),"trial":uuid(id)}))
    };
    write(&app, &h, &p, 12, promote(12), 409).await;
    write(&app, &h, &p, 12, trial("editor", PEER), 200).await;
    write(&app, &h, &p, 13, promote(13), 200).await;
    let appoint = review(json!({"kind":"appoint","nomination":uuid(14),"share":50,"costMinor":10}));
    state.lock().unwrap().offline = true;
    write(&app, &h, &p, 14, appoint.clone(), 409).await;
    state.lock().unwrap().offline = false;
    write(&app, &h, &p, 14, appoint, 200).await;
    write(&app, &h, &p, 15, onboard(15), 409).await;
    let second = login(&other, FOUNDER).await;
    for (position, agents) in [("editor", json!([])), ("desk", json!([PEER, THIRD]))] {
        let route = format!("{p}/route?position={position}&scope={position}");
        assert_eq!(
            expect(&other, M::GET, &route, &second, Value::Null, 200).await["agents"],
            agents
        )
    }
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn performance_does_not_credit_the_same_work_to_another_appointment() {
    let (_n, _g, app, other, h, p, _) = setup_with(Default::default()).await;
    seed(&app, &h, &p).await;
    write(&app, &h, &p, 7, period(), 200).await;
    write(&app, &h, &p, 8, assess(3, 0), 200).await;
    let mut duplicate = assess(3, 0);
    duplicate["order"]["appointment"] = json!(uuid(6));
    write(&app, &h, &p, 9, duplicate, 200).await;
    let second = login(&other, FOUNDER).await;
    let v = expect(&other, M::GET, &p, &second, Value::Null, 200).await;
    assert_eq!(
        v["performance"]["results"][1]["reasons"],
        json!(["duplicateCredit"])
    );
    assert!(v["performance"]["results"][1]["points"].is_null());
    app.store.db.drop().await.unwrap();
}

fn review(order: Value) -> Value {
    json!({"kind":"performance","order":order})
}
fn period() -> Value {
    review(
        json!({"kind":"publish","terms":{"position":"desk","start":now()-1,"end":now()+300,"minimum":10,"baselineMinor":100,
        "weights":{"quality":40,"time":20,"customer":20,"safety":10,"cost":10}}}),
    )
}
fn assess(a: i64, returns: usize) -> Value {
    let mut rows = (0..10)
        .map(|i| {
            json!({"work":format!("work-{a}-{i}"),"at":now(),"evidence":"local-sample",
    "rework":i<returns,"onTime":true,"accepted":true,"safe":true,"costMinor":50})
        })
        .collect::<Vec<_>>();
    rows.push(rows[0].clone());
    review(
        json!({"kind":"assess","period":uuid(8),"appointment":uuid(a),"samples":rows,"conflict":false}),
    )
}
async fn seed(app: &App, h: &HeaderMap, p: &str) {
    for (i, c) in [
        approve("desk", 2),
        trial("desk", PEER),
        hire(2, 50),
        onboard(3),
        trial("desk", THIRD),
        hire(5, 50),
        onboard(6),
    ]
    .into_iter()
    .enumerate()
    {
        write(app, h, p, i as i64, c, 200).await;
    }
}
async fn independent(app: &App, h: &HeaderMap, p: &str, n: i64, order: Value, code: u16) -> Value {
    let mut input = cmd(n, review(order));
    input["subject"] = json!(GUEST);
    expect(app, M::PUT, p, h, input, code).await
}
#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn performance_defers_invalid_or_incomplete_evidence_with_explicit_reasons() {
    let (_n, _g, app, _other, h, p, _) = setup_with(Default::default()).await;
    seed(&app, &h, &p).await;
    let mut bad = period();
    bad["order"]["terms"]["weights"]["cost"] = json!(5);
    write(&app, &h, &p, 7, bad, 200).await;
    let mut empty = assess(3, 0);
    empty["order"]["samples"] = json!([]);
    write(&app, &h, &p, 8, empty, 200).await;
    let mut missing = assess(6, 0);
    missing["order"]["samples"][1]["costMinor"] = Value::Null;
    missing["order"]["samples"][2]["evidence"] = Value::Null;
    missing["order"]["samples"][10]["rework"] = json!(true);
    missing["order"]["conflict"] = json!(true);
    write(&app, &h, &p, 9, missing, 200).await;
    let view = expect(&app, M::GET, &p, &h, Value::Null, 200).await;
    let rows = &view["performance"]["results"];
    for (i, reasons) in [
        (0, vec!["weights", "empty", "insufficient"]),
        (
            1,
            vec![
                "weights",
                "unknownCost",
                "missingEvidence",
                "inconsistent",
                "conflict",
            ],
        ),
    ] {
        assert!(rows[i]["points"].is_null());
        for reason in reasons {
            assert!(
                rows[i]["reasons"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(reason)),
                "{rows}"
            );
        }
    }
    write(
        &app,
        &h,
        &p,
        10,
        review(json!({"kind":"develop","result":uuid(10),"points":20,"plan":"study"})),
        409,
    )
    .await;
    app.store.db.drop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires TEST_MONGODB_URI"]
async fn performance_recomputes_appeals_retests_and_checks_succession_without_authorizing_work() {
    let auth = Arc::new(Mutex::new(Authority::default()));
    let (_n, _g, app, other, h, p, _) = setup_with(auth.clone()).await;
    let peer = login(&other, GUEST).await;
    seed(&app, &h, &p).await;
    write(&app, &h, &p, 7, period(), 200).await;
    write(&app, &h, &p, 8, assess(3, 0), 200).await;
    write(&app, &h, &p, 9, assess(6, 2), 200).await;
    write(&app, &h, &p, 10, assess(6, 2), 409).await;
    write(
        &app,
        &h,
        &p,
        10,
        review(json!({"kind":"appeal","result":uuid(10),"reason":"check return"})),
        200,
    )
    .await;
    let reconsider = json!({"kind":"reconsider","result":uuid(10),"samples":assess(6,1)["order"]["samples"],"conflict":false,"reason":"one confirmed return"});
    write(&app, &h, &p, 11, review(reconsider.clone()), 403).await;
    independent(&other, &peer, &p, 11, reconsider.clone(), 403).await;
    auth.lock().unwrap().peer_admin = true;
    let ok = independent(&other, &peer, &p, 11, reconsider.clone(), 200).await;
    assert_eq!(
        independent(&other, &peer, &p, 11, reconsider, 200).await,
        ok
    );
    write(
        &app,
        &h,
        &p,
        12,
        review(json!({"kind":"develop","result":uuid(10),"points":25,"plan":"training"})),
        409,
    )
    .await;
    write(
        &app,
        &h,
        &p,
        12,
        review(json!({"kind":"develop","result":uuid(12),"points":25,"plan":"training"})),
        200,
    )
    .await;
    let mut low = trial("desk", THIRD);
    low["answers"] = json!([0, 13]);
    write(&app, &h, &p, 13, low, 200).await;
    write(&app, &h, &p, 14, trial("desk", THIRD), 200).await;
    let retest = |before| {
        review(json!({"kind":"retest","result":uuid(12),"before":uuid(before),"after":uuid(15)}))
    };
    write(&app, &h, &p, 15, retest(2), 409).await;
    write(&app, &h, &p, 15, retest(14), 200).await;
    write(&app, &h, &p, 16, approve("lead", 1), 200).await;
    write(&app, &h, &p, 17, trial("lead", PEER), 200).await;
    write(&app, &h, &p, 18, hire(18, 50), 200).await;
    write(&app, &h, &p, 19, trial("lead", THIRD), 200).await;
    let nominate = |trial| {
        review(
            json!({"kind":"nominate","result":uuid(12),"trial":uuid(trial),"track":"succession"}),
        )
    };
    write(&app, &h, &p, 20, nominate(18), 409).await;
    write(&app, &h, &p, 20, nominate(20), 200).await;
    let activate =
        review(json!({"kind":"appoint","nomination":uuid(21),"share":50,"costMinor":20}));
    write(&app, &h, &p, 21, activate.clone(), 409).await;
    write(
        &app,
        &h,
        &p,
        21,
        json!({"kind":"duty","order":{"kind":"transfer","appointment":uuid(19),"items":[]}}),
        200,
    )
    .await;
    write(&app, &h, &p, 22, activate, 200).await;
    let route = format!("{p}/route?position=lead&scope=lead");
    assert_eq!(
        expect(&app, M::GET, &route, &h, Value::Null, 200).await["agents"],
        json!([])
    );
    write(&app, &h, &p, 23, onboard(23), 200).await;
    assert_eq!(
        expect(&app, M::GET, &route, &h, Value::Null, 200).await["agents"],
        json!([THIRD])
    );
    let view = expect(&other, M::GET, &p, &peer, Value::Null, 200).await;
    let perf = &view["performance"];
    let rows = perf["results"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| r["points"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [10000, 9200, 9600]
    );
    assert!(rows.iter().all(|r| r["count"] == 10));
    assert_eq!(rows[2]["prior"], uuid(10));
    assert_eq!(perf["incentives"][0]["points"], 25);
    assert_eq!(perf["training"][0]["before"], 1);
    assert_eq!(perf["training"][0]["after"], 2);
    auth.lock().unwrap().peer_admin = false;
    expect(&other, M::GET, &p, &peer, Value::Null, 403).await;
    app.store.db.drop().await.unwrap();
}

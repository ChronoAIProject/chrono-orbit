use super::*;
fn manual() -> Value {
    json!({"principles":"Trace every quote","skills":["checking"],"sources":["press"],"competitors":["post"],"columns":["daily","longform"],"channels":[
      {"key":"news","brand":"Studio","language":"zh","audience":"members","connector":"sandbox","offsetMinutes":480,"from":0,"until":1440},
      {"key":"english","brand":"Bridge","language":"en","audience":"all","connector":"sandbox","offsetMinutes":-300,"from":60,"until":360}
    ],"independent":true,"windows":[60,3600],"minimum":20})
}
fn record(w: &mut Workspace, actor: &str, at: u64, action: Value) -> Outcome<i64> {
    let cmd =
        serde_json::from_value(json!({"expectedRevision":w.revision,"action":action})).unwrap();
    let mut updated = w.clone();
    let revision = updated.editorial_change(actor, cmd, at)?.revision;
    *w = updated;
    Ok(revision)
}
fn roster() -> Value {
    json!({"kind":"handover","roster":{"channel":"news","account":"studio","owner":"lead","writer":"a","checker":"b","editor":"c","publisher":"d","start":1,"due":100000,"reason":"Morning shift","next":"Check facts"}})
}
fn setup() -> Workspace {
    let mut w = Workspace::default();
    record(
        &mut w,
        "lead",
        1,
        json!({"kind":"install","manual":manual()}),
    )
    .unwrap();
    record(&mut w, "lead", 2, roster()).unwrap();
    w
}
#[test]
fn editorial_two_brands_solo_and_portability() {
    let mut w = setup();
    let mut one = manual();
    one["channels"].as_array_mut().unwrap().truncate(1);
    one["independent"] = json!(false);
    let mut solo = Workspace::default();
    record(&mut solo, "a", 1, json!({"kind":"install","manual":one})).unwrap();
    let mut duty = roster();
    for role in ["writer", "checker", "editor", "publisher"] {
        duty["roster"][role] = json!("a");
    }
    record(&mut solo, "a", 2, duty.clone()).unwrap();
    record(&mut w, "a", 3, duty.clone()).unwrap();
    let ready = |w: &Workspace, at| {
        let b = w.editorial.as_ref().unwrap();
        b.ready(&b.guides[0].manual.channels[0], at)
    };
    assert!(ready(&solo, 50));
    assert!(!ready(&w, 50));
    assert!(!ready(&solo, 100000));
    for missing in ["writer", "account", "publisher"] {
        let mut vacant = roster();
        vacant["roster"][missing] = Value::Null;
        record(&mut w, "lead", 4, vacant).unwrap();
        assert!(!ready(&w, 50));
    }
    record(&mut w, "lead", 5, roster()).unwrap();
    assert!(ready(&w, 50));
    let old = w.editorial.as_ref().unwrap();
    assert_eq!(
        serde_json::to_value(&old.guide().unwrap().manual).unwrap(),
        manual()
    );
    assert_eq!(old.shifts.len(), 6);
    let mut imported = manual();
    imported["channels"][0]["connector"] = json!("unknown");
    record(
        &mut w,
        "lead",
        6,
        json!({"kind":"install","manual":imported}),
    )
    .unwrap();
    assert!(w.editorial.as_ref().unwrap().shift("news").is_none());
    record(&mut w, "lead", 7, roster()).unwrap();
    assert!(!w.editorial.as_ref().unwrap().ready(
        &w.editorial
            .as_ref()
            .unwrap()
            .guide()
            .unwrap()
            .manual
            .channels[0],
        10
    ));
}

fn observation() -> Value {
    json!({"kind":"observe","entry":{"source":"press","locator":"topic","original":"topic","account":"reader","class":"local","theme":"access","quote":"Can 42 people enter?","inference":"Check capacity","interaction":"q","from":1,"until":9,"published":5,"truncated":false,"available":true}})
}
fn pitch(purpose: &str) -> Value {
    json!({"kind":"pitch","pitch":{"finding":3,"purpose":purpose,"audience":"members","goal":"Explain access","risk":"Venue capacity"}})
}
fn researched() -> Workspace {
    let mut w = setup();
    record(&mut w, "a", 10, observation()).unwrap();
    record(
        &mut w,
        "b",
        11,
        json!({"kind":"verifySource","finding":3,"basis":"Original checked"}),
    )
    .unwrap();
    record(&mut w, "c", 12, pitch("feature")).unwrap();
    w
}
#[test]
fn editorial_research_deduplicates_originals_and_filters_peers() {
    let mut w = setup();
    record(&mut w, "a", 10, observation()).unwrap();
    assert!(record(&mut w, "a", 10, pitch("product")).is_err());
    let check = json!({"kind":"verifySource","finding":3,"basis":"Checked source"});
    assert!(record(&mut w, "a", 10, check.clone()).is_err());
    for i in 0..3 {
        let mut rec = observation();
        let e = &mut rec["entry"];
        e["parent"] = json!("topic");
        e["locator"] = json!(format!("copy{i}"));
        e["account"] = json!(if i == 0 { "post" } else { "other" });
        e["quote"] = json!(format!("Retelling {i}"));
        if i != 2 {
            e["interaction"] = json!(format!("share{i}"));
        }
        record(&mut w, "a", 11, rec).unwrap();
    }
    let b = w.editorial.as_ref().unwrap();
    assert_eq!(
        serde_json::to_value(b.counts()).unwrap(),
        json!({"originals":1,"accounts":3,"expressions":4,"interactions":3})
    );
    assert_eq!(b.findings[1].peers, vec![3]);
    println!(
        "editorial research {}",
        json!({"counts":b.counts(),"chain":b.findings})
    );
    assert!(b.findings[3].duplicate && !b.findings[3].complete);
    for (field, value) in [
        ("published", Value::Null),
        ("quote", Value::Null),
        ("truncated", json!(true)),
        ("available", json!(false)),
        ("class", json!("unrelated")),
        ("until", json!(8)),
    ] {
        let mut rec = observation();
        let e = &mut rec["entry"];
        e["locator"] = json!(field);
        e["original"] = json!(field);
        e["interaction"] = json!(field);
        e["account"] = json!("post");
        e[field] = value;
        let id = record(&mut w, "a", 12, rec).unwrap();
        assert!(w
            .editorial
            .as_ref()
            .unwrap()
            .findings
            .last()
            .unwrap()
            .peers
            .is_empty());
        if field != "class" && field != "until" {
            assert!(record(
                &mut w,
                "b",
                12,
                json!({"kind":"verifySource","finding":id,"basis":"Checked"})
            )
            .is_err());
        }
    }
    record(&mut w, "b", 13, check).unwrap();
    for use_case in ["reply", "feature", "product"] {
        record(&mut w, "c", 14, pitch(use_case)).unwrap();
        assert!(record(&mut w, "c", 14, pitch(use_case)).is_err());
    }
    assert!(w
        .editorial
        .as_ref()
        .unwrap()
        .briefs
        .iter()
        .all(|b| b.parent == "topic"));
    assert_eq!(researched().revision, 5);
}

fn copy(brief: i64) -> Value {
    json!({"kind":"draft","copy":{"brief":brief,"channel":"news","column":"daily","body":"42 people","start":100,"end":200}})
}
fn vote(w: &mut Workspace, draft: i64, facts: bool, verdict: &str) -> Outcome<i64> {
    record(
        w,
        if facts { "b" } else { "c" },
        25,
        json!({"kind":"review","draft":draft,"facts":facts,"verdict":verdict,"reason":"Read copy"}),
    )
}
fn schedule_copy(w: &mut Workspace, draft: i64, slot: &str) -> Outcome<i64> {
    record(
        w,
        "c",
        26,
        json!({"kind":"schedule","draft":draft,"slot":slot}),
    )
}
fn confirm(w: &mut Workspace, id: i64) -> i64 {
    vote(w, id, true, "approve").unwrap();
    vote(w, id, false, "approve").unwrap();
    schedule_copy(w, id, "confirmed").unwrap()
}
fn on_calendar() -> Workspace {
    let mut w = researched();
    record(&mut w, "a", 20, copy(5)).unwrap();
    confirm(&mut w, 6);
    w
}
#[test]
fn editorial_two_checks_notes_revisions_and_calendar() {
    for (k, v) in [
        ("body", "142 people"),
        ("link", "https://wrong.invalid"),
        ("asset", "unlicensed"),
        ("body", "https://fake.invalid"),
    ] {
        let mut w = researched();
        let mut action = copy(5);
        action["copy"][k] = json!(v);
        record(&mut w, "a", 20, action).unwrap();
        assert!(vote(&mut w, 6, true, "approve").is_err());
        vote(&mut w, 6, true, "return").unwrap();
        vote(&mut w, 6, false, "approve").unwrap();
        assert!(schedule_copy(&mut w, 6, "confirmed").is_err());
    }
    let mut w = on_calendar();
    let queued = |w: &Workspace| {
        let b = w.editorial.as_ref().unwrap();
        b.drafts.iter().filter(|d| b.queued(d, 40)).count()
    };
    assert_eq!(queued(&w), 1);
    for verdict in ["hold", "return", "revoke"] {
        vote(&mut w, 6, false, verdict).unwrap();
        assert_eq!(queued(&w), 0);
        vote(&mut w, 6, false, "approve").unwrap();
        assert_eq!(queued(&w), 0);
        schedule_copy(&mut w, 6, "confirmed").unwrap();
    }
    for note in [
        json!({"kind":"note","account":"studio","text":"Tone"}),
        json!({"kind":"note","draft":6,"text":"Shorten"}),
    ] {
        record(&mut w, "a", 30, note).unwrap();
    }
    assert!(record(
        &mut w,
        "a",
        31,
        json!({"kind":"note","draft":6,"account":"studio","text":"Both"})
    )
    .is_err());
    for (k, v) in [
        ("body", json!("New copy")),
        ("asset", json!("photo")),
        ("end", json!(199)),
        ("start", json!(110)),
    ] {
        let mut fork = w.clone();
        let mut edit = copy(5);
        edit["copy"][k] = v;
        edit["copy"]["replaces"] = json!(6);
        let id = record(&mut fork, "a", 32, edit).unwrap();
        assert_eq!(queued(&fork), 0);
        assert!(schedule_copy(&mut fork, id, "confirmed").is_err());
    }
    let other = record(&mut w, "a", 32, copy(5)).unwrap();
    assert!(schedule_copy(&mut w, other, "column").is_err());
    schedule_copy(&mut w, 6, "tentative").unwrap();
    schedule_copy(&mut w, other, "experiment").unwrap();
    assert!(schedule_copy(&mut w, 6, "confirmed").is_err());
    schedule_copy(&mut w, other, "tentative").unwrap();
    schedule_copy(&mut w, 6, "column").unwrap();
    schedule_copy(&mut w, 6, "confirmed").unwrap();
    let mut shift = roster();
    shift["roster"]["account"] = json!("switched");
    record(&mut w, "lead", 35, shift).unwrap();
    assert_eq!(queued(&w), 0);
    assert!(vote(&mut w, 6, true, "approve").is_err());
}

fn permit(id: i64, kind: &str, parent: Option<&str>, target: Option<i64>) -> Value {
    json!({"kind":"authorizePost","scope":{"draft":id,"operation":kind,"account":"studio","channel":"news","parent":parent,"target":target,"start":100,"end":200,"reason":"Limited local rehearsal"}})
}
fn transmit(w: &mut Workspace, at: u64, permit: i64, mode: &str) -> Outcome<i64> {
    record(
        w,
        "d",
        at,
        json!({"kind":"simulatePost","permit":permit,"response":mode}),
    )
}
fn posted() -> Workspace {
    let mut w = on_calendar();
    record(&mut w, "c", 40, permit(6, "original", None, None)).unwrap();
    transmit(&mut w, 100, 10, "accept").unwrap();
    w
}
#[test]
fn editorial_sandbox_zero_sends_out_of_scope_and_uncertain_recovery() {
    let mut w = on_calendar();
    assert!(transmit(&mut w, 100, 9, "accept").is_err());
    let one = permit(6, "original", None, None);
    assert!(record(&mut w, "d", 40, one.clone()).is_err());
    for (key, value) in [
        ("account", "other"),
        ("channel", "other"),
        ("parent", "wrong"),
    ] {
        let mut bogus = one.clone();
        bogus["scope"][key] = json!(value);
        assert!(record(&mut w, "c", 40, bogus).is_err());
    }
    let id = record(&mut w, "c", 40, one).unwrap();
    assert!(record(
        &mut w,
        "a",
        100,
        json!({"kind":"simulatePost","permit":id,"response":"accept"})
    )
    .is_err());
    for at in [99, 200] {
        assert!(transmit(&mut w, at, id, "accept").is_err());
    }
    let mut edit = copy(5);
    edit["copy"]["replaces"] = json!(6);
    let mut change = roster();
    change["roster"]["account"] = json!("other");
    for (actor, action) in [
        ("a", edit),
        ("lead", change),
        (
            "c",
            json!({"kind":"revokePost","permit":id,"reason":"Stop"}),
        ),
        (
            "b",
            json!({"kind":"review","draft":6,"facts":true,"verdict":"revoke","reason":"Unclear"}),
        ),
    ] {
        let mut fork = w.clone();
        record(&mut fork, actor, 50, action).unwrap();
        assert!(transmit(&mut fork, 100, id, "accept").is_err());
        assert!(fork.editorial.as_ref().unwrap().sandbox.is_empty());
    }
    assert!(w.editorial.as_ref().unwrap().sandbox.is_empty());
    let mut rejected = w.clone();
    let r = transmit(&mut rejected, 100, id, "reject").unwrap();
    assert!(rejected
        .editorial
        .as_ref()
        .unwrap()
        .confirmed_post(r)
        .is_err());
    let post = transmit(&mut w, 100, id, "loseResponse").unwrap();
    assert!(w.editorial.as_ref().unwrap().confirmed_post(post).is_err());
    assert!(transmit(&mut w, 100, id, "accept").is_err());
    assert!(record(&mut w, "c", 101, permit(6, "original", None, None)).is_err());
    let lookup = json!({"kind":"lookupPost","post":post});
    assert!(record(&mut w, "a", 102, lookup.clone()).is_err());
    record(&mut w, "d", 103, lookup.clone()).unwrap();
    assert!(record(&mut w, "d", 104, lookup).is_err());
    let b = w.editorial.as_ref().unwrap();
    assert_eq!(b.sandbox.len(), 1);
    assert_eq!(
        b.confirmed_post(post).unwrap().reference.as_deref(),
        Some("sandbox-11")
    );
}
#[test]
fn editorial_parent_correction_and_withdrawal_keep_history() {
    for operation in ["reply", "quote"] {
        let mut w = researched();
        let brief = if operation == "reply" {
            record(&mut w, "c", 13, pitch("reply")).unwrap()
        } else {
            5
        };
        let id = record(&mut w, "a", 20, copy(brief)).unwrap();
        confirm(&mut w, id);
        assert!(record(&mut w, "c", 40, permit(id, operation, Some("wrong"), None)).is_err());
        let p = record(&mut w, "c", 40, permit(id, operation, Some("topic"), None)).unwrap();
        let post = transmit(&mut w, 101, p, "accept").unwrap();
        let result = w.editorial.as_ref().unwrap().confirmed_post(post).unwrap();
        assert_eq!(result.scope.parent.as_deref(), Some("topic"));
        assert_eq!(result.scope.account, "studio");
    }
    let mut w = posted();
    let mut edit = copy(5);
    edit["copy"]["body"] = json!("Correction: 42 people");
    edit["copy"]["replaces"] = json!(6);
    let id = record(&mut w, "a", 105, edit).unwrap();
    confirm(&mut w, id);
    let p = record(
        &mut w,
        "c",
        111,
        permit(id, "correct", Some("sandbox-11"), Some(11)),
    )
    .unwrap();
    let fixed = transmit(&mut w, 112, p, "accept").unwrap();
    assert!(record(
        &mut w,
        "c",
        113,
        permit(6, "withdraw", Some("sandbox-11"), Some(11))
    )
    .is_err());
    let p = record(
        &mut w,
        "c",
        114,
        permit(
            id,
            "withdraw",
            Some(&format!("sandbox-{fixed}")),
            Some(fixed),
        ),
    )
    .unwrap();
    let withdrawn = transmit(&mut w, 115, p, "accept").unwrap();
    let b = w.editorial.as_ref().unwrap();
    assert_eq!(b.sandbox.len(), 3);
    println!(
        "editorial correction history {}",
        serde_json::to_value(&b.sandbox).unwrap()
    );
    assert_eq!(b.confirmed_post(fixed).unwrap().scope.target, Some(11));
    assert_eq!(
        b.confirmed_post(withdrawn).unwrap().scope.target,
        Some(fixed)
    );
}

fn snap(post: i64, window: u32, hits: u32) -> Value {
    json!({"kind":"snapshot","sample":{"post":post,"window":window,"metric":"read","organic":100,"hits":hits,"paid":0}})
}
fn pair() -> Value {
    json!({"kind":"pair","plan":{"first":6,"second":10,"metric":"read","hypothesis":"Later time may have more readers","exclusions":"Paid or holiday distribution"}})
}
fn paired() -> Workspace {
    let mut w = on_calendar();
    let mut second = copy(5);
    second["copy"]["start"] = json!(300);
    second["copy"]["end"] = json!(400);
    record(&mut w, "a", 26, second).unwrap();
    confirm(&mut w, 10);
    record(&mut w, "c", 40, pair()).unwrap();
    for (draft, start) in [(6, 100), (10, 300)] {
        let mut p = permit(draft, "original", None, None);
        p["scope"]["start"] = json!(start);
        p["scope"]["end"] = json!(start + 100);
        let id = record(&mut w, "c", start, p).unwrap();
        transmit(&mut w, start, id, "accept").unwrap();
    }
    w
}
fn compare(w: &Workspace, at: u64) -> PairResult {
    let b = w.editorial.as_ref().unwrap();
    b.compare(&b.pairs[0], at).unwrap()
}
#[test]
fn editorial_paired_readings_keep_nulls_and_never_promote_incomparable_samples() {
    let mut w = paired();
    assert!(record(&mut w, "a", 301, pair()).is_err());
    assert_eq!(compare(&w, 301).higher, None);
    let mut early = snap(16, 60, 2);
    early["sample"]["organic"] = Value::Null;
    let mut missed = w.clone();
    record(&mut missed, "a", 159, early).unwrap();
    record(&mut missed, "a", 220, snap(16, 60, 1)).unwrap();
    let b = missed.editorial.unwrap();
    let v = serde_json::to_value(&b).unwrap();
    assert!(v["samples"][0]["sample"]["organic"].is_null());
    assert_eq!(v["samples"][0]["timing"], "early");
    assert_eq!(v["samples"][1]["timing"], "late");
    assert_eq!(
        serde_json::to_value(b.observations(220).unwrap()).unwrap()[0]["timing"],
        "missing"
    );
    record(&mut w, "a", 160, snap(16, 60, 2)).unwrap();
    record(&mut w, "a", 161, snap(16, 60, 98)).unwrap();
    record(&mut w, "a", 360, snap(18, 60, 5)).unwrap();
    record(&mut w, "a", 3700, snap(16, 3600, 10)).unwrap();
    let lesson = json!({"kind":"learn","pair":14,"course":"revise","reason":"Observed difference, test again","principles":"Compare timing again"});
    assert!(record(&mut w, "c", 3800, lesson.clone()).is_err());
    for (field, value) in [
        ("organic", json!(19)),
        ("paid", json!(1)),
        ("hits", Value::Null),
        ("metric", json!("like")),
        ("abnormal", json!("holiday")),
    ] {
        let mut other = w.clone();
        let mut row = snap(18, 3600, 15);
        row["sample"][field] = value;
        record(&mut other, "a", 3900, row).unwrap();
        let r = compare(&other, 3901);
        assert_eq!(r.higher, None);
        assert!(!r.excluded.is_empty());
        assert!(record(&mut other, "c", 3901, lesson.clone()).is_err());
    }
    record(&mut w, "a", 3900, snap(18, 3600, 15)).unwrap();
    assert_eq!(compare(&w, 3901).higher, Some(10));
    record(&mut w, "c", 3901, lesson).unwrap();
    let b = w.editorial.as_ref().unwrap();
    assert_eq!(
        serde_json::to_value(b).unwrap()["samples"][1]["timing"],
        "duplicate"
    );
    assert_eq!(b.guides.len(), 2);
    assert_eq!(b.guides[0].manual.principles, "Trace every quote");
    assert_eq!(compare(&w, 4500).higher, Some(10));
    println!(
        "editorial paired replay {}",
        serde_json::to_value(b).unwrap()
    );
}
#[test]
fn editorial_linked_interactions_and_single_variable() {
    let mut w = on_calendar();
    let mut changed = copy(5);
    changed["copy"]["start"] = json!(300);
    changed["copy"]["end"] = json!(400);
    changed["copy"]["body"] = json!("Reworded");
    record(&mut w, "a", 26, changed).unwrap();
    confirm(&mut w, 10);
    assert!(record(&mut w, "c", 40, pair()).is_err());
    let mut w = posted();
    for (kind, event, choice, previous) in [
        ("reply", "e1", "answer", None),
        ("quote", "e2", "watch", None),
        ("followup", "e3", "decline", Some(12)),
    ] {
        let cmd = json!({"kind":"respond","touch":{"post":11,"event":event,"kind":kind,"choice":choice,"previous":previous,"reason":"Reviewed by community desk"}});
        record(&mut w, "a", 120, cmd.clone()).unwrap();
        assert!(record(&mut w, "b", 121, cmd).is_err());
    }
    let mut entry = observation();
    entry["entry"]["interaction"] = json!("e4");
    entry["entry"]["locator"] = json!("e4-source");
    entry["entry"]["original"] = json!("e4-source");
    entry["entry"]["parent"] = json!("sandbox-11");
    let id = record(&mut w, "a", 122, entry).unwrap();
    record(&mut w,"a",123,json!({"kind":"respond","touch":{"post":11,"event":"e4","kind":"reply","choice":"watch","finding":id,"reason":"Verify access"}})).unwrap();
    let mut item = pitch("product");
    item["pitch"]["finding"] = json!(id);
    assert!(record(&mut w, "c", 124, item.clone()).is_err());
    record(
        &mut w,
        "b",
        125,
        json!({"kind":"verifySource","finding":id,"basis":"Confirmed on site"}),
    )
    .unwrap();
    record(&mut w, "c", 126, item).unwrap();
}

#[test]
fn editorial_shift_bounds_and_slot_edges() {
    let mut w = researched();
    let mut shift = roster();
    shift["roster"]["due"] = json!(9_007_199_254_740_991_u64);
    assert!(record(&mut w, "lead", 13, shift).is_err());
    let mut huge = copy(5);
    huge["copy"]["end"] = json!(9_007_199_254_740_991_u64);
    assert!(record(&mut w, "a", 14, huge).is_err());
    let mut one = copy(5);
    one["copy"]["end"] = json!(57600);
    let a = record(&mut w, "a", 15, one).unwrap();
    schedule_copy(&mut w, a, "column").unwrap();
    let mut two = copy(5);
    two["copy"]["start"] = json!(57600);
    two["copy"]["end"] = json!(58000);
    let b = record(&mut w, "a", 16, two).unwrap();
    schedule_copy(&mut w, b, "column").unwrap();
    let mut midnight = copy(5);
    midnight["copy"]["start"] = json!(57599);
    midnight["copy"]["end"] = json!(57601);
    let c = record(&mut w, "a", 17, midnight).unwrap();
    schedule_copy(&mut w, a, "tentative").unwrap();
    schedule_copy(&mut w, b, "tentative").unwrap();
    assert!(schedule_copy(&mut w, c, "confirmed").is_err());
    assert!(schedule_copy(&mut w, c, "column").is_err());
}

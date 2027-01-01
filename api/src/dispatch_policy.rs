#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(test)]
tokio::task_local! {
    pub(crate) static BEFORE_TRIAL_WRITE: std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
    pub(crate) static AFTER_TRIAL_BOOK: std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_person && admin && current && at < deadline && chart > 0 && department > 0),
))]
pub fn may_send(
    same_person: bool,
    admin: bool,
    current: bool,
    at: u64,
    deadline: u64,
    chart: i64,
    department: i64,
) -> bool {
    same_person && admin && current && at < deadline && chart > 0 && department > 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_ticket && same_workspace && same_department && same_input && same_review && stable_parent && versions.0 >= versions.1 && versions.1 > 0),
))]
pub fn linked(
    same_ticket: bool,
    same_workspace: bool,
    same_department: bool,
    same_input: bool,
    same_review: bool,
    stable_parent: bool,
    versions: (i64, i64),
) -> bool {
    same_ticket
        && same_workspace
        && same_department
        && same_input
        && same_review
        && stable_parent
        && versions.0 >= versions.1
        && versions.1 > 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (submitted && matches_result && reviewed && independent && artifact && current),
))]
pub fn completed(
    submitted: bool,
    matches_result: bool,
    reviewed: bool,
    independent: bool,
    artifact: bool,
    current: bool,
) -> bool {
    submitted && matches_result && reviewed && independent && artifact && current
}

/// A claim starts exactly one generation. It remains active only while that run holds the work.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (0 < position <= latest <= 9007199254740991int && fence == position &&
        unique && same_ticket && active == (current && position == latest)),
))]
pub fn claimed_run(
    position: u64,
    latest: u64,
    fence: u64,
    unique: bool,
    same_ticket: bool,
    active: bool,
    current: bool,
) -> bool {
    position > 0
        && position <= latest
        && latest <= 9_007_199_254_740_991
        && fence == position
        && unique
        && same_ticket
        && active == (current && position == latest)
}

/// Only different fields in a single edit may share a workspace event sequence.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (previous < sequence || (previous == sequence && prior_edit && fresh_field)),
))]
pub fn history_entry(previous: u64, sequence: u64, prior_edit: bool, fresh_field: bool) -> bool {
    previous < sequence || (previous == sequence && prior_edit && fresh_field)
}

/// Guild counts requests for changes, not claims, when assigning review rounds.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (prior < round && round - prior == 1 && prior <= revisions && last == (prior == revisions)),
))]
pub fn review_round(prior: u64, round: u64, revisions: u64, last: bool) -> bool {
    prior < round && round - prior == 1 && prior <= revisions && last == (prior == revisions)
}

/// A leader-reviewed step cannot close through direct submission or a decision with no reviewer.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == ((!entering || (submitted_for_review && same_submission)) &&
        (!completing || (from_review && approved))),
))]
pub fn review_path(
    entering: bool,
    submitted_for_review: bool,
    same_submission: bool,
    completing: bool,
    from_review: bool,
    approved: bool,
) -> bool {
    (!entering || (submitted_for_review && same_submission))
        && (!completing || (from_review && approved))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (backlog && assigned && unchanged && 0 < revision <= 9007199254740991int),
))]
pub fn may_start(backlog: bool, assigned: bool, unchanged: bool, revision: i64) -> bool {
    backlog && assigned && unchanged && revision > 0 && revision <= 9_007_199_254_740_991
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (previous>=0 && previous<=now && now-previous<604792),
))]
pub fn may_replay(previous: i64, now: i64) -> bool {
    previous >= 0 && previous <= now && now - previous < 604_792
}

/// For the final approval re-read the precise receipt, including the digest and the run set.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (recorded && same_digest && same_approval && same_runs && same_revision),
))]
pub fn delivery_match(
    recorded: bool,
    same_digest: bool,
    same_approval: bool,
    same_runs: bool,
    same_revision: bool,
) -> bool {
    recorded && same_digest && same_approval && same_runs && same_revision
}

/// A missing or unreported cost must stay unknown, even if Guild serializes zero.
#[cfg_attr(verus_keep_ghost, verus_spec(value => ensures
    value.is_some() == (reported && micros.is_some() && micros.unwrap() <= 9007199254740991int),
    value.is_some() ==> value == micros,
))]
pub fn reported_micros(reported: bool, micros: Option<u64>) -> Option<u64> {
    match micros {
        Some(v) if reported && v <= 9_007_199_254_740_991 => Some(v),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (previous < fence <= 9007199254740991int && unique && independent && (if last { approved && !revision } else { !approved && revision })),
))]
pub fn reviewed_version(
    previous: u64,
    fence: u64,
    unique: bool,
    independent: bool,
    last: bool,
    approved: bool,
    revision: bool,
) -> bool {
    previous < fence
        && fence <= 9_007_199_254_740_991
        && unique
        && independent
        && if last {
            approved && !revision
        } else {
            !approved && revision
        }
}

/// Only the initiating administrator can deliver the independently approved revision.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (initiator && ticket && digest && approval && covered && current),
))]
pub fn trial_eligible(
    initiator: bool,
    ticket: bool,
    digest: bool,
    approval: bool,
    covered: bool,
    current: bool,
) -> bool {
    initiator && ticket && digest && approval && covered && current
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (reserved > 0 && same_work && same_holder && same_department && !settled),
))]
pub fn trial_hold(
    reserved: i64,
    same_work: bool,
    same_holder: bool,
    same_department: bool,
    settled: bool,
) -> bool {
    reserved > 0 && same_work && same_holder && same_department && !settled
}

/// A live hold must belong to a nonempty month. The temporary revision is
/// restored before commit, leaving no financial entry or version change.
#[cfg_attr(verus_keep_ghost, verus_spec(next => ensures
    next.is_some() == (covered && 0 < revision < i64::MAX),
    next.is_some() ==> next.unwrap() as int == revision as int + 1,
))]
pub fn trial_guard_revision(covered: bool, revision: i64) -> Option<i64> {
    if covered && (1..i64::MAX).contains(&revision) {
        Some(revision + 1)
    } else {
        None
    }
}

/// None is a conflict. Some(true) means the bound channel still needs its one post.
#[cfg_attr(verus_keep_ghost, verus_spec(next => ensures
   next.is_some() == ((!publishing && ((!posted && !prepared) || (prepared && identical))) || (publishing && prepared && identical)),
   next.is_some() ==> next.unwrap() == (publishing && !posted),
))]
pub fn trial_transition(
    publishing: bool,
    prepared: bool,
    identical: bool,
    posted: bool,
) -> Option<bool> {
    if publishing && prepared && identical {
        Some(!posted)
    } else if !publishing && ((!posted && !prepared) || (prepared && identical)) {
        Some(false)
    } else {
        None
    }
}

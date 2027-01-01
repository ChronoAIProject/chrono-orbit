#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(test)]
tokio::task_local! {
    pub(crate) static AFTER_KEY_DUTY: std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
    pub(crate) static LOSE_KEY_COMMIT_REPLY: ();
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (departed && whole_workspace && !employed && 0 < observed == expected && 0 <= recorded <= now && now < recorded + 604800int),
))]
pub fn stop_offers(
    departed: bool,
    whole_workspace: bool,
    employed: bool,
    observed: i64,
    expected: i64,
    recorded: i64,
    now: i64,
) -> bool {
    departed
        && whole_workspace
        && !employed
        && observed > 0
        && observed == expected
        && recorded >= 0
        && recorded <= now
        && now - recorded < 604800
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (0 <= start < end <= 253402300799int && (!overlaps || !absence)),
))]
pub fn window(start: i64, end: i64, overlaps: bool, absence: bool) -> bool {
    start >= 0 && start < end && end <= 253_402_300_799 && (!overlaps || !absence)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (from<=at<until && !cancelled),
))]
pub fn active(from: i64, until: i64, at: i64, cancelled: bool) -> bool {
    from <= at && at < until && !cancelled
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (!frozen && !away && (own_shift || delegated)),
))]
pub fn staffed(frozen: bool, away: bool, own_shift: bool, delegated: bool) -> bool {
    !frozen && !away && (own_shift || delegated)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (same_scope && separate_worker && open && checked && qualified),
))]
pub fn proxy(
    same_scope: bool,
    separate_worker: bool,
    open: bool,
    checked: bool,
    qualified: bool,
) -> bool {
    same_scope && separate_worker && open && checked && qualified
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (assigned && same_actor && !already_owned && evidence),
))]
pub fn receive(assigned: bool, same_actor: bool, already_owned: bool, evidence: bool) -> bool {
    assigned && same_actor && !already_owned && evidence
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (!departed && suspended != requested),
))]
pub fn transition(departed: bool, suspended: bool, requested: bool) -> bool {
    !departed && suspended != requested
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (!frozen && (!managed || (active && selected))),
))]
pub fn access(frozen: bool, managed: bool, active: bool, selected: bool) -> bool {
    !frozen && (!managed || (active && selected))
}

#[cfg_attr(verus_keep_ghost, verus_spec(next => ensures
 next.is_some() == (0 < revision < i64::MAX),
 next.is_some() ==> next.unwrap() == revision + 1,
))]
pub fn staffing_guard(revision: i64) -> Option<i64> {
    if (1..i64::MAX).contains(&revision) {
        Some(revision + 1)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (same_run && same_work && same_state && 0 < fence <= 9007199254740991int && latest == Some(fence)),
))]
pub fn current_run(
    same_run: bool,
    same_work: bool,
    same_state: bool,
    fence: u64,
    latest: Option<u64>,
) -> bool {
    same_run
        && same_work
        && same_state
        && fence > 0
        && fence <= 9_007_199_254_740_991
        && latest == Some(fence)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (open && agent && same_id && coordinator != has_ticket && unique),
))]
pub fn current_ask(
    open: bool,
    agent: bool,
    same_id: bool,
    coordinator: bool,
    has_ticket: bool,
    unique: bool,
) -> bool {
    open && agent && same_id && coordinator != has_ticket && unique
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (same_employee && (!transfer || same_term)),
))]
pub fn case_appointment(same_employee: bool, transfer: bool, same_term: bool) -> bool {
    same_employee && (!transfer || same_term)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (enabled && timed && (assignee || reviewer)),
))]
pub fn direct_schedule(enabled: bool, timed: bool, assignee: bool, reviewer: bool) -> bool {
    enabled && timed && (assignee || reviewer)
}

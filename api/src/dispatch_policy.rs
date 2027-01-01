#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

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

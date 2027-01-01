#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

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

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (0<workflow && 0<budget<=9007199254740991int && named && unique && compatible),
))]
pub fn position(workflow: i64, budget: i64, named: bool, unique: bool, compatible: bool) -> bool {
    workflow > 0 && (1..=9_007_199_254_740_991).contains(&budget) && named && unique && compatible
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (now<until<=253402300799int && evidence && worker),
))]
pub fn assessment(now: i64, until: i64, evidence: bool, worker: bool) -> bool {
    now < until && until <= 253_402_300_799 && evidence && worker
}
pub struct AssessmentChecks {
    pub independent: bool,
    pub workspace: bool,
    pub candidate: bool,
    pub position: bool,
    pub chart: bool,
    pub term: bool,
    pub basis: bool,
    pub approve: bool,
    pub reject: bool,
}

#[cfg_attr(verus_keep_ghost, verus_spec(out => ensures
 out == (if c.independent && c.workspace && c.candidate && c.position && c.chart && c.term && c.basis && c.approve != c.reject {
    Some(c.approve)
 } else { None }),
))]
pub fn assessed(c: AssessmentChecks) -> Option<bool> {
    if c.independent
        && c.workspace
        && c.candidate
        && c.position
        && c.chart
        && c.term
        && c.basis
        && c.approve != c.reject
    {
        Some(c.approve)
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (occupied<seats && !retired && !conflict && !used && authorized),
))]
pub fn hire(
    occupied: usize,
    seats: usize,
    retired: bool,
    conflict: bool,
    used: bool,
    authorized: bool,
) -> bool {
    occupied < seats && !retired && !conflict && !used && authorized
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (0<share && load as int + share as int<=100 && 0<=cost<=budget),
))]
pub fn capacity(load: u32, share: u32, cost: i64, budget: i64) -> bool {
    share > 0 && load as u64 + share as u64 <= 100 && cost >= 0 && cost <= budget
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (same || excludes || excluded),
))]
pub fn collision(same: bool, excludes: bool, excluded: bool) -> bool {
    same || excludes || excluded
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (current && member && employed && skills && services),
))]
pub fn checklist(
    current: bool,
    member: bool,
    employed: bool,
    skills: bool,
    services: bool,
) -> bool {
    current && member && employed && skills && services
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (from<=now<end && now<expires && checked && !retired && same_scope),
))]
pub fn route(
    from: i64,
    end: i64,
    expires: i64,
    now: i64,
    checked: bool,
    retired: bool,
    same_scope: bool,
) -> bool {
    from <= now && now < end && now < expires && checked && !retired && same_scope
}

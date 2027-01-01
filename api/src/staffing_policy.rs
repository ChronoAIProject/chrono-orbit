#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (1<=pass<=count<=32 && 0<budget<=9007199254740991int && named && unique && compatible),
))]
pub fn position(
    pass: usize,
    count: usize,
    budget: i64,
    named: bool,
    unique: bool,
    compatible: bool,
) -> bool {
    pass > 0
        && pass <= count
        && count <= 32
        && (1..=9_007_199_254_740_991).contains(&budget)
        && named
        && unique
        && compatible
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (left as int + right as int == answer as int),
))]
pub fn correct(left: i32, right: i32, answer: i64) -> bool {
    left as i64 + right as i64 == answer
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (now<until<=253402300799int && answers==samples && evidence && worker),
))]
pub fn assessment(
    now: i64,
    until: i64,
    answers: usize,
    samples: usize,
    evidence: bool,
    worker: bool,
) -> bool {
    now < until && until <= 253_402_300_799 && answers == samples && evidence && worker
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (occupied<seats && !retired && !conflict && !used && score>=pass),
))]
pub fn hire(
    occupied: usize,
    seats: usize,
    retired: bool,
    conflict: bool,
    used: bool,
    score: u32,
    pass: u32,
) -> bool {
    occupied < seats && !retired && !conflict && !used && score >= pass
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

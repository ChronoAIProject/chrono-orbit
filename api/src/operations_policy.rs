#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (free && !recalled && now < until)
))]
pub fn saleable(free: bool, recalled: bool, now: u64, until: u64) -> bool {
    free && !recalled && now < until
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (added>0 && booked as int + added as int <= good as int)
))]
pub fn intake(good: u32, booked: usize, added: usize) -> bool {
    added > 0 && booked as u128 + added as u128 <= good as u128
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (sent && !signed && !refused && !returned)
))]
pub fn can_sign(sent: bool, signed: bool, refused: bool, returned: bool) -> bool {
    sent && !signed && !refused && !returned
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (input>0 && input as int == good as int + rework as int + scrap as int && independent && complete && !stopped)
))]
pub fn balance(
    input: u32,
    good: u32,
    rework: u32,
    scrap: u32,
    independent: bool,
    complete: bool,
    stopped: bool,
) -> bool {
    input > 0
        && input as u64 == good as u64 + rework as u64 + scrap as u64
        && independent
        && complete
        && !stopped
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (!stopped && !inspected && next && evidence && (!critical || (work && independent)))
))]
pub fn operation(
    stopped: bool,
    inspected: bool,
    next: bool,
    evidence: bool,
    critical: bool,
    work: bool,
    independent: bool,
) -> bool {
    !stopped && !inspected && next && evidence && (!critical || (work && independent))
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (stopped && repaired && retested && independent && qualified && first)
))]
pub fn resume(
    stopped: bool,
    repaired: bool,
    retested: bool,
    independent: bool,
    qualified: bool,
    first: bool,
) -> bool {
    stopped && repaired && retested && independent && qualified && first
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (original || (authorized && independent && correct_material && now<until))
))]
pub fn material(
    original: bool,
    authorized: bool,
    independent: bool,
    correct_material: bool,
    now: u64,
    until: u64,
) -> bool {
    original || (authorized && independent && correct_material && now < until)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(start<end && from<until && start<until && from<end)))]
pub fn overlap(start: u64, end: u64, from: u64, until: u64) -> bool {
    start < end && from < until && start < until && from < end
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(now<licence && now<due && !retired && !isolated && present && qualified)))]
pub fn ready(
    now: u64,
    licence: u64,
    due: u64,
    retired: bool,
    isolated: bool,
    present: bool,
    qualified: bool,
) -> bool {
    now < licence && now < due && !retired && !isolated && present && qualified
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(active && repaired && independent && onsite && qualified && passed)))]
pub fn recommission(
    active: bool,
    repaired: bool,
    independent: bool,
    onsite: bool,
    qualified: bool,
    passed: bool,
) -> bool {
    active && repaired && independent && onsite && qualified && passed
}

#[cfg_attr(verus_keep_ghost,verus_spec(n=>ensures
 n.is_some()==(0<=old && 0<=charge && old as int+charge as int<=9007199254740991int),
 n matches Some(z) ==> z as int==old as int+charge as int
))]
pub fn total_cost(old: i64, charge: i64) -> Option<i64> {
    if old < 0 || charge < 0 || old as i128 + charge as i128 > 9_007_199_254_740_991i128 {
        None
    } else {
        Some(old + charge)
    }
}

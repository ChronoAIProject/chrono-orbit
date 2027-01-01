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

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok==(quantity>0 && lot as int+quantity as int<=accepted as int && used as int+quantity as int<=net as int && used as int+quantity as int<=allocated as int)))]
pub fn issue(quantity: u32, lot: u32, accepted: u32, used: u32, net: u32, allocated: u32) -> bool {
    quantity > 0
        && lot as u64 + quantity as u64 <= accepted as u64
        && used as u64 + quantity as u64 <= net as u64
        && used as u64 + quantity as u64 <= allocated as u64
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok==(issued==picked && released as int+isolated as int==issued as int && stocked<=released && delivered as int+returned as int<=stocked as int)))]
pub fn reconcile_lot(
    picked: u32,
    issued: u32,
    released: u32,
    isolated: u32,
    stocked: u32,
    delivered: u32,
    returned: u32,
) -> bool {
    issued == picked
        && released as u64 + isolated as u64 == issued as u64
        && stocked <= released
        && delivered as u64 + returned as u64 <= stocked as u64
}
#[cfg_attr(verus_keep_ghost, verus_spec(v=>ensures v.is_some()==(units<=1000000 && rate<=1000000),v matches Some(z) ==> z as int==units as int*rate as int))]
pub fn extended(units: u32, rate: u32) -> Option<i64> {
    if units > 1_000_000 || rate > 1_000_000 {
        None
    } else {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(0 <= units as int * rate as int <= i64::MAX as int) by(nonlinear_arith)
                requires units <= 1_000_000, rate <= 1_000_000;
        }
        Some(units as i64 * rate as i64)
    }
}

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (q as int + t as int + c as int + r as int + f as int == 100)
))]
pub fn weights(q: u32, t: u32, c: u32, r: u32, f: u32) -> bool {
    q as u64 + t as u64 + c as u64 + r as u64 + f as u64 == 100
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (start <= at < end && from <= at < until && at <= now)
))]
pub fn in_term(at: i64, start: i64, end: i64, from: i64, until: i64, now: i64) -> bool {
    start <= at && at < end && from <= at && at < until && at <= now
}

#[cfg_attr(verus_keep_ghost, verus_spec(points => ensures
    if count>0 && total <= count as u64 * 100int {
        points.is_some() && points.unwrap() == total as int * 100 / count as int
    } else { points.is_none() }
))]
pub fn score(total: u64, count: u32) -> Option<u64> {
    if count == 0 || total > count as u64 * 100 {
        return None;
    }
    Some((total * 100) / count as u64)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (!scorer && !appellant && (appealed || incomplete) && !superseded)
))]
pub fn independent(
    scorer: bool,
    appellant: bool,
    appealed: bool,
    incomplete: bool,
    superseded: bool,
) -> bool {
    !scorer && !appellant && (appealed || incomplete) && !superseded
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (scored && !appealed && !superseded && !frozen)
))]
pub fn actionable(scored: bool, appealed: bool, superseded: bool, frozen: bool) -> bool {
    scored && !appealed && !superseded && !frozen
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same && distinct && active && !retired && !used && valid_until > now)
))]
pub fn candidate(
    same: bool,
    distinct: bool,
    active: bool,
    retired: bool,
    used: bool,
    valid_until: i64,
    now: i64,
) -> bool {
    same && distinct && active && !retired && !used && valid_until > now
}

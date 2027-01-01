#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (0<=start<end<=253402300800int),
))]
pub fn interval(start: i64, end: i64) -> bool {
    start >= 0 && start < end && end <= 253_402_300_800
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (start<=at<end),
))]
pub fn live(start: i64, end: i64, at: i64) -> bool {
    start <= at && at < end
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (source_start<=start<end<=source_end && target_start<=start && end<=target_end),
))]
pub fn covered(
    start: i64,
    end: i64,
    source_start: i64,
    source_end: i64,
    target_start: i64,
    target_end: i64,
) -> bool {
    source_start <= start
        && start < end
        && end <= source_end
        && target_start <= start
        && end <= target_end
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (outgoing<out_limit && incoming<in_limit),
))]
pub fn room(outgoing: usize, out_limit: usize, incoming: usize, in_limit: usize) -> bool {
    outgoing < out_limit && incoming < in_limit
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (!acyclic || !reaches_source),
))]
pub fn permits_edge(acyclic: bool, reaches_source: bool) -> bool {
    !acyclic || !reaches_source
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (reciprocal && same_id && same_scope && same_start && same_end && active),
))]
pub fn agreed(
    reciprocal: bool,
    same_id: bool,
    same_scope: bool,
    same_start: bool,
    same_end: bool,
    active: bool,
) -> bool {
    reciprocal && same_id && same_scope && same_start && same_end && active
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (id_present && unique && reference_valid && valid_lifetime),
))]
pub fn record(id_present: bool, unique: bool, reference_valid: bool, valid_lifetime: bool) -> bool {
    id_present && unique && reference_valid && valid_lifetime
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (expected==actual && 0<=actual<9007199254740991int),
))]
pub fn current(expected: i64, actual: i64) -> bool {
    expected == actual && (0..9_007_199_254_740_991).contains(&actual)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (same_draft && is_draft && (at==0 || now<=at<253402300800int)),
))]
pub fn publication(same_draft: bool, is_draft: bool, at: i64, now: i64) -> bool {
    same_draft && is_draft && (at == 0 || (at >= now && at < 253_402_300_800))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (effective<=at && (effective>previous || (effective==previous && version>old))),
))]
pub fn supersedes(effective: i64, at: i64, version: i64, previous: i64, old: i64) -> bool {
    effective <= at && (effective > previous || (effective == previous && version > old))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (bytes<=8388608),
))]
pub fn fits(bytes: usize) -> bool {
    bytes <= 8_388_608
}

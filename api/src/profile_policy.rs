#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures
    valid == (0 < bytes <= 1024 && clean && !reserved && !unknown_variable),
))]
pub fn field(bytes: usize, clean: bool, reserved: bool, unknown_variable: bool) -> bool {
    (1..=1024).contains(&bytes) && clean && !reserved && !unknown_variable
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (0 < bytes <= limit && 0 < limit <= 16384),
))]
pub fn fits(bytes: usize, limit: usize) -> bool {
    bytes > 0 && bytes <= limit && limit <= 16384
}

#[cfg_attr(verus_keep_ghost, verus_spec(next => ensures
    next.is_some() == (revision == expected && 0 <= revision < 256),
    next matches Some(n) ==> n as int == revision as int + 1,
))]
pub fn advance(revision: i64, expected: i64) -> Option<i64> {
    if revision == expected && (0..256).contains(&revision) {
        Some(revision + 1)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (version > 0 && version <= revision && is_publication),
))]
pub fn published(version: i64, revision: i64, is_publication: bool) -> bool {
    version > 0 && version <= revision && is_publication
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_issuer && same_subject && same_request && same_input),
))]
pub fn replay(same_issuer: bool, same_subject: bool, same_request: bool, same_input: bool) -> bool {
    same_issuer && same_subject && same_request && same_input
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (employed && bytes <= 8388608),
))]
pub fn commit(employed: bool, bytes: usize) -> bool {
    employed && bytes <= 8_388_608
}

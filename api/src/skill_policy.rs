#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (distance > 0 && depth as int == distance as int - 1)
))]
pub fn reached(distance: usize, depth: usize) -> bool {
    distance > 0 && depth == distance - 1
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (dependencies <= 500 && packages as int == dependencies as int + 1)
))]
pub fn complete(packages: usize, dependencies: usize) -> bool {
    dependencies <= 500 && packages == dependencies + 1
}

// Each half of Ornn's major.minor is a decimal number with no leading zeroes.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (s@.len() > 0 && (s@.len() == 1 || s@[0] != 48) &&
        forall|j:int| 0 <= j < s@.len() ==> 48 <= #[trigger] s@[j] <= 57)
))]
pub fn component(s: &[u8]) -> bool {
    if s.is_empty() || (s.len() > 1 && s[0] == b'0') {
        return false;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i <= s@.len(),
        forall|j:int| 0 <= j < i ==> 48 <= #[trigger] s@[j] <= 57,
        decreases s@.len() - i,
    ))]
    while i < s.len() {
        if !matches!(s[i], 48..=57) {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (valid_guid && valid_name && major && minor && unique && direct <= 50)
))]
pub fn pin(
    valid_guid: bool,
    valid_name: bool,
    major: bool,
    minor: bool,
    unique: bool,
    direct: usize,
) -> bool {
    valid_guid && valid_name && major && minor && unique && direct <= 50
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (prerequisite < dependent && same_version && unique)
))]
pub fn precedes(prerequisite: usize, dependent: usize, same_version: bool, unique: bool) -> bool {
    prerequisite < dependent && same_version && unique
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (size > 0 && same_hash && same_integrity)
))]
pub fn matches(size: usize, same_hash: bool, same_integrity: bool) -> bool {
    size > 0 && same_hash && same_integrity
}

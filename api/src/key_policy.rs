#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// Guild v1 identifiers consist of a typed prefix and a canonical lower-case ULID.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn guild_byte(i:int,b:u8)->bool {
        if i == 0 {48 <= b <= 55}
        else {48 <= b <= 57 || 97 <= b <= 104 || 106 <= b <= 107 || 109 <= b <= 110 || 112 <= b <= 116 || 118 <= b <= 122}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (bytes@.len() == 26 && forall|i:int| 0 <= i < 26 ==> guild_byte(i,#[trigger] bytes@[i])),
))]
pub fn guild_id(bytes: &[u8]) -> bool {
    if bytes.len() != 26 {
        return false;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        bytes@.len()==26, i<=26,
        forall|j:int| 0<=j<i ==> guild_byte(j,#[trigger] bytes@[j]),
        decreases 26-i,
    ))]
    while i < 26 {
        let b = bytes[i];
        let valid = if i == 0 {
            (48..=55).contains(&b)
        } else {
            matches!(b,48..=57|97..=104|106..=107|109..=110|112..=116|118..=122)
        };
        if !valid {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_subject && person && (admin || owner)),
))]
pub fn guild_person(same_subject: bool, person: bool, admin: bool, owner: bool) -> bool {
    same_subject && person && (admin || owner)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_workspace && organization && same_owner && same_agent && workspace_agent),
))]
pub fn guild_owner(
    same_workspace: bool,
    organization: bool,
    same_owner: bool,
    same_agent: bool,
    workspace_agent: bool,
) -> bool {
    same_workspace && organization && same_owner && same_agent && workspace_agent
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (workspace_live && !stopped && employee_live && enabled && !removed),
))]
pub fn employed(
    workspace_live: bool,
    stopped: bool,
    employee_live: bool,
    enabled: bool,
    removed: bool,
) -> bool {
    workspace_live && !stopped && employee_live && enabled && !removed
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (references == 1 && states == 1 && works && !refused),
))]
pub fn first_identity(references: usize, states: usize, works: bool, refused: bool) -> bool {
    references == 1 && states == 1 && works && !refused
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (matches_id && active && general && organization && administrator && proxy && !service_flags.0 && !service_flags.1),
))]
pub fn scoped_key(
    matches_id: bool,
    active: bool,
    general: bool,
    organization: bool,
    administrator: bool,
    proxy: bool,
    service_flags: (bool, bool),
) -> bool {
    matches_id
        && active
        && general
        && organization
        && administrator
        && proxy
        && !service_flags.0
        && !service_flags.1
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (requested > 0 && requested == unique && unique == actual && exact),
))]
pub fn allowlist(requested: usize, unique: usize, actual: usize, exact: bool) -> bool {
    requested > 0 && requested == unique && unique == actual && exact
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (unique_service && published && !all && selected && !requires_inputs),
))]
pub fn operation(
    unique_service: bool,
    published: bool,
    all: bool,
    selected: bool,
    requires_inputs: bool,
) -> bool {
    unique_service && published && !all && selected && !requires_inputs
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (now < until && until <= key_until && 0 < limit <= 9007199254740991int),
))]
pub fn limits(now: u64, until: u64, key_until: u64, limit: i64) -> bool {
    now < until && until <= key_until && limit > 0 && limit <= 9_007_199_254_740_991
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_revision && !revoked && still_live && verified && selected && 0<=amount<=limit),
))]
pub fn permit(
    same_revision: bool,
    revoked: bool,
    still_live: bool,
    verified: bool,
    selected: bool,
    amount: i64,
    limit: i64,
) -> bool {
    same_revision
        && !revoked
        && still_live
        && verified
        && selected
        && amount >= 0
        && amount <= limit
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (expected == actual && 0 <= actual < 9007199254740991int && (!revoking || active)),
))]
pub fn change(expected: i64, actual: i64, revoking: bool, active: bool) -> bool {
    expected == actual && (0..9_007_199_254_740_991).contains(&actual) && (!revoking || active)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (!previous || successor || same),
))]
pub fn lineage(previous: bool, successor: bool, same: bool) -> bool {
    !previous || successor || same
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (matching_revision && !sent && claimed==1),
))]
pub fn dispatch(matching_revision: bool, sent: bool, claimed: u64) -> bool {
    matching_revision && !sent && claimed == 1
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (remove != included),
))]
pub fn delivered(remove: bool, included: bool) -> bool {
    if remove {
        !included
    } else {
        included
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (!pending && !referenced),
))]
pub fn removal_confirmed(pending: bool, referenced: bool) -> bool {
    !pending && !referenced
}

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures
    valid == (0 < bytes && bytes <= 256 && !control && 0 < characters && characters <= 128),
))]
pub fn opening_name(bytes: usize, control: bool, characters: usize) -> bool {
    valid_name(bytes, control) && 0 < characters && characters <= 128
}

#[cfg_attr(verus_keep_ghost, verus_spec(send => ensures
    send == (personal_grant && draft && reserved == 1),
))]
pub fn create_once(personal_grant: bool, draft: bool, reserved: u64) -> bool {
    personal_grant && draft && reserved == 1
}

#[cfg_attr(verus_keep_ghost, verus_spec(accepted => ensures
    accepted == (status == 201 && canonical && administrator),
))]
pub fn created_organization(status: u16, canonical: bool, administrator: bool) -> bool {
    status == 201 && canonical && administrator
}

#[cfg_attr(verus_keep_ghost, verus_spec(denied => ensures
    denied == (status == 401 || status == 403),
))]
pub fn creation_denied(status: u16) -> bool {
    status == 401 || status == 403
}

#[cfg_attr(verus_keep_ghost, verus_spec(show => ensures
    show == (!created || (current_admin && !bound)),
))]
pub fn outstanding_opening(created: bool, current_admin: bool, bound: bool) -> bool {
    !created || (current_admin && !bound)
}

// NyxID returns null for unrestricted membership. An empty list grants no services.
#[cfg_attr(verus_keep_ghost, verus_spec(allowed => ensures
    allowed == (same_role && (!restricted || listed)),
))]
pub fn service_scope(same_role: bool, restricted: bool, listed: bool) -> bool {
    same_role && (!restricted || listed)
}

#[cfg_attr(verus_keep_ghost, verus_spec(allowed => ensures
    allowed == (admin || (member && !admin_only)),
))]
pub fn service_role(admin: bool, member: bool, admin_only: bool) -> bool {
    admin || (member && !admin_only)
}

#[cfg_attr(verus_keep_ghost, verus_spec(allowed => ensures
    allowed == (unique && active && owner && same_role && granted && role_allowed),
))]
pub fn service_access(
    unique: bool,
    active: bool,
    owner: bool,
    same_role: bool,
    granted: bool,
    role_allowed: bool,
) -> bool {
    unique && active && owner && same_role && granted && role_allowed
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompanyAction {
    Read,
    Manage,
}

#[cfg_attr(verus_keep_ghost, verus_spec(active => ensures
    active == (same_subject && person && account_active),
))]
pub fn personal_account(same_subject: bool, person: bool, account_active: bool) -> bool {
    same_subject && person && account_active
}

#[cfg_attr(verus_keep_ghost, verus_spec(active => ensures
    active == (same_subject && !revoked),
))]
pub fn current_membership(same_subject: bool, revoked: bool) -> bool {
    same_subject && !revoked
}

#[cfg_attr(verus_keep_ghost, verus_spec(allowed => ensures
    allowed == (admin || (action is Read && (member || viewer))),
))]
pub fn allowed(action: CompanyAction, admin: bool, member: bool, viewer: bool) -> bool {
    admin || (matches!(action, CompanyAction::Read) && (member || viewer))
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures
    valid == (!present || matches_subject),
))]
pub fn expected_subject(present: bool, matches_subject: bool) -> bool {
    !present || matches_subject
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures
    valid == (same_issuer && same_subject),
))]
pub fn same_account(same_issuer: bool, same_subject: bool) -> bool {
    same_issuer && same_subject
}

#[cfg_attr(verus_keep_ghost, verus_spec(visible => ensures
    visible == (same_subject && same_key),
))]
pub fn own_receipt(same_subject: bool, same_key: bool) -> bool {
    same_subject && same_key
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures
    valid == (0 < bytes && bytes <= 256 && !has_control),
))]
pub fn valid_name(bytes: usize, has_control: bool) -> bool {
    0 < bytes && bytes <= 256 && !has_control
}

#[cfg_attr(verus_keep_ghost, verus_spec(replay => ensures
    replay == (same_subject && same_key && same_name),
))]
pub fn replay_binding(same_subject: bool, same_key: bool, same_name: bool) -> bool {
    own_receipt(same_subject, same_key) && same_name
}

#[cfg_attr(verus_keep_ghost, verus_spec(present => ensures
    present == (current > 0 && current == requested && node && edge),
))]
pub fn duty_chart(current: i64, requested: i64, node: bool, edge: bool) -> bool {
    current > 0 && current == requested && node && edge
}

#[cfg_attr(verus_keep_ghost, verus_spec(present => ensures
    present == (same_node && version && listed && revision > 0),
))]
pub fn duty_staff(same_node: bool, version: bool, listed: bool, revision: i64) -> bool {
    same_node && version && listed && revision > 0
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (first && second && !same)))]
pub fn company_pair(first: bool, second: bool, same: bool) -> bool {
    first && second && !same
}

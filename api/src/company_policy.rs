#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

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

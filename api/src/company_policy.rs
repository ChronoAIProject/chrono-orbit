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

// An appointment and a signing account are distinct facts. A mandate covers one
// workflow step at an exact revision, never a company-wide management role.
#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (different && identities && resource && fields && 0 <= start < end
        && now < end && end < 253402300800int),
))]
pub fn mandate_grant(
    different: bool,
    identities: bool,
    resource: bool,
    fields: bool,
    start: i64,
    end: i64,
    now: i64,
) -> bool {
    different
        && identities
        && resource
        && fields
        && 0 <= start
        && start < end
        && now < end
        && end < 253402300800
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (latest && step && (!publish || !published)),
))]
pub fn mandate_resource(latest: bool, step: bool, publish: bool, published: bool) -> bool {
    latest && step && (!publish || !published)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (other_fields_equal && (changed.0 || changed.1 || changed.2)
      && (changed.0 ==> allowed.0) && (changed.1 ==> allowed.1) && (changed.2 ==> allowed.2)),
))]
pub fn mandate_delta(
    other_fields_equal: bool,
    changed: (bool, bool, bool),
    allowed: (bool, bool, bool),
) -> bool {
    other_fields_equal
        && (changed.0 || changed.1 || changed.2)
        && (!changed.0 || allowed.0)
        && (!changed.1 || allowed.1)
        && (!changed.2 || allowed.2)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == ((next.0 || next.1 || next.2)
        && (next.0 ==> prior.0) && (next.1 ==> prior.1) && (next.2 ==> prior.2)
        && start < next.3 <= prior.3 && now < next.3
        && (next.0 != prior.0 || next.1 != prior.1 || next.2 != prior.2 || next.3 < prior.3)),
))]
pub fn mandate_narrow(
    prior: (bool, bool, bool, i64),
    next: (bool, bool, bool, i64),
    start: i64,
    now: i64,
) -> bool {
    (next.0 || next.1 || next.2)
        && (!next.0 || prior.0)
        && (!next.1 || prior.1)
        && (!next.2 || prior.2)
        && start < next.3
        && next.3 <= prior.3
        && now < next.3
        && next != prior
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (!revoked && term.0 <= now < term.1 && principal && member && appointed && resource),
))]
pub fn mandate_visible(
    revoked: bool,
    term: (i64, i64),
    now: i64,
    principal: bool,
    member: bool,
    appointed: bool,
    resource: bool,
) -> bool {
    !revoked && term.0 <= now && now < term.1 && principal && member && appointed && resource
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (named && scope && available && active_chart && current),
))]
pub fn mandate_appointment(
    named: bool,
    scope: bool,
    available: bool,
    active_chart: bool,
    current: bool,
) -> bool {
    named && scope && available && active_chart && current
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (prior >= 0 && prior < 9007199254740991int && expected == prior &&
        !revoked && ((prior == 0 && grant && original_key) || (prior > 0 && !grant))),
))]
pub fn mandate_change(
    prior: i64,
    expected: i64,
    revoked: bool,
    grant: bool,
    original_key: bool,
) -> bool {
    (0..9_007_199_254_740_991).contains(&prior)
        && expected == prior
        && !revoked
        && ((prior == 0 && grant && original_key) || (prior > 0 && !grant))
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (confirmed && assigned && version && mapping),
))]
pub fn mandate_mapping(confirmed: bool, assigned: bool, version: bool, mapping: bool) -> bool {
    confirmed && assigned && version && mapping
}

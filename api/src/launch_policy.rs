#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// Guild retains the first answer for seven days. Avoid a second in-flight send
// within the original transport deadline and reserve one deadline at expiry.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (first>=0 && first <= last <= now && now-last > 8 && now-first < 604792),
))]
pub fn can_recover(first: i64, last: i64, now: i64) -> bool {
    first >= 0 && first <= last && last <= now && now - last > 8 && now - first < 604_792
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (personal && same_person && same_list && admin),
))]
pub fn person(personal: bool, same_person: bool, same_list: bool, admin: bool) -> bool {
    personal && same_person && same_list && admin
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (organization && owner && same_external_id && exact && active && !stopped && prefix),
))]
pub fn workspace(
    organization: bool,
    owner: bool,
    same_external_id: bool,
    exact: bool,
    active: bool,
    stopped: bool,
    prefix: bool,
) -> bool {
    organization && owner && same_external_id && exact && active && !stopped && prefix
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (version > 0 && budget > 0 && 100001<=period<=999912 && 1<=period%100<=12),
))]
pub fn versions(version: i64, budget: i64, period: u32) -> bool {
    version > 0
        && budget > 0
        && (100001..=999912).contains(&period)
        && (1..=12).contains(&(period % 100))
}

// Generated plans cannot be opened from a publication alone. No resource
// confirmation is currently stored with their simulated sample.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == !has_unverified_plan,
))]
pub fn resources_known(has_unverified_plan: bool) -> bool {
    !has_unverified_plan
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (draft && published && matches_version && resources>0 && exact_budget && 0 < available <= cap),
))]
pub fn freeze(
    draft: bool,
    published: bool,
    matches_version: bool,
    resources: usize,
    exact_budget: bool,
    available: i64,
    cap: i64,
) -> bool {
    draft
        && published
        && matches_version
        && resources > 0
        && exact_budget
        && available > 0
        && available <= cap
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (owned && !ready && !cancelled),
))]
pub fn mutable(owned: bool, ready: bool, cancelled: bool) -> bool {
    owned && !ready && !cancelled
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (!partial && !listed && !claimed && !known),
))]
pub fn can_create(partial: bool, listed: bool, claimed: bool, known: bool) -> bool {
    !partial && !listed && !claimed && !known
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (confirmed && same_plan && same_budget && !cancelled && expected>0 && expected==actual && todo),
))]
pub fn ready(
    confirmed: bool,
    same_plan: bool,
    same_budget: bool,
    cancelled: bool,
    expected: usize,
    actual: usize,
    todo: bool,
) -> bool {
    confirmed
        && same_plan
        && same_budget
        && !cancelled
        && expected > 0
        && expected == actual
        && todo
}

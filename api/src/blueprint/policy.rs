#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(next => ensures
    next.is_some() == (current == expected && current >= 0 && current < i64::MAX),
    next.is_some() ==> next.unwrap() as int == current as int + 1,
))]
pub fn next_revision(current: i64, expected: i64) -> Option<i64> {
    if current == expected && current >= 0 && current < i64::MAX {
        Some(current + 1)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(replay => ensures replay == (same_input && same_actor)))]
pub fn replay_matches(same_input: bool, same_actor: bool) -> bool {
    same_input && same_actor
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (known_from && known_to && !from_terminal && known_condition)))]
pub fn valid_transition(
    known_from: bool,
    known_to: bool,
    from_terminal: bool,
    known_condition: bool,
) -> bool {
    known_from && known_to && !from_terminal && known_condition
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (actual_from && actual_to && count < max && max > 0)))]
pub fn valid_edge(actual_from: bool, actual_to: bool, count: usize, max: usize) -> bool {
    actual_from && actual_to && count < max && max > 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (same_tenant && same_type && present)))]
pub fn valid_reference(same_tenant: bool, same_type: bool, present: bool) -> bool {
    same_tenant && same_type && present
}

#[cfg_attr(verus_keep_ghost, verus_spec(allow => ensures allow == (budget_known && within_budget && reviewer && qualification && permission)))]
pub fn allow_simulation(
    budget_known: bool,
    within_budget: bool,
    reviewer: bool,
    qualification: bool,
    permission: bool,
) -> bool {
    budget_known && within_budget && reviewer && qualification && permission
}

#[cfg_attr(verus_keep_ghost, verus_spec(stop => ensures stop == (terminal || steps >= limit)))]
pub fn stop_simulation(terminal: bool, steps: usize, limit: usize) -> bool {
    terminal || steps >= limit
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (allowed && size > 0 && size <= max && !has_nul)))]
pub fn permit_attachment(allowed: bool, size: usize, max: usize, has_nul: bool) -> bool {
    allowed && size > 0 && size <= max && !has_nul
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (byte >= b'a' && byte <= b'z' || byte >= b'0' && byte <= b'9' || byte == b'_')))]
pub fn identifier_byte(byte: u8) -> bool {
    (b'a'..=b'z').contains(&byte) || (b'0'..=b'9').contains(&byte) || byte == b'_'
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (from_current && condition_met)))]
pub fn can_advance(from_current: bool, condition_met: bool) -> bool {
    from_current && condition_met
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (draft && latest)))]
pub fn can_publish(draft: bool, latest: bool) -> bool {
    draft && latest
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (bytes <= 8_388_608)))]
pub fn fits_workspace(bytes: usize) -> bool {
    bytes <= 8_388_608
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (limit >= 1 && limit <= 64)))]
pub fn simulation_limit(limit: usize) -> bool {
    limit >= 1 && limit <= 64
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (estimated <= budget)))]
pub fn affordable(estimated: u64, budget: u64) -> bool {
    estimated <= budget
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (amount < 9_007_199_254_740_992)))]
pub fn safe_minor(amount: u64) -> bool {
    amount <= 9_007_199_254_740_991
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (bytes > 0 && bytes <= 48 && starts_lower && all_valid)))]
pub fn valid_identifier(bytes: usize, starts_lower: bool, all_valid: bool) -> bool {
    bytes > 0 && bytes <= 48 && starts_lower && all_valid
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (bytes > 0 && bytes <= 200)))]
pub fn valid_label(bytes: usize) -> bool {
    bytes > 0 && bytes <= 200
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (size >= 1 && size <= 32 && unique == size && all_valid)))]
pub fn option_set(size: usize, unique: usize, all_valid: bool) -> bool {
    size >= 1 && size <= 32 && unique == size && all_valid
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (bytes <= 24 && language && subtags)))]
pub fn language_tag(bytes: usize, language: bool, subtags: bool) -> bool {
    bytes <= 24 && language && subtags
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (media && limit > 0 && limit <= 32_768)))]
pub fn attachment_rule(media: bool, limit: u32) -> bool {
    media && limit > 0 && limit <= 32_768
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (fields <= 32 && states <= 32 && transitions <= 64)))]
pub fn object_limits(fields: usize, states: usize, transitions: usize) -> bool {
    fields <= 32 && states <= 32 && transitions <= 64
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (objects > 0 && objects <= 32 && edges <= 64 && views <= 32)))]
pub fn graph_limits(objects: usize, edges: usize, views: usize) -> bool {
    objects > 0 && objects <= 32 && edges <= 64 && views <= 32
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (bound > 0 && bound <= 64)))]
pub fn cardinality(bound: u16) -> bool {
    bound > 0 && bound <= 64
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (exists && unique)))]
pub fn valid_column(exists: bool, unique: bool) -> bool {
    exists && unique
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (count == 2 && same_currency && integral_minor)))]
pub fn money(count: usize, same_currency: bool, integral_minor: bool) -> bool {
    count == 2 && same_currency && integral_minor
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (actual == required && translated)))]
pub fn localized(actual: usize, required: usize, translated: bool) -> bool {
    actual == required && translated
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (nonblank && bytes <= 2_000)))]
pub fn text_value(nonblank: bool, bytes: usize) -> bool {
    nonblank && bytes <= 2_000
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (bytes <= 35 && with_offset)))]
pub fn timestamp(bytes: usize, with_offset: bool) -> bool {
    bytes <= 35 && with_offset
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (bytes == 24 && hexadecimal)))]
pub fn reference_format(bytes: usize, hexadecimal: bool) -> bool {
    bytes == 24 && hexadecimal
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (single && bytes >= 1 && bytes <= 100 && safe)))]
pub fn operation_key(single: bool, bytes: usize, safe: bool) -> bool {
    single && bytes >= 1 && bytes <= 100 && safe
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (actual == requested && actual > 0)))]
pub fn current_publication(actual: i64, requested: i64) -> bool {
    actual == requested && actual > 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(visible => ensures visible == (publication == version && same_object)))]
pub fn view_member(publication: i64, version: i64, same_object: bool) -> bool {
    publication == version && same_object
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (if present { decoded } else { !required })))]
pub fn field_admitted(required: bool, present: bool, decoded: bool) -> bool {
    if present {
        decoded
    } else {
        !required
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (size == 3 && uppercase)))]
pub fn currency_code(size: usize, uppercase: bool) -> bool {
    size == 3 && uppercase
}

#[cfg_attr(verus_keep_ghost, verus_spec(code => ensures
    (code == 0) == (valid && unique),
    (code == 1) == !valid,
    (code == 2) == (valid && !unique),
))]
pub fn key_problem(valid: bool, unique: bool) -> u8 {
    if !valid {
        1
    } else if !unique {
        2
    } else {
        0
    }
}

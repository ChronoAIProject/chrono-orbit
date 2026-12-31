#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(next => ensures
    next.is_some() == (current == expected && current >= 0 && current < i64::MAX),
    next.is_some() ==> next.unwrap() as int == current as int + 1,
))]
pub fn next_revision(current: i64, expected: i64) -> Option<i64> {
    if current == expected && (0..i64::MAX).contains(&current) {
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
    matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_')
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
    (1..=64).contains(&limit)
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
    (1..=32).contains(&size) && unique == size && all_valid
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
    single && (1..=100).contains(&bytes) && safe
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

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == ((!derived && !dialogue && !parent && !instruction)
        || (derived && !dialogue && parent && !instruction)
        || (derived && dialogue && parent && instruction))))]
pub fn origin(derived: bool, dialogue: bool, parent: bool, instruction: bool) -> bool {
    derived == parent && dialogue == instruction && (!dialogue || parent)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (budget <= 9007199254740991int && low_set == high_set
        && (!low_set || (low <= high && high <= 9007199254740991int)))))]
pub fn cost_range(budget: u64, low_set: bool, low: u64, high_set: bool, high: u64) -> bool {
    safe_minor(budget) && low_set == high_set && (!low_set || low <= high && safe_minor(high))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (steps >= 2 && steps <= 8 && valid_labels && skills && services && assumption)))]
pub fn suggestion(
    steps: usize,
    valid_labels: bool,
    skills: bool,
    services: bool,
    assumption: bool,
) -> bool {
    (2..=8).contains(&steps) && valid_labels && skills && services && assumption
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (count <= 16 && (empty_allowed || count > 0) && valid)))]
pub fn plan_items(count: usize, empty_allowed: bool, valid: bool) -> bool {
    count <= 16 && (empty_allowed || count > 0) && valid
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (vacant && pending && valid_id)))]
pub fn claim_plan(vacant: bool, pending: bool, valid_id: bool) -> bool {
    vacant && pending && valid_id
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (same_claim && pending && unchanged)))]
pub fn complete_plan(same_claim: bool, pending: bool, unchanged: bool) -> bool {
    same_claim && pending && unchanged
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (turns == 1 && tools == 0 && input > 0 && output > 0)))]
pub fn generation(turns: u32, tools: u32, input: u32, output: u32) -> bool {
    turns == 1 && tools == 0 && input > 0 && output > 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (!proxy || !wait)))]
pub fn readable_job(proxy: bool, wait: bool) -> bool {
    !(wait && proxy)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (synthetic && instruction_valid && (!dialogue || generated_base))))]
pub fn plan_source(
    synthetic: bool,
    instruction_valid: bool,
    dialogue: bool,
    generated_base: bool,
) -> bool {
    synthetic && instruction_valid && (!dialogue || generated_base)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (current && owner && pending)))]
pub fn open_plan(current: bool, owner: bool, pending: bool) -> bool {
    owner && current && pending
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (!managed || same_steps)))]
pub fn graph_edit(managed: bool, same_steps: bool) -> bool {
    !managed || same_steps
}

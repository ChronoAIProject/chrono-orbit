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

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (0 < count <= 32 && matched == count)))]
pub fn all_conditions(count: usize, matched: usize) -> bool {
    (1..=32).contains(&count) && matched == count
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (unique && same_version && correct_type && !paused && allowed_state)))]
pub fn reference_state(
    unique: bool,
    same_version: bool,
    correct_type: bool,
    paused: bool,
    allowed_state: bool,
) -> bool {
    valid_reference(same_version, correct_type, unique) && !paused && allowed_state
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_step && same_destination && same_recorded_state)))]
pub fn entry_matches(same_step: bool, same_destination: bool, same_recorded_state: bool) -> bool {
    same_step && same_destination && same_recorded_state
}

#[cfg_attr(verus_keep_ghost, verus_spec(valid => ensures valid == (draft && latest)))]
pub fn can_publish(draft: bool, latest: bool) -> bool {
    draft && latest
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (definitions == 0 && flows == 0 && instances == 0 && runs == 0 && schedules == 0)
))]
pub fn empty_work_target(
    definitions: usize,
    flows: usize,
    instances: usize,
    runs: usize,
    schedules: usize,
) -> bool {
    definitions == 0 && flows == 0 && instances == 0 && runs == 0 && schedules == 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (format && count > 0 && count <= 64 && unique == count && handoffs == count)
))]
pub fn package_size(format: bool, count: usize, unique: usize, handoffs: usize) -> bool {
    format && (1..=64).contains(&count) && unique == count && handoffs == count
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (count <= 64)))]
pub fn read_count(count: usize) -> bool {
    count <= 64
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (unique && from_matches && to_matches && state_exists)))]
pub fn read_link(unique: bool, from_matches: bool, to_matches: bool, state_exists: bool) -> bool {
    unique && from_matches && to_matches && state_exists
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (limit == 1 && direct_group && from_matches && to_matches && visible_fields)))]
pub fn read_membership(
    limit: u16,
    direct_group: bool,
    from_matches: bool,
    to_matches: bool,
    visible_fields: bool,
) -> bool {
    limit == 1 && direct_group && from_matches && to_matches && visible_fields
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (unique_visible && supported && covers_required)))]
pub fn read_projection(unique_visible: bool, supported: bool, covers_required: bool) -> bool {
    unique_visible && supported && covers_required
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (if reads { second } else { first })))]
pub fn package_format(reads: bool, first: bool, second: bool) -> bool {
    if reads {
        second
    } else {
        first
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (first && role_matches && local && manual_only && reviewed && root_reachable)
))]
pub fn portable_handoff(
    first: bool,
    role_matches: bool,
    local: bool,
    manual_only: bool,
    reviewed: bool,
    root_reachable: bool,
) -> bool {
    first && role_matches && local && manual_only && reviewed && root_reachable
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

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (nodes >= 1 && nodes <= 64 && fields <= 16 && depth >= 1 && depth <= 8 && starts >= 1 && starts <= 64 && budget <= 9007199254740991int)))]
pub fn flow_limits(nodes: usize, fields: usize, depth: u32, starts: u32, budget: u64) -> bool {
    simulation_limit(nodes)
        && fields <= 16
        && depth > 0
        && depth <= 8
        && starts > 0
        && starts <= 64
        && safe_minor(budget)
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (seconds > 0 && seconds <= 31536000)))]
pub fn deadline_valid(seconds: u32) -> bool {
    seconds > 0 && seconds <= 31536000
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (n>0 && n<=16 && required>0 && required<=n && (!all || required==n) && (!any || required==1) && distinct)))]
pub fn join_possible(n: usize, required: usize, all: bool, any: bool, distinct: bool) -> bool {
    n > 0
        && n <= 16
        && required > 0
        && required <= n
        && (!all || required == n)
        && (!any || required == 1)
        && distinct
}

#[cfg_attr(verus_keep_ghost,verus_spec(result => ensures
 (result==1) == (yes >= required),
 (result==2) == (yes < required && (yes as int + remaining as int) < required),
 (result==0) == (yes < required && (yes as int + remaining as int) >= required)))]
pub fn resolve_join(yes: usize, remaining: usize, required: usize) -> u8 {
    if yes >= required {
        1
    } else if remaining < required - yes {
        2
    } else {
        0
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (unclaimed && assigned && (!distinct || fresh))))]
pub fn branch_allowed(unclaimed: bool, assigned: bool, distinct: bool, fresh: bool) -> bool {
    unclaimed && assigned && (!distinct || fresh)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (pending && !paused && activation==expected && now < until && fresh)))]
pub fn can_wake(
    pending: bool,
    paused: bool,
    activation: u32,
    expected: u32,
    now: u64,
    until: u64,
    fresh: bool,
) -> bool {
    pending && !paused && activation == expected && now < until && fresh
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (allowed && fresh && ((manual && !numbered) || (!manual && numbered && sequence > previous && sequence <= 9007199254740991int)))))]
pub fn accept_trigger(
    allowed: bool,
    fresh: bool,
    manual: bool,
    numbered: bool,
    sequence: u64,
    previous: u64,
) -> bool {
    allowed
        && fresh
        && if manual {
            !numbered
        } else {
            numbered && sequence > previous && safe_minor(sequence)
        }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (same_wait && compatible && !nested && !dispatched && !expired)))]
pub fn can_migrate(
    same_wait: bool,
    compatible: bool,
    nested: bool,
    dispatched: bool,
    expired: bool,
) -> bool {
    same_wait && compatible && !nested && !dispatched && !expired
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (depth < max_depth && starts < max_starts)))]
pub fn can_call(depth: usize, max_depth: u32, starts: u32, max_starts: u32) -> bool {
    depth < max_depth as usize && starts < max_starts
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (amount < threshold)))]
pub fn lower_path(amount: u64, threshold: u64) -> bool {
    amount < threshold
}

/// One recovery attempt after a failed subscription, capped at one per minute during outages.
#[cfg_attr(verus_keep_ghost,verus_spec(delay => ensures
    1 <= delay <= 60,
    (previous == 0 || live >= 60) ==> delay == 1,
    (previous > 0 && previous < 30 && live < 60) ==> delay as int == previous as int * 2,
    (previous >= 30 && live < 60) ==> delay == 60,
))]
pub fn clock_backoff(previous: u64, live: u64) -> u64 {
    if previous == 0 || live >= 60 {
        1
    } else if previous >= 30 {
        60
    } else {
        previous * 2
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (active && due <= now)))]
pub fn time_due(active: bool, due: u64, now: u64) -> bool {
    active && due <= now
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (admin && pending && fresh && valid)))]
pub fn guild_receipt(admin: bool, pending: bool, fresh: bool, valid: bool) -> bool {
    admin && pending && fresh && valid
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (
    visible && present && scalar && !duplicate
)))]
pub fn work_field(visible: bool, present: bool, scalar: bool, duplicate: bool) -> bool {
    visible && present && scalar && !duplicate
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (
    manual && no_form && exits && !nested && available && role
)))]
pub fn work_entry(
    manual: bool,
    no_form: bool,
    exits: bool,
    nested: bool,
    available: bool,
    role: bool,
) -> bool {
    manual && no_form && exits && !nested && available && role
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (
    bound && same_packet && same_result && approved && independent && fence > 0 && current
)))]
pub fn work_receipt(
    bound: bool,
    same_packet: bool,
    same_result: bool,
    approved: bool,
    independent: bool,
    fence: u64,
    current: bool,
) -> bool {
    bound && same_packet && same_result && approved && independent && fence > 0 && current
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (
    id && version && cited && populated && !links
)))]
pub fn work_lineage(id: bool, version: bool, cited: bool, populated: bool, links: bool) -> bool {
    id && version && cited && populated && !links
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (days > 0 && days <= 31 && hour < 24 && minute < 60)))]
pub fn schedule_range(days: u32, hour: u32, minute: u32) -> bool {
    days > 0 && days <= 31 && hour < 24 && minute < 60
}

#[cfg_attr(verus_keep_ghost, verus_spec(code => ensures
 (code == 0) == (reachable && bounded),
 (code == 1) == !reachable,
 (code == 2) == (reachable && !bounded)))]
pub fn path_problem(reachable: bool, bounded: bool) -> u8 {
    if !reachable {
        1
    } else if !bounded {
        2
    } else {
        0
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(valid => ensures valid == (minor <= 9007199254740991int && fields == values && complete)))]
pub fn flow_form(minor: u64, fields: usize, values: usize, complete: bool) -> bool {
    safe_minor(minor) && fields == values && complete
}

#[cfg_attr(verus_keep_ghost,verus_spec(allowed => ensures allowed == (valid && enabled && future && !overlap)))]
pub fn daily_allowed(valid: bool, enabled: bool, future: bool, overlap: bool) -> bool {
    valid && enabled && future && !overlap
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (same_flow && target>original && waiting && !dispatched && !expired)))]
pub fn migration_requested(
    same_flow: bool,
    target: i64,
    original: i64,
    waiting: bool,
    dispatched: bool,
    expired: bool,
) -> bool {
    same_flow && target > original && waiting && !dispatched && !expired
}

#[cfg_attr(verus_keep_ghost,verus_spec(result => ensures
  (result == 0) == (passed && count < times),
  (result == 1) == (passed && count >= times),
  (result == 2) == !passed))]
pub fn return_from_call(passed: bool, count: u32, times: u32) -> u8 {
    if !passed {
        2
    } else if count < times {
        0
    } else {
        1
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures ok == (fresh_key && (!distinct || !already_voted))))]
pub fn remaining_branch(fresh_key: bool, distinct: bool, already_voted: bool) -> bool {
    fresh_key && (!distinct || !already_voted)
}

#[cfg_attr(verus_keep_ghost, verus_spec(side => ensures
    (side == 0) == local_same,
    (side == 1) == (!local_same && (target_same || agree)),
    (side == 2) == (!local_same && !target_same && !agree && structured),
    (side == 3) == (!local_same && !target_same && !agree && !structured)))]
pub fn merge_side(local_same: bool, target_same: bool, agree: bool, structured: bool) -> u8 {
    if local_same {
        0
    } else if target_same || agree {
        1
    } else if structured {
        2
    } else {
        3
    }
}
#[cfg_attr(verus_keep_ghost, verus_spec(direct => ensures direct == (manual && child_of_local)))]
pub fn direct_edit(manual: bool, child_of_local: bool) -> bool {
    manual && child_of_local
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=> ensures ok == (published && lineage && latest && !retired && distinct)))]
pub fn upgrade_source(
    published: bool,
    lineage: bool,
    latest: bool,
    retired: bool,
    distinct: bool,
) -> bool {
    published && lineage && latest && !retired && distinct
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=> ensures ok == (found && terminal==destination && valid && same_scope)))]
pub fn map_instance(
    found: bool,
    terminal: bool,
    destination: bool,
    valid: bool,
    same_scope: bool,
) -> bool {
    found && terminal == destination && valid && same_scope
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=> ensures ok == (active && offset == progress && batch > 0 && batch <= 32 && progress < total)))]
pub fn fill_batch(
    active: bool,
    offset: usize,
    progress: usize,
    batch: usize,
    total: usize,
) -> bool {
    active && offset == progress && (1..=32).contains(&batch) && progress < total
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=> ensures ok == (active && progress==total && equal)))]
pub fn reconcile_upgrade(active: bool, progress: usize, total: usize, equal: bool) -> bool {
    active && progress == total && equal
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=> ensures ok == ((staged || active) && !written)))]
pub fn may_revert(staged: bool, active: bool, written: bool) -> bool {
    (staged || active) && !written
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=> ensures ok == (!paused && (!busy || (active && (new_record || keep))))))]
pub fn during_upgrade(
    paused: bool,
    busy: bool,
    active: bool,
    new_record: bool,
    keep: bool,
) -> bool {
    !paused && (!busy || (active && (new_record || keep)))
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=> ensures ok == (!removed || (!pending && !referenced))))]
pub fn role_preserved(removed: bool, pending: bool, referenced: bool) -> bool {
    !removed || (!pending && !referenced)
}

#[cfg_attr(verus_keep_ghost,verus_spec(hit=>ensures hit == (amount >= minimum && (!bounded || amount < ceiling) && facts)))]
pub fn decision_hit(amount: u64, minimum: u64, bounded: bool, ceiling: u64, facts: bool) -> bool {
    minimum <= amount && (!bounded || amount < ceiling) && facts
}

#[cfg_attr(verus_keep_ghost,verus_spec(code=>ensures
(code==0)==(hits==0),(code==1)==(hits>0&&leaders==1),(code==2)==(hits>0&&leaders!=1)))]
pub fn decision_leader(hits: usize, leaders: usize) -> u8 {
    if hits == 0 {
        0
    } else if leaders == 1 {
        1
    } else {
        2
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (n>0 && n<=16 && quorum>0 && quorum<=n && (!(serial||veto)||quorum==n) && unique)))]
pub fn approval_chain(n: usize, quorum: usize, serial: bool, veto: bool, unique: bool) -> bool {
    n > 0 && n <= 16 && quorum > 0 && quorum <= n && (!(serial || veto) || quorum == n) && unique
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (eligible && !conflicted && (!delegated || (now >= start && now < until)))))]
pub fn approval_actor(
    eligible: bool,
    conflicted: bool,
    delegated: bool,
    now: u64,
    start: u64,
    until: u64,
) -> bool {
    eligible && !conflicted && (!delegated || now >= start && now < until)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (!answered && fresh_actor && (!serial || next==slot) && permitted && current)))]
pub fn answer_once(
    answered: bool,
    fresh_actor: bool,
    serial: bool,
    next: usize,
    slot: usize,
    permitted: bool,
    current: bool,
) -> bool {
    !answered && fresh_actor && (!serial || next == slot) && permitted && current
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (principal && object && action && digest && amount && deadline && version)))]
pub fn approval_binding(
    principal: bool,
    object: bool,
    action: bool,
    digest: bool,
    amount: bool,
    deadline: bool,
    version: bool,
) -> bool {
    principal && object && action && digest && amount && deadline && version
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (bound && current && !revoked && entitled && now < deadline)))]
pub fn approval_live(
    bound: bool,
    current: bool,
    revoked: bool,
    entitled: bool,
    now: u64,
    deadline: u64,
) -> bool {
    bound && current && !revoked && entitled && now < deadline
}

#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
 (result==1)==(yes>=required && !(veto&&rejected)),
 (result==2)==((veto&&rejected) || (yes as int+left as int)<required),
 (result==0)==(!(veto&&rejected)&&yes<required&&(yes as int+left as int)>=required)))]
pub fn decision_tally(yes: usize, left: usize, required: usize, veto: bool, rejected: bool) -> u8 {
    if veto && rejected {
        2
    } else {
        resolve_join(yes, left, required)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (eligible && !already && (!waiting || activation==current))))]
pub fn may_revoke(
    eligible: bool,
    already: bool,
    waiting: bool,
    activation: u32,
    current: u32,
) -> bool {
    eligible && !already && (!waiting || activation == current)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (authority<=deadline)))]
pub fn authority_first(deadline: u64, authority: u64) -> bool {
    deadline >= authority
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (allowed && live && subject && object && digest && amount)))]
pub fn executable_decision(
    allowed: bool,
    live: bool,
    subject: bool,
    object: bool,
    digest: bool,
    amount: bool,
) -> bool {
    allowed && live && subject && object && digest && amount
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (valid && (!bounded || minimum < ceiling) && start<until)))]
pub fn decision_range(
    valid: bool,
    bounded: bool,
    minimum: u64,
    ceiling: u64,
    start: u64,
    until: u64,
) -> bool {
    valid && (!bounded || minimum < ceiling) && start < until
}

#[cfg_attr(verus_keep_ghost,verus_spec(code=>ensures
 (code==1)==(now>=end),
 (code==2)==(now<end && kind==1),
 (code==3)==(now<end && kind==2),
 (code==4)==(now<end && (kind==3||kind==4)&&!current),
 (code==5)==(now<end && kind==3&&current),
 (code==6)==(now<end && kind==4&&current&&available<quorum),
 (code==7)==(now<end && kind==4&&current&&available>=quorum),
 (code==0)==(now<end && (kind==0 || kind>4)) ))]
pub fn decision_path(
    now: u64,
    end: u64,
    kind: u8,
    current: bool,
    available: usize,
    quorum: usize,
) -> u8 {
    if now >= end {
        return 1;
    }
    match kind {
        1 => 2,
        2 => 3,
        3 if !current => 4,
        4 if !current => 4,
        3 => 5,
        4 if available < quorum => 6,
        4 => 7,
        _ => 0,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (complete && subject && live && unused && valid)))]
pub fn effect_intent(complete: bool, subject: bool, live: bool, unused: bool, valid: bool) -> bool {
    complete && subject && live && unused && valid
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (actor && recoverable && (!held || now>=until))))]
pub fn effect_claim(actor: bool, recoverable: bool, held: bool, now: u64, until: u64) -> bool {
    actor && recoverable && (!held || now >= until)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (actor && token && current==generation && now<until && open)))]
pub fn effect_fence(
    actor: bool,
    token: bool,
    current: i64,
    generation: i64,
    now: u64,
    until: u64,
    open: bool,
) -> bool {
    actor && token && current == generation && now < until && open
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (held && current && !armed && (first || (dedup && checked_absent)))))]
pub fn effect_send(
    held: bool,
    current: bool,
    armed: bool,
    first: bool,
    dedup: bool,
    checked_absent: bool,
) -> bool {
    held && current && !armed && (first || (dedup && checked_absent))
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (actor && confirmed && fresh && reason)))]
pub fn effect_compensate(actor: bool, confirmed: bool, fresh: bool, reason: bool) -> bool {
    actor && confirmed && fresh && reason
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (authority && key && bound && step && reference)))]
pub fn effect_proof(authority: bool, key: bool, bound: bool, step: bool, reference: bool) -> bool {
    authority && key && bound && step && reference
}

#[cfg_attr(verus_keep_ghost,verus_spec(code=>ensures
 (code==0)==(!compensating), (code==1)==(compensating && !irreversible), (code==2)==(compensating && irreversible)))]
pub fn effect_step(compensating: bool, irreversible: bool) -> u8 {
    if !compensating {
        0
    } else if irreversible {
        2
    } else {
        1
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (run && owner && subject && funding)))]
pub fn effect_replay(run: bool, owner: bool, subject: bool, funding: bool) -> bool {
    run && owner && subject && funding
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (if original {live} else {reason && proofs==1})))]
pub fn effect_authority(original: bool, live: bool, reason: bool, proofs: usize) -> bool {
    if original {
        live
    } else {
        reason && proofs == 1
    }
}

// A missing hello result blocks an original. Reversals and corrections use
// their verified prior receipt and do not require a lifecycle admission.
#[cfg_attr(verus_keep_ghost, verus_spec(plan => ensures
    plan.is_some() == (!original || topology.is_some()),
    (plan == Some(true)) == (original && topology == Some(true)),
    (plan == Some(false)) == (!original || topology == Some(false)),
))]
pub fn local_delivery_transaction(original: bool, topology: Option<bool>) -> Option<bool> {
    if original {
        topology
    } else {
        Some(false)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (same && armed && within && (blind || current))))]
pub fn delivery_ready(same: bool, armed: bool, within: bool, blind: bool, current: bool) -> bool {
    same && armed && within && (blind || current)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (needed && covered && independent && !halted)))]
pub fn control_choice(needed: bool, covered: bool, independent: bool, halted: bool) -> bool {
    needed && covered && independent && !halted
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (member && (founder || party))))]
pub fn governance_access(member: bool, founder: bool, party: bool) -> bool {
    member && (founder || party)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (settled && current && ((first && creator) || (!first && designated)))))]
pub fn constitution_authority(
    first: bool,
    creator: bool,
    designated: bool,
    current: bool,
    settled: bool,
) -> bool {
    settled && current && ((first && creator) || (!first && designated))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (purpose && law && independent && holdings && bodies && amendment)))]
pub fn charter_terms(
    purpose: bool,
    law: bool,
    independent: bool,
    holdings: bool,
    bodies: bool,
    amendment: bool,
) -> bool {
    purpose && law && independent && holdings && bodies && amendment
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (size>0 && size<=256 && size==unique && quorum>0 && quorum as usize<=size && numerator>0 && numerator<=denominator && eligible)))]
pub fn assembly_rule(
    size: usize,
    unique: usize,
    quorum: u32,
    numerator: u32,
    denominator: u32,
    eligible: bool,
) -> bool {
    size > 0
        && size <= 256
        && size == unique
        && quorum > 0
        && quorum as usize <= size
        && numerator > 0
        && numerator <= denominator
        && eligible
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == ((!written || allowed) && opens>=now && opens as int - now as int >= notice as int && closes>opens && closes<=253402300799)))]
pub fn notice_period(
    now: u64,
    notice: u32,
    opens: u64,
    closes: u64,
    written: bool,
    allowed: bool,
) -> bool {
    (!written || allowed)
        && opens >= now
        && opens - now >= notice as u64
        && closes > opens
        && closes <= 253402300799
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (allowed && owner && free && unique && before && valid)))]
pub fn proxy_grant(
    allowed: bool,
    owner: bool,
    free: bool,
    unique: bool,
    before: bool,
    valid: bool,
) -> bool {
    allowed && owner && free && unique && before && valid
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (opens<=now && now<closes && eligible)))]
pub fn ballot_open(now: u64, opens: u64, closes: u64, eligible: bool) -> bool {
    opens <= now && now < closes && eligible
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (quorum && sufficient && majority && !veto && (!unanimous || complete))))]
pub fn assembly_pass(
    quorum: bool,
    sufficient: bool,
    majority: bool,
    veto: bool,
    unanimous: bool,
    complete: bool,
) -> bool {
    quorum && sufficient && majority && !veto && (!unanimous || complete)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (authorized && settled && current && reviewed && !concluded && timely)))]
pub fn resolution_ready(
    authorized: bool,
    settled: bool,
    current: bool,
    reviewed: bool,
    concluded: bool,
    timely: bool,
) -> bool {
    authorized && settled && current && reviewed && !concluded && timely
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (valid && amount>0 && ((issued && after as int == before as int + amount as int) || (!issued && before == after)))))]
pub fn capital_update(valid: bool, issued: bool, before: u32, after: u32, amount: u32) -> bool {
    valid
        && amount > 0
        && ((issued && after as u64 == before as u64 + amount as u64)
            || (!issued && before == after))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (assigned && passed && vacant && evidence)))]
pub fn report_once(assigned: bool, passed: bool, vacant: bool, evidence: bool) -> bool {
    assigned && passed && vacant && evidence
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (yes as int * denominator as int >= total as int * numerator as int)))]
pub fn voting_threshold(yes: u32, total: u32, numerator: u32, denominator: u32) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(yes as int * denominator as int <= u64::MAX as int) by(nonlinear_arith)
            requires yes <= u32::MAX, denominator <= u32::MAX;
        assert(total as int * numerator as int <= u64::MAX as int) by(nonlinear_arith)
            requires total <= u32::MAX, numerator <= u32::MAX;
    }
    yes as u64 * denominator as u64 >= total as u64 * numerator as u64
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (different && lower>=upper && (lower>=2 || same_body))))]
pub fn constitutional_limit(different: bool, upper: u8, lower: u8, same_body: bool) -> bool {
    different && lower >= upper && (lower >= 2 || same_body)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (!withdrawn && ((report && resolved) || (!report && !resolved && latest)))))]
pub fn motion_current(withdrawn: bool, resolved: bool, latest: bool, report: bool) -> bool {
    !withdrawn && ((report && resolved) || (!report && !resolved && latest))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (unique && eligible && ((direct && recusal) || (!conflicted && !recusal && (direct || delegated))))))]
pub fn voter_eligible(
    unique: bool,
    eligible: bool,
    conflicted: bool,
    recusal: bool,
    direct: bool,
    delegated: bool,
) -> bool {
    unique
        && eligible
        && ((direct && recusal) || (!conflicted && !recusal && (direct || delegated)))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (same_jurisdiction && same_reviewer && complete)))]
pub fn statute_preserved(same_jurisdiction: bool, same_reviewer: bool, complete: bool) -> bool {
    same_jurisdiction && same_reviewer && complete
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (published<=effective && effective<=at)))]
pub fn valid_edition(published: u64, effective: u64, at: u64) -> bool {
    published <= effective && effective <= at
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (opens<=now && now as int<=closes as int+grace as int)))]
pub fn governance_count_time(opens: u64, closes: u64, now: u64, grace: u32) -> bool {
    opens <= now && (now <= closes || now - closes <= grace as u64)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (present && same_chart && agent == staffed && valid)))]
pub fn duty_observed(
    present: bool,
    same_chart: bool,
    agent: bool,
    staffed: bool,
    valid: bool,
) -> bool {
    present && same_chart && agent == staffed && valid
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (may_delegate && same_role && same_need && distinct)))]
pub fn duty_link(may_delegate: bool, same_role: bool, same_need: bool, distinct: bool) -> bool {
    may_delegate && same_role && same_need && distinct
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (from <= at && at < until && amount <= ceiling && object)))]
pub fn duty_covers(
    from: u64,
    until: u64,
    at: u64,
    amount: u64,
    ceiling: u64,
    object: bool,
) -> bool {
    from <= at && at < until && amount <= ceiling && object
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (expected && current && independent && unchanged)))]
pub fn duty_step(expected: bool, current: bool, independent: bool, unchanged: bool) -> bool {
    expected && current && independent && unchanged
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (low && reversible && !separate && !review)))]
pub fn routine_allowed(low: bool, reversible: bool, separate: bool, review: bool) -> bool {
    low && reversible && !separate && !review
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (amount <= unit && (used as int) + (amount as int) <= total as int)))]
pub fn within_allowance(used: u64, amount: u64, unit: u64, total: u64) -> bool {
    used <= total && amount <= unit && amount <= total - used
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (reason && bound > 0 && bound <= maximum && now < until && independent)))]
pub fn exception_window(
    reason: bool,
    bound: u64,
    maximum: u64,
    now: u64,
    until: u64,
    independent: bool,
) -> bool {
    reason && bound > 0 && bound <= maximum && now < until && independent
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (same && unused && at < until && amount <= bound)))]
pub fn exception_live(
    same: bool,
    unused: bool,
    at: u64,
    until: u64,
    amount: u64,
    bound: u64,
) -> bool {
    same && unused && at < until && amount <= bound
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (active && (company || flow || (employee && (!known || matched))))))]
pub fn stop_applies(
    active: bool,
    company: bool,
    flow: bool,
    employee: bool,
    known: bool,
    matched: bool,
) -> bool {
    active && (company || flow || (employee && (!known || matched)))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (active && disposition && inventoried)))]
pub fn resume_ready(active: bool, disposition: bool, inventoried: bool) -> bool {
    active && disposition && inventoried
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (same_run && complete && current && unchanged && active)))]
pub fn duty_gate(
    same_run: bool,
    complete: bool,
    current: bool,
    unchanged: bool,
    active: bool,
) -> bool {
    same_run && complete && current && unchanged && active
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (writable && (officer || (process && named)))))]
pub fn control_actor(writable: bool, named: bool, officer: bool, process: bool) -> bool {
    writable && (officer || (process && named))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (delegable && internal)))]
pub fn allowed_internal(delegable: bool, internal: bool) -> bool {
    delegable && internal
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (matched && need && role)))]
pub fn duty_identity(matched: bool, need: bool, role: bool) -> bool {
    matched && need && role
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (same_subject && (membership || selected) && active)))]
pub fn duty_visible(same_subject: bool, membership: bool, selected: bool, active: bool) -> bool {
    same_subject && (membership || selected) && active
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (!same_subject && !same_agent)))]
pub fn duty_distinct(same_subject: bool, same_agent: bool) -> bool {
    !same_subject && !same_agent
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (scope && (personal || (has_node && valid_version && (staffed || plain) && ids)))))]
pub fn duty_shape(
    personal: bool,
    has_node: bool,
    valid_version: bool,
    staffed: bool,
    plain: bool,
    ids: bool,
    scope: bool,
) -> bool {
    scope && (personal || (has_node && valid_version && (staffed || plain) && ids))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (start <= at && at < end)))]
pub fn duty_path_time(start: u64, end: u64, at: u64) -> bool {
    start <= at && at < end
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (unique && !reserved && !protected && n > 0 && n <= 128)))]
pub fn matrix_rule(unique: bool, reserved: bool, protected: bool, n: usize) -> bool {
    unique && !reserved && !protected && n > 0 && n <= 128
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (unique && known && eligible && dated && scope && objects)))]
pub fn assignment_key(
    unique: bool,
    known: bool,
    eligible: bool,
    dated: bool,
    scope: bool,
    objects: bool,
) -> bool {
    unique && known && eligible && dated && scope && objects
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (identified && reason)))]
pub fn stop_target(identified: bool, reason: bool) -> bool {
    identified && reason
}
#[cfg_attr(verus_keep_ghost,verus_spec(step=>ensures
 (step==0) == prohibited,
 (step==1) == (!prohibited && !permitted),
 (step==2) == (!prohibited && permitted && handling && !autonomous),
 (step==3) == (!prohibited && permitted && (!handling || autonomous) && approving && review),
 (step==4) == (!prohibited && permitted && (!handling || autonomous) && (!approving || !review)),
 step<=4
))]
pub fn duty_outcome(
    prohibited: bool,
    permitted: bool,
    handling: bool,
    autonomous: bool,
    approving: bool,
    review: bool,
) -> u8 {
    if prohibited {
        0
    } else if !permitted {
        1
    } else if handling && !autonomous {
        2
    } else if approving && review {
        3
    } else {
        4
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (member && named && office && personal && valid && !stopped)))]
pub fn finance_duty(
    member: bool,
    named: bool,
    office: bool,
    personal: bool,
    valid: bool,
    stopped: bool,
) -> bool {
    member && named && office && personal && valid && !stopped
}

#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
  (den == 0 || num == 0) ==> result.is_none(),
  result.is_some() ==> den > 0 && num > 0 && result.unwrap() <= 9_007_199_254_740_991 && result.unwrap() as int == (value as int * num as int + den as int / 2) / den as int,
  (den > 0 && num > 0 && (value as int * num as int + den as int / 2) / den as int <= 9_007_199_254_740_991) ==> result.is_some()
))]
pub fn journal_round(value: u64, num: u32, den: u32) -> Option<u64> {
    if den == 0 || num == 0 {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
      assert(den as int / 2 <= u32::MAX as int);
      assert(value as int * num as int + den as int / 2 <= u128::MAX as int) by(nonlinear_arith)
         requires value <= u64::MAX,num <= u32::MAX,den as int / 2 <= u32::MAX as int;
    }
    let result = (value as u128 * num as u128 + (den / 2) as u128) / den as u128;
    if result > 9_007_199_254_740_991 {
        None
    } else {
        Some(result as u64)
    }
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (matched==1 && modified==1)))]
pub fn revision_guard(matched: u64, modified: u64) -> bool {
    matched == 1 && modified == 1
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (open && (!timed || slot>resumed))))]
pub fn company_operating(open: bool, timed: bool, slot: u64, resumed: u64) -> bool {
    open && (!timed || slot > resumed)
}

/// A later revision may still need to return an original archive receipt.
/// A future revision must never reuse a pre-wind-down inventory.
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (expected >= 0 && expected <= observed)))]
pub fn inventory_observed(observed: i64, expected: i64) -> bool {
    expected >= 0 && expected <= observed
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (count == 1)))]
pub fn temporary_key_removed(count: u64) -> bool {
    count == 1
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (selected && same && passed && active && executor && unused && scope)))]
pub fn exit_mandate(
    selected: bool,
    same: bool,
    passed: bool,
    active: bool,
    executor: bool,
    unused: bool,
    scope: bool,
) -> bool {
    selected && same && passed && active && executor && unused && scope
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (peer && from && to && permit && at<until && until<=253402300799)))]
pub fn succession_scope(
    peer: bool,
    from: bool,
    to: bool,
    permit: bool,
    at: u64,
    until: u64,
) -> bool {
    peer && from && to && permit && at < until && until <= 253402300799
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (access && peer && same && both && open && at<expiry)))]
pub fn succession_match(
    access: bool,
    peer: bool,
    same: bool,
    both: bool,
    open: bool,
    expiry: u64,
    at: u64,
) -> bool {
    access && peer && same && both && open && at < expiry
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (winding && named && source && unique && since>0 && since<=at && since<=due && due<=253402300799)))]
pub fn exit_entry(
    winding: bool,
    named: bool,
    source: bool,
    unique: bool,
    at: u64,
    since: u64,
    due: u64,
) -> bool {
    winding
        && named
        && source
        && unique
        && since > 0
        && since <= at
        && since <= due
        && due <= 253402300799
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (winding && distinct && pending && reference && retention==kept)))]
pub fn exit_clear(
    winding: bool,
    distinct: bool,
    pending: bool,
    reference: bool,
    retention: bool,
    kept: bool,
) -> bool {
    winding && distinct && pending && reference && retention == kept
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (winding && independent && all_classes && clean && resolved && steward)))]
pub fn exit_complete(
    winding: bool,
    independent: bool,
    all_classes: bool,
    clean: bool,
    resolved: bool,
    steward: bool,
) -> bool {
    winding && independent && all_classes && clean && resolved && steward
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == ((open && pause) || (paused && resume) || ((open || paused) && wind))))]
pub fn operating_change(open: bool, paused: bool, pause: bool, resume: bool, wind: bool) -> bool {
    (open && pause) || (paused && resume) || ((open || paused) && wind)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (stopped && selected && due<=now)))]
pub fn skip_slot(stopped: bool, selected: bool, due: u64, now: u64) -> bool {
    stopped && selected && due <= now
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (!departed || assigned || waiting)))]
pub fn departure_pending(departed: bool, assigned: bool, waiting: bool) -> bool {
    !departed || assigned || waiting
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (!reserved_value && !reserved_fact)))]
pub fn active_input(reserved_value: bool, reserved_fact: bool) -> bool {
    !reserved_value && !reserved_fact
}

#[cfg_attr(verus_keep_ghost, verus_spec(pending => ensures pending == (unverified || unfinished)))]
pub fn legacy_hold(unverified: bool, unfinished: bool) -> bool {
    unverified || unfinished
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (local && !pending)))]
pub fn local_effect_allowed(local: bool, pending: bool) -> bool {
    local && !pending
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (
    named && known_role && known_view && valid_output && valid_projection && unique
)))]
pub fn handoff_schema(
    named: bool,
    known_role: bool,
    known_view: bool,
    valid_output: bool,
    valid_projection: bool,
    unique: bool,
) -> bool {
    named && known_role && known_view && valid_output && valid_projection && unique
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (
    flow && role && view && projection && output && skill && version
)))]
pub fn handoff_matches(
    flow: bool,
    role: bool,
    view: bool,
    projection: bool,
    output: bool,
    skill: bool,
    version: bool,
) -> bool {
    flow && role && view && projection && output && skill && version
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (!configured || projected)))]
pub fn handoff_required(configured: bool, projected: bool) -> bool {
    !configured || projected
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (
    if expects_prior { !manual && accepted_prior } else { manual }
)))]
pub fn handoff_source(expects_prior: bool, manual: bool, accepted_prior: bool) -> bool {
    if expects_prior {
        !manual && accepted_prior
    } else {
        manual
    }
}

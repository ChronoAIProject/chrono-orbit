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

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (head && n>0 && n<=10 && unique && objective && amount)))]
pub fn desk_design(head: bool, n: usize, unique: bool, objective: bool, amount: bool) -> bool {
    head && n > 0 && n <= 10 && unique && objective && amount
}

#[cfg_attr(verus_keep_ghost,verus_spec(level=>ensures
 (level==2)==admin,(level==1)==(!admin&&member&&assigned),(level==0)==(!admin&&(!member||!assigned))))]
pub fn desk_access(admin: bool, member: bool, assigned: bool) -> u8 {
    if admin {
        2
    } else if member && assigned {
        1
    } else {
        0
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (same_run && same_version && same_object && same_dispatch)))]
pub fn meeting_link(
    same_run: bool,
    same_version: bool,
    same_object: bool,
    same_dispatch: bool,
) -> bool {
    same_run && same_version && same_object && same_dispatch
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (linked && completed && trace && ticket)))]
pub fn meeting_report(linked: bool, completed: bool, trace: bool, ticket: bool) -> bool {
    linked && completed && trace && ticket
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (member && !owner && linked && bound && personal && active && !halted)))]
pub fn desk_review(
    member: bool,
    owner: bool,
    linked: bool,
    bound: bool,
    personal: bool,
    active: bool,
    halted: bool,
) -> bool {
    member && !owner && linked && bound && personal && active && !halted
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (needed && covered && independent && !halted)))]
pub fn control_choice(needed: bool, covered: bool, independent: bool, halted: bool) -> bool {
    needed && covered && independent && !halted
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (length==43 && url_safe)))]
pub fn desk_cursor(length: usize, url_safe: bool) -> bool {
    length == 43 && url_safe
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (eligible && permitted)))]
pub fn review_action(eligible: bool, permitted: bool) -> bool {
    eligible && permitted
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (fresh && valid && future && bounded && owner)))]
pub fn agenda_resolution(
    fresh: bool,
    valid: bool,
    future: bool,
    bounded: bool,
    owner: bool,
) -> bool {
    fresh && valid && future && bounded && owner
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (open && guild && result && authorized && distinct && evidence)))]
pub fn agenda_close(
    open: bool,
    guild: bool,
    result: bool,
    authorized: bool,
    distinct: bool,
    evidence: bool,
) -> bool {
    open && guild && result && authorized && distinct && evidence
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (open && !already && due<=now)))]
pub fn agenda_escalate(open: bool, already: bool, due: u64, now: u64) -> bool {
    open && !already && due <= now
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (active && permitted && deadline && dispatch)))]
pub fn agenda_job(active: bool, permitted: bool, deadline: bool, dispatch: bool) -> bool {
    active && permitted && deadline && dispatch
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

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (period && terms && evidence && has_goals && has_options)))]
pub fn plan_ready(
    period: bool,
    terms: bool,
    evidence: bool,
    has_goals: bool,
    has_options: bool,
) -> bool {
    period && terms && evidence && has_goals && has_options
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (rooted && unique && distinct && owner && sourced && dated)))]
pub fn goal_path(
    rooted: bool,
    unique: bool,
    distinct: bool,
    owner: bool,
    sourced: bool,
    dated: bool,
) -> bool {
    rooted && unique && distinct && owner && sourced && dated
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (goal && key && owner && reason && stop && milestone)))]
pub fn project_ready(
    goal: bool,
    key: bool,
    owner: bool,
    reason: bool,
    stop: bool,
    milestone: bool,
) -> bool {
    goal && key && owner && reason && stop && milestone
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (currency && same_base && duties && sources)))]
pub fn plan_preserved(currency: bool, same_base: bool, duties: bool, sources: bool) -> bool {
    currency && same_base && duties && sources
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (risk <= limit && cost <= remaining)))]
pub fn fundable(risk: u32, limit: u32, cost: u64, remaining: u64) -> bool {
    risk <= limit && cost <= remaining
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (!seen || equal)))]
pub fn unique_reading(seen: bool, equal: bool) -> bool {
    !seen || equal
}
#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures result as int == base as int + units as int * demand as int))]
pub fn demand_score(base: u32, units: u32, demand: u32) -> u64 {
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(base as int + units as int * demand as int <= u64::MAX as int) by(nonlinear_arith)
           requires base <= u32::MAX, units <= u32::MAX, demand <= u32::MAX;
    }
    base as u64 + units as u64 * demand as u64
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (charter && previous)))]
pub fn forecast_base(charter: bool, previous: bool) -> bool {
    charter && previous
}

#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
    result.0 == (risk <= limit && cost <= remaining),
    result.1 == (mandatory && (risk > limit || cost > remaining)),
    result.2 == (if result.0 {cost} else {0}),
    result.3 as int + result.2 as int == remaining as int
))]
pub fn allocate_project(
    mandatory: bool,
    risk: u32,
    limit: u32,
    cost: u64,
    remaining: u64,
) -> (bool, bool, u64, u64) {
    let yes = fundable(risk, limit, cost, remaining);
    let amount = if yes { cost } else { 0 };
    (yes, mandatory && !yes, amount, remaining - amount)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (closed < month && month <= 12)))]
pub fn period_open(month: u32, closed: u32) -> bool {
    closed < month && month <= 12
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (currency && centers && codes && rate <= 10000 && basis)))]
pub fn journal_terms(currency: bool, centers: bool, codes: bool, rate: u32, basis: bool) -> bool {
    currency && centers && codes && rate <= 10000 && basis
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (event && evidence && instance)))]
pub fn journal_unique(event: bool, evidence: bool, instance: bool) -> bool {
    event && evidence && instance
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (debit > 0 && debit == credit && debit <= 9_007_199_254_740_991)))]
pub fn voucher_balanced(debit: u64, credit: u64) -> bool {
    debit > 0 && debit == credit && debit <= 9_007_199_254_740_991
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == ((debit > 0 && credit == 0) || (credit > 0 && debit == 0))))]
pub fn debit_side(debit: u64, credit: u64) -> bool {
    (debit > 0 && credit == 0) || (credit > 0 && debit == 0)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (discount < gross && count > 0 && month > 0 && month <= 12 && count <= 13-month && (!same_currency || parity))))]
pub fn sale_terms(
    gross: u64,
    discount: u64,
    month: u32,
    count: u32,
    same_currency: bool,
    parity: bool,
) -> bool {
    discount < gross
        && count > 0
        && month > 0
        && month <= 12
        && count <= 13 - month
        && (!same_currency || parity)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (independent && pending && recalculated && fresh)))]
pub fn journal_decision(independent: bool, pending: bool, recalculated: bool, fresh: bool) -> bool {
    independent && pending && recalculated && fresh
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (amount > 0 && amount <= available)))]
pub fn adjustment(amount: u64, available: u64) -> bool {
    amount > 0 && amount <= available
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (index < count && period == index)))]
pub fn delivery_slot(period: u32, index: u32, count: u32) -> bool {
    index < count && period == index
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (latest && posted && original)))]
pub fn reversal_allowed(latest: bool, posted: bool, original: bool) -> bool {
    latest && posted && original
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
#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
 result.is_some() == (index < count && value <= 9_007_199_254_740_991),
 result.is_some() ==> count>0 && result.unwrap() as int == value as int / count as int + (if (index as int) < (value as int) % (count as int) {1int} else {0int})
))]
pub fn delivery_amount(value: u64, count: u32, index: u32) -> Option<u64> {
    if index >= count || !safe_minor(value) {
        return None;
    }
    let divisor = count as u64;
    Some(
        value / divisor
            + if (index as u64) < value % divisor {
                1
            } else {
                0
            },
    )
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (field && money && currency && amount)))]
pub fn source_money(field: bool, money: bool, currency: bool, amount: bool) -> bool {
    field && money && currency && amount
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (same_currency && consistent && settled)))]
pub fn chart_change(same_currency: bool, consistent: bool, settled: bool) -> bool {
    same_currency && consistent && settled
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (accept && (!review || approved))))]
pub fn journal_final(accept: bool, review: bool, approved: bool) -> bool {
    accept && (!review || approved)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (configured && evidence && open && !pending)))]
pub fn month_closable(configured: bool, evidence: bool, open: bool, pending: bool) -> bool {
    configured && evidence && open && !pending
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (delivered >= total || delivered >= due)))]
pub fn schedule_complete(delivered: u32, total: u32, due: u32) -> bool {
    delivered >= total || delivered >= due
}
#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
  result.0 <= available,
  result.0 as int + result.1 as int == amount as int,
  result.0 as int + result.2 as int == available as int,
  result.1 > 0 ==> result.2 == 0
))]
pub fn refund_credits(amount: u64, available: u64) -> (u64, u64, u64) {
    let credit = if available < amount {
        available
    } else {
        amount
    };
    (credit, amount - credit, available - credit)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (active && free && terms && (debtor || legal))))]
pub fn pay_request(active: bool, free: bool, debtor: bool, terms: bool, legal: bool) -> bool {
    active && free && terms && (debtor || legal)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (current && independent && unchanged && pending && evidence)))]
pub fn pay_approval(
    current: bool,
    independent: bool,
    unchanged: bool,
    pending: bool,
    evidence: bool,
) -> bool {
    current && independent && unchanged && pending && evidence
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (approved && unchanged && live && simulator && !payroll && !dispatched)))]
pub fn pay_dispatch(
    approved: bool,
    unchanged: bool,
    live: bool,
    simulator: bool,
    payroll: bool,
    dispatched: bool,
) -> bool {
    approved && unchanged && live && simulator && !payroll && !dispatched
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (linked && same_value && same_account && direction && currency && unique)))]
pub fn pay_match(
    linked: bool,
    same_value: bool,
    same_account: bool,
    direction: bool,
    currency: bool,
    unique: bool,
) -> bool {
    linked && same_value && same_account && direction && currency && unique
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (proof && authorized && balanced && !already)))]
pub fn pay_clear(proof: bool, authorized: bool, balanced: bool, already: bool) -> bool {
    proof && authorized && balanced && !already
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (currency && unique && account && receipt && gross > 0 && gross <= 9_007_199_254_740_991)))]
pub fn charge_allowed(
    currency: bool,
    unique: bool,
    account: bool,
    receipt: bool,
    gross: u64,
) -> bool {
    currency && unique && account && receipt && gross > 0 && gross <= 9_007_199_254_740_991
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (outstanding>0 && overdue && !dispute)))]
pub fn cash_due(outstanding: u64, overdue: bool, dispute: bool) -> bool {
    outstanding > 0 && overdue && !dispute
}
#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
 result.is_some() == (amount>0 && amount<=open),
 result.is_some() ==> result.unwrap() as int + amount as int == open as int
))]
pub fn remaining_due(open: u64, amount: u64) -> Option<u64> {
    if amount == 0 || amount > open {
        None
    } else {
        Some(open - amount)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(status=>ensures
 (status==0)==(!linked),
 (status==1)==(linked && posted),
 (status==2)==(linked && !posted && pending),
 (status==3)==(linked && !posted && !pending && excess),
 (status==4)==(linked && !posted && !pending && !excess && missing_debit),
 (status==5)==(linked && !posted && !pending && !excess && !missing_debit && rejected),
 (status==6)==(linked && !posted && !pending && !excess && !missing_debit && !rejected)
))]
pub fn statement_status(
    linked: bool,
    posted: bool,
    pending: bool,
    excess: bool,
    missing_debit: bool,
    rejected: bool,
) -> usize {
    if !linked {
        0
    } else if posted {
        1
    } else if pending {
        2
    } else if excess {
        3
    } else if missing_debit {
        4
    } else if rejected {
        5
    } else {
        6
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
 result.0 == (open == 0 && reversal),
 result.1 == (if inbound {open} else {0}),
 result.2 == (if inbound {0} else if reversal {amount} else {open})
))]
pub fn cash_forecast(inbound: bool, open: u64, reversal: bool, amount: u64) -> (bool, u64, u64) {
    (
        open == 0 && reversal,
        if inbound { open } else { 0 },
        if inbound {
            0
        } else if reversal {
            amount
        } else {
            open
        },
    )
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (active && identical && now < expiry && supplied > 0 && supplied == current)
))]
pub fn contact_authorized(
    active: bool,
    identical: bool,
    now: u64,
    expiry: u64,
    supplied: i64,
    current: i64,
) -> bool {
    active && identical && now < expiry && supplied > 0 && supplied == current
}

// 0 nurture, 1 qualified, 2 handed off, 3 lost.
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (evidence && owner && due > at && due <= 9_007_199_254_740_991 &&
    ((old==0 && next==1) || (old==1 && next==2 && different)
        || (old<=2 && next==3) || (old==3 && next==0)))))]
pub fn opportunity_step(
    old: u8,
    next: u8,
    evidence: bool,
    owner: bool,
    different: bool,
    due: u64,
    at: u64,
) -> bool {
    evidence
        && owner
        && due > at
        && due <= 9_007_199_254_740_991
        && ((old == 0 && next == 1)
            || (old == 1 && next == 2 && different)
            || (old <= 2 && next == 3)
            || (old == 3 && next == 0))
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (original && unused && identity && evidence && due>at && due<=9_007_199_254_740_991)))]
pub fn capture_source(
    original: bool,
    unused: bool,
    identity: bool,
    evidence: bool,
    due: u64,
    at: u64,
) -> bool {
    original && unused && identity && evidence && due > at && due <= 9_007_199_254_740_991
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (count>=2 && fresh && evidence && valid)))]
pub fn separate_source(count: usize, fresh: bool, evidence: bool, valid: bool) -> bool {
    count >= 2 && fresh && evidence && valid
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (from<=event && event<until && until as int<=now as int+1)))]
pub fn funnel_window(from: u64, event: u64, until: u64, now: u64) -> bool {
    from <= event && event < until && until as u128 <= now as u128 + 1
}

// The residual basis points stay unattributed. Never round every campaign up.
#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
    result.is_some() == (0 < n <= 10000),
    result matches Some((share,rest)) ==> share>0 && rest<n && share as int * n + rest == 10000,
))]
pub fn campaign_share(n: u32) -> Option<(u32, u32)> {
    if n == 0 || n > 10_000 {
        return None;
    }
    let share = 10_000 / n;
    let rest = 10_000 % n;
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(10000, n as int);
        vstd::arithmetic::div_mod::lemma_mod_bound(10000, n as int);
        assert((share as int) * n + rest == 10000) by(nonlinear_arith)
            requires (n as int) * share + rest == 10000;
        assert(share > 0) by(nonlinear_arith)
            requires (share as int) * n + rest == 10000, n <= 10000, rest < n, n > 0;
    }
    Some((share, rest))
}

#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
    result.is_some() == (0<total && converted<=total),
    result matches Some(v) ==> v<=10000 && v as int == converted as int * 10000 / (total as int),
))]
pub fn conversion_bps(converted: u32, total: u32) -> Option<u32> {
    if total == 0 || converted > total {
        return None;
    }
    let bps = (converted as u64 * 10000) / total as u64;
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(converted as int * 10000, total as int);
        vstd::arithmetic::div_mod::lemma_mod_bound(converted as int * 10000, total as int);
        assert(bps <= 10000) by(nonlinear_arith)
          requires total>0, converted<=total, total as int * bps <= converted as int * 10000;
    }
    Some(bps as u32)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (kind && partner && evidence && !duplicate)))]
pub fn internal_origin(kind: bool, partner: bool, evidence: bool, duplicate: bool) -> bool {
    kind && partner && evidence && !duplicate
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (same_account && distinct && first && second)))]
pub fn group_authority(same_account: bool, distinct: bool, first: bool, second: bool) -> bool {
    same_account && distinct && first && second
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (calendar && evidence && cutoff && figures && !unconfirmed)))]
pub fn report_ready(
    calendar: bool,
    evidence: bool,
    cutoff: bool,
    figures: bool,
    unconfirmed: bool,
) -> bool {
    calendar && evidence && cutoff && figures && !unconfirmed
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (current && currency && opposite && same_label && amount > 0 && amount == reciprocal)))]
pub fn pair_balance(
    current: bool,
    currency: bool,
    opposite: bool,
    same_label: bool,
    amount: u64,
    reciprocal: u64,
) -> bool {
    current && currency && opposite && same_label && amount > 0 && amount == reciprocal
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (day > previous && day <= 90 && incoming <= 9_007_199_254_740_991 && outgoing <= 9_007_199_254_740_991 && (incoming>0 || outgoing>0))))]
pub fn cash_day(day: u32, previous: u32, incoming: u64, outgoing: u64) -> bool {
    day > previous
        && day <= 90
        && incoming <= 9_007_199_254_740_991
        && outgoing <= 9_007_199_254_740_991
        && (incoming > 0 || outgoing > 0)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (count == 3 && names == 3 && source)))]
pub fn stress_inputs(count: usize, names: usize, source: bool) -> bool {
    count == 3 && names == 3 && source
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (region && evidence)))]
pub fn tax_basis(region: bool, evidence: bool) -> bool {
    region && evidence
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
 ok == (assets as int == liabilities as int + equity as int && opening as int + movement as int == closing as int)
))]
pub fn report_balanced(
    assets: i64,
    liabilities: i64,
    equity: i64,
    opening: i64,
    movement: i64,
    closing: i64,
) -> bool {
    assets as i128 == liabilities as i128 + equity as i128
        && opening as i128 + movement as i128 == closing as i128
}
#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
 result.is_some() == (-9_007_199_254_740_991 <= start as int + inflow as int - outflow as int <= 9_007_199_254_740_991),
 result.is_some() ==> result.unwrap() as int == start as int + inflow as int - outflow as int
))]
pub fn cash_step(start: i64, inflow: u64, outflow: u64) -> Option<i64> {
    let end = start as i128 + inflow as i128 - outflow as i128;
    if -end > 9_007_199_254_740_991 || end > 9_007_199_254_740_991 {
        None
    } else {
        Some(end as i64)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
 result.0 <= low, result.0 <= end,
 result.0 == low || result.0 == end,
 result.1 == (if first!=0 || end>=0 {first} else {day})
))]
pub fn cash_gap(low: i64, end: i64, first: u32, day: u32) -> (i64, u32) {
    (
        if low < end { low } else { end },
        if first != 0 || end >= 0 { first } else { day },
    )
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (start < end && end as int + delay as int <= at as int && minimum > 0 && limit <= 10000)))]
pub fn metric_window(start: u64, end: u64, delay: u32, at: u64, minimum: u32, limit: u32) -> bool {
    start < end && end <= at && at - end >= delay as u64 && minimum > 0 && limit <= 10000
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (fresh && start <= time && time < end && income > 0 && refund <= income && income <= 9007199254740991)))]
pub fn metric_event(
    start: u64,
    end: u64,
    time: u64,
    income: u64,
    refund: u64,
    fresh: bool,
) -> bool {
    fresh && start <= time && time < end && income > 0 && refund <= income && safe_minor(income)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (income > 0 && (refund as int) * 10000 <= (limit as int) * (income as int))))]
pub fn refund_within(income: u64, refund: u64, limit: u32) -> bool {
    refund_stable(income, refund, 10000, limit as u64)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (income > 0 && prior_income > 0 && (refund as int) * (prior_income as int) <= (prior_refund as int) * (income as int))))]
pub fn refund_stable(income: u64, refund: u64, prior_income: u64, prior_refund: u64) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(refund as int * prior_income as int <= u128::MAX as int) by(nonlinear_arith)
            requires refund <= u64::MAX, prior_income <= u64::MAX;
        assert(prior_refund as int * income as int <= u128::MAX as int) by(nonlinear_arith)
            requires prior_refund <= u64::MAX, income <= u64::MAX;
    }
    income > 0
        && prior_income > 0
        && (refund as u128) * (prior_income as u128) <= (prior_refund as u128) * (income as u128)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (mature && minimum > 0 && count as int >= minimum as int)))]
pub fn metric_known(mature: bool, count: usize, minimum: u32) -> bool {
    mature && minimum > 0 && count >= minimum as usize
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (known && (!met || !within))))]
pub fn improvement_due(known: bool, met: bool, within: bool) -> bool {
    known && (!met || !within)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (known && met && within && stable)))]
pub fn improvement_pass(known: bool, met: bool, within: bool, stable: bool) -> bool {
    known && met && within && stable
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (admin && authorized && plan)))]
pub fn trial_order(admin: bool, authorized: bool, plan: bool) -> bool {
    admin && authorized && plan
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (exact && confirmed && completed && success && current && evidence)))]
pub fn trial_execution(
    exact: bool,
    confirmed: bool,
    completed: bool,
    success: bool,
    current: bool,
    evidence: bool,
) -> bool {
    exact && confirmed && completed && success && current && evidence
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (new_meeting && independent && distinct && executed < start && comparable)))]
pub fn trial_reviewer(
    new_meeting: bool,
    independent: bool,
    distinct: bool,
    executed: u64,
    start: u64,
    comparable: bool,
) -> bool {
    new_meeting && independent && distinct && executed < start && comparable
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (latest && open && revised && new_key)))]
pub fn trial_revision(latest: bool, open: bool, revised: bool, new_key: bool) -> bool {
    latest && open && revised && new_key
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (known && passed != reopen)))]
pub fn trial_decision(known: bool, passed: bool, reopen: bool) -> bool {
    known && passed != reopen
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (bound && correct && authorized && origin && timely)))]
pub fn trial_clearance(
    bound: bool,
    correct: bool,
    authorized: bool,
    origin: bool,
    timely: bool,
) -> bool {
    bound && correct && authorized && origin && timely
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (currency && target > 0 && source)))]
pub fn trial_goal(currency: bool, target: i64, source: bool) -> bool {
    currency && target > 0 && source
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (ordered && end <= 9007199254740991 && evidence && minimum > 0 && limit <= 10000)))]
pub fn trial_input(ordered: bool, end: u64, evidence: bool, minimum: u32, limit: u32) -> bool {
    ordered && safe_minor(end) && evidence && minimum > 0 && limit <= 10000
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (decided && correct && bound)))]
pub fn trial_dispatch(decided: bool, correct: bool, bound: bool) -> bool {
    decided && correct && bound
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (quantity > 0 && periods > 0 && (recurring || periods == 1) &&
        discount <= 10000 && tax <= 10000 && floor <= price && price > 0)
))]
pub fn rate_terms(
    quantity: u32,
    periods: u32,
    recurring: bool,
    discount: u32,
    tax: u32,
    floor: u32,
    price: u32,
) -> bool {
    quantity > 0
        && periods > 0
        && (recurring || periods == 1)
        && discount <= 10000
        && tax <= 10000
        && floor <= price
        && price > 0
}

#[cfg_attr(verus_keep_ghost,verus_spec(amount=>ensures
    amount.is_some() == (gross <= 9_007_199_254_740_991 && discount <= gross &&
        gross as int - discount >= floor && gross as int - discount + tax <= 9_007_199_254_740_991),
    amount matches Some(v) ==> v as int == gross as int - discount + tax
))]
pub fn priced_total(gross: u64, discount: u64, tax: u64, floor: u64) -> Option<u64> {
    if !safe_minor(gross) || discount > gross {
        return None;
    }
    let net = gross - discount;
    if net < floor || tax > 9_007_199_254_740_991 - net {
        return None;
    }
    Some(net + tax)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (latest && same_party && !ended && (if initial { !signed } else { signed }) && (!paused || resume_or_end))
))]
pub fn offer_chain(
    latest: bool,
    same_party: bool,
    ended: bool,
    initial: bool,
    signed: bool,
    paused: bool,
    resume_or_end: bool,
) -> bool {
    latest && same_party && !ended && initial != signed && (!paused || resume_or_end)
}

#[cfg_attr(verus_keep_ghost,verus_spec(result=>ensures
    result.is_some() == (den > 0 && (value as int * num as int + den as int / 2) / den as int <= 9_007_199_254_740_991),
    result matches Some(v) ==> den > 0 && v as int == (value as int * num as int + den as int / 2) / den as int
))]
pub fn price_round(value: u64, num: u32, den: u32) -> Option<u64> {
    if den > 0 && num == 0 {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(0 <= den as int / 2 < den as int);
            assert((den as int / 2) / den as int == 0) by(nonlinear_arith)
                requires den > 0, 0 <= den as int / 2 < den as int;
        }
        Some(0)
    } else {
        journal_round(value, num, den)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
   ok == (latest && live && catalog_current && (!risk || reviewed) && issued && unexpired)
))]
pub fn order_allowed(
    latest: bool,
    live: bool,
    catalog_current: bool,
    risk: bool,
    reviewed: bool,
    issued: bool,
    unexpired: bool,
) -> bool {
    latest && live && catalog_current && (!risk || reviewed) && issued && unexpired
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (distinct && seller && buyer && start <= now && now < end)
))]
pub fn signed_order(
    distinct: bool,
    seller: bool,
    buyer: bool,
    start: u64,
    end: u64,
    now: u64,
) -> bool {
    distinct && seller && buyer && start <= now && now < end
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures
    ok == (current && active && signed_at <= at && at < due)
))]
pub fn obligation_live(current: bool, active: bool, signed_at: u64, due: u64, at: u64) -> bool {
    current && active && signed_at <= at && at < due
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (known && current && complete && fresh && clear && within && active)))]
pub fn control_effective(
    known: bool,
    current: bool,
    complete: bool,
    fresh: bool,
    clear: bool,
    within: bool,
    active: bool,
) -> bool {
    known && current && complete && fresh && clear && within && active
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (valid && distinct && assigned && authorized)))]
pub fn confidential_recipient(
    valid: bool,
    distinct: bool,
    assigned: bool,
    authorized: bool,
) -> bool {
    valid && distinct && assigned && authorized
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (1 <= impact && impact <= 5 && 1 <= likelihood && likelihood <= 5 && start <= now && now < end && cycle > 0 && cycle <= end - start)))]
pub fn obligation_period(
    impact: u8,
    likelihood: u8,
    start: u64,
    end: u64,
    now: u64,
    cycle: u64,
) -> bool {
    (1..=5).contains(&impact)
        && (1..=5).contains(&likelihood)
        && start <= now
        && now < end
        && cycle > 0
        && cycle <= end - start
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (eligible && score<=exposure && (!avoid || score==0) && (!accept || score<=limit) && timely)))]
pub fn risk_response(
    eligible: bool,
    score: u8,
    exposure: u8,
    avoid: bool,
    accept: bool,
    limit: u8,
    timely: bool,
) -> bool {
    eligible && score <= exposure && (!avoid || score == 0) && (!accept || score <= limit) && timely
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (execution <= at && at < end && at-execution < cycle)))]
pub fn control_fresh(execution: u64, at: u64, end: u64, cycle: u64) -> bool {
    execution <= at && at < end && at - execution < cycle
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (independent && selected && current && evidence && !pending)))]
pub fn independent_sample(
    independent: bool,
    selected: bool,
    current: bool,
    evidence: bool,
    pending: bool,
) -> bool {
    independent && selected && current && evidence && !pending
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (pending && fixed && distinct && changed && fresh)))]
pub fn exception_retest(
    pending: bool,
    fixed: bool,
    distinct: bool,
    changed: bool,
    fresh: bool,
) -> bool {
    pending && fixed && distinct && changed && fresh
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (known && assessed && active && assigned && evidence)))]
pub fn control_execution(
    known: bool,
    assessed: bool,
    active: bool,
    assigned: bool,
    evidence: bool,
) -> bool {
    known && assessed && active && assigned && evidence
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (named && authorized && matching && live)))]
pub fn integrity_mandate(named: bool, authorized: bool, matching: bool, live: bool) -> bool {
    named && authorized && matching && live
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (matched==1 && modified==1)))]
pub fn revision_guard(matched: u64, modified: u64) -> bool {
    matched == 1 && modified == 1
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (appetite<=25 && independent && !pending)))]
pub fn set_appetite(appetite: u8, independent: bool, pending: bool) -> bool {
    appetite <= 25 && independent && !pending
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (applicable && clear && authorized && (!accepted || fresh || reassessed))))]
pub fn treatment_allowed(
    applicable: bool,
    clear: bool,
    authorized: bool,
    accepted: bool,
    fresh: bool,
    reassessed: bool,
) -> bool {
    applicable && clear && authorized && (!accepted || fresh || reassessed)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (owner && (failed || (waiting && expired)) && new_source && separate)))]
pub fn repair_due(
    owner: bool,
    failed: bool,
    waiting: bool,
    expired: bool,
    new_source: bool,
    separate: bool,
) -> bool {
    owner && (failed || waiting && expired) && new_source && separate
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (ready && independent && covered)))]
pub fn risk_closure(ready: bool, independent: bool, covered: bool) -> bool {
    ready && independent && covered
}

#[cfg_attr(verus_keep_ghost, verus_spec(state=>ensures
 (state==0) == (!known),
 (state==1) == (known && !applicable),
 (state==2) == (known && applicable && !treated),
 (state==3) == (known && applicable && treated && !live),
 (state==4) == (known && applicable && treated && live && !within),
 (state==5) == (known && applicable && treated && live && within),
))]
pub fn treatment_state(
    known: bool,
    applicable: bool,
    treated: bool,
    live: bool,
    within: bool,
) -> u8 {
    if !known {
        0
    } else if !applicable {
        1
    } else if !treated {
        2
    } else if !live {
        3
    } else if !within {
        4
    } else {
        5
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(state=>ensures
 (state==0) == passed, (state==1) == (!passed && repair<=last), (state==2) == (!passed && repair>last),
))]
pub fn repair_state(passed: bool, repair: i64, last: i64) -> u8 {
    if passed {
        0
    } else if repair > last {
        2
    } else {
        1
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
 ok == (start < end && other_start < other_end && start < other_end && other_start < end)
))]
pub fn slot_overlap(start: u64, end: u64, other_start: u64, other_end: u64) -> bool {
    start < end && other_start < other_end && start < other_end && other_start < end
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
 ok == (current && ready && !busy && !accepted && now>=start && now<end)
))]
pub fn milestone_ready(
    current: bool,
    ready: bool,
    busy: bool,
    accepted: bool,
    now: u64,
    start: u64,
    end: u64,
) -> bool {
    current && ready && !busy && !accepted && now >= start && now < end
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
 ok == (completed && report && original && independent && fresh)
))]
pub fn inspected(
    completed: bool,
    report: bool,
    original: bool,
    independent: bool,
    fresh: bool,
) -> bool {
    completed && report && original && independent && fresh
}
#[cfg_attr(verus_keep_ghost,verus_spec(value=>ensures
 value.is_some() == (total<=9_007_199_254_740_991 && prior<=total && !counted && amount as int+prior as int<=total),
 value matches Some(v) ==> v as int==prior as int+amount as int
))]
pub fn accepted_minor(total: u64, prior: u64, amount: u64, counted: bool) -> Option<u64> {
    if !safe_minor(total) || prior > total || counted || amount > total - prior {
        None
    } else {
        Some(prior + amount)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
 ok == (complete && count>0 && count==accepted && paid_basis==total && documented)
))]
pub fn handover_allowed(
    complete: bool,
    count: usize,
    accepted: usize,
    paid_basis: u64,
    total: u64,
    documented: bool,
) -> bool {
    complete && count > 0 && count == accepted && paid_basis == total && documented
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (personal && !withdrawn && !held && supplied && now<until)))]
pub fn personal_copy(
    personal: bool,
    withdrawn: bool,
    held: bool,
    supplied: bool,
    now: u64,
    until: u64,
) -> bool {
    personal && !withdrawn && !held && supplied && now < until
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (readable && verified && author && territory && matching && at<expires)))]
pub fn license_permits(
    readable: bool,
    verified: bool,
    author: bool,
    territory: bool,
    matching: bool,
    at: u64,
    expires: u64,
) -> bool {
    readable && verified && author && territory && matching && at < expires
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (requested && !held && !destroyed && now>=retain_until)))]
pub fn dispose_field(
    requested: bool,
    held: bool,
    destroyed: bool,
    now: u64,
    retain_until: u64,
) -> bool {
    requested && !held && !destroyed && now >= retain_until
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (allowed && same_owner && version && authentic && !outside_manifest)))]
pub fn restore_field(
    allowed: bool,
    same_owner: bool,
    version: bool,
    authentic: bool,
    outside_manifest: bool,
) -> bool {
    allowed && same_owner && version && authentic && !outside_manifest
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (independent && held != freeze && !gone && authority && cause)))]
pub fn hold_field(
    independent: bool,
    held: bool,
    freeze: bool,
    gone: bool,
    authority: bool,
    cause: bool,
) -> bool {
    independent && held != freeze && !gone && authority && cause
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (known && complete && distinct && at<access && access<=253402300799 && retention<=253402300799)))]
pub fn data_terms(
    known: bool,
    complete: bool,
    distinct: bool,
    at: u64,
    access: u64,
    retention: u64,
) -> bool {
    known
        && complete
        && distinct
        && at < access
        && access <= 253402300799
        && retention <= 253402300799
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (erased && !third_party && !held)))]
pub fn cleared_field(erased: bool, third_party: bool, held: bool) -> bool {
    erased && !third_party && !held
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (independent && !blocked && supplied && same_terms && now<expiry && expiry<=authorized)))]
pub fn issue_license(
    independent: bool,
    blocked: bool,
    supplied: bool,
    same_terms: bool,
    now: u64,
    expiry: u64,
    authorized: u64,
) -> bool {
    independent && !blocked && supplied && same_terms && now < expiry && expiry <= authorized
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (readable && source && cache && index)))]
pub fn projected_content(readable: bool, source: bool, cache: bool, index: bool) -> bool {
    readable && source && cache && index
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (base>0 && base<candidate && current==candidate && min>0 && min<=100 && ms>0 && budget>0 && unique)))]
pub fn freeze_quality(
    base: i64,
    candidate: i64,
    current: i64,
    min: u32,
    ms: u32,
    budget: u32,
    unique: bool,
) -> bool {
    base > 0
        && base < candidate
        && current == candidate
        && min > 0
        && min <= 100
        && ms > 0
        && budget > 0
        && unique
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (n==32 && ordered && source && independent && empty && same)))]
pub fn sample_set(
    n: usize,
    ordered: bool,
    source: bool,
    independent: bool,
    empty: bool,
    same: bool,
) -> bool {
    n == 32 && ordered && source && independent && empty && same
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == ((restricted || invalid) && disclosed)))]
pub fn critical_release(restricted: bool, invalid: bool, disclosed: bool) -> bool {
    (restricted || invalid) && disclosed
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (critical==0 && correct<=32 && (correct as int)*100 >= (threshold as int)*32 && (ms as int)<=(limit as int)*32 && known && affordable)))]
pub fn quality_ready(
    critical: u32,
    correct: u32,
    threshold: u32,
    ms: u64,
    limit: u32,
    known: bool,
    affordable: bool,
) -> bool {
    critical == 0
        && correct <= 32
        && u64::from(correct) * 100 >= u64::from(threshold) * 32
        && ms <= u64::from(limit) * 32
        && known
        && affordable
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (active && unique && parent && amount>0 && (used as int)+(amount as int)<=budget as int)))]
pub fn admit_trial(
    active: bool,
    unique: bool,
    parent: bool,
    amount: u32,
    used: u64,
    budget: u32,
) -> bool {
    active
        && unique
        && parent
        && amount > 0
        && used <= u64::from(budget)
        && used + u64::from(amount) <= u64::from(budget)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (stopped && restored && fresh && original && active==baseline)))]
pub fn confirmed_restore(
    stopped: bool,
    restored: bool,
    fresh: bool,
    original: bool,
    active: i64,
    baseline: i64,
) -> bool {
    stopped && restored && fresh && original && active == baseline
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (baseline && observed && under && fast && clean)))]
pub fn compare_receipts(
    baseline: bool,
    observed: bool,
    under: bool,
    fast: bool,
    clean: bool,
) -> bool {
    baseline && observed && under && fast && clean
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (issuer && subject && (admin || member))))]
pub fn incident_actor(issuer: bool, subject: bool, admin: bool, member: bool) -> bool {
    issuer && subject && (admin || member)
}

#[cfg_attr(verus_keep_ghost, verus_spec(result=>ensures
    result.0 == closed,
    result.1 == (if closed || next < due { next } else { due })
))]
pub fn incident_restart(closed: bool, due: u64, next: u64) -> (bool, u64) {
    if closed {
        (true, next)
    } else {
        (false, due.min(next))
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (started<=at && at<=due)))]
pub fn incident_window(started: u64, at: u64, due: u64) -> bool {
    started <= at && at <= due
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (valid && known && customers>0 && customers<=100 && distinct && effects>0 && effects<=100 && level>=1 && level<=3)))]
pub fn response_setup(
    valid: bool,
    known: bool,
    customers: usize,
    distinct: bool,
    effects: usize,
    level: u32,
) -> bool {
    valid
        && known
        && customers > 0
        && customers <= 100
        && distinct
        && effects > 0
        && effects <= 100
        && (1..=3).contains(&level)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (named && distinct && eligible && prior && active)))]
pub fn response_take(
    named: bool,
    distinct: bool,
    eligible: bool,
    prior: bool,
    active: bool,
) -> bool {
    named && distinct && eligible && prior && active
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (proof && (corrected || (verified && !required)))))]
pub fn recovered_effect(verified: bool, corrected: bool, required: bool, proof: bool) -> bool {
    proof && (corrected || (verified && !required))
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (resolved && escalated && authorized && health && owner && until>at && until<=253402300799)))]
pub fn incident_review(
    resolved: bool,
    escalated: bool,
    authorized: bool,
    health: bool,
    owner: bool,
    until: u64,
    at: u64,
) -> bool {
    resolved && escalated && authorized && health && owner && until > at && until <= 253402300799
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (passed && independent && resolved && live && !trigger)))]
pub fn rehearsal_clear(
    passed: bool,
    independent: bool,
    resolved: bool,
    live: bool,
    trigger: bool,
) -> bool {
    passed && independent && resolved && live && !trigger
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (active && affected && original)))]
pub fn response_stop(active: bool, affected: bool, original: bool) -> bool {
    active && affected && original
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (units>0 && !duplicate && start<=occurred && occurred<end && occurred<=now)))]
pub fn usage_event(
    occurred: u64,
    now: u64,
    start: u64,
    end: u64,
    units: u32,
    duplicate: bool,
) -> bool {
    units > 0 && !duplicate && start <= occurred && occurred < end && occurred <= now
}

#[cfg_attr(verus_keep_ghost, verus_spec(code=>ensures
 code == (if !current {0u8} else if at>=window[3] {6} else if blocked {7} else if at<window[0] {1}
 else if at<window[1] {2} else if paid {4} else if at<window[2] {3} else {5})
))]
pub fn service_access(current: bool, blocked: bool, paid: bool, at: u64, window: [u64; 4]) -> u8 {
    if !current {
        0
    } else if at >= window[3] {
        6
    } else if blocked {
        7
    } else if at < window[0] {
        1
    } else if at < window[1] {
        2
    } else if paid {
        4
    } else if at < window[2] {
        3
    } else {
        5
    }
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
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (start < end && end <= 1440 && -720 <= offset && offset <= 840 && unique && complete)
))]
pub fn editorial_channel(start: u16, end: u16, offset: i16, unique: bool, complete: bool) -> bool {
    start < end && end <= 1440 && (-720..=840).contains(&offset) && unique && complete
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (lists && channels && short > 0 && short < long && minimum > 0)
))]
pub fn editorial_manual(lists: bool, channels: bool, short: u32, long: u32, minimum: u32) -> bool {
    lists && channels && short > 0 && short < long && minimum > 0
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok == (supported && bound && staffed && (!independent || separate) && shift.0 <= now && now < shift.1)
))]
pub fn editorial_ready(
    supported: bool,
    bound: bool,
    staffed: bool,
    independent: bool,
    separate: bool,
    shift: (u64, u64),
    now: u64,
) -> bool {
    supported && bound && staffed && (!independent || separate) && shift.0 <= now && now < shift.1
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (available && dated && full && original && unique)))]
pub fn sample_complete(
    available: bool,
    dated: bool,
    full: bool,
    original: bool,
    unique: bool,
) -> bool {
    available && dated && full && original && unique
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (complete && same_window && same_class && distinct && tracked)))]
pub fn peer_pair(
    complete: bool,
    same_window: bool,
    same_class: bool,
    distinct: bool,
    tracked: bool,
) -> bool {
    complete && same_window && same_class && distinct && tracked
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (original && checked && !duplicate)))]
pub fn source_use(original: bool, checked: bool, duplicate: bool) -> bool {
    original && checked && !duplicate
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (complete && (!independent || different) && reason)))]
pub fn source_check(complete: bool, independent: bool, different: bool, reason: bool) -> bool {
    complete && (!independent || different) && reason
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (available && writer && valid_source && predecessor && start < end && end <= 8640000000000)))]
pub fn editorial_version(
    available: bool,
    writer: bool,
    valid_source: bool,
    predecessor: bool,
    start: u64,
    end: u64,
) -> bool {
    available && writer && valid_source && predecessor && editorial_interval(start, end)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (numbers && link && material && inline_safe)))]
pub fn copy_evidence(numbers: bool, link: bool, material: bool, inline_safe: bool) -> bool {
    numbers && link && material && inline_safe
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (current && assigned && (!positive || (complete && (!facts || proven))))))]
pub fn review_allowed(
    current: bool,
    assigned: bool,
    complete: bool,
    positive: bool,
    facts: bool,
    proven: bool,
) -> bool {
    current && assigned && (!positive || (complete && (!facts || proven)))
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (same && active && latest && facts && expression && now < end)))]
pub fn copy_live(
    same: bool,
    active: bool,
    latest: bool,
    facts: bool,
    expression: bool,
    now: u64,
    end: u64,
) -> bool {
    same && active && latest && facts && expression && now < end
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == ((!reserved || (!overlap && fits)) && (!confirm || reviewed))))]
pub fn copy_slot(reserved: bool, overlap: bool, confirm: bool, reviewed: bool, fits: bool) -> bool {
    (!reserved || (!overlap && fits)) && (!confirm || reviewed)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (same && from < end && other < until)))]
pub fn copy_overlap(same: bool, from: u64, until: u64, other: u64, end: u64) -> bool {
    same && from < end && other < until
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (text && (account != draft))))]
pub fn copy_annotation(account: bool, draft: bool, text: bool) -> bool {
    text && (account != draft)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (same && independent && eligible && slot.0 <= start && start < end && end <= slot.1 && now < end)))]
pub fn post_range(
    same: bool,
    independent: bool,
    eligible: bool,
    slot: (u64, u64),
    start: u64,
    end: u64,
    now: u64,
) -> bool {
    same && independent && eligible && slot.0 <= start && start < end && end <= slot.1 && now < end
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == ((needs_parent == has_parent) && (!needs_parent || exact))))]
pub fn post_parent(needs_parent: bool, exact: bool, has_parent: bool) -> bool {
    (needs_parent == has_parent) && (!needs_parent || exact)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (valid && unchanged && executor && start <= now && now < end)))]
pub fn post_live(
    valid: bool,
    unchanged: bool,
    executor: bool,
    start: u64,
    now: u64,
    end: u64,
) -> bool {
    valid && unchanged && executor && start <= now && now < end
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (accepted && (known || found))))]
pub fn post_readback(accepted: bool, known: bool, found: bool) -> bool {
    accepted && (known || found)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (preregistered && same && unique && now < first && first < second)))]
pub fn paired_slots(
    preregistered: bool,
    same: bool,
    unique: bool,
    now: u64,
    first: u64,
    second: u64,
) -> bool {
    preregistered && same && unique && now < first && first < second
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (due <= at && at - due < grace)))]
pub fn sample_current(at: u64, due: u64, grace: u64) -> bool {
    due <= at && at - due < grace
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (known && unpaid && normal && minimum > 0 && organic >= minimum && events <= organic)))]
pub fn sample_consistent(
    organic: u32,
    events: u32,
    minimum: u32,
    known: bool,
    unpaid: bool,
    normal: bool,
) -> bool {
    known && unpaid && normal && minimum > 0 && organic >= minimum && events <= organic
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (distinct && source && reason && (secondary == chained))))]
pub fn touch_once(
    distinct: bool,
    source: bool,
    reason: bool,
    secondary: bool,
    chained: bool,
) -> bool {
    distinct && source && reason && (secondary == chained)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (sufficient && unique && current && (revision == text))))]
pub fn lesson_ready(
    sufficient: bool,
    unique: bool,
    current: bool,
    revision: bool,
    text: bool,
) -> bool {
    sufficient && unique && current && (revision == text)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (hits as int * other_total as int > other_hits as int * total as int)))]
pub fn organic_higher(hits: u32, total: u32, other_hits: u32, other_total: u32) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(hits as int * other_total as int <= u64::MAX as int) by(nonlinear_arith)
            requires hits<=u32::MAX,other_total<=u32::MAX;
        assert(other_hits as int * total as int <= u64::MAX as int) by(nonlinear_arith)
            requires other_hits<=u32::MAX,total<=u32::MAX;
    }
    (hits as u64) * (other_total as u64) > (other_hits as u64) * (total as u64)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (start < end && end <= 8640000000000)))]
pub fn editorial_interval(start: u64, end: u64) -> bool {
    start < end && end <= 8640000000000
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (within_shift && now < end && minute as int * 60 <= local && local + duration <= until as int * 60)))]
pub fn editorial_slot_fits(
    within_shift: bool,
    now: u64,
    end: u64,
    minute: u16,
    until: u16,
    local: u64,
    duration: u64,
) -> bool {
    let last = until as u64 * 60;
    within_shift
        && now < end
        && minute as u64 * 60 <= local
        && local <= last
        && duration <= last - local
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (known && interval && details && seats)))]
pub fn editorial_handover(known: bool, interval: bool, details: bool, seats: bool) -> bool {
    known && interval && details && seats
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (same && !attempted && !revoked)))]
pub fn post_unused(same: bool, attempted: bool, revoked: bool) -> bool {
    same && !attempted && !revoked
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (eligible && !sent)))]
pub fn post_candidate(eligible: bool, sent: bool) -> bool {
    eligible && !sent
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (known && single && source && level>=1 && level<=5 && retain>0 && retain<=315360000 && renew>0 && renew<=31536000)))]
pub fn regional_rule(
    known: bool,
    single: bool,
    source: bool,
    level: u8,
    retain: u64,
    renew: u64,
) -> bool {
    known
        && single
        && source
        && (1..=5).contains(&level)
        && retain > 0
        && retain <= 315360000
        && renew > 0
        && renew <= 31536000
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (matched && distinct && !revoked && from<=at && at<until && until<=253402300799)))]
pub fn license_current(
    matched: bool,
    distinct: bool,
    revoked: bool,
    from: u64,
    at: u64,
    until: u64,
) -> bool {
    matched && distinct && !revoked && from <= at && at < until && until <= 253402300799
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (current && same && unique && separate && consent && 1<=level && level<=5)))]
pub fn case_open(
    current: bool,
    same: bool,
    unique: bool,
    separate: bool,
    consent: bool,
    level: u8,
) -> bool {
    current && same && unique && separate && consent && (1..=5).contains(&level)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (!stopped && !closed && (level<threshold || reviewed) && at<until)))]
pub fn service_live(
    stopped: bool,
    closed: bool,
    level: u8,
    threshold: u8,
    reviewed: bool,
    until: u64,
    at: u64,
) -> bool {
    !stopped && !closed && (level < threshold || reviewed) && at < until
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (owner && version && manual && single && matches_key && authorized)))]
pub fn case_job(
    owner: bool,
    version: bool,
    manual: bool,
    single: bool,
    matches_key: bool,
    authorized: bool,
) -> bool {
    owner && version && manual && single && matches_key && authorized
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (live && handoff && qualified && one && completed && permitted)))]
pub fn service_proof(
    live: bool,
    handoff: bool,
    qualified: bool,
    one: bool,
    completed: bool,
    permitted: bool,
) -> bool {
    live && handoff && qualified && one && completed && permitted
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (assigned && unsigned && matched && verified)))]
pub fn professional_sign(assigned: bool, unsigned: bool, matched: bool, verified: bool) -> bool {
    assigned && unsigned && matched && verified
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (stopped && exists && at>=keep)))]
pub fn service_release(stopped: bool, exists: bool, at: u64, keep: u64) -> bool {
    stopped && exists && at >= keep
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (live && issued && distinct && required==progress)))]
pub fn follow_step(live: bool, issued: bool, distinct: bool, required: u8, progress: u8) -> bool {
    live && issued && distinct && required == progress
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (allowed && issued && !already && at>=due)))]
pub fn renew_service(allowed: bool, issued: bool, already: bool, due: u64, at: u64) -> bool {
    allowed && issued && !already && at >= due
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (consent && (owner || signer && assigned))))]
pub fn can_examine(owner: bool, signer: bool, consent: bool, assigned: bool) -> bool {
    consent && (owner || signer && assigned)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (owner || reviewer || (assigned && (challenge || signed)))))]
pub fn case_visible(
    owner: bool,
    reviewer: bool,
    assigned: bool,
    challenge: bool,
    signed: bool,
) -> bool {
    owner || reviewer || (assigned && (challenge || signed))
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (open as int + 60 <= close as int && close <= 1440 && first > 0 && first <= solve && solve <= 43200 && exceptions <= 366)))]
pub fn service_window(open: u32, close: u32, first: u32, solve: u32, exceptions: usize) -> bool {
    close.saturating_sub(open) >= 60
        && close <= 1440
        && first > 0
        && first <= solve
        && solve <= 43200
        && exceptions <= 366
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (extra || (weekday && !holiday))))]
pub fn on_duty(weekday: bool, holiday: bool, extra: bool) -> bool {
    extra || (weekday && !holiday)
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures
 s == if start >= close || open >= close {0int} else if start > open {close as int-start as int} else {close as int-open as int}))]
pub fn duty_left(start: u64, open: u64, close: u64) -> u64 {
    close.saturating_sub(start.max(open))
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (now>=due && !done && !paused && !sent)))]
pub fn service_late(now: u64, due: u64, done: bool, paused: bool, sent: bool) -> bool {
    now >= due && !done && !paused && !sent
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (live && !closed && !waiting && (!started || failed))))]
pub fn support_start(live: bool, closed: bool, waiting: bool, started: bool, failed: bool) -> bool {
    live && !closed && !waiting && (!started || failed)
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (passed && completed && traced && digest && responded && !waiting && !closed)))]
pub fn repair_ready(
    passed: bool,
    completed: bool,
    traced: bool,
    digest: bool,
    responded: bool,
    waiting: bool,
    closed: bool,
) -> bool {
    passed && completed && traced && digest && responded && !waiting && !closed
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (verified && same_key && current && !closed && !waiting)))]
pub fn support_resolved(
    verified: bool,
    same_key: bool,
    current: bool,
    closed: bool,
    waiting: bool,
) -> bool {
    verified && same_key && current && !closed && !waiting
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (matched && approved && confirmed && posted && !reversed && !synthetic)))]
pub fn customer_paid(
    matched: bool,
    approved: bool,
    confirmed: bool,
    posted: bool,
    reversed: bool,
    synthetic: bool,
) -> bool {
    matched && approved && confirmed && posted && !reversed && !synthetic
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (multiple && exact && owner && independent && passed && adopted && resolved)))]
pub fn support_learning(
    multiple: bool,
    exact: bool,
    owner: bool,
    independent: bool,
    passed: bool,
    adopted: bool,
    resolved: bool,
) -> bool {
    multiple && exact && owner && independent && passed && adopted && resolved
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (tenant && party && key && reader && start<=at && at<until)))]
pub fn support_reader(
    tenant: bool,
    party: bool,
    key: bool,
    reader: bool,
    start: u64,
    until: u64,
    at: u64,
) -> bool {
    tenant && party && key && reader && start <= at && at < until
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (reference && !duplicate && nonempty && bytes <= 8192 && monotone && (if exists {flags.1 == flags.2 && !flags.0} else {flags.0 && !flags.1}))))]
pub fn service_contact(
    reference: bool,
    duplicate: bool,
    nonempty: bool,
    bytes: usize,
    monotone: bool,
    exists: bool,
    flags: (bool, bool, bool),
) -> bool {
    let (initial, reopen, closed) = flags;
    reference
        && !duplicate
        && nonempty
        && bytes <= 8192
        && monotone
        && if exists {
            reopen == closed && !initial
        } else {
            initial && !reopen
        }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (outgoing && exact && matching && currency && amount>0 && amount<=ceiling && later)))]
pub fn claim_matches(
    outgoing: bool,
    exact: bool,
    matching: bool,
    currency: bool,
    amount: u64,
    ceiling: u64,
    later: bool,
) -> bool {
    outgoing && exact && matching && currency && amount > 0 && amount <= ceiling && later
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (same_order && distinct && earlier && resolved && same_cause)))]
pub fn repeat_incident(
    same_order: bool,
    distinct: bool,
    earlier: bool,
    resolved: bool,
    same_cause: bool,
) -> bool {
    same_order && distinct && earlier && resolved && same_cause
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (active && assigned && authorized && at < keep_until)))]
pub fn consulting_visible(
    active: bool,
    assigned: bool,
    authorized: bool,
    at: u64,
    keep_until: u64,
) -> bool {
    active && assigned && authorized && at < keep_until
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (independent && known && unused && separated && valid && within)))]
pub fn consulting_open(
    independent: bool,
    known: bool,
    unused: bool,
    separated: bool,
    valid: bool,
    within: bool,
) -> bool {
    independent && known && unused && separated && valid && within
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (hourly && scoped && fresh && free && window.0 < window.1 && window.1 <= now && window.1 - window.0 <= 86400 && (window.1 - window.0) % 3600 == 0)))]
pub fn consulting_time(
    hourly: bool,
    scoped: bool,
    fresh: bool,
    free: bool,
    window: (u64, u64),
    now: u64,
) -> bool {
    hourly
        && scoped
        && fresh
        && free
        && window.0 < window.1
        && window.1 <= now
        && window.1 - window.0 <= 86400
        && (window.1 - window.0) / 3600 * 3600 == window.1 - window.0
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (separate && current && (!extra || signed_extra) && amount > 0 && amount <= remaining)))]
pub fn consulting_bill(
    separate: bool,
    current: bool,
    extra: bool,
    signed_extra: bool,
    amount: u64,
    remaining: u64,
) -> bool {
    separate && current && (!extra || signed_extra) && amount > 0 && amount <= remaining
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (handover && unique && posted && paid && eligible>0 && eligible == total && total == cash)))]
pub fn consulting_close(
    handover: bool,
    unique: bool,
    posted: bool,
    paid: bool,
    eligible: u64,
    total: u64,
    cash: u64,
) -> bool {
    handover && unique && posted && paid && eligible > 0 && eligible == total && total == cash
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (previous.1 <= next.0 || next.1 <= previous.0)))]
pub fn consulting_free(previous: (u64, u64), next: (u64, u64)) -> bool {
    previous.1 <= next.0 || next.1 <= previous.0
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok=>ensures ok == (same_customer || (!touched && !assigned))))]
pub fn consulting_separate(same_customer: bool, touched: bool, assigned: bool) -> bool {
    same_customer || (!touched && !assigned)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (accepted && exact && first && approved > 0 && approved == billed)))]
pub fn consulting_invoice(
    accepted: bool,
    exact: bool,
    first: bool,
    approved: u64,
    billed: u64,
) -> bool {
    accepted && exact && first && approved > 0 && approved == billed
}

#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures
    v.is_some() == (hours>0 && hours<=24 && rate>0),
    v.is_some() ==> v.unwrap() as int == hours as int * rate as int
))]
pub fn consulting_charge(hours: u64, rate: u32) -> Option<u64> {
    if hours == 0 || hours > 24 || rate == 0 {
        None
    } else {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(hours as int * rate as int <= u64::MAX as int) by(nonlinear_arith)
                requires 0 < hours as int <= 24, 0 < rate as int <= 4294967295;
        }
        Some(hours * rate as u64)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (trial || grace || active)))]
pub fn software_entitled(trial: bool, grace: bool, active: bool) -> bool {
    trial || grace || active
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (feedback && digest && scope && minimum>0 && minimum<=10000 && limit<10000 && fresh && coherent)))]
pub fn software_plan(
    feedback: bool,
    digest: bool,
    scope: bool,
    minimum: u32,
    limit: u32,
    fresh: bool,
    coherent: bool,
) -> bool {
    feedback
        && digest
        && scope
        && minimum > 0
        && minimum <= 10000
        && limit < 10000
        && fresh
        && coherent
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (reviewer && independent && run && completed && trace && binding && test)))]
pub fn build_evidence(
    reviewer: bool,
    independent: bool,
    run: bool,
    completed: bool,
    trace: bool,
    binding: bool,
    test: bool,
) -> bool {
    reviewer && independent && run && completed && trace && binding && test
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (eligible && (general || (canary && cohort)))))]
pub fn version_visible(eligible: bool, general: bool, canary: bool, cohort: bool) -> bool {
    eligible && (general || (canary && cohort))
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (requests>0 && failures<=requests && limit<10000 && failures as int * 10000 <= requests as int * limit as int)))]
pub fn healthy_sample(requests: u32, failures: u32, limit: u32) -> bool {
    requests > 0
        && failures <= requests
        && limit < 10000
        && voting_threshold(requests, failures, 10000, limit)
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (canary && independent && eligible && observed>=minimum && minimum>0 && complete && stable)))]
pub fn promote_build(
    canary: bool,
    independent: bool,
    eligible: bool,
    observed: u64,
    minimum: u32,
    complete: bool,
    stable: bool,
) -> bool {
    canary
        && independent
        && eligible
        && observed >= u64::from(minimum)
        && minimum > 0
        && complete
        && stable
}
#[cfg_attr(verus_keep_ghost,verus_spec(dt=>ensures dt.is_some()==(at>=fault && healthy && rollback && fresh), dt.is_some() ==> dt.unwrap() as int==at as int-fault as int))]
pub fn recovery_seconds(
    fault: u64,
    at: u64,
    healthy: bool,
    rollback: bool,
    fresh: bool,
) -> Option<u64> {
    if at >= fault && healthy && rollback && fresh {
        Some(at - fault)
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (matching && posted && live && amount>0 && amount<=returned && unused && later)))]
pub fn service_credit(
    matching: bool,
    posted: bool,
    live: bool,
    amount: u64,
    returned: u64,
    unused: bool,
    later: bool,
) -> bool {
    matching && posted && live && amount > 0 && amount <= returned && unused && later
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok == (retested && before>0 && failed<=before && after>0 && errors<=after && errors as int * before as int <= failed as int * after as int)))]
pub fn release_comparison(
    before: u32,
    failed: u32,
    after: u64,
    errors: u64,
    retested: bool,
) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(errors as int * before as int <= u128::MAX as int) by(nonlinear_arith)
            requires errors <= u64::MAX, before <= u32::MAX;
        assert(failed as int * after as int <= u128::MAX as int) by(nonlinear_arith)
            requires failed <= u32::MAX, after <= u64::MAX;
    }
    retested
        && before > 0
        && failed <= before
        && after > 0
        && errors <= after
        && (errors as u128) * (before as u128) <= (failed as u128) * (after as u128)
}

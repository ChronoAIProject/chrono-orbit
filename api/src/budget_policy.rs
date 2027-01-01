#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(required => ensures
    !required == (writable && !clustered),
))]
pub fn reserve_transaction(writable: bool, clustered: bool) -> bool {
    !writable || clustered
}

/// One posting, expressed in integer minor units. A final invoice can exceed
/// the quote. Keep the resulting debt visible instead of dropping the invoice.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result.is_some() == (0 < limit <= 9007199254740991int
        && 0 <= held as int + hold_delta <= 9007199254740991int
        && 0 <= spent as int + cost_delta <= 9007199254740991int
        && held as int + hold_delta + spent + cost_delta <= 9007199254740991int
        && (hold_delta <= 0 || held as int + hold_delta + spent + cost_delta <= limit)),
    result matches Some((h, s, a)) ==> h == held as int + hold_delta
        && s == spent as int + cost_delta && a as int + h + s == limit,
))]
pub fn post(
    limit: i64,
    held: i64,
    spent: i64,
    hold_delta: i64,
    cost_delta: i64,
) -> Option<(i64, i64, i64)> {
    let max = 9_007_199_254_740_991i128;
    let h = held as i128 + hold_delta as i128;
    let s = spent as i128 + cost_delta as i128;
    let cap = limit as i128;
    if cap <= 0 || cap > max || h < 0 || s < 0 || h + s > max || (hold_delta > 0 && h + s > cap) {
        return None;
    }
    Some((h as i64, s as i64, (cap - h - s) as i64))
}

/// Never release an unresolved reservation from an estimate or usage sample.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result.is_some() == (reserved > 0 && actual >= 0 && !closed && !protected),
    result matches Some((h, s)) ==> h as int == -(reserved as int) && s == actual,
))]
pub fn settle(reserved: i64, actual: i64, closed: bool, protected: bool) -> Option<(i64, i64)> {
    if reserved > 0 && actual >= 0 && !closed && !protected {
        Some((-reserved, actual))
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result.is_some() == (amount > 0 && remaining >= amount),
    result matches Some(v) ==> v as int + amount == 0,
))]
pub fn refund(remaining: i64, amount: i64) -> Option<i64> {
    if amount > 0 && amount <= remaining {
        Some(-amount)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_actor && same_payload),
))]
pub fn replay(same_actor: bool, same_payload: bool) -> bool {
    same_actor && same_payload
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (n > 0 && n <= 96 && clean),
))]
pub fn reference(n: usize, clean: bool) -> bool {
    n > 0 && n <= 96 && clean
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (0 < amount <= 9007199254740991int),
))]
pub fn positive(amount: i64) -> bool {
    amount > 0 && amount <= 9_007_199_254_740_991
}

/// Reserve one future settlement slot per open reservation, including the new one.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (entries as int + open + 1 + (if reserve { 1int } else { 0int }) <= 2048
        || (settling && open > 0 && !reserve && entries as int + open <= 2048)),
))]
pub fn room(entries: usize, open: usize, reserve: bool, settling: bool) -> bool {
    let occupied = entries as u128 + open as u128;
    occupied + 1 + (if reserve { 1 } else { 0 }) <= 2048
        || (settling && open > 0 && !reserve && occupied <= 2048)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (month >= 100001 && month <= 999912 && 1 <= month % 100 <= 12),
))]
pub fn period(month: u32) -> bool {
    (100001..=999912).contains(&month) && (1..=12).contains(&(month % 100))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (valid_label && company > 0 && company <= 9007199254740991int
        && 0 < department <= 9007199254740991int && 0 < project <= 9007199254740991int
        && 0 < employee <= 9007199254740991int && 0 < root <= 9007199254740991int),
))]
pub fn limits(
    valid_label: bool,
    company: i64,
    department: i64,
    project: i64,
    employee: i64,
    root: i64,
) -> bool {
    valid_label
        && positive(company)
        && positive(department)
        && positive(project)
        && positive(employee)
        && positive(root)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (company && department && project && employee && root),
))]
pub fn within_all(
    company: bool,
    department: bool,
    project: bool,
    employee: bool,
    root: bool,
) -> bool {
    company && department && project && employee && root
}

/// Aggregate one line from the authoritative receipt stream only when the
/// scope identifier matches the proposed posting. Never wrap on corrupt data.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    !same ==> result == Some((held, cost)),
    same ==> (result.is_some() == (0 <= held as int + dh <= i64::MAX as int
             && 0 <= cost as int + dc <= i64::MAX as int)),
    same ==> (result matches Some((h,c)) ==> h == held as int + dh && c == cost as int + dc),
))]
pub fn add_line(same: bool, held: i64, cost: i64, dh: i64, dc: i64) -> Option<(i64, i64)> {
    if !same {
        return Some((held, cost));
    }
    let h = held as i128 + dh as i128;
    let c = cost as i128 + dc as i128;
    if h < 0 || c < 0 || h > i64::MAX as i128 || c > i64::MAX as i128 {
        None
    } else {
        Some((h as i64, c as i64))
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(count => ensures
    delta == 0 ==> count == Some(previous),
    delta > 0 ==> (count.is_some() == (previous < usize::MAX)),
    delta < 0 ==> (count.is_some() == (previous > 0)),
    count matches Some(n) ==> n as int == previous as int + (if delta > 0 {1int} else if delta < 0 {-1int} else {0int}),
))]
pub fn pending(previous: usize, delta: i64) -> Option<usize> {
    if delta > 0 {
        previous.checked_add(1)
    } else if delta < 0 {
        previous.checked_sub(1)
    } else {
        Some(previous)
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(admit => ensures
    admit == (reserved > 0 && unit_valid && 0 < quantity <= 9007199254740991int),
))]
pub fn usage(reserved: i64, unit_valid: bool, quantity: i64) -> bool {
    reserved > 0 && unit_valid && positive(quantity)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (same_subject && same_currency && same_run && !settled &&
        0 < amount <= 9007199254740991int && amount as int == approved as int),
))]
pub fn effect_hold(
    same_subject: bool,
    same_currency: bool,
    same_run: bool,
    settled: bool,
    amount: i64,
    approved: u64,
) -> bool {
    same_subject
        && same_currency
        && same_run
        && !settled
        && positive(amount)
        && amount as u64 == approved
}

/// Apply a new valuation to the gross bill only. Refunded minor units stay put.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    result.is_some() == (current && ordered && 0 <= credited <= prior <= 9007199254740991int
        && credited <= next <= 9007199254740991int),
    result matches Some(delta) ==> prior as int + delta == next,
))]
pub fn repricing(
    prior: i64,
    next: i64,
    credited: i64,
    current: bool,
    ordered: bool,
) -> Option<i64> {
    if !current
        || !ordered
        || credited < 0
        || credited > prior
        || credited > next
        || prior > 9_007_199_254_740_991
        || next > 9_007_199_254_740_991
    {
        return None;
    }
    Some(next - prior)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (100001 <= billed <= 999912 && 1 <= billed % 100 <= 12 && billed >= booked && 0 < original <= 9007199254740991int &&
        valid_references && (foreign || num == den) && num > 0 && den > 0),
))]
pub fn rate_allowed(
    booked: u32,
    billed: u32,
    original: i64,
    valid_references: bool,
    foreign: bool,
    num: u32,
    den: u32,
) -> bool {
    period(billed)
        && billed >= booked
        && positive(original)
        && valid_references
        && (foreign || num == den)
        && num > 0
        && den > 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (0 < reserved <= 9007199254740991int && named && 0 <= amount <= 9007199254740991int),
))]
pub fn quote(reserved: i64, named: bool, amount: i64) -> bool {
    positive(reserved) && named && (0..=9_007_199_254_740_991).contains(&amount)
}

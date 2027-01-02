#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (assigned_elsewhere || (different_department && !assigned_here)),
))]
pub fn reassigned(
    different_department: bool,
    assigned_elsewhere: bool,
    assigned_here: bool,
) -> bool {
    assigned_elsewhere || (different_department && !assigned_here)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (name_len>=1 && name_len<=100 && distinct && (open || leader) && leaders==1 && parties>=1 && parties<=201),
))]
pub fn supported(
    name_len: usize,
    distinct: bool,
    open: bool,
    leader: bool,
    leaders: usize,
    parties: usize,
) -> bool {
    (1..=100).contains(&name_len)
        && distinct
        && (open || leader)
        && leaders == 1
        && (1..=201).contains(&parties)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (is_agent || (is_member && !leader)),
))]
pub fn party(is_agent: bool, is_member: bool, leader: bool) -> bool {
    is_agent || (is_member && !leader)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (active && enabled && !removed && takes_work && allowed && obstacles == 0),
))]
pub fn eligible(
    active: bool,
    enabled: bool,
    removed: bool,
    takes_work: bool,
    allowed: bool,
    obstacles: usize,
) -> bool {
    active && enabled && !removed && takes_work && allowed && obstacles == 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (same_id && current_version && revision==expected && 0<=revision<=9007199254740991int && present==mapping),
))]
pub fn writable(
    same_id: bool,
    current_version: bool,
    revision: i64,
    expected: i64,
    present: bool,
    mapping: bool,
) -> bool {
    same_id
        && current_version
        && revision == expected
        && (0..=9_007_199_254_740_991).contains(&revision)
        && present == mapping
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (started<=now && started>=0 && now-started<604800int && original && same_revision),
))]
pub fn replay(started: i64, now: i64, original: bool, same_revision: bool) -> bool {
    started >= 0 && started <= now && now - started < 604_800 && original && same_revision
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (confirmed && active && current_version && requested==version && differences==0 && ready),
))]
pub fn dispatch(
    confirmed: bool,
    active: bool,
    current_version: bool,
    requested: i64,
    version: i64,
    differences: usize,
    ready: bool,
) -> bool {
    confirmed && active && current_version && requested == version && differences == 0 && ready
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (0 < pinned && pinned == current && confirmed && same_department &&
        0 < observed && observed == recorded && same_mapping),
))]
pub fn send_current(
    pinned: i64,
    current: i64,
    confirmed: bool,
    same_department: bool,
    observed: i64,
    recorded: i64,
    same_mapping: bool,
) -> bool {
    pinned > 0
        && pinned == current
        && confirmed
        && same_department
        && observed > 0
        && observed == recorded
        && same_mapping
}

#[cfg_attr(verus_keep_ghost, verus_spec(d => ensures
 (d==0 <==> terminal),
 (d==1 <==> !terminal && working && running),
 (d==2 <==> !terminal && !(working && running) && reassigned),
 (d==3 <==> !terminal && !(working && running) && !reassigned),
))]
pub fn disposition(terminal: bool, working: bool, running: bool, reassigned: bool) -> u8 {
    if terminal {
        0
    } else if working && running {
        1
    } else if reassigned {
        2
    } else {
        3
    }
}

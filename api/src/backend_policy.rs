#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (local_closed && key_ids == 0 && key_states == 0)
))]
pub fn credentials_clear(local_closed: bool, key_ids: usize, key_states: usize) -> bool {
    local_closed && key_ids == 0 && key_states == 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (authorization && paused && same_run && !held && !submitted && ordered)
))]
pub fn authorization_wait(
    authorization: bool,
    paused: bool,
    same_run: bool,
    held: bool,
    submitted: bool,
    ordered: bool,
) -> bool {
    authorization && paused && same_run && !held && !submitted && ordered
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (retained && before > 0 && ((same_run && same_step && after == before)
        || (!same_run && later_claim && after > before)))
))]
pub fn follows_claim(
    retained: bool,
    same_run: bool,
    same_step: bool,
    later_claim: bool,
    before: i64,
    after: i64,
) -> bool {
    retained
        && before > 0
        && if same_run {
            same_step && after == before
        } else {
            later_claim && after > before
        }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (bytes@.len() == 19 && forall|i:int| 0<=i<19 ==> 48 <= #[trigger] bytes@[i] <= 57)
))]
pub fn sequence(bytes: &[u8]) -> bool {
    if bytes.len() != 19 {
        return false;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        bytes@.len()==19, i<=19,
        forall|j:int| 0<=j<i ==> 48 <= #[trigger] bytes@[j] <= 57,
        decreases 19-i,
    ))]
    while i < 19 {
        if bytes[i] < 48 || bytes[i] > 57 {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (employee && runtime && ticket && fence>0 && fence==current && after_move && latest)
))]
pub fn claim(
    employee: bool,
    runtime: bool,
    ticket: bool,
    fence: i64,
    current: i64,
    after_move: bool,
    latest: bool,
) -> bool {
    employee && runtime && ticket && fence > 0 && fence == current && after_move && latest
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == ((working && active && held && !submitted) ||
           (!working && !active && !held && submitted && same_output && ordered))
))]
pub fn observed(
    working: bool,
    active: bool,
    held: bool,
    submitted: bool,
    same_output: bool,
    ordered: bool,
) -> bool {
    if working {
        active && held && !submitted
    } else {
        !active && !held && submitted && same_output && ordered
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (pristine && same_ticket && first_claim && exact_path && before > 0 &&
        1 <= steps <= 3 && before <= 9007199254740991 - steps as int &&
        after as int == before as int + steps as int)
))]
pub fn arrived(
    pristine: bool,
    same_ticket: bool,
    first_claim: bool,
    exact_path: bool,
    before: i64,
    after: i64,
    steps: i64,
) -> bool {
    pristine
        && same_ticket
        && first_claim
        && exact_path
        && before > 0
        && (1..=3).contains(&steps)
        && before <= 9_007_199_254_740_991 - steps
        && after == before + steps
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok => ensures
    ok == (known && (!required || (!absent && !empty)) && (absent || matches))
))]
pub fn value(known: bool, required: bool, absent: bool, empty: bool, matches: bool) -> bool {
    known && (!required || (!absent && !empty)) && (absent || matches)
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (live && public_target && same_workspace && manage && perform && no_expansion && ready)
))]
pub fn connection(
    live: bool,
    public_target: bool,
    same_workspace: bool,
    manage: bool,
    perform: bool,
    no_expansion: bool,
    ready: bool,
) -> bool {
    live && public_target && same_workspace && manage && perform && no_expansion && ready
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (native && employee && independent && exact && known && safe && runs==0)
))]
pub fn prepare(
    native: bool,
    employee: bool,
    independent: bool,
    exact: bool,
    known: bool,
    safe: bool,
    runs: u32,
) -> bool {
    native && employee && independent && exact && known && safe && runs == 0
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (!pending && matches && same_person && current==expected && 0<=current<1024)
))]
pub fn fresh(pending: bool, matches: bool, same_person: bool, current: i64, expected: i64) -> bool {
    !pending && matches && same_person && current == expected && (0..1024).contains(&current)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (same_identity && same_work && target && before > 0 && before < 9007199254740991 && after as int == before as int + 1)
))]
pub fn confirmed(
    same_identity: bool,
    same_work: bool,
    target: bool,
    before: i64,
    after: i64,
) -> bool {
    same_identity
        && same_work
        && target
        && before > 0
        && before < 9_007_199_254_740_991
        && after == before + 1
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (no_running && (terminal || (unstarted && no_claim && no_requirements)))
))]
pub fn safe_work(
    terminal: bool,
    unstarted: bool,
    no_claim: bool,
    no_running: bool,
    no_requirements: bool,
) -> bool {
    no_running && (terminal || (unstarted && no_claim && no_requirements))
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (native && provided && attributable && 0 <= amount <= 9007199254740991)
))]
pub fn cost(native: bool, provided: bool, attributable: bool, amount: i64) -> bool {
    native && provided && attributable && (0..=9_007_199_254_740_991).contains(&amount)
}

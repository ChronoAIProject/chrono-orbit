#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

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

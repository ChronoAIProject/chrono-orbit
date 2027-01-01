#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
  ok == (internal && appointment && published && employed && (!project || granted))
))]
pub fn context(
    internal: bool,
    appointment: bool,
    published: bool,
    employed: bool,
    project: bool,
    granted: bool,
) -> bool {
    internal && appointment && published && employed && (!project || granted)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
  ok == (same_partition && ((scope==0 && same_employee) || (scope==1 && same_position) || (scope==2 && project) || scope==3))
))]
pub fn audience(
    same_partition: bool,
    scope: u8,
    same_employee: bool,
    same_position: bool,
    project: bool,
) -> bool {
    same_partition
        && match scope {
            0 => same_employee,
            1 => same_position,
            2 => project,
            3 => true,
            _ => false,
        }
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
  ok == (exists && now < until && same_version && (!package || (!personal && transferable)))
))]
pub fn active(
    exists: bool,
    now: i64,
    until: i64,
    same_version: bool,
    package: bool,
    personal: bool,
    transferable: bool,
) -> bool {
    exists && now < until && same_version && (!package || (!personal && transferable))
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
  ok == (matching && (same_term || (source_matches && knowledge && accepted)))
))]
pub fn handover(
    matching: bool,
    same_term: bool,
    source_matches: bool,
    knowledge: bool,
    accepted: bool,
) -> bool {
    matching && (same_term || (source_matches && knowledge && accepted))
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
  ok == (now < until <= 253402300799int && named && !(transfer && private))
))]
pub fn entry(now: i64, until: i64, named: bool, transfer: bool, private: bool) -> bool {
    now < until && until <= 253_402_300_799 && named && !(transfer && private)
}

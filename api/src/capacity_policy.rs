#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(n => ensures
    (converted <= forecast && converted <= firm) ==> n as int == forecast as int + firm as int - converted as int,
    (converted > forecast || converted > firm) ==> n == 0
))]
pub fn net(forecast: u32, firm: u32, converted: u32) -> u64 {
    if converted > forecast || converted > firm {
        0
    } else {
        (forecast - converted) as u64 + firm as u64
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(n => ensures
    n <= supply, n <= demand, n == demand || n == supply
))]
pub fn allocate(supply: u64, demand: u64) -> u64 {
    if supply < demand {
        supply
    } else {
        demand
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(n => ensures
   (late>materials || down>equipment) ==> n==0,
   (late<=materials && down<=equipment) ==>
       (n as int <= materials as int - late as int && n as int <= equipment as int - down as int &&
        (n as int == materials as int - late as int || n as int == equipment as int - down as int))
))]
pub fn output(materials: u32, late: u32, equipment: u32, down: u32) -> u64 {
    if late > materials || down > equipment {
        0
    } else {
        allocate((materials - late) as u64, (equipment - down) as u64)
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(n => ensures
    n <= 100,
    (share as int + current as int <= 100) ==> n as int == share as int + current as int,
    (share as int + current as int > 100) ==> n==100
))]
pub fn staffed(current: u32, share: u32) -> u32 {
    if current >= 100 || share >= 100 - current {
        100
    } else {
        current + share
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (plan && grant && revision==expected && 0<=revision<1024)
))]
pub fn publish(plan: bool, grant: bool, revision: i64, expected: i64) -> bool {
    plan && grant && revision == expected && (0..1024).contains(&revision)
}

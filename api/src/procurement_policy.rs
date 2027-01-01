#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (fresh && priced && cheapest && quotes>0 && (quotes>1 || single) && (!related || disclosed))
))]
pub fn sourcing(
    fresh: bool,
    priced: bool,
    cheapest: bool,
    quotes: usize,
    single: bool,
    related: bool,
    disclosed: bool,
) -> bool {
    fresh && priced && cheapest && quotes > 0 && (quotes > 1 || single) && (!related || disclosed)
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (independent && current && original && exact && signed && unused)
))]
pub fn approved(
    independent: bool,
    current: bool,
    original: bool,
    exact: bool,
    signed: bool,
    unused: bool,
) -> bool {
    independent && current && original && exact && signed && unused
}
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
 ok == (independent && !cancelled && amount>0 && amount as int + delivered as int <= ordered as int && qualified<=amount)
))]
pub fn receive(
    independent: bool,
    cancelled: bool,
    amount: u32,
    delivered: u32,
    ordered: u32,
    qualified: u32,
) -> bool {
    independent
        && !cancelled
        && amount > 0
        && delivered <= ordered
        && amount <= ordered - delivered
        && qualified <= amount
}

#[cfg_attr(verus_keep_ghost, verus_spec(n => ensures
   n<=ordered && n<=invoiced,
   (returned>=qualified) ==> n==0,
   (returned<qualified) ==> (n as int <= qualified as int-returned as int &&
    (n==ordered || n==invoiced || n as int==qualified as int-returned as int))
))]
pub fn payable(ordered: u32, qualified: u32, returned: u32, invoiced: u32) -> u32 {
    if returned >= qualified {
        return 0;
    }
    let net = qualified - returned;
    if ordered <= net && ordered <= invoiced {
        ordered
    } else if net < invoiced {
        net
    } else {
        invoiced
    }
}
#[cfg_attr(verus_keep_ghost, verus_spec(held => ensures
 held<=ordered,
 (returned<=qualified<=delivered<=ordered) ==> (
 (cancelled ==> held as int == qualified as int-returned as int) &&
 (!cancelled ==> held as int == ordered as int-delivered as int+qualified as int-returned as int))
))]
pub fn outstanding(
    ordered: u32,
    delivered: u32,
    qualified: u32,
    returned: u32,
    cancelled: bool,
) -> u32 {
    if returned > qualified || qualified > delivered || delivered > ordered {
        return 0;
    }
    let open = if cancelled { 0 } else { ordered - delivered };
    open + (qualified - returned)
}

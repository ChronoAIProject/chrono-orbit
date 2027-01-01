use super::*;

#[test]
fn sales_line_limits_are_exact() {
    assert!(policy::rate_terms(1, 1, false, 1000, 750, 0, 100));
    assert!(!policy::rate_terms(1, 2, false, 1000, 750, 0, 100));
    assert!(!policy::rate_terms(1, 1, false, 10001, 750, 0, 100));
    assert_eq!(policy::price_round(175, 0, 10000), Some(0));
    assert_eq!(policy::price_round(5, 1000, 10000), Some(1));
    assert_eq!(policy::price_round(5, 0, 0), None);
    assert_eq!(policy::price_round(u64::MAX, u32::MAX, 1), None);
    assert_eq!(policy::priced_total(101, 10, 7, 91), Some(98));
    assert_eq!(policy::priced_total(101, 10, 7, 92), None);
    assert_eq!(policy::priced_total(9_007_199_254_740_991, 0, 1, 0), None);
    assert!(!policy::order_allowed(
        true, true, true, true, false, true, true
    ));
    assert!(!policy::signed_order(true, true, true, 2, 12, 12));
}

#[test]
fn sales_approval_expiry_and_order_handoff() {
    assert!(policy::order_allowed(
        true, true, true, true, true, true, true
    ));
    assert!(!policy::order_allowed(
        true, true, true, true, true, true, false
    ));
    assert!(!policy::order_allowed(
        true, true, false, false, false, true, true
    ));
    assert!(!policy::order_allowed(
        false, true, true, true, true, true, true
    ));
    assert!(policy::obligation_live(true, true, 20, 30, 20));
    assert!(!policy::obligation_live(true, true, 20, 30, 30));
    assert!(!policy::obligation_live(false, true, 20, 30, 29));
    assert!(!policy::obligation_live(true, false, 20, 30, 29));
    assert!(!policy::signed_order(false, true, true, 7, 9, 8));
    assert!(!policy::signed_order(true, true, true, 7, 9, 6));
    assert!(Signatories::read(&crate::Settings::default()).is_ok());
    let bad = json!([{"issuer":"issuer","organization":"org","party":"buyer","subject":"signer","publicKey":"bad","start":1,"until":9}]);
    let settings = crate::Settings::from([("ORBIT_CONTRACT_SIGNERS".into(), bad.to_string())]);
    assert!(Signatories::read(&settings).is_err());
}

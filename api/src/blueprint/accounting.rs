//! Journal only. The cashier and payment authority are separate.
use super::{
    annual_member, ledger,
    model::{identifier, issue, label},
    parse, policy, request_key, AnnualDuty, App, Bytes, DutyGrant, DutyRole, Failure, FiscalYear,
    HeaderMap, Json, Method, Outcome, Path, Receipt, State, Workspace,
};
use crate::identity::now;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct JournalSettings {
    pub currency: String,
    pub basis: String,
    pub jurisdiction: Option<String>,
    pub centers: Vec<String>,
    pub tax_bps: u32,
    pub cash: String,
    pub receivable: String,
    pub liability: String,
    pub revenue: String,
    pub tax: String,
    pub loss: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charges: Option<super::ChargeCodes>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct JournalStamp {
    pub revision: i64,
    pub edition: i64,
    pub subject: String,
    pub at: u64,
    pub chain: Vec<DutyGrant>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct JournalChart {
    pub stamp: JournalStamp,
    pub settings: JournalSettings,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ClosedMonth {
    pub month: u32,
    pub stamp: JournalStamp,
    pub evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FiscalJournal {
    pub year: u32,
    pub charts: Vec<JournalChart>,
    pub vouchers: Vec<Voucher>,
    pub closed: Vec<ClosedMonth>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Voucher {
    pub prepared: JournalStamp,
    pub approval: Option<JournalStamp>,
    pub assessment: Option<String>,
    pub posted: Option<JournalStamp>,
    pub rejected: Option<JournalStamp>,
    pub review: Option<String>,
    pub input: JournalInput,
    pub lines: Vec<JournalLine>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct JournalLine {
    pub account: String,
    pub debit: u64,
    pub credit: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct JournalInput {
    pub month: u32,
    pub chart: i64,
    pub instance: String,
    pub version: i64,
    pub object: String,
    pub center: String,
    pub event: String,
    pub evidence: String,
    pub entry: JournalEvent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intercompany: Option<super::Intercompany>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum JournalEvent {
    Charge {
        field: String,
        currency: String,
        gross: u64,
        category: super::ChargeKind,
        beneficiary: String,
        account: String,
        document: String,
        contract: String,
    },
    Payout {
        charge: i64,
        amount: u64,
    },
    Sale {
        field: String,
        currency: String,
        gross: u64,
        discount: u64,
        numerator: u32,
        denominator: u32,
        periods: u32,
        obligation: String,
        prepaid: bool,
    },
    Deliver {
        sale: i64,
    },
    Return {
        sale: i64,
        amount: u64,
    },
    BadDebt {
        sale: i64,
        amount: u64,
    },
    Collect {
        sale: i64,
        amount: u64,
    },
    Reverse {
        original: i64,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct JournalCommand {
    pub year: u32,
    pub expected_revision: i64,
    pub edition: i64,
    pub action: JournalAction,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum JournalAction {
    Configure {
        settings: JournalSettings,
    },
    Prepare {
        input: JournalInput,
    },
    Decide {
        voucher: i64,
        accept: bool,
        evidence: String,
    },
    Close {
        month: u32,
        evidence: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrialLine {
    pub account: String,
    pub debit: u64,
    pub credit: u64,
    pub vouchers: Vec<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Deferral {
    pub sale: i64,
    pub instance: String,
    pub currency: String,
    pub net: u64,
    pub tax: u64,
    pub recognized: u64,
    pub remaining: u64,
    pub cash: u64,
    pub receivable: u64,
    pub bad_debt: u64,
    pub returned: u64,
    pub periods: u32,
    pub fulfilled: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AccountingView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub revision: i64,
    pub edition: i64,
    pub journal: FiscalJournal,
    pub trial: Vec<TrialLine>,
    pub deferred: Vec<Deferral>,
    pub debit: u64,
    pub credit: u64,
    pub compliance_verified: bool,
    pub external_evidence_verified: bool,
}

// verus-boundary 77069cec424c41e6168d927663c172553597430b6c121bd3c8d562df46276288 Maps an unresolved journal reference to a stable HTTP conflict.
fn conflict() -> Failure {
    Failure::Conflict("journal_conflict")
}
// verus-boundary 5a33e6dbb8f74875f31d6f815f7afe818f3ca6084eb5c1736c6b39561f4b8f74 Trims event and evidence keys before the registered label length check.
pub(super) fn check_text(s: &str) -> bool {
    label(s) && s.trim() == s
}
// verus-boundary 1921588610d0bf4b2d136bdb0adb88c5592e4698273bd33aef6e32b6775a0e30 Maps UTF-8 currency bytes to currency_code.
fn currency(c: &str) -> bool {
    policy::currency_code(c.len(), c.bytes().all(|b| b.is_ascii_uppercase()))
}
impl JournalSettings {
    // verus-boundary 118a0556e8beb0cf8ca3e72044b64c123eaafde0e3f55e52bbeff565e25a79b3 Enumerates chart account names in fixed semantic order for chart_change.
    fn codes(&self) -> Vec<&String> {
        let mut keys = vec![
            &self.cash,
            &self.receivable,
            &self.liability,
            &self.revenue,
            &self.tax,
            &self.loss,
        ];
        if let Some(x) = &self.charges {
            keys.extend([
                &x.payable,
                &x.supplier,
                &x.reimbursement,
                &x.incentive,
                &x.wages,
            ])
        }
        keys
    }
    // verus-boundary f8fa4f50f4d78948c2600bc85372d4e10878ab5283328e0d316dcca2c37ca04f Indexes distinct account codes and cost centers to evaluate journal_terms.
    fn validate_settings(&self) -> Outcome<()> {
        let accounts = self.codes();
        if policy::journal_terms(
            currency(&self.currency),
            !self.centers.is_empty()
                && self.centers.iter().all(|x| check_text(x))
                && self.centers.iter().collect::<BTreeSet<_>>().len() == self.centers.len(),
            self.charges.as_ref().is_none_or(|x| {
                check_text(&x.payroll_policy)
                    && check_text(&x.incentive_policy)
                    && x.payroll_policy != x.incentive_policy
            }) && accounts.iter().all(|c| check_text(c))
                && accounts.iter().collect::<BTreeSet<_>>().len() == accounts.len(),
            self.tax_bps,
            check_text(&self.basis) && self.jurisdiction.as_deref().is_none_or(check_text),
        ) {
            Ok(())
        } else {
            Err(Failure::Invalid(vec![issue(
                "/action/settings",
                "journal_terms",
            )]))
        }
    }
}
use JournalEvent::*;
impl Voucher {
    // verus-boundary ccc28ba28e4bc6843b9d4bb0c01571f733e1e1bfdeb11cf910defbc3782979bf Reads the immutable preparation revision from an entry.
    pub(super) fn id(&self) -> i64 {
        self.prepared.revision
    }
    // verus-boundary 1e892d8c06d3ef5909fd30d75690099902f482261c7969520f9eb253bc496af3 Resolves typed obligation references to the original voucher number.
    fn related(&self, sale: i64) -> bool {
        match self.input.entry {
            Sale { .. } => self.id() == sale,
            Deliver { sale: s }
            | Return { sale: s, .. }
            | BadDebt { sale: s, .. }
            | Collect { sale: s, .. } => s == sale,
            Reverse { .. } | Charge { .. } | Payout { .. } => false,
        }
    }
}
// verus-boundary d34ef0f25bfa2ffa7d7c5b73a2786c67b6b033974d762d813078edc7a5f0f76c Folds checked line amounts for debit_side and voucher_balanced.
pub(super) fn journal_total(lines: &[JournalLine]) -> Outcome<u64> {
    let mut debit = 0u64;
    let mut credit = 0u64;
    for line in lines {
        if !policy::debit_side(line.debit, line.credit) {
            return Err(conflict());
        }
        debit = debit.checked_add(line.debit).ok_or(Failure::Capacity)?;
        credit = credit.checked_add(line.credit).ok_or(Failure::Capacity)?;
    }
    if !policy::voucher_balanced(debit, credit) {
        return Err(Failure::Conflict("journal_unbalanced"));
    }
    Ok(debit)
}
// verus-boundary 3169478a6b0ab8344e0341adf3a82d55d38de489058514678458288a1605fc25 Appends equal debit and credit lines to be checked by voucher_balanced.
fn pair(lines: &mut Vec<JournalLine>, debit: &str, credit: &str, amount: u64) {
    if amount > 0 {
        lines.push(JournalLine {
            account: debit.into(),
            debit: amount,
            credit: 0,
        });
        lines.push(JournalLine {
            account: credit.into(),
            debit: 0,
            credit: amount,
        });
    }
}
// verus-boundary 8df16e4bb32b6781748ee28f0630da27faf904f00b5273893bbb3358119f2aef Converts configured positive basis points through journal_round or emits zero tax.
fn applied_tax(net: u64, bps: u32) -> Outcome<u64> {
    if bps == 0 {
        return Ok(0);
    }
    policy::journal_round(net, bps, 10000).ok_or_else(conflict)
}
impl FiscalJournal {
    // verus-boundary 2e889c28cf5558b5191eb5485ec4db45250d1ecd1465277478e1ecf1737b3996 Resolves an immutable account edition by its journal stamp.
    pub(super) fn settings(&self, version: i64) -> Outcome<&JournalSettings> {
        self.charts
            .iter()
            .find(|x| x.stamp.revision == version)
            .map(|x| &x.settings)
            .ok_or_else(conflict)
    }
    // verus-boundary 9bd47bcc6d612b3c503db49b9a14189dbc2a3dd5ee5a30662c36b7620804d8b3 Enumerates entries containing the final posting stamp.
    fn posted(&self) -> impl Iterator<Item = &Voucher> {
        self.vouchers.iter().filter(|v| v.posted.is_some())
    }
    // verus-boundary 244e90583ab0573e7d5f467d68669a7b4e50c057dea04ee67ede0c19ff93a0db Joins original and reversed voucher references within posted entries.
    pub(super) fn active_entries(&self) -> impl Iterator<Item = &Voucher> {
        let reversed: BTreeSet<_> = self
            .posted()
            .filter_map(|v| match v.input.entry {
                Reverse { original } => Some(original),
                _ => None,
            })
            .collect();
        self.posted().filter(move |v| {
            !reversed.contains(&v.id()) && !matches!(v.input.entry, Reverse { .. })
        })
    }
    // verus-boundary ce01df87d353a4dcec6a8f9d169edccf82422fbeb8ca62a6dc120de4b074ba0b Indexes postings by obligation and folds their chart-specific balances and delivery counts.
    pub(super) fn schedule(&self, sale: i64) -> Outcome<Deferral> {
        let root = self
            .active_entries()
            .find(|v| v.id() == sale)
            .ok_or_else(conflict)?;
        let Sale { periods, .. } = root.input.entry else {
            return Err(conflict());
        };
        let s = self.settings(root.input.chart)?;
        let mut d = Deferral {
            sale,
            instance: root.input.instance.clone(),
            currency: s.currency.clone(),
            net: 0,
            tax: 0,
            recognized: 0,
            remaining: 0,
            cash: 0,
            receivable: 0,
            bad_debt: 0,
            returned: 0,
            periods,
            fulfilled: 0,
        };
        for v in self.active_entries().filter(|v| v.related(sale)) {
            match v.input.entry {
                Deliver { .. } => d.fulfilled += 1,
                Return { amount, .. } => d.returned += amount,
                _ => {}
            }
            for l in &v.lines {
                let (target, dr) = if l.account == s.cash {
                    (&mut d.cash, true)
                } else if l.account == s.receivable {
                    (&mut d.receivable, true)
                } else if l.account == s.revenue {
                    (&mut d.recognized, false)
                } else if l.account == s.tax {
                    (&mut d.tax, false)
                } else if l.account == s.loss {
                    (&mut d.bad_debt, true)
                } else if l.account == s.liability {
                    if v.id() == sale {
                        d.net = l.credit;
                    }
                    (&mut d.remaining, false)
                } else {
                    return Err(conflict());
                };
                let (add, sub) = if dr {
                    (l.debit, l.credit)
                } else {
                    (l.credit, l.debit)
                };
                *target = target
                    .checked_add(add)
                    .and_then(|x| x.checked_sub(sub))
                    .ok_or_else(conflict)?;
            }
        }
        Ok(d)
    }
    // verus-boundary 5815d931df2ce5c61ca648d78ef2744b75ad08eccee75c9891c1effd332ae4b9 Groups checked lines by account retaining ids and checking both voucher and total sides.
    pub(super) fn trial_balance(&self) -> Outcome<(Vec<TrialLine>, u64, u64)> {
        let mut trial: BTreeMap<String, TrialLine> = BTreeMap::new();
        let mut debit = 0u64;
        let mut credit = 0u64;
        for v in self.posted() {
            journal_total(&v.lines)?;
            for l in &v.lines {
                debit = debit
                    .checked_add(l.debit)
                    .filter(|v| policy::safe_minor(*v))
                    .ok_or(Failure::Capacity)?;
                credit = credit
                    .checked_add(l.credit)
                    .filter(|v| policy::safe_minor(*v))
                    .ok_or(Failure::Capacity)?;
                let row = trial.entry(l.account.clone()).or_default();
                row.account = l.account.clone();
                row.debit += l.debit;
                row.credit += l.credit;
                if row.vouchers.last() != Some(&v.id()) {
                    row.vouchers.push(v.id())
                }
            }
        }
        if debit != credit {
            return Err(conflict());
        }
        Ok((trial.into_values().collect(), debit, credit))
    }

    // verus-boundary 67e1274b64c3ead032196741df2abb1986736fb81e956c0cc6f528ab60195c7e Binds contract, chart and historical lines to sale_terms, journal_round, delivery_slot, adjustment, refund_credits and reversal_allowed.
    fn build_lines(&self, input: &JournalInput) -> Outcome<Vec<JournalLine>> {
        let s = self.settings(input.chart)?;
        if !s.centers.contains(&input.center)
            || !policy::period_open(input.month, self.closed.last().map_or(0, |r| r.month))
        {
            return Err(Failure::Conflict("journal_period"));
        }
        if let Some(link) = &input.intercompany {
            if !policy::internal_origin(
                matches!(
                    input.entry,
                    Sale { prepaid: false, .. }
                        | Charge {
                            category: super::ChargeKind::Supplier,
                            ..
                        }
                ),
                crate::permissions::decision::service_account_bytes(link.counterparty.as_bytes()),
                check_text(&link.reference),
                self.active_entries()
                    .any(|v| v.input.intercompany.as_ref() == Some(link)),
            ) {
                return Err(Failure::Conflict("internal_origin"));
            }
        }
        let mut lines = vec![];
        let origin = |id: i64| {
            self.active_entries()
                .find(|v| {
                    v.id() == id
                        && v.input.instance == input.instance
                        && v.input.version == input.version
                        && v.input.object == input.object
                        && v.input.chart == input.chart
                        && v.input.center == input.center
                })
                .ok_or_else(conflict)
        };
        if self
            .posted()
            .any(|v| v.input.instance == input.instance && v.input.month > input.month)
        {
            return Err(conflict());
        }
        match &input.entry {
            Charge {
                currency,
                gross,
                category,
                beneficiary,
                account,
                document,
                contract,
                ..
            } => {
                let codes = s.charges.as_ref().ok_or_else(conflict)?;
                if !policy::charge_allowed(
                    *currency == s.currency,
                    !self
                        .active_entries()
                        .any(|v| v.input.instance == input.instance),
                    check_text(beneficiary) && check_text(account),
                    check_text(document) && check_text(contract),
                    *gross,
                ) || self.charts.last().map(|c| c.stamp.revision) != Some(input.chart)
                {
                    return Err(conflict());
                }
                let expense = match category {
                    super::ChargeKind::Supplier => &codes.supplier,
                    super::ChargeKind::Expense => &codes.reimbursement,
                    super::ChargeKind::Incentive => &codes.incentive,
                    super::ChargeKind::Payroll => &codes.wages,
                };
                pair(&mut lines, expense, &codes.payable, *gross)
            }
            Payout { charge, amount } => {
                let original = origin(*charge)?;
                if !matches!(original.input.entry,Charge{gross,..} if gross==*amount)
                    || self
                        .active_entries()
                        .any(|v| matches!(v.input.entry,Payout{charge:n,..} if n==*charge))
                {
                    return Err(conflict());
                }
                pair(
                    &mut lines,
                    &s.charges.as_ref().ok_or_else(conflict)?.payable,
                    &s.cash,
                    *amount,
                )
            }
            Sale {
                currency: code,
                gross,
                discount,
                numerator,
                denominator,
                periods,
                obligation,
                prepaid,
                ..
            } => {
                if !policy::sale_terms(
                    *gross,
                    *discount,
                    input.month,
                    *periods,
                    *code == s.currency,
                    numerator == denominator,
                ) || !check_text(obligation)
                    || !currency(code)
                    || !policy::safe_minor(*gross)
                    || self
                        .active_entries()
                        .any(|v| v.input.instance == input.instance)
                    || self.charts.last().map(|c| c.stamp.revision) != Some(input.chart)
                {
                    return Err(conflict());
                }
                let net = policy::journal_round(gross - discount, *numerator, *denominator)
                    .ok_or_else(conflict)?;
                if net < u64::from(*periods) {
                    return Err(conflict());
                }
                let asset = if *prepaid { &s.cash } else { &s.receivable };
                pair(&mut lines, asset, &s.liability, net);
                pair(&mut lines, asset, &s.tax, applied_tax(net, s.tax_bps)?);
            }
            Deliver { sale } => {
                let root = origin(*sale)?;
                let d = self.schedule(*sale)?;
                let elapsed = input
                    .month
                    .checked_sub(root.input.month)
                    .ok_or_else(conflict)?;
                if !policy::delivery_slot(elapsed, d.fulfilled, d.periods) {
                    return Err(Failure::Conflict("delivery_period"));
                }
                let amount =
                    policy::delivery_amount(d.net, d.periods, d.fulfilled).ok_or_else(conflict)?;
                pair(&mut lines, &s.liability, &s.revenue, amount)
            }
            Return { sale, amount } => {
                origin(*sale)?;
                let d = self.schedule(*sale)?;
                if !policy::adjustment(*amount, d.recognized) {
                    return Err(conflict());
                }
                let remaining_tax = applied_tax(d.net - d.returned - amount, s.tax_bps)?;
                let release = d.tax.checked_sub(remaining_tax).ok_or_else(conflict)?;
                if amount + release > d.receivable + d.cash {
                    return Err(conflict());
                }
                let mut open = d.receivable;
                for (account, n) in [(&s.revenue, *amount), (&s.tax, release)] {
                    let (credit, cash, left) = policy::refund_credits(n, open);
                    pair(&mut lines, account, &s.receivable, credit);
                    pair(&mut lines, account, &s.cash, cash);
                    open = left;
                }
            }
            BadDebt { sale, amount } | Collect { sale, amount } => {
                origin(*sale)?;
                if !policy::adjustment(*amount, self.schedule(*sale)?.receivable) {
                    return Err(conflict());
                }
                pair(
                    &mut lines,
                    if matches!(input.entry, BadDebt { .. }) {
                        &s.loss
                    } else {
                        &s.cash
                    },
                    &s.receivable,
                    *amount,
                );
            }
            Reverse { original } => {
                let v = origin(*original)?;
                if matches!(v.input.entry, Deliver { .. }) && input.month != v.input.month {
                    return Err(Failure::Conflict("delivery_period"));
                }
                if !policy::reversal_allowed(
                    !self
                        .active_entries()
                        .any(|other| other.input.instance == input.instance && other.id() > v.id()),
                    v.posted.is_some(),
                    !matches!(v.input.entry, Reverse { .. }),
                ) {
                    return Err(conflict());
                }
                lines = v
                    .lines
                    .iter()
                    .map(|l| JournalLine {
                        account: l.account.clone(),
                        debit: l.credit,
                        credit: l.debit,
                    })
                    .collect()
            }
        }
        journal_total(&lines)?;
        Ok(lines)
    }
}

impl Workspace {
    // verus-boundary e9334d5e95139cece1d7d0fb497821b65e2bd174a325ff6bbf4b9f04d4d29b17 Resolves tenant instance, definition and immutable money field for source_money.
    fn verify_origin(&self, x: &JournalInput) -> Outcome<()> {
        let source = self
            .instances
            .iter()
            .find(|i| i.id == x.instance && i.version == x.version && i.record.object == x.object)
            .ok_or(Failure::Missing)?;
        if !check_text(&x.event) || !check_text(&x.evidence) {
            return Err(Failure::Invalid(vec![issue(
                "/action/input",
                "journal_evidence",
            )]));
        }
        if let Charge {
            field,
            gross,
            currency,
            ..
        }
        | Sale {
            field,
            gross,
            currency,
            ..
        } = &x.entry
        {
            let Some(value) = source.record.values.get(field) else {
                return Err(conflict());
            };
            let def = &self.version(x.version)?.definition;
            let actual = def
                .objects
                .iter()
                .find(|o| o.key == x.object)
                .and_then(|o| o.fields.iter().find(|f| f.key == *field));
            if !policy::source_money(
                identifier(field),
                actual.is_some_and(
                    |f| matches!(&f.field_type,super::FieldType::Money{currency:c} if c==currency),
                ),
                value["currency"] == *currency,
                value["minor"].as_str().and_then(|s| s.parse::<u64>().ok()) == Some(*gross),
            ) {
                return Err(Failure::Conflict("journal_source"));
            }
        }
        Ok(())
    }
    // verus-boundary 906fd6a9aeab698dc33edd961944cd408254195d2522be883999c89d45728bd8 Guards settlement-controlled sources and payout vouchers at the public journal entry point.
    pub(super) fn adjust_journal(
        &mut self,
        subject: &str,
        membership: &str,
        c: JournalCommand,
        at: u64,
    ) -> Outcome<Receipt> {
        if let JournalAction::Prepare { input } = &c.action {
            if matches!(input.entry, Payout { .. }) || self.payment_guard(input) {
                return Err(Failure::Conflict("bank_evidence_required"));
            }
        }
        self.record_journal(subject, membership, c, at)
    }
    // verus-boundary bb571ebe64afb467e9654243c26a69b0dcda64e48c643b16747518a71fc7ea1f Collects year, stamp and ledger indexes for journal_unique, journal_decision, journal_final and month_closable in a revision-scoped mutation.
    pub(super) fn record_journal(
        &mut self,
        subject: &str,
        membership: &str,
        c: JournalCommand,
        at: u64,
    ) -> Outcome<Receipt> {
        let revision = policy::next_revision(self.revision, c.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let year = c.year;
        if !(1000..=9999).contains(&year) {
            return Err(conflict());
        }
        let stamp = |role, amount| -> Outcome<JournalStamp> {
            let (edition, chain) = self.annual_duty(
                subject,
                membership,
                AnnualDuty {
                    action: "journal",
                    year,
                    role: Some(role),
                    amount,
                    at,
                },
            )?;
            if edition != c.edition {
                return Err(Failure::Conflict("journal_charter"));
            }
            Ok(JournalStamp {
                revision,
                edition,
                subject: subject.into(),
                at,
                chain,
            })
        };
        self.annual_duty(
            subject,
            membership,
            AnnualDuty {
                action: "journal",
                year,
                role: None,
                amount: 0,
                at,
            },
        )?;
        let index = self.journals.iter().position(|j| j.year == year);
        let mut book = index
            .map(|i| self.journals[i].clone())
            .unwrap_or(FiscalJournal {
                year,
                ..Default::default()
            });
        let mut version = revision;
        match c.action {
            JournalAction::Configure { settings } => {
                let stamp = stamp(DutyRole::Review, 0)?;
                settings.validate_settings()?;
                let consistent = book.charts.iter().all(|prior| {
                    prior.settings.codes().iter().enumerate().all(|(i, old)| {
                        settings
                            .codes()
                            .iter()
                            .enumerate()
                            .all(|(j, new)| i == j || old != new)
                    })
                });
                if !policy::chart_change(
                    book.charts
                        .first()
                        .is_none_or(|s| s.settings.currency == settings.currency),
                    consistent,
                    book.vouchers
                        .iter()
                        .all(|v| v.posted.is_some() || v.rejected.is_some()),
                ) {
                    return Err(conflict());
                }
                book.charts.push(JournalChart { stamp, settings })
            }
            JournalAction::Prepare { input } => {
                stamp(DutyRole::Handle, 0)?;
                self.verify_origin(&input)?;
                let mut events = true;
                let mut evidence = true;
                let mut free = true;
                for journal in &self.journals {
                    for v in &journal.vouchers {
                        events &= v.input.event != input.event;
                        if v.rejected.is_some() {
                            continue;
                        }
                        evidence &= v.input.evidence != input.evidence;
                        if let (Charge { document: a, .. }, Charge { document: b, .. }) =
                            (&input.entry, &v.input.entry)
                        {
                            evidence &= a != b;
                        }
                        if v.input.instance == input.instance
                            && (v.posted.is_none() || journal.year != year)
                        {
                            free = false
                        }
                    }
                }
                if !policy::journal_unique(events, evidence, free) {
                    return Err(Failure::Conflict("journal_duplicate"));
                }
                let lines = book.build_lines(&input)?;
                let prepared = stamp(DutyRole::Handle, journal_total(&lines)?)?;
                book.vouchers.push(Voucher {
                    prepared,
                    approval: None,
                    assessment: None,
                    posted: None,
                    rejected: None,
                    review: None,
                    input,
                    lines,
                });
            }
            JournalAction::Decide {
                voucher,
                accept,
                evidence,
            } => {
                let i = book
                    .vouchers
                    .iter()
                    .position(|v| v.id() == voucher)
                    .ok_or(Failure::Missing)?;
                let v = &book.vouchers[i];
                let review = self
                    .governance
                    .effective(at)
                    .and_then(|e| e.charter.controls.as_ref())
                    .and_then(|p| p.rules.iter().find(|r| r.action == "journal"))
                    .is_some_and(|r| r.review);
                let approver = stamp(
                    if v.approval.is_some() {
                        DutyRole::Review
                    } else {
                        DutyRole::Approve
                    },
                    journal_total(&v.lines)?,
                )?;
                let separate = approver.chain.iter().all(|g| {
                    v.prepared
                        .chain
                        .iter()
                        .chain(v.approval.iter().flat_map(|a| a.chain.iter()))
                        .all(|p| policy::duty_distinct(g.subject == p.subject, false))
                });
                let current = std::iter::once(&v.prepared)
                    .chain(v.approval.iter())
                    .all(|step| {
                        step.edition == approver.edition
                            && step
                                .chain
                                .iter()
                                .all(|g| policy::duty_path_time(g.from, g.until, at))
                            && !self.controls.halted("journal", Some(&step.subject))
                    });
                if !check_text(&evidence)
                    || !policy::journal_decision(
                        separate,
                        v.posted.is_none() && v.rejected.is_none(),
                        !accept || book.build_lines(&v.input)? == v.lines,
                        !accept || current,
                    )
                {
                    return Err(conflict());
                }
                if accept {
                    self.verify_origin(&v.input)?;
                }
                version = voucher;
                let v = &mut book.vouchers[i];
                if accept && !policy::journal_final(accept, review, v.approval.is_some()) {
                    v.approval = Some(approver);
                    v.assessment = Some(evidence)
                } else {
                    if accept {
                        v.posted = Some(approver)
                    } else {
                        v.rejected = Some(approver)
                    }
                    v.review = Some(evidence);
                }
            }
            JournalAction::Close { month, evidence } => {
                let stamp = stamp(DutyRole::Review, 0)?;
                if self.bank_pending(year, month) {
                    return Err(Failure::Conflict("bank_unsettled"));
                }
                if !policy::month_closable(
                    !book.charts.is_empty(),
                    check_text(&evidence),
                    policy::period_open(month, book.closed.last().map_or(0, |x| x.month)),
                    book.vouchers.iter().any(|v| {
                        v.input.month <= month && v.posted.is_none() && v.rejected.is_none()
                    }),
                ) {
                    return Err(Failure::Conflict("journal_period"));
                }
                for v in book
                    .active_entries()
                    .filter(|v| matches!(v.input.entry, Sale { .. }) && v.input.month <= month)
                {
                    let d = book.schedule(v.id())?;
                    if !policy::schedule_complete(d.fulfilled, d.periods, month + 1 - v.input.month)
                    {
                        return Err(Failure::Conflict("delivery_period"));
                    }
                }
                book.closed.push(ClosedMonth {
                    stamp,
                    month,
                    evidence,
                })
            }
        }
        book.trial_balance()?;
        if let Some(i) = index {
            self.journals[i] = book
        } else {
            self.journals.push(book)
        }
        self.revision = revision;
        Ok(Receipt {
            version,
            revision,
            instance: None,
        })
    }
}

#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/accounting",operation_id="getOrbitAccounting",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=AccountingView),(status=401,description="Sign in"),(status=403,description="No journal mandate"),(status=404,description="No membership"),(status=503,description="Unconfirmed")))]
// verus-boundary 9cf11dbccf8e6967e0d214ff291db49e7df33d43085c4ed8323ec5d7e04d6391 Serializes only the authorized yearly journal, posted trial and contract balances.
pub(super) async fn accounting_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<Json<AccountingView>> {
    let m = annual_member(&a, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or(Failure::Auth(crate::invalid("missing_year")))?;
    let w = ledger(&a, &m).load().await?;
    let (edition, _) = w.annual_duty(
        &m.subject,
        &m.role,
        AnnualDuty {
            action: "journal",
            year,
            role: None,
            amount: 0,
            at: now(),
        },
    )?;
    let journal = w
        .journals
        .into_iter()
        .find(|j| j.year == year)
        .unwrap_or(FiscalJournal {
            year,
            ..Default::default()
        });
    let (trial, debit, credit) = journal.trial_balance()?;
    let deferred = journal
        .active_entries()
        .filter(|v| matches!(v.input.entry, Sale { .. }))
        .map(|v| journal.schedule(v.id()))
        .collect::<Outcome<_>>()?;
    Ok(Json(AccountingView {
        issuer: m.issuer,
        organization_id: m.organization_id,
        subject: m.subject,
        edition,
        year,
        revision: w.revision,
        journal,
        trial,
        deferred,
        debit,
        credit,
        compliance_verified: false,
        external_evidence_verified: false,
    }))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/accounting",operation_id="commitOrbitAccounting",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=JournalCommand,
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="No mandate"),(status=404,description="Unknown origin"),(status=409,description="Source, role, period or balance conflict"),(status=422,description="Invalid journal command"),(status=503,description="Unconfirmed")))]
// verus-boundary 2ff8b0308110f225f5539b6b396ed5399dbd4d90548b6e3df3809e032d7764da Authenticates and decodes one personal journal operation for a MongoDB revision CAS.
pub(super) async fn accounting_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd = parse::<JournalCommand>(&h, &b)?;
    let data = serde_json::to_vec(&cmd).map_err(|_| Failure::Unavailable)?;
    let basis = super::consulting_amount(&a, &m, &cmd).await?;
    let year = cmd.year;
    let validation = match &cmd.action {
        JournalAction::Prepare { input }
            if input.object == "consulting" && matches!(input.entry, Sale { .. }) =>
        {
            Some(true)
        }
        JournalAction::Decide { accept: true, .. } => Some(false),
        _ => None,
    };
    ledger(&a, &m)
        .transact(request_key(&h)?, &data, |w| {
            let result = w.adjust_journal(&m.subject, &m.role, cmd, now())?;
            if let Some(preparing) = validation {
                super::check_consulting(w, year, result.version, preparing, basis)?;
            }
            Ok(result)
        })
        .await
        .map(Json)
}

impl super::FacilityRecords {
    // verus-boundary 34877ab8231929266dc52dc473c814b06e8ff2bc462c5e08070bc31662f6094f A production read cannot confer journal authority. Report only this instance's posted, non-reversed obligation, never a bank confirmation.
    pub(crate) fn order_posting(
        &self,
        m: &crate::companies::CompanyMember,
        year: u32,
        instance: &str,
    ) -> crate::Result<Option<Deferral>> {
        let w = &self.0;
        if w.annual_duty(
            &m.subject,
            &m.role,
            AnnualDuty {
                action: "journal",
                year,
                role: None,
                amount: 0,
                at: now(),
            },
        )
        .is_err()
        {
            return Ok(None);
        }
        let Some(j) = w.journals.iter().find(|j| j.year == year) else {
            return Ok(None);
        };
        let Some(v) = j.active_entries().find(|v| {
            v.input.instance == instance
                && v.input.object == "fulfillment"
                && matches!(&v.input.entry, Sale {field,discount:0,..} if field=="order_total")
        }) else {
            return Ok(None);
        };
        j.schedule(v.id())
            .map(Some)
            .map_err(|_| crate::ApiError(crate::StatusCode::CONFLICT, "journal_conflict"))
    }
}

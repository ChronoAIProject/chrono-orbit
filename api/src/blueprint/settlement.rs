//! Synthetic transfers are isolated from manual applications. Neither can issue a real payment.
use super::{
    accounting::check_text, annual_member, ledger, parse, policy, request_key, AnnualDuty, App,
    Bytes, DutyRole, Failure, FiscalJournal, FiscalYear, HeaderMap, JournalAction, JournalCommand,
    JournalEvent, JournalInput, JournalStamp, Json, Ledger, Method, Outcome, Path, Receipt, State,
    Workspace,
};
use crate::identity::now;
use chrono::{DateTime, NaiveDate};
use mongodb::bson::{self, doc, Document};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChargeCodes {
    pub payable: String,
    pub supplier: String,
    pub reimbursement: String,
    pub incentive: String,
    pub wages: String,
    pub payroll_policy: String,
    pub incentive_policy: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PaymentReview {
    pub stamp: JournalStamp,
    pub evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PayOrder {
    pub maker: JournalStamp,
    pub invoice: i64,
    pub due: String,
    pub party: String,
    pub account: String,
    pub amount: u64,
    pub currency: String,
    pub inbound: bool,
    pub route: BankRoute,
    pub approval: Option<PaymentReview>,
    pub review_required: bool,
    pub review: Option<PaymentReview>,
    pub simulation_review: Option<JournalStamp>,
    pub sent: Option<JournalStamp>,
    pub sent_month: Option<u32>,
    pub checked: Option<JournalStamp>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StatementInput {
    pub reference: String,
    pub order: i64,
    pub currency: String,
    pub party: String,
    pub account: String,
    pub amount: u64,
    pub month: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BankLine {
    pub data: StatementInput,
    pub kind: BankKind,
    pub original: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Movement {
    pub imported: JournalStamp,
    pub line: BankLine,
    pub voucher: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SettlementBook {
    pub year: u32,
    pub orders: Vec<PayOrder>,
    pub statements: Vec<Movement>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DueItem {
    pub order: i64,
    pub state: String,
    pub open: u64,
    pub days: u64,
    pub collection: bool,
    pub expected_in: u64,
    pub expected_out: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SettlementView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub revision: i64,
    pub edition: i64,
    pub as_of: String,
    pub book: SettlementBook,
    pub aging: Vec<DueItem>,
    pub unmatched: Vec<String>,
    pub payments_enabled: bool,
    pub differences: Vec<StatementComparison>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StatementComparison {
    pub reference: String,
    pub status: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SettlementCommand {
    pub year: u32,
    pub edition: i64,
    pub expected_revision: i64,
    pub action: SettlementAction,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum SettlementAction {
    Request {
        invoice: i64,
        due: String,
        party: String,
        account: String,
        route: BankRoute,
    },
    Approve {
        order: i64,
        party: String,
        account: String,
        evidence: String,
    },
    Send {
        order: i64,
        party: String,
        account: String,
        month: u32,
    },
    Probe {
        order: i64,
    },
    Import {
        line: StatementInput,
    },
    Apply {
        reference: String,
    },
}

#[derive(Clone, Debug, Copy, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChargeKind {
    Supplier,
    Expense,
    Payroll,
    Incentive,
}

#[derive(Clone, Debug, Copy, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BankRoute {
    Application,
    SyntheticDebit,
    SyntheticBounce,
    SyntheticRefund,
}

#[derive(Clone, Debug, Copy, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BankKind {
    Credit,
    Debit,
    Bounce,
    Refund,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct BankProof {
    pub(super) order: PayOrder,
    pub(super) lines: Vec<BankLine>,
}

// verus-boundary 885aaa9acbe1f7cb7d8e8a8253e19b0bef02d7dc73d403a0979899db86122886 Maps an unverifiable payment or match to a stable HTTP conflict.
fn pending() -> Failure {
    Failure::Conflict("settlement_pending")
}
// verus-boundary 7d16147998ab39ab2689925aadc238da39ff8c828320c36aaf8ba859af8bd9a8 Compares the two retained authorization paths using duty_distinct for every pair of principals.
pub(super) fn independent(a: &JournalStamp, b: &JournalStamp) -> bool {
    a.chain.iter().all(|x| {
        b.chain
            .iter()
            .all(|y| policy::duty_distinct(x.subject == y.subject, false))
    })
}
// verus-boundary 56c1aa2a8f8d8ac6de81b5173ff83e4d3f772ee60406d363bce8264809d90274 Compares the original beneficiary and account aliases byte for byte for pay_approval and pay_dispatch.
fn matches_account(p: &PayOrder, party: &str, account: &str) -> bool {
    p.party == party && p.account == account
}
impl SettlementBook {
    // verus-boundary 544381429d7b18967793705cbe1dce3785798c1983e061bbffa86460a88b457b Indexes this fiscal year's retained requests by their original workspace revision.
    fn position_of(&self, id: i64) -> Outcome<usize> {
        self.orders
            .iter()
            .position(|p| p.maker.revision == id)
            .ok_or(Failure::Missing)
    }
    // verus-boundary 3fb5bdc402cb4d5266032cd4af8a98dfd2537c1476dd315e7a0e84486e449ac5 Looks up the posting stamp on the exact journal voucher retained with this line.
    fn paid(&self, j: &FiscalJournal, m: &Movement) -> bool {
        j.vouchers
            .iter()
            .any(|v| Some(v.id()) == m.voucher && v.posted.is_some())
    }
    // verus-boundary 95e7e54425903dc1c067914a0f7eb724f840a73135c2b7a801369973c7f4f846 Extracts the retained order, statement and account facts for pay_match and adjustment.
    fn match_order(&self, m: &Movement) -> Option<&PayOrder> {
        let line = &m.line.data;
        let order = self
            .orders
            .iter()
            .find(|x| x.maker.revision == line.order)?;
        let credit = m.line.kind == BankKind::Credit;
        if policy::pay_match(
            order.invoice > 0 && line.order < m.imported.revision,
            if credit {
                policy::adjustment(line.amount, order.amount)
            } else {
                line.amount == order.amount
            },
            matches_account(order, &line.party, &line.account),
            credit == order.inbound,
            order.currency == line.currency,
            credit || order.checked.is_some(),
        ) {
            Some(order)
        } else {
            None
        }
    }
    // verus-boundary a939568b8ced298325a74f666e4f4e84b8d6eef3dfbc8cb91f74e7d383d3f0ac Collects voucher, return and receivable facts for statement_status and maps its code to the public difference label.
    fn compare_line(&self, j: &FiscalJournal, m: &Movement) -> Outcome<&'static str> {
        let order = self.match_order(m);
        let voucher = m
            .voucher
            .map(|id| j.vouchers.iter().find(|v| v.id() == id).ok_or_else(pending))
            .transpose()?;
        let excess = match order {
            Some(p) if p.inbound && voucher.is_none_or(|v| v.posted.is_none()) => {
                m.line.data.amount > j.schedule(p.invoice)?.receivable
            }
            _ => false,
        };
        let missing_debit = m.line.original.as_ref().is_some_and(|key| {
            !self
                .statements
                .iter()
                .any(|x| &x.line.data.reference == key && self.paid(j, x))
        });
        let status = policy::statement_status(
            order.is_some(),
            voucher.is_some_and(|v| v.posted.is_some()),
            voucher.is_some_and(|v| v.rejected.is_none()),
            excess,
            missing_debit,
            voucher.is_some(),
        );
        Ok([
            "unmatched",
            "posted",
            "posting",
            "excess",
            "awaitDebit",
            "rejected",
            "ready",
        ][status])
    }
    // verus-boundary 1a2ae1053a86e30da1bd26efc9a80e7070d926fd5c3f00e670e5309b22a7d698 Folds posted lines by order using remaining_due, cash_forecast and cash_due with calendar dates and ledger comparison.
    pub(super) fn balances(&self, j: &FiscalJournal, today: NaiveDate) -> Outcome<Vec<DueItem>> {
        let mut rows = vec![];
        for p in &self.orders {
            let mut open = p.amount;
            let mut state = if p.inbound {
                "due"
            } else if p.checked.is_some() {
                "bankConfirmed"
            } else if p.sent.is_some() {
                "sent"
            } else if p.approval.is_some() && p.review_required && p.review.is_none() {
                "awaitReview"
            } else if p.approval.is_some() {
                "approved"
            } else {
                "requested"
            };
            let mut exception = false;
            let mut reversing = false;
            for m in self
                .statements
                .iter()
                .filter(|m| m.line.data.order == p.maker.revision)
            {
                let status = self.compare_line(j, m)?;
                if status != "posted" {
                    exception |= matches!(status, "unmatched" | "excess");
                    reversing |= matches!(m.line.kind, BankKind::Refund | BankKind::Bounce);
                    continue;
                }
                match m.line.kind {
                    BankKind::Credit | BankKind::Debit => {
                        open =
                            policy::remaining_due(open, m.line.data.amount).ok_or_else(pending)?;
                        state = if open == 0 { "cleared" } else { "partial" }
                    }
                    BankKind::Refund | BankKind::Bounce => {
                        if open != 0 {
                            return Err(pending());
                        }
                        open = p.amount;
                        state = if m.line.kind == BankKind::Refund {
                            "refunded"
                        } else {
                            "bounced"
                        }
                    }
                }
            }
            if p.inbound && j.schedule(p.invoice)?.receivable != open {
                exception = true
            }
            let (awaiting, expected_in, expected_out) =
                policy::cash_forecast(p.inbound, open, reversing, p.amount);
            if awaiting {
                state = "reversalPending"
            }
            if exception {
                state = "disputed"
            }
            let due = NaiveDate::parse_from_str(&p.due, "%Y-%m-%d").map_err(|_| pending())?;
            let days = (today - due).num_days().max(0) as u64;
            rows.push(DueItem {
                order: p.maker.revision,
                open,
                days: if open == 0 { 0 } else { days },
                state: state.into(),
                collection: policy::cash_due(open, days > 0, exception) && p.inbound,
                expected_in,
                expected_out,
            })
        }
        Ok(rows)
    }
}

impl Workspace {
    // verus-boundary 6ce894ab0ebaa34969d12d36b7eae1df420fe39303318ec6c89f9ed85319d767 Looks up settlement-controlled source instances before accepting a manual journal adjustment.
    pub(super) fn payment_guard(&self, input: &JournalInput) -> bool {
        if matches!(
            input.entry,
            JournalEvent::Sale { .. } | JournalEvent::Charge { .. } | JournalEvent::Deliver { .. }
        ) {
            return false;
        }
        self.settlements.iter().flat_map(|b| &b.orders).any(|p| {
            self.journals
                .iter()
                .flat_map(|j| &j.vouchers)
                .any(|v| v.id() == p.invoice && v.input.instance == input.instance)
        })
    }
    // verus-boundary 70dff475b59d46c8550756f5cb328a590c3d54a57e6937ccfb5d58e3a42e02dc Checks retained intent, statement and posting stamps through the requested closing month.
    pub(super) fn bank_pending(&self, year: u32, month: u32) -> bool {
        let Some(book) = self.settlements.iter().find(|j| j.year == year) else {
            return false;
        };
        let Some(j) = self.journals.iter().find(|j| j.year == year) else {
            return true;
        };
        book.orders
            .iter()
            .any(|p| p.sent_month.is_some_and(|m| m <= month) && p.checked.is_none())
            || book
                .statements
                .iter()
                .any(|m| m.line.data.month <= month && !book.paid(j, m))
    }
    // verus-boundary 3fbcc3b69d6071043bd72b98b190fc2c1dcd74fcbcfb9a3aa7b2c778017f8037 Binds the current charter and tenant journal to pay_request, pay_approval, journal_final, pay_dispatch, effect_proof and pay_clear within one workspace revision.
    pub(super) fn settle(
        &mut self,
        actor: &str,
        role: &str,
        c: SettlementCommand,
        at: u64,
        proof: Option<BankProof>,
    ) -> Outcome<Receipt> {
        let rev = policy::next_revision(self.revision, c.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let year = c.year;
        let stamp = |action, kind, amount| -> Outcome<JournalStamp> {
            let (edition, chain) = self.annual_duty(
                actor,
                role,
                AnnualDuty {
                    action,
                    year,
                    role: Some(kind),
                    amount,
                    at,
                },
            )?;
            if edition != c.edition {
                return Err(pending());
            }
            Ok(JournalStamp {
                revision: rev,
                edition,
                chain,
                subject: actor.into(),
                at,
            })
        };
        self.annual_duty(
            actor,
            role,
            AnnualDuty {
                action: "settlement",
                year,
                role: None,
                amount: 0,
                at,
            },
        )?;
        let j = self
            .journals
            .iter()
            .find(|j| j.year == year)
            .ok_or_else(pending)?;
        let source = |id: i64| {
            j.active_entries()
                .find(|v| v.id() == id)
                .ok_or_else(pending)
        };
        let index = self.settlements.iter().position(|b| b.year == year);
        let mut book = index
            .map(|i| self.settlements[i].clone())
            .unwrap_or(SettlementBook {
                year,
                ..Default::default()
            });
        let mut version = rev;
        let mut record = None;
        let requires_review = |action: &str| {
            self.governance
                .effective(at)
                .and_then(|e| e.charter.controls.as_ref())
                .and_then(|p| p.rules.iter().find(|r| r.action == action))
                .is_some_and(|r| r.review)
        };
        match c.action {
            SettlementAction::Request {
                invoice,
                due,
                party,
                account,
                route,
            } => {
                let origin = source(invoice)?;
                let s = j.settings(origin.input.chart)?;
                let (inbound, amount, legal) = match &origin.input.entry {
                    JournalEvent::Sale { prepaid: false, .. }
                        if route == BankRoute::Application =>
                    {
                        (true, j.schedule(invoice)?.receivable, true)
                    }
                    JournalEvent::Charge {
                        category,
                        beneficiary,
                        account: approved,
                        gross,
                        ..
                    } => (
                        false,
                        *gross,
                        party == *beneficiary
                            && account == *approved
                            && (*category != ChargeKind::Payroll
                                || route == BankRoute::Application),
                    ),
                    _ => return Err(pending()),
                };
                if !policy::pay_request(
                    amount > 0
                        && !j.vouchers.iter().any(|v| {
                            v.input.instance == origin.input.instance
                                && v.posted.is_none()
                                && v.rejected.is_none()
                        }),
                    !book.orders.iter().any(|p| p.invoice == invoice),
                    inbound,
                    check_text(&party)
                        && check_text(&account)
                        && NaiveDate::parse_from_str(&due, "%Y-%m-%d").is_ok(),
                    legal,
                ) {
                    return Err(pending());
                }
                let maker = stamp("settlement", DutyRole::Handle, amount)?;
                book.orders.push(PayOrder {
                    maker,
                    invoice,
                    due,
                    party,
                    account,
                    amount,
                    currency: s.currency.clone(),
                    inbound,
                    route,
                    approval: None,
                    review_required: !inbound
                        && (requires_review("settlement")
                            || (route != BankRoute::Application
                                && requires_review("simulate_bank"))),
                    review: None,
                    simulation_review: None,
                    sent: None,
                    sent_month: None,
                    checked: None,
                })
            }
            SettlementAction::Approve {
                order,
                party,
                account,
                evidence,
            } => {
                let i = book.position_of(order)?;
                let p = &mut book.orders[i];
                let origin = source(p.invoice)?;
                let extra = p.approval.is_some();
                let signed = stamp(
                    "settlement",
                    if extra {
                        DutyRole::Review
                    } else {
                        DutyRole::Approve
                    },
                    p.amount,
                )?;
                let simulation_review = (extra
                    && p.route != BankRoute::Application
                    && requires_review("simulate_bank"))
                .then(|| stamp("simulate_bank", DutyRole::Review, p.amount))
                .transpose()?;
                let separate = std::iter::once(&signed).chain(&simulation_review).all(|s| {
                    independent(s, &p.maker)
                        && independent(s, &origin.prepared)
                        && p.approval.as_ref().is_none_or(|a| independent(s, &a.stamp))
                });
                if !policy::pay_approval(
                    signed.edition == p.maker.edition,
                    separate,
                    matches_account(p, &party, &account),
                    !p.inbound && (!extra || (p.review_required && p.review.is_none())),
                    check_text(&evidence),
                ) {
                    return Err(pending());
                }
                let decision = Some(PaymentReview {
                    stamp: signed,
                    evidence,
                });
                if extra {
                    p.review = decision;
                    p.simulation_review = simulation_review
                } else {
                    p.approval = decision
                }
                version = order
            }
            SettlementAction::Send {
                order,
                party,
                account,
                month,
            } => {
                let i = book.position_of(order)?;
                let p = &mut book.orders[i];
                let origin = source(p.invoice)?;
                let approval = p.approval.as_ref().ok_or_else(pending)?;
                let live = [&p.maker, &approval.stamp]
                    .into_iter()
                    .chain(p.review.iter().map(|r| &r.stamp))
                    .chain(&p.simulation_review)
                    .all(|s| {
                        s.edition == c.edition
                            && s.chain.iter().all(|a| {
                                policy::duty_path_time(a.from, a.until, at)
                                    && !self.controls.halted(&a.need.scope, Some(&s.subject))
                            })
                    });
                if !policy::pay_dispatch(
                    p.maker.subject == actor
                        && policy::journal_final(true, p.review_required, p.review.is_some()),
                    matches_account(p, &party, &account),
                    live && policy::period_open(month, j.closed.last().map_or(0, |x| x.month))
                        && month >= origin.input.month,
                    p.route != BankRoute::Application,
                    matches!(
                        origin.input.entry,
                        JournalEvent::Charge {
                            category: ChargeKind::Payroll,
                            ..
                        }
                    ),
                    p.sent.is_some(),
                ) {
                    return Err(pending());
                }
                stamp("settlement", DutyRole::Handle, p.amount)?;
                p.sent_month = Some(month);
                p.sent = Some(stamp("simulate_bank", DutyRole::Handle, p.amount)?);
                version = order;
            }
            SettlementAction::Probe { order } => {
                let i = book.position_of(order)?;
                let p = &mut book.orders[i];
                let checker = stamp("settlement", DutyRole::Review, p.amount)?;
                let result = proof.ok_or_else(pending)?;
                if !policy::effect_proof(
                    p.sent.is_some() && p.checked.is_none(),
                    p.maker.revision == result.order.maker.revision,
                    *p == result.order,
                    independent(&checker, &p.maker)
                        && independent(&checker, &p.approval.as_ref().ok_or_else(pending)?.stamp),
                    result.lines == p.simulated_lines()?,
                ) {
                    return Err(pending());
                }
                p.checked = Some(checker.clone());
                for line in result.lines {
                    book.statements.push(Movement {
                        imported: checker.clone(),
                        line,
                        voucher: None,
                    })
                }
                version = order
            }
            SettlementAction::Import { line } => {
                let maker = stamp("settlement", DutyRole::Handle, line.amount)?;
                if ![&line.reference, &line.party, &line.account]
                    .iter()
                    .all(|s| check_text(s))
                    || line.reference.starts_with("bank:")
                    || !policy::safe_minor(line.amount)
                    || line.amount == 0
                    || !policy::currency_code(
                        line.currency.len(),
                        line.currency.bytes().all(|b| b.is_ascii_uppercase()),
                    )
                    || !policy::period_open(line.month, j.closed.last().map_or(0, |x| x.month))
                {
                    return Err(pending());
                }
                if self
                    .settlements
                    .iter()
                    .flat_map(|b| &b.statements)
                    .any(|s| s.line.data.reference == line.reference)
                {
                    return Err(Failure::Conflict("duplicate_statement"));
                }
                book.statements.push(Movement {
                    imported: maker,
                    line: BankLine {
                        data: line,
                        kind: BankKind::Credit,
                        original: None,
                    },
                    voucher: None,
                })
            }
            SettlementAction::Apply { reference } => {
                let i = book
                    .statements
                    .iter()
                    .position(|m| m.line.data.reference == reference)
                    .ok_or(Failure::Missing)?;
                let m = &book.statements[i];
                let p = book.match_order(m).ok_or_else(pending)?;
                let handler = stamp("settlement", DutyRole::Handle, m.line.data.amount)?;
                let prior = m
                    .voucher
                    .and_then(|id| j.vouchers.iter().find(|v| v.id() == id));
                let incoming = m.line.kind == BankKind::Credit;
                if !policy::pay_clear(
                    incoming || p.checked.is_some(),
                    if incoming {
                        handler.subject == m.imported.subject
                    } else {
                        handler.subject == p.maker.subject
                    },
                    j.trial_balance().is_ok(),
                    prior.is_some_and(|v| v.rejected.is_none()),
                ) {
                    return Err(pending());
                }
                let origin = source(p.invoice)?;
                let entry = match m.line.kind {
                    BankKind::Credit => JournalEvent::Collect {
                        sale: p.invoice,
                        amount: m.line.data.amount,
                    },
                    BankKind::Debit => JournalEvent::Payout {
                        charge: p.invoice,
                        amount: p.amount,
                    },
                    BankKind::Refund | BankKind::Bounce => {
                        let original = book
                            .statements
                            .iter()
                            .find(|x| {
                                Some(&x.line.data.reference) == m.line.original.as_ref()
                                    && x.line.data.order == p.maker.revision
                                    && book.paid(j, x)
                            })
                            .and_then(|x| x.voucher)
                            .ok_or_else(pending)?;
                        JournalEvent::Reverse { original }
                    }
                };
                record = Some(JournalInput {
                    entry,
                    event: format!("bank-{rev}"),
                    evidence: reference,
                    month: m.line.data.month,
                    intercompany: None,
                    ..origin.input.clone()
                });
                book.statements[i].voucher = Some(rev);
            }
        }
        if let Some(input) = record {
            self.record_journal(
                actor,
                role,
                JournalCommand {
                    year,
                    expected_revision: c.expected_revision,
                    edition: c.edition,
                    action: JournalAction::Prepare { input },
                },
                at,
            )?;
        }
        if let Some(i) = index {
            self.settlements[i] = book
        } else {
            self.settlements.push(book)
        }
        self.revision = rev;
        Ok(Receipt {
            revision: rev,
            version,
            instance: None,
        })
    }
}

impl PayOrder {
    // verus-boundary 65f53024c2406ba3bd9d776955d17386aa64088ce47341b1085145489e7b208e Serializes the explicit synthetic route as exact debit and optional linked return records. No external transfers.
    pub(super) fn simulated_lines(&self) -> Outcome<Vec<BankLine>> {
        let month = self.sent_month.ok_or_else(pending)?;
        let original = format!("bank:{}:debit", self.maker.revision);
        let data = StatementInput {
            month,
            reference: original.clone(),
            amount: self.amount,
            currency: self.currency.clone(),
            party: self.party.clone(),
            account: self.account.clone(),
            order: self.maker.revision,
        };
        let mut rows = vec![BankLine {
            data: data.clone(),
            kind: BankKind::Debit,
            original: None,
        }];
        let kind = match self.route {
            BankRoute::SyntheticDebit => return Ok(rows),
            BankRoute::SyntheticRefund => BankKind::Refund,
            BankRoute::SyntheticBounce => BankKind::Bounce,
            BankRoute::Application => return Err(pending()),
        };
        rows.push(BankLine {
            data: StatementInput {
                reference: format!("bank:{}:return", self.maker.revision),
                ..data
            },
            kind,
            original: Some(original),
        });
        Ok(rows)
    }
}
impl Ledger<'_> {
    // verus-boundary defc35de21a228e7ee1525ac667253c410d4cf4d7b004d2fe98317173b959b89 Encodes the authenticated issuer, tenant and original request into the MongoDB unique key.
    fn bank_key(&self, order: i64) -> Document {
        doc! {"issuer":self.issuer,"organization":self.organization,"order":order}
    }
    // verus-boundary 936e6050bd3311c063a871b9a5d4d6e4cab637c9488c7533023262327026bea5 Joins the synthetic debit to the current ledger and lifecycle guards before writing its independent bank receipt.
    pub(super) async fn simulate_bank(&self, id: i64, revision: i64) -> Outcome<()> {
        let w = self.load().await?;
        self.insert_simulated("orbitSyntheticBank", true, w.revision, false, || {
            self.bank_record(&w, id, revision)
        })
        .await
    }

    // verus-boundary 72141b6b9e33f31789c285895814e56f9427009142583c4ed65a157df6e1458a Map the original send revision, live approval chain and clock to effect_send and encode the exact scoped statement.
    fn bank_record(&self, w: &Workspace, id: i64, revision: i64) -> Outcome<Document> {
        let p = w
            .settlements
            .iter()
            .flat_map(|b| &b.orders)
            .find(|p| p.maker.revision == id)
            .ok_or(Failure::Missing)?;
        let sent = p.sent.as_ref().ok_or_else(pending)?;
        let at = now();
        let live = w
            .governance
            .effective(at)
            .is_some_and(|e| e.version == sent.edition)
            && [
                &p.maker,
                &p.approval.as_ref().ok_or_else(pending)?.stamp,
                sent,
            ]
            .into_iter()
            .chain(p.review.iter().map(|r| &r.stamp))
            .chain(&p.simulation_review)
            .all(|step| {
                step.chain.iter().all(|g| {
                    policy::duty_path_time(g.from, g.until, at)
                        && !w.controls.halted(&g.need.scope, Some(&step.subject))
                })
            });
        if !policy::effect_send(
            sent.subject == self.author && sent.revision == revision,
            live,
            p.checked.is_some(),
            true,
            true,
            false,
        ) {
            return Err(pending());
        }
        let mut record = bson::serialize_to_document(&BankProof {
            order: p.clone(),
            lines: p.simulated_lines()?,
        })
        .map_err(|_| Failure::Unavailable)?;
        record.insert("_id", self.bank_key(id));
        Ok(record)
    }
    // verus-boundary 4ff272163d015bb4b3c1d611a2627d6d344008b66a5c78f2226aa298fa3d3f44 Reads the original tenant-scoped synthetic bank document for effect_proof comparison.
    pub(super) async fn bank_proof(&self, id: i64) -> Outcome<Option<BankProof>> {
        let Some(mut row) = self
            .store
            .durable_collection("orbitSyntheticBank")
            .find_one(doc! {"_id":self.bank_key(id)})
            .await?
        else {
            return Ok(None);
        };
        row.remove("_id");
        let proof: BankProof =
            bson::deserialize_from_document(row).map_err(|_| Failure::Unavailable)?;
        Ok(Some(proof))
    }
}

#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/settlements",operation_id="getOrbitSettlements",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=SettlementView),(status=401,description="Sign in"),(status=403,description="No mandate"),(status=404,description="Unknown organization"),(status=503,description="Unconfirmed")))]
// verus-boundary e5bb4df5eb9f1ab6e58cd960910da0819f840aa9c9cf3687e5a2db4efcea388d Serializes the scoped journal, aging and statement comparisons as of the server UTC date.
pub(super) async fn settlement_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<Json<SettlementView>> {
    let m = annual_member(&a, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or(Failure::Auth(crate::invalid("missing_year")))?;
    let w = ledger(&a, &m).load().await?;
    let at = now();
    let (edition, _) = w.annual_duty(
        &m.subject,
        &m.role,
        AnnualDuty {
            action: "settlement",
            year,
            role: None,
            amount: 0,
            at,
        },
    )?;
    let book = w
        .settlements
        .into_iter()
        .find(|x| x.year == year)
        .unwrap_or(SettlementBook {
            year,
            ..Default::default()
        });
    let j = w
        .journals
        .into_iter()
        .find(|x| x.year == year)
        .unwrap_or(FiscalJournal {
            year,
            ..Default::default()
        });
    let today = DateTime::from_timestamp(at as i64, 0)
        .ok_or(Failure::Unavailable)?
        .date_naive();
    let aging = book.balances(&j, today)?;
    let mut differences = vec![];
    let mut unmatched = vec![];
    for m in &book.statements {
        let status = book.compare_line(&j, m)?;
        if status != "posted" {
            let reference = m.line.data.reference.clone();
            unmatched.push(reference.clone());
            differences.push(StatementComparison {
                reference,
                status: status.into(),
            });
        }
    }
    Ok(Json(SettlementView {
        issuer: m.issuer,
        organization_id: m.organization_id,
        subject: m.subject,
        edition,
        year,
        revision: w.revision,
        as_of: today.to_string(),
        book,
        aging,
        unmatched,
        payments_enabled: false,
        differences,
    }))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/settlements",operation_id="commitOrbitSettlements",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=SettlementCommand,
 responses((status=200,body=Receipt),(status=403,description="No mandate"),(status=404,description="Unknown source"),(status=409,description="Unmatched or pending"),(status=422,description="Malformed input"),(status=503,description="Unconfirmed")))]
// verus-boundary 747f1bd3e75e33549e0b902bda42e9846d3d963b62a0fb66e250672cd40aaf24 Verifies the current account, resolves original proof and dispatches only the confirmed fresh write.
pub(super) async fn settlement_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd = parse::<SettlementCommand>(&h, &b)?;
    let data = serde_json::to_vec(&cmd).map_err(|_| Failure::Unavailable)?;
    let db = ledger(&a, &m);
    let key = request_key(&h)?;
    // A receipt replay still requires the current year's scope before looking up bank evidence.
    db.load().await?.annual_duty(
        &m.subject,
        &m.role,
        AnnualDuty {
            action: "settlement",
            year: cmd.year,
            role: None,
            amount: 0,
            at: now(),
        },
    )?;
    let new_work = matches!(
        cmd.action,
        SettlementAction::Request { .. } | SettlementAction::Send { .. }
    );
    let proof = match cmd.action {
        SettlementAction::Probe { order } => db.bank_proof(order).await?,
        _ => None,
    };
    let mut send = None;
    let (receipt, fresh) = db
        .transact_fresh(key, &data, new_work, |w| {
            if let SettlementAction::Send { order, .. } = cmd.action {
                send = Some(order)
            }
            w.settle(&m.subject, &m.role, cmd, now(), proof)
        })
        .await?;
    // A fresh intent may transmit once. Receipt replay cannot transmit again.
    if let Some(id) = send.filter(|_| fresh) {
        if !matches!(db.operating(None).await, Ok(true))
            || db.simulate_bank(id, receipt.revision).await.is_err()
        {
            summer::tracing::warn!("synthetic bank status unknown, use original order inquiry")
        }
    }
    Ok(Json(receipt))
}

/// Only a matching outbound transfer can be evidence for a customer claim.
/// A bank "refund" in #47 returns the original debit to us.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RefundCheck {
    pub round: i64,
    pub payment: i64,
    pub approved: bool,
    pub confirmed: bool,
    pub posted: bool,
    pub reversed: bool,
    pub synthetic: bool,
    pub paid: bool,
}
impl Workspace {
    // verus-boundary 85fa70d7d4791889428609185a5a053853442571980f1c70fff6b1e720323031 Resolve the retained charge, current approval, bank line and posted voucher via #47 match_order and customer_paid. No account, grant or bank reference leaves finance.
    pub(super) fn check_refund(
        &self,
        id: i64,
        round: i64,
        party: &str,
        contract: &str,
        currency: &str,
        total: u64,
    ) -> Option<(u32, RefundCheck)> {
        let (book, p) = self.settlements.iter().find_map(|b| {
            b.orders
                .iter()
                .find(|o| o.maker.revision == id)
                .map(|o| (b, o))
        })?;
        let j = self.journals.iter().find(|j| j.year == book.year)?;
        let charge = j.active_entries().find(|v| v.id() == p.invoice)?;
        let JournalEvent::Charge {
            category,
            beneficiary,
            account,
            document,
            contract: agreement,
            gross,
            ..
        } = &charge.input.entry
        else {
            return None;
        };
        if !policy::claim_matches(
            !p.inbound && *category == ChargeKind::Expense,
            document == &format!("support-{round}") && agreement == contract,
            party == beneficiary && matches_account(p, party, account) && p.amount == *gross,
            p.currency == currency,
            *gross,
            total,
            p.maker.revision > round && charge.id() > round,
        ) {
            return None;
        }
        let approved = p.approval.is_some() && (!p.review_required || p.review.is_some());
        let confirmed = p.sent.is_some() && p.checked.is_some();
        let mut lines = book
            .statements
            .iter()
            .filter(|m| m.line.data.order == id && m.line.kind == BankKind::Debit);
        let debit = lines.next();
        let matched =
            lines.next().is_none() && debit.is_some_and(|m| book.match_order(m) == Some(p));
        let posted = debit.is_some_and(|m| {
            book.paid(j, m) && j.active_entries().any(|v| {
                Some(v.id()) == m.voucher && matches!(v.input.entry,
                    JournalEvent::Payout { charge, amount } if charge == p.invoice && amount == p.amount)
            })
        });
        let reversed = book.statements.iter().any(|m| {
            m.line.data.order == id && matches!(m.line.kind, BankKind::Refund | BankKind::Bounce)
        });
        let synthetic = p.route != BankRoute::Application;
        Some((
            book.year,
            RefundCheck {
                round,
                payment: id,
                approved,
                confirmed,
                posted,
                reversed,
                synthetic,
                paid: policy::customer_paid(
                    matched, approved, confirmed, posted, reversed, synthetic,
                ),
            },
        ))
    }
}

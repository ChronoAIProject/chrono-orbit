//! Monthly restricted reports are frozen with their posting cutoff, never copied between tenants.
use super::{
    accounting::check_text, annual_member, companies, ledger, parse, policy, request_key,
    AnnualDuty, App, Bytes, ChargeKind, DutyRole, Failure, FiscalJournal, FiscalYear, HeaderMap,
    JournalAction, JournalCommand, JournalEvent, JournalStamp, Json, Method, Outcome, Path,
    Receipt, State, Workspace,
};
use crate::identity::now;
use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Intercompany {
    pub counterparty: String,
    pub reference: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CashFlow {
    pub day: u32,
    pub incoming: u64,
    pub outgoing: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CashScenario {
    pub name: String,
    pub source: String,
    pub flows: Vec<CashFlow>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Stress {
    pub assumption: CashScenario,
    pub first_gap: Option<String>,
    pub available_days: u32,
    pub shortfall: u64,
    pub ending_cash: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Closure {
    pub cutoff: String,
    pub accruals: String,
    pub depreciation: String,
    pub deferrals: String,
    pub exchange: String,
    pub reconciliation: String,
    pub tax_rule: Option<String>,
    pub unresolved: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReportCommand {
    pub year: u32,
    pub expected_revision: i64,
    pub edition: i64,
    pub month: u32,
    pub checklist: Closure,
    pub scenarios: Vec<CashScenario>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Financials {
    pub cash: i64,
    pub receivable: i64,
    pub deferred: i64,
    pub tax: i64,
    pub payable: i64,
    pub revenue: i64,
    pub expense: i64,
    pub opening_cash: i64,
    pub movement: i64,
    pub assets: i64,
    pub liabilities: i64,
    pub equity: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AccountTrace {
    pub voucher: i64,
    pub chart: i64,
    pub month: u32,
    pub account: String,
    pub category: String,
    pub debit: u64,
    pub credit: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MonthlyReport {
    pub year: u32,
    pub month: u32,
    pub currency: String,
    pub through: String,
    pub stamp: JournalStamp,
    pub close_revision: Option<i64>,
    pub checklist: Closure,
    pub actual: Financials,
    pub trace: Vec<AccountTrace>,
    pub stress: Vec<Stress>,
    pub jurisdiction: Option<String>,
    pub tax_rule_known: bool,
    pub filing_receipt: Option<String>,
    pub blocked: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReportView {
    pub issuer: String,
    pub subject: String,
    pub organization_id: String,
    pub year: u32,
    pub revision: i64,
    pub edition: i64,
    pub reports: Vec<MonthlyReport>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GroupReport {
    pub issuer: String,
    pub subject: String,
    pub organization_id: String,
    pub counterparty: String,
    pub year: u32,
    pub month: u32,
    pub currency: String,
    pub first_version: i64,
    pub second_version: i64,
    pub matches: usize,
    pub eliminated: u64,
    pub eliminated_income: u64,
    pub combined: Financials,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GroupQuery {
    year: u32,
    month: u32,
    counterparty: String,
}

// verus-boundary 4844c6ee40a72020219dad2f20e59694da9c06048e624be71847fb52a188ce2a Maps unresolved cutoff, accounting and group facts to a common HTTP conflict.
fn report_conflict() -> Failure {
    Failure::Conflict("report_unconfirmed")
}

impl CashScenario {
    // verus-boundary 4b52ceb335e185288cb64fe192d233e2cc8a9beccd61b1f49eacf9ec80127901 Binds dated scenarios to cash_day, cash_step and cash_gap and converts offsets to calendar dates.
    fn stress(self, start: i64, through: NaiveDate) -> Outcome<Stress> {
        let mut end = start;
        let mut low = start;
        let mut first = 0;
        let mut previous = 0;
        if self.flows.is_empty() {
            return Err(report_conflict());
        }
        for f in &self.flows {
            if !policy::cash_day(f.day, previous, f.incoming, f.outgoing) {
                return Err(report_conflict());
            }
            end = policy::cash_step(end, f.incoming, f.outgoing).ok_or(Failure::Capacity)?;
            (low, first) = policy::cash_gap(low, end, first, f.day);
            previous = f.day;
        }
        let gap = if start < 0 {
            Some(0)
        } else if first != 0 {
            Some(first)
        } else {
            None
        };
        let first_gap = gap
            .map(|day| {
                through
                    .checked_add_days(Days::new(u64::from(day)))
                    .map(|d| d.to_string())
                    .ok_or_else(report_conflict)
            })
            .transpose()?;
        Ok(Stress {
            assumption: self,
            first_gap,
            available_days: gap.map_or(90, |day| day.saturating_sub(1)),
            shortfall: low.min(0).unsigned_abs(),
            ending_cash: end,
        })
    }
}

impl Financials {
    // verus-boundary 72853910c62d4f8fb131caafccef2e8a2e8a366fc07ad557c31af944396bfb8b Maps category totals to report_balanced and checks the safe reporting bounds.
    fn reconcile(&mut self) -> Outcome<()> {
        self.assets = self.cash + self.receivable;
        self.liabilities = self.deferred + self.tax + self.payable;
        self.equity = self.revenue - self.expense;
        if !policy::report_balanced(
            self.assets,
            self.liabilities,
            self.equity,
            self.opening_cash,
            self.movement,
            self.cash,
        ) || ![self.assets, self.liabilities, self.equity]
            .iter()
            .all(|v| policy::safe_minor(v.unsigned_abs()))
        {
            return Err(report_conflict());
        }
        Ok(())
    }
    // verus-boundary d32fd2e9996de6a147bd5e33864d4c5b099227f74aacb0160deac6c357bb382c Combines statement fields using cash_step and verifies report_balanced after the reciprocal eliminations.
    fn aggregated(&self, other: &Self, open: u64, earned: u64) -> Outcome<Self> {
        let merge = |x: i64, y: i64, remove: u64| {
            policy::cash_step(x, y.max(0) as u64, y.min(0).unsigned_abs() + remove)
                .ok_or(Failure::Capacity)
        };
        let mut combined = Self {
            cash: merge(self.cash, other.cash, 0)?,
            receivable: merge(self.receivable, other.receivable, open)?,
            deferred: merge(self.deferred, other.deferred, 0)?,
            tax: merge(self.tax, other.tax, 0)?,
            payable: merge(self.payable, other.payable, open)?,
            revenue: merge(self.revenue, other.revenue, earned)?,
            expense: merge(self.expense, other.expense, earned)?,
            opening_cash: merge(self.opening_cash, other.opening_cash, 0)?,
            movement: merge(self.movement, other.movement, 0)?,
            ..Default::default()
        };
        combined.reconcile()?;
        Ok(combined)
    }
}
impl FiscalJournal {
    // verus-boundary 578d2a2850f0bd5ac3860ec3ac742abbb40db5c07142cfe1c1f5b4fe20335b3f Projects journal entries through the original voucher month, preserving later corrections outside this cutoff.
    fn through_month(&self, month: u32) -> Self {
        let mut j = self.clone();
        j.vouchers.retain(|v| v.input.month <= month);
        j
    }
    // verus-boundary 5cf73a8a4673071d3b778e9257d896f89d8c1e5df10fef566566e916ea5b959d Maps trial-balanced postings to their original chart categories, retaining each voucher reference for report_balanced.
    fn financials(&self, month: u32) -> Outcome<(Financials, Vec<AccountTrace>)> {
        self.trial_balance()?;
        let mut sums = Financials::default();
        let mut trace = vec![];
        for v in self.vouchers.iter().filter(|v| v.posted.is_some()) {
            let chart = self.settings(v.input.chart)?;
            for l in &v.lines {
                let net = l.debit as i64 - l.credit as i64;
                let code = &l.account;
                let category = if code == &chart.cash {
                    sums.cash += net;
                    if v.input.month == month {
                        sums.movement += net
                    } else {
                        sums.opening_cash += net
                    }
                    "cash"
                } else if code == &chart.receivable {
                    sums.receivable += net;
                    "receivable"
                } else if code == &chart.liability {
                    sums.deferred -= net;
                    "deferred"
                } else if code == &chart.tax {
                    sums.tax -= net;
                    "tax"
                } else if code == &chart.revenue {
                    sums.revenue -= net;
                    "revenue"
                } else if chart.charges.as_ref().is_some_and(|c| code == &c.payable) {
                    sums.payable -= net;
                    "payable"
                } else if code == &chart.loss
                    || chart.charges.as_ref().is_some_and(|c| {
                        [&c.supplier, &c.reimbursement, &c.incentive, &c.wages].contains(&code)
                    })
                {
                    sums.expense += net;
                    "expense"
                } else {
                    return Err(report_conflict());
                };
                trace.push(AccountTrace {
                    voucher: v.id(),
                    month: v.input.month,
                    chart: v.input.chart,
                    account: code.clone(),
                    category: category.into(),
                    debit: l.debit,
                    credit: l.credit,
                })
            }
        }
        sums.reconcile()?;
        Ok((sums, trace))
    }
}
impl Workspace {
    // verus-boundary 27fc9a0027e54ccba643f805f359b73befe74ff8f903fba698b54d332b5ef65f Resolves journal authorization, closed calendar, effective charts and outstanding work for stress_inputs, tax_basis and schedule_complete.
    pub(super) fn prepare_report(
        &self,
        subject: &str,
        role: &str,
        org: &str,
        c: ReportCommand,
        at: u64,
    ) -> Outcome<MonthlyReport> {
        let rev = policy::next_revision(self.revision, c.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let (year, month) = (c.year, c.month);
        let (edition, chain) = self.annual_duty(
            subject,
            role,
            AnnualDuty {
                action: "journal",
                year,
                role: Some(DutyRole::Review),
                amount: 0,
                at,
            },
        )?;
        if edition != c.edition || !(1000..=9999).contains(&year) || !policy::period_open(month, 0)
        {
            return Err(report_conflict());
        }
        let journal = self
            .journals
            .iter()
            .find(|j| j.year == year)
            .ok_or_else(report_conflict)?;
        let j = journal.through_month(month);
        let (actual, trace) = j.financials(month)?;
        let chart = j.charts.last().ok_or_else(report_conflict)?;
        let through = NaiveDate::from_ymd_opt(year as i32, month, 1)
            .and_then(|d| d.checked_add_months(chrono::Months::new(1)))
            .and_then(|d| d.pred_opt())
            .ok_or_else(report_conflict)?;
        if !policy::stress_inputs(
            c.scenarios.len(),
            c.scenarios
                .iter()
                .map(|s| &s.name)
                .collect::<BTreeSet<_>>()
                .len(),
            c.scenarios
                .iter()
                .all(|s| check_text(&s.name) && check_text(&s.source)),
        ) {
            return Err(Failure::Conflict("cash_scenarios"));
        }
        let stress = c
            .scenarios
            .into_iter()
            .map(|s| s.stress(actual.cash, through))
            .collect::<Outcome<_>>()?;
        let evidence = c.checklist;
        let mut blocked = vec![];
        if self
            .reports
            .iter()
            .any(|r| r.year == year && r.month == month)
        {
            blocked.push("published")
        }
        if trace.is_empty() {
            blocked.push("empty")
        }
        if ![
            &evidence.cutoff,
            &evidence.accruals,
            &evidence.depreciation,
            &evidence.deferrals,
            &evidence.exchange,
            &evidence.reconciliation,
        ]
        .iter()
        .all(|x| check_text(x))
        {
            blocked.push("checklist")
        }
        if !evidence.unresolved.is_empty() {
            blocked.push("differences")
        }
        if self.bank_pending(year, month) {
            blocked.push("bank_unsettled")
        }
        if j.vouchers
            .iter()
            .any(|v| v.rejected.is_none() && v.posted.is_none())
        {
            blocked.push("posting")
        }
        if j.active_entries().any(|v| {
            v.input
                .intercompany
                .as_ref()
                .is_some_and(|x| x.counterparty == org)
        }) {
            blocked.push("internal_origin")
        }
        let close_revision = j
            .closed
            .iter()
            .find(|x| x.month >= month)
            .map(|x| x.stamp.revision);
        for sale in j
            .active_entries()
            .filter(|v| matches!(v.input.entry, JournalEvent::Sale { .. }))
        {
            let d = j.schedule(sale.id())?;
            if !policy::schedule_complete(d.fulfilled, d.periods, month + 1 - sale.input.month) {
                blocked.push("delivery_period");
                break;
            }
        }
        // Missing or mixed accounting jurisdictions leave the filing basis unresolved.
        let region = j
            .vouchers
            .iter()
            .filter(|v| v.posted.is_some())
            .try_fold(None, |prior, v| {
                let next = j.settings(v.input.chart)?.jurisdiction.as_ref();
                Ok::<_, Failure>(match prior {
                    None => Some(next),
                    Some(old) if old == next => Some(next),
                    _ => Some(None),
                })
            })?
            .flatten()
            .cloned();
        let tax_rule_known = policy::tax_basis(
            region.is_some(),
            evidence.tax_rule.as_ref().is_some_and(|s| check_text(s)),
        );
        Ok(MonthlyReport {
            year,
            month,
            currency: chart.settings.currency.clone(),
            through: through.to_string(),
            stamp: JournalStamp {
                revision: rev,
                edition,
                subject: subject.into(),
                at,
                chain,
            },
            close_revision,
            checklist: evidence,
            actual,
            trace,
            stress,
            jurisdiction: region,
            tax_rule_known,
            filing_receipt: None,
            blocked: blocked.into_iter().map(str::to_owned).collect(),
        })
    }
    // verus-boundary 7946e5426e91bcd9f778bf8070f50e89513b19a07bf56e4e3e09db8e8f9dc4a1 Assembles the report_ready facts and commits the evidence and journal close within the same workspace operation.
    pub(super) fn publish_report(
        &mut self,
        subject: &str,
        role: &str,
        org: &str,
        c: ReportCommand,
        at: u64,
    ) -> Outcome<Receipt> {
        let (year, month, edition, expected_revision) =
            (c.year, c.month, c.edition, c.expected_revision);
        let mut report = self.prepare_report(subject, role, org, c, at)?;
        if !policy::report_ready(
            !self
                .reports
                .iter()
                .any(|r| r.year == year && r.month == month),
            report.blocked.is_empty(),
            !report.trace.is_empty(),
            report.stress.len() == 3,
            !report.checklist.unresolved.is_empty(),
        ) {
            return Err(report_conflict());
        }
        let revision = report.stamp.revision;
        if report.close_revision.is_none() {
            self.record_journal(
                subject,
                role,
                JournalCommand {
                    year,
                    edition,
                    expected_revision,
                    action: JournalAction::Close {
                        month,
                        evidence: report.checklist.reconciliation.clone(),
                    },
                },
                at,
            )?;
            report.close_revision = Some(revision);
        }
        self.reports.push(report);
        self.revision = revision;
        Ok(Receipt {
            revision,
            version: revision,
            instance: None,
        })
    }
}

// Only the reciprocal amount and direction are carried into the elimination.
struct InternalBalance {
    receivable: bool,
    gross: u64,
    open: u64,
}
impl FiscalJournal {
    // verus-boundary 4245a7a543f6ad48ece74f4279c3ca79bf6670a88b1317a16c4292ce756f108d Indexes the original reciprocal references and open balances from posted invoice and supplier sources.
    fn intercompany(&self, peer: &str) -> Outcome<BTreeMap<String, InternalBalance>> {
        let mut items = BTreeMap::new();
        for v in self.active_entries() {
            let Some(link) = &v.input.intercompany else {
                continue;
            };
            if link.counterparty != peer {
                continue;
            }
            let item = match v.input.entry {
                JournalEvent::Sale { .. } => {
                    let d = self.schedule(v.id())?;
                    if d.remaining != 0 || d.returned != 0 || d.bad_debt != 0 || d.tax != 0 {
                        return Err(report_conflict());
                    }
                    InternalBalance {
                        receivable: true,
                        gross: d.recognized,
                        open: d.receivable,
                    }
                }
                JournalEvent::Charge {
                    category: ChargeKind::Supplier,
                    gross,
                    ..
                } => {
                    let paid=self.active_entries().any(|x|matches!(x.input.entry,JournalEvent::Payout{charge,..} if charge==v.id()));
                    InternalBalance {
                        receivable: false,
                        gross,
                        open: if paid { 0 } else { gross },
                    }
                }
                _ => return Err(report_conflict()),
            };
            if items.insert(link.reference.clone(), item).is_some() {
                return Err(report_conflict());
            }
        }
        Ok(items)
    }
}
pub(super) struct ReportingSide<'a> {
    pub(super) org: &'a str,
    pub(super) who: &'a str,
    pub(super) issuer: &'a str,
    pub(super) role: &'a str,
    pub(super) workspace: &'a Workspace,
}
impl ReportingSide<'_> {
    // verus-boundary fa39195f285ad3df1e46a2b194db743779b934b002a7879cba09e83365442b7e Resolves the effective yearly and counterparty grant path required by group_authority.
    pub(super) fn scope(&self, year: u32, peer: &str, at: u64) -> bool {
        let grant = AnnualDuty {
            action: "consolidate",
            role: Some(DutyRole::Consult),
            year,
            amount: 0,
            at,
        };
        self.workspace
            .scoped_duty(self.who, self.role, grant, Some(&format!("{year}:{peer}")))
            .is_ok()
    }
    // verus-boundary 67c6d4b7a7efe3edc4472bdb7eb3f023a17e042e8bdb05a4c5b7b3a19b42932a Resolves the locked period by the published close stamp and compares its recomputed statement and trace.
    fn released(&self, year: u32, month: u32) -> Outcome<(&MonthlyReport, FiscalJournal)> {
        let r = self
            .workspace
            .reports
            .iter()
            .find(|r| {
                r.year == year
                    && r.month == month
                    && r.close_revision.is_some()
                    && r.blocked.is_empty()
            })
            .ok_or_else(report_conflict)?;
        let j = self
            .workspace
            .journals
            .iter()
            .find(|j| j.year == year)
            .ok_or_else(report_conflict)?
            .through_month(month);
        if !j
            .closed
            .iter()
            .any(|c| c.month >= month && Some(c.stamp.revision) == r.close_revision)
            || j.financials(month)? != (r.actual.clone(), r.trace.clone())
        {
            return Err(report_conflict());
        }
        Ok((r, j))
    }
    // verus-boundary 149952808824b952eec5e75f6cb32711eec2d47ff90bc914b916afbac1c524ec Maps verified principals, grants and reciprocal references to group_authority and pair_balance, returning only aggregates.
    pub(super) fn combine(
        &self,
        other: &ReportingSide<'_>,
        year: u32,
        month: u32,
        at: u64,
    ) -> Outcome<GroupReport> {
        if !policy::group_authority(
            crate::company_policy::same_account(self.issuer == other.issuer, self.who == other.who),
            self.org != other.org,
            self.scope(year, other.org, at),
            other.scope(year, self.org, at),
        ) {
            return Err(Failure::Missing);
        }
        let (a, left) = self.released(year, month)?;
        let (b, right) = other.released(year, month)?;
        let origin = left.intercompany(other.org)?;
        let mut paired = right.intercompany(self.org)?;
        if a.currency != b.currency || origin.len() != paired.len() {
            return Err(report_conflict());
        }
        let (mut eliminated, mut earned) = (0u64, 0u64);
        for (key, item) in &origin {
            let (reference, opposite) = paired.remove_entry(key).ok_or_else(report_conflict)?;
            if !policy::pair_balance(
                item.open == opposite.open,
                a.currency == b.currency,
                item.receivable != opposite.receivable,
                reference == *key,
                item.gross,
                opposite.gross,
            ) {
                return Err(report_conflict());
            }
            eliminated = eliminated.checked_add(item.open).ok_or(Failure::Capacity)?;
            earned = earned.checked_add(item.gross).ok_or(Failure::Capacity)?;
        }
        if !policy::safe_minor(earned) || !policy::safe_minor(eliminated) {
            return Err(Failure::Capacity);
        }
        let combined = a.actual.aggregated(&b.actual, eliminated, earned)?;
        Ok(GroupReport {
            issuer: self.issuer.into(),
            subject: self.who.into(),
            organization_id: self.org.into(),
            counterparty: other.org.into(),
            year,
            month,
            currency: a.currency.clone(),
            first_version: a.stamp.revision,
            second_version: b.stamp.revision,
            matches: origin.len(),
            eliminated,
            eliminated_income: earned,
            combined,
        })
    }
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/reporting",operation_id="getOrbitReports",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=ReportView),(status=401,description="Sign in"),(status=403,description="No journal mandate"),(status=404,description="Unknown company"),(status=503,description="Unconfirmed")))]
// verus-boundary 0de74eef6f1e63af7e6906e9eda88cc8a74f9d6c691d93a4e292d40b6ebfd7ad Serializes published reports after checking the active journal mandate for the selected year.
pub(super) async fn reporting_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<Json<ReportView>> {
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
    Ok(Json(ReportView {
        issuer: m.issuer,
        subject: m.subject,
        organization_id: m.organization_id,
        year,
        revision: w.revision,
        edition,
        reports: w.reports.into_iter().filter(|r| r.year == year).collect(),
    }))
}
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/reporting/preview",operation_id="previewOrbitReport",
 params(("organization"=String,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=ReportCommand,
 responses((status=200,body=MonthlyReport),(status=401,description="Sign in"),(status=403,description="No journal reviewer"),(status=409,description="Missing or conflicting evidence"),(status=422,description="Malformed input")))]
// verus-boundary bb1b7c53c933f9aed280c6b61c6a92f9580c1aedd643aaf68c73c98e12c222ba Checks the current personal session and projects a proposed report without mutating either ledger.
pub(super) async fn reporting_preview(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<MonthlyReport>> {
    let m = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd = parse::<ReportCommand>(&h, &b)?;
    ledger(&a, &m)
        .load()
        .await?
        .prepare_report(&m.subject, &m.role, &m.organization_id, cmd, now())
        .map(Json)
}
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/reporting",operation_id="publishOrbitReport",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=ReportCommand,
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="No journal reviewer"),(status=409,description="Unresolved closing"),(status=422,description="Malformed input"),(status=503,description="Unconfirmed")))]
// verus-boundary e01d1fdc971d5df4658c88c638f1b099d294dc1cc787b25ac643de07f6d75bb3 Applies the frozen annual report request through the majority journal and original request key.
pub(super) async fn reporting_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd = parse::<ReportCommand>(&h, &b)?;
    let data = serde_json::to_vec(&cmd).map_err(|_| Failure::Unavailable)?;
    let db = ledger(&a, &m);
    db.load().await?.annual_duty(
        &m.subject,
        &m.role,
        AnnualDuty {
            action: "journal",
            year: cmd.year,
            role: Some(DutyRole::Review),
            amount: 0,
            at: now(),
        },
    )?;
    db.transact(request_key(&h)?, &data, |w| {
        w.publish_report(&m.subject, &m.role, &m.organization_id, cmd, now())
    })
    .await
    .map(Json)
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/reporting/consolidation",operation_id="getOrbitConsolidation",
 params(("organization"=String,Path),("year"=u32,Query),("month"=u32,Query),("counterparty"=String,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=GroupReport),(status=401,description="Sign in"),(status=404,description="Scope unavailable"),(status=409,description="Group not reconciled"),(status=503,description="Unconfirmed")))]
// verus-boundary 4638a71f5a59ac7b156ad10af9aafad26c681fefbc0775241a65a4d3f34de70c Reads two bound tenants with one authenticated request and renders the restricted aggregate only.
pub(super) async fn consolidation(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<GroupQuery>,
) -> Outcome<Json<GroupReport>> {
    let (one, two) = companies::authorize_pair(&a, &h, &Method::GET, &org, &q.counterparty)
        .await
        .map_err(Failure::Auth)?;
    let left = ledger(&a, &one).load().await?;
    let right = ledger(&a, &two).load().await?;
    let first = ReportingSide {
        org: &one.organization_id,
        who: &one.subject,
        issuer: &one.issuer,
        role: &one.role,
        workspace: &left,
    };
    let second = ReportingSide {
        org: &two.organization_id,
        who: &two.subject,
        issuer: &two.issuer,
        role: &two.role,
        workspace: &right,
    };
    first.combine(&second, q.year, q.month, now()).map(Json)
}

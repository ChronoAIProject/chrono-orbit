//! Restricted lifecycle records. Eligibility is evaluated on each operation and replay.
use super::{
    accounting::check_text,
    annual_member, ledger,
    model::identifier,
    parse, policy,
    private::{Cabinet, Officer},
    request_key, App, Bytes, DutyRole, Failure, FiscalYear, HeaderMap, Json, Method, Outcome, Path,
    Receipt, State,
};
use super::{
    companies,
    governance::{person, Proposal},
    CompanyMember, EffectPhase, JournalEvent, Ledger, ReportingSide, Workspace,
};
use crate::identity::now;
use crate::store::Store;
use futures_util::TryStreamExt;
use mongodb::bson::{self, doc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use DutyRole::{Approve, Handle, Review};
const COLLECTION: &str = "orbitLifecycle";
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LifecycleCommand {
    pub year: u32,
    pub edition: i64,
    pub expected_revision: i64,
    pub action: LifecycleAction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum OperatingMode {
    Active,
    Paused,
    WindingDown,
    Archived,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ExitClass {
    Orders,
    Refunds,
    Taxes,
    Receivables,
    Debts,
    Access,
    Assets,
    Retention,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum CompanyDirective {
    Pause,
    Resume,
    WindDown,
    Archive,
    Group,
    Split,
    Merge,
    Withdraw,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Succession {
    pub peer: String,
    pub source: String,
    pub destination: String,
    pub permit: String,
    pub until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StateRecord {
    pub revision: i64,
    pub year: u32,
    pub edition: i64,
    pub motion: i64,
    pub actor: String,
    pub at: u64,
    pub directive: CompanyDirective,
    pub terms: Option<Succession>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ExitItem {
    pub key: String,
    pub category: ExitClass,
    pub owner: String,
    pub source: String,
    pub since: u64,
    pub due: u64,
    pub amount: u64,
    pub filing: String,
    pub reviewer: Option<String>,
    pub reviewed: Option<u64>,
    pub evidence: Option<String>,
    pub retained: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ExitBlocker {
    pub category: ExitClass,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Inheritance {
    pub issuer: String,
    pub organization_id: String,
    pub counterparty: String,
    pub subject: String,
    pub year: u32,
    pub directive: CompanyDirective,
    pub terms: Succession,
    pub first_motion: i64,
    pub second_motion: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LifecycleView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub edition: i64,
    pub revision: i64,
    pub roles: Vec<DutyRole>,
    pub mode: OperatingMode,
    pub resumed: u64,
    pub history: Vec<StateRecord>,
    pub inventory: Vec<ExitItem>,
    pub blockers: Vec<ExitBlocker>,
}
#[derive(Deserialize, Default, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LifecycleBook {
    mode: Option<OperatingMode>,
    resumed: u64,
    history: Vec<StateRecord>,
    inventory: Vec<ExitItem>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum LifecycleAction {
    Decide {
        motion: i64,
        directive: CompanyDirective,
        terms: Option<Succession>,
    },
    File {
        key: String,
        category: ExitClass,
        owner: String,
        source: String,
        since: u64,
        due: u64,
        amount: u64,
    },
    Verify {
        key: String,
        evidence: String,
        retained: bool,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PeerPeriod {
    year: u32,
    counterparty: String,
}
// verus-boundary 138c94a9b425ef3fc826aaef1a59563f11e519af78b7f6b981dd10fda012977d Maps a missing or unresolved dependency to a stable error without returning protected input.
fn pending() -> Failure {
    Failure::Conflict("lifecycle_pending")
}
use CompanyDirective::*;
use ExitClass::*;
use LifecycleAction::*;
use OperatingMode::*;
const CATEGORIES: [ExitClass; 8] = [
    Orders,
    Refunds,
    Taxes,
    Receivables,
    Debts,
    Access,
    Assets,
    Retention,
];
const PAUSED: crate::ApiError = crate::ApiError(axum::http::StatusCode::CONFLICT, "company_paused");
const UNKNOWN: crate::ApiError = crate::ApiError(
    axum::http::StatusCode::SERVICE_UNAVAILABLE,
    "lifecycle_unknown",
);
#[derive(Deserialize)]
struct Gate {
    mode: OperatingMode,
    resumed: u64,
}
// verus-boundary 2cb454c5efb141771dff35ea0a7a0f9b012ef96181d0f20239d982580e868f24 Encodes the issuer and company with the year-zero lifecycle key for both preflight and transaction writes.
fn lifecycle_id(issuer: &str, organization: &str) -> bson::Document {
    doc! {"issuer":issuer,"organization":organization,"year":0_i64}
}
// verus-boundary 470304238b7e02881209b6493344359bd078921fc494f05652dee731d2a253ef One majority projection of the exact organization-wide state. A missing record predates lifecycle decisions. Missing state on an existing record fails closed.
async fn allows(
    store: &Store,
    issuer: &str,
    org: &str,
    scheduled_at: Option<u64>,
) -> crate::Result<bool> {
    let row = store
        .durable_collection(COLLECTION)
        .find_one(doc! {"_id":lifecycle_id(issuer,org)})
        .projection(doc! {"records.mode":1,"records.resumed":1})
        .await?;
    let Some(row) = row else { return Ok(true) };
    gate_allows(&row, scheduled_at)
}

// verus-boundary 9e5ce4f7341df6e966072eff0b353a5e765535f99759a3753aa650c6a7ca120e Decodes the minimal BSON projection and calls company_operating for the live or scheduled request.
fn gate_allows(row: &bson::Document, scheduled_at: Option<u64>) -> crate::Result<bool> {
    let gate: Gate =
        bson::deserialize_from_document(row.get_document("records").map_err(|_| UNKNOWN)?.clone())
            .map_err(|_| UNKNOWN)?;
    Ok(policy::company_operating(
        gate.mode == Active,
        scheduled_at.is_some(),
        scheduled_at.unwrap_or_default(),
        gate.resumed,
    ))
}

/// Only inside the caller's transaction. Abort on any error. The first decision
/// inserts this same primary key, so absence also needs a conflicting write.
// verus-boundary ed9edf783c8a6ad2be8a70cfa364cd905512f6e13d113acada2535b98c6a2af8 Passes the authorized member's ledger and active MongoDB transaction to guard_ledger_operating.
pub(crate) async fn guard_operating(
    app: &App,
    member: &CompanyMember,
    session: &mut mongodb::ClientSession,
) -> crate::Result<()> {
    guard_ledger_operating(&ledger(app, member), session).await
}

// verus-boundary da5d9ddd6c1d10612cb469fe33c89974e740a3f9fbe7484cae8b8c1b5e215d5d Acquires a real write conflict in the caller's MongoDB transaction. Checks company_operating, next_revision, revision_guard and temporary_key_removed before returning.
pub(super) async fn guard_ledger_operating(
    ledger: &Ledger<'_>,
    session: &mut mongodb::ClientSession,
) -> crate::Result<()> {
    let rows = ledger.store.db.collection::<bson::Document>(COLLECTION);
    let id = lifecycle_id(ledger.issuer, ledger.organization);
    let before = rows
        .find_one_and_update(doc! {"_id": &id}, doc! {"$inc":{"revision":1_i64}})
        .projection(doc! {"revision":1,"records.mode":1,"records.resumed":1})
        .upsert(true)
        .session(&mut *session)
        .await
        .map_err(guard_error)?;
    if let Some(row) = before {
        if !gate_allows(&row, None)? {
            return Err(PAUSED);
        }
        let rev = row.get_i64("revision").map_err(|_| UNKNOWN)?;
        let bumped = policy::next_revision(rev, rev).ok_or(UNKNOWN)?;
        let restored = rows
            .update_one(
                doc! {"_id":id,"revision":bumped},
                doc! {"$inc":{"revision":-1_i64}},
            )
            .session(session)
            .await?;
        if !policy::revision_guard(restored.matched_count, restored.modified_count) {
            return Err(UNKNOWN);
        }
    } else {
        // No records, mode, motion or operations. Remove only our transient
        // key in the same transaction, leaving the first decision at r0.
        let removed = rows
            .delete_one(doc! {"_id":id,"revision":1_i64,"records":{"$exists":false},"operations":{"$exists":false}})
            .session(session)
            .await?;
        if !policy::temporary_key_removed(removed.deleted_count) {
            return Err(UNKNOWN);
        }
    }
    Ok(())
}

// verus-boundary 9d3f2de869b4e236837fecd74b7ee2953ecd5a10caaab749a1a524f115342763 Maps MongoDB duplicate keys and transaction conflicts separately from unknown storage errors.
fn guard_error(error: mongodb::error::Error) -> crate::ApiError {
    if crate::store::duplicate_key(&error) || error.contains_label("TransientTransactionError") {
        crate::ApiError(axum::http::StatusCode::CONFLICT, "lifecycle_changed")
    } else {
        UNKNOWN
    }
}
// verus-boundary 82c66a490f892fba00ca6edc38caab8bafaa80df23c9ac5f8f79c7a83704505a Shared preflight for fresh dispatch, reservation and timer actions. Existing receipt lookups are performed by each owner first.
pub(crate) async fn admit_new(
    app: &App,
    issuer: &str,
    organization: &str,
    scheduled_at: Option<u64>,
) -> crate::Result<()> {
    if allows(&app.store, issuer, organization, scheduled_at).await? {
        Ok(())
    } else {
        Err(PAUSED)
    }
}
impl Ledger<'_> {
    // verus-boundary a9cd03723377a0560f361eefa30464ba488246d46232e40e58c4615369680788 Reads the exact gate and evaluates company_operating under a staged replacement of the charter document that every lifecycle decision must write first.
    pub(super) async fn check_staged_work(
        &self,
        session: &mut mongodb::ClientSession,
        due: Option<u64>,
    ) -> Outcome<()> {
        // Cabinet::persist writes the same orbitBlueprints key via guard_revision
        // even for a company's first pause. This transaction already owns it.
        // A read here also avoids creating an empty lifecycle collection.
        let gate = self
            .store
            .db
            .collection::<bson::Document>(COLLECTION)
            .find_one(doc! {"_id":lifecycle_id(self.issuer,self.organization)})
            .projection(doc! {"records.mode":1,"records.resumed":1})
            .session(session)
            .await?;
        if let Some(row) = gate {
            if !gate_allows(&row, due).map_err(Failure::Auth)? {
                return Err(Failure::Conflict("company_paused"));
            }
        }
        Ok(())
    }

    // verus-boundary 4b8b4b94a39e6c2948546167401d08e45b2b501ef6391ac2a2607f464134373b Gets the same live admission decision at the actual timer slot or provider send.
    pub(super) async fn operating(&self, at: Option<u64>) -> Outcome<bool> {
        allows(self.store, self.issuer, self.organization, at)
            .await
            .map_err(Failure::Auth)
    }
}
impl LifecycleAction {
    // verus-boundary 542a39d2d595610ba8bc4fe8ee531b543825d01168c94a561df973b08c2be5bd Decodes custody, execution and independent verification roles.
    fn role(&self) -> DutyRole {
        match self {
            Verify { .. } => Review,
            File { .. } => Handle,
            Decide { .. } => Approve,
        }
    }
}
impl CompanyDirective {
    // verus-boundary 5912891a397c16b0df73de49833fd74c846b76daafa72dfdc136527cd3050302 Canonical plain-text proposal format displayed in the UI and compared to the #40 motion.
    fn mandate(self, year: u32, revision: i64, terms: Option<&Succession>) -> String {
        let mut command = format!("{year} {revision} {self:?}");
        if let Some(t) = terms {
            command.push_str(&format!(
                " {} {} {} {} {}",
                t.peer, t.source, t.destination, t.permit, t.until
            ))
        }
        command
    }
}
impl LifecycleBook {
    // verus-boundary 9e9b80c36688214f25eea0377559637bac039a7d8f62f9878c20b1209af62061 Never infer authority from a historical state. Derive current mode from a newly created or stored ledger.
    fn state(&self) -> OperatingMode {
        self.mode.unwrap_or(Active)
    }
    // verus-boundary 3f2ec487040c0cea11939200bea36758ba238a92f1c0b8ccf0d44b2aba3e44a2 Selects the most recent unilateral permission or withdrawal in the active year and original edition.
    fn link(&self, peer: &str, year: u32, edition: i64) -> Outcome<&StateRecord> {
        self.history
            .iter()
            .rev()
            .find(|r| r.terms.as_ref().is_some_and(|t| t.peer == peer))
            .filter(|r| r.year == year && r.edition == edition && r.directive != Withdraw)
            .ok_or(Failure::Missing)
    }
    // verus-boundary dc92cbbf264791873c094a470e8d17bee12b722e1adcc6c1395e9a7a7cb6d8b9 Applies the exact passed, unused #40 mandate through the active named #42 executor. No organization or binding writes.
    fn decision(
        &mut self,
        a: &Officer,
        c: &LifecycleCommand,
        revision: i64,
        checks: &[ExitBlocker],
    ) -> Outcome<()> {
        let Decide {
            motion,
            directive,
            terms,
        } = &c.action
        else {
            return Err(pending());
        };
        let w = a.workspace;
        let who = &a.member.subject;
        let m = w
            .governance
            .motions
            .iter()
            .find(|m| m.id == *motion)
            .ok_or_else(pending)?;
        let Proposal::Mandate {
            action,
            text,
            executor,
        } = &m.proposal
        else {
            return Err(pending());
        };
        let expected = directive.mandate(a.year, c.expected_revision, terms.as_ref());
        let link = matches!(directive, Group | Split | Merge | Withdraw);
        if !policy::exit_mandate(
            action == "lifecycle",
            text == &expected,
            m.outcome.as_ref().is_some_and(|r| {
                r.count.passed
                    && r.task
                        .as_ref()
                        .is_some_and(|t| t.report.is_none() && t.executor == *who)
            }),
            m.base == Some(c.edition) && m.withdrawn_at.is_none(),
            who == executor,
            !self.history.iter().any(|x| x.motion == *motion),
            terms.is_some() == link,
        ) {
            return Err(pending());
        }
        let mode = self.state();
        if let Some(t) = terms {
            if !policy::succession_scope(
                person(&t.peer) && t.peer != a.member.organization_id,
                identifier(&t.source),
                identifier(&t.destination),
                identifier(&t.permit) && (*directive == Withdraw || mode == Active),
                a.at,
                t.until,
            ) {
                return Err(pending());
            }
        } else if *directive == Archive {
            let all = CATEGORIES
                .iter()
                .all(|k| self.inventory.iter().any(|r| r.category == *k));
            if !policy::exit_complete(
                mode == WindingDown,
                self.inventory
                    .iter()
                    .all(|r| r.reviewer.as_ref() != Some(&r.filing)),
                all,
                checks.is_empty(),
                self.inventory.iter().all(|r| r.reviewed.is_some()),
                self.inventory
                    .iter()
                    .all(|r| r.category != Retention || r.retained && a.at < r.due),
            ) {
                return Err(pending());
            }
            self.mode = Some(Archived);
        } else {
            if !policy::operating_change(
                mode == Active,
                mode == Paused,
                *directive == Pause,
                *directive == Resume,
                *directive == WindDown,
            ) {
                return Err(pending());
            }
            self.mode = Some(match directive {
                Pause => Paused,
                Resume => {
                    self.resumed = a.at;
                    Active
                }
                WindDown => WindingDown,
                _ => return Err(pending()),
            });
        }
        if self.mode.is_none() {
            self.mode = Some(Active)
        }
        self.history.push(StateRecord {
            revision,
            year: a.year,
            edition: c.edition,
            motion: *motion,
            actor: who.clone(),
            at: a.at,
            directive: *directive,
            terms: terms.clone(),
        });
        Ok(())
    }
    // verus-boundary 1878071807d4dfd8bd32a6a3f6f0d920be02b8a3a6559f264c9e73f834ec9a46 Retains category-specific responsibilities and evidence, refusing incomplete or self-reviewed releases.
    fn apply(
        &mut self,
        a: &Officer,
        c: &LifecycleCommand,
        revision: i64,
        checks: &[ExitBlocker],
    ) -> Outcome<()> {
        let who = &a.member.subject;
        let winding = self.state() == WindingDown;
        if self.state() == Archived
            || self.state() != Active
                && self.history.last().is_some_and(|r| r.year != a.year)
                && !matches!(
                    c.action,
                    Decide {
                        directive: Resume,
                        ..
                    }
                )
        {
            return Err(pending());
        }
        match &c.action {
            Decide { .. } => self.decision(a, c, revision, checks)?,
            File {
                key,
                category,
                owner,
                source,
                since,
                due,
                amount,
            } => {
                if !policy::exit_entry(
                    winding,
                    person(owner) && identifier(key),
                    check_text(source) && policy::safe_minor(*amount),
                    !self
                        .inventory
                        .iter()
                        .any(|r| r.key == *key || r.source == *source),
                    a.at,
                    *since,
                    *due,
                ) {
                    return Err(pending());
                }
                self.inventory.push(ExitItem {
                    key: key.clone(),
                    category: *category,
                    owner: owner.clone(),
                    source: source.clone(),
                    since: *since,
                    due: *due,
                    amount: *amount,
                    filing: who.clone(),
                    reviewer: None,
                    reviewed: None,
                    evidence: None,
                    retained: false,
                });
            }
            Verify {
                key,
                evidence,
                retained,
            } => {
                if self
                    .inventory
                    .iter()
                    .any(|i| i.evidence.as_ref() == Some(evidence))
                {
                    return Err(pending());
                }
                let r = self
                    .inventory
                    .iter_mut()
                    .find(|i| i.key == *key)
                    .ok_or(Failure::Missing)?;
                if !policy::exit_clear(
                    winding,
                    who != &r.filing && who != &r.owner,
                    r.reviewed.is_none(),
                    check_text(evidence) && evidence != &r.source,
                    r.category == Retention,
                    *retained,
                ) {
                    return Err(pending());
                }
                r.reviewed = Some(a.at);
                r.reviewer = Some(who.clone());
                r.evidence = Some(evidence.clone());
                r.retained = *retained;
            }
        }
        Ok(())
    }
}
impl Officer<'_> {
    // verus-boundary 910364b28e75254ff82b83c018f02134727a1f9c4d2c60ca0c62432121af6224 Limits the annual case file to this authorized period, exposing company-wide mode without other years' inventory.
    fn lifecycle_view(
        &self,
        mut book: LifecycleBook,
        revision: i64,
        blockers: Vec<ExitBlocker>,
    ) -> Outcome<LifecycleView> {
        let (edition, roles) = self.roles()?;
        let mode = book.state();
        if !book
            .history
            .iter()
            .any(|r| r.year == self.year && r.directive == WindDown)
        {
            book.inventory.clear()
        }
        book.history.retain(|r| r.year == self.year);
        Ok(LifecycleView {
            issuer: self.member.issuer.clone(),
            organization_id: self.member.organization_id.clone(),
            subject: self.member.subject.clone(),
            year: self.year,
            edition,
            revision,
            roles,
            mode,
            resumed: book.resumed,
            history: book.history,
            inventory: book.inventory,
            blockers,
        })
    }
}

// verus-boundary c4c993dc1aa436afefb375a51182a7686e16de182b882cb1bb557bd62228299d Reads local unresolved work and fiscal facts without returning client bodies, personnel data, protected subjects or other-year detail.
fn outstanding(w: &Workspace, at: u64) -> Outcome<Vec<ExitBlocker>> {
    let mut out = vec![];
    let mut mark = |category, reason: &str| {
        out.push(ExitBlocker {
            category,
            reason: reason.into(),
        })
    };
    if w.plans.iter().any(|x| x.result.is_none())
        || w.workflows.runs.iter().any(|r| r.result.is_none())
    {
        mark(Orders, "unfinished")
    }
    for e in &w.workflows.effects {
        if !matches!(
            e.phase,
            EffectPhase::Confirmed | EffectPhase::Reversed | EffectPhase::Corrected
        ) {
            mark(Orders, "effect_pending")
        }
    }
    let date = chrono::DateTime::from_timestamp(at as i64, 0)
        .ok_or(Failure::Unavailable)?
        .date_naive();
    for book in &w.settlements {
        let j = w
            .journals
            .iter()
            .find(|j| j.year == book.year)
            .ok_or_else(pending)?;
        if w.bank_pending(book.year, 12) {
            mark(Refunds, "bank_pending")
        }
        for item in book.balances(j, date)? {
            if item.open != 0 || item.state != "cleared" {
                mark(
                    if item.collection { Receivables } else { Debts },
                    "unsettled",
                )
            }
        }
    }
    for j in &w.journals {
        j.trial_balance()?;
        if j.vouchers
            .iter()
            .any(|v| v.posted.is_none() && v.rejected.is_none())
        {
            mark(Debts, "voucher_pending")
        }
        for v in j.active_entries() {
            if !w.reports.iter().any(|r| {
                r.year == j.year
                    && r.month == v.input.month
                    && r.close_revision.is_some()
                    && r.blocked.is_empty()
                    && r.tax_rule_known
                    && r.filing_receipt.is_some()
            }) {
                mark(Taxes, "tax_unverified")
            }
            match v.input.entry {
                JournalEvent::Sale { .. } => {
                    let s = j.schedule(v.id())?;
                    if s.receivable > 0 {
                        mark(Receivables, "open_sale")
                    }
                    if s.remaining > 0 {
                        mark(Orders, "unfulfilled")
                    }
                }
                JournalEvent::Charge { gross, .. } => {
                    let paid = j
                        .active_entries()
                        .filter_map(|i| match i.input.entry {
                            JournalEvent::Payout { charge, amount } if charge == v.id() => {
                                Some(amount)
                            }
                            _ => None,
                        })
                        .try_fold(0u64, |s, n| s.checked_add(n));
                    if paid != Some(gross) {
                        mark(Debts, "open_charge")
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}
#[derive(Deserialize)]
struct StaffExit {
    appointments: Vec<StaffTerm>,
    duty: ExitDuty,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StaffTerm {
    agent_id: String,
    until: Option<i64>,
}
#[derive(Deserialize)]
struct ExitDuty {
    departed: Vec<String>,
    cases: Vec<ExitHandoff>,
}
#[derive(Deserialize)]
struct ExitHandoff {
    items: Vec<ExitUnit>,
}
#[derive(Deserialize)]
struct ExitUnit {
    owner: Option<String>,
    evidence: Option<String>,
}
// verus-boundary 06ea74dbb0cdf4856163937c2f7ca6e02ba2501119dff0eda34da89f0f801286 Reads only the #23 appointment and handoff projection, unresolved work, restricted holds and #45 reservations in the same tenant. An external revocation never follows from local acceptance alone.
async fn remaining(app: &App, m: &CompanyMember, at: u64) -> Outcome<Vec<ExitBlocker>> {
    let common = doc! {"_id.issuer":&m.issuer,"_id.organizationId":&m.organization_id};
    let mut out = vec![];
    let mut mark = |category, reason: &str| {
        out.push(ExitBlocker {
            category,
            reason: reason.into(),
        })
    };
    let mut staff=app.store.durable_collection("companyStaffing").clone_with_type::<StaffExit>().find(common.clone()).projection(doc!{"appointments.agentId":1,"appointments.until":1,"duty.departed":1,"duty.cases.items.owner":1,"duty.cases.items.evidence":1}).await?;
    while let Some(f) = staff.try_next().await? {
        let waiting = f
            .duty
            .cases
            .iter()
            .flat_map(|c| &c.items)
            .any(|i| i.owner.is_none() || i.evidence.is_none());
        if waiting
            || f.appointments.iter().any(|t| {
                policy::departure_pending(
                    f.duty.departed.contains(&t.agent_id),
                    t.until.is_none_or(|end| end > at as i64),
                    waiting,
                )
            })
        {
            mark(Access, "handover")
        }
        if !f.duty.departed.is_empty() {
            mark(Access, "externalVerification")
        }
    }
    let mut budget = app
        .store
        .durable_collection("companyBudgets")
        .clone_with_type::<crate::budget::BudgetBook>()
        .find(common.clone())
        .await?;
    while let Some(b) = budget.try_next().await? {
        if !b.protected_effects.is_empty() || b.receipts.last().is_some_and(|r| r.balance.held != 0)
        {
            mark(Debts, "reservation")
        }
    }
    for (collection, field) in [
        ("companyDispatches", "view.receipt"),
        ("employeeKeys", "journal"),
    ] {
        let mut filter = common.clone();
        if collection == "companyDispatches" {
            filter.insert(field, bson::Bson::Null);
        } else {
            filter.insert(field, doc! {"$ne":[]});
        }
        if app
            .store
            .durable_collection(collection)
            .find_one(filter)
            .projection(doc! {"_id":1})
            .await?
            .is_some()
        {
            mark(Access, "externalVerification")
        }
    }
    for (name, check) in [
        (
            "orbitPrivacy",
            doc! {"records.items":{"$elemMatch":{"$or":[{"held":true},{"terms.locations":"external"}]}}},
        ),
        (
            "orbitIncident",
            doc! {"records.cases":{"$elemMatch":{"closed":false}}},
        ),
        (
            "orbitConsulting",
            doc! {"records.projects":{"$elemMatch":{"$or":[{"proof":null},{"disposed":false}]}}},
        ),
        (
            "orbitRegulated",
            doc! {"records.cases":{"$elemMatch":{"material":{"$ne":null}}}},
        ),
    ] {
        let mut filter = doc! {"_id.issuer":&m.issuer,"_id.organization":&m.organization_id};
        filter.extend(check);
        if app
            .store
            .durable_collection(name)
            .find_one(filter)
            .projection(doc! {"_id":1})
            .await?
            .is_some()
        {
            mark(Retention, "protected")
        }
    }
    Ok(out)
}
// verus-boundary aa551d8f92c6be4718f24bb4d4fe8c90a193dd7b6720cd3567488dd1fd9a04f7 Uses a single tenant-wide cabinet slot, so a new calendar year cannot reset a suspension.
fn register<'a>(app: &'a App, member: &'a CompanyMember) -> Cabinet<'a> {
    Cabinet {
        app,
        member,
        year: 0,
        collection: COLLECTION,
    }
}
// verus-boundary 69bc57d1e31bd18e28b34452b60baed5aa66c8c3479ae9e4e0d6c5e9e36a8d11 Maps each side to the original #48 counterparty scope plus #42 annual lifecycle role, with no new identity authentication.
fn relationship_scope(
    w: &Workspace,
    m: &CompanyMember,
    year: u32,
    peer: &str,
    at: u64,
) -> Outcome<i64> {
    let side = ReportingSide {
        issuer: &m.issuer,
        who: &m.subject,
        org: &m.organization_id,
        role: &m.role,
        workspace: w,
    };
    if !side.scope(year, peer, at) {
        return Err(Failure::Missing);
    }
    let a = Officer {
        action: "lifecycle",
        member: m,
        workspace: w,
        year,
        at,
    };
    a.grant(Handle).map_err(|_| Failure::Missing)
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/lifecycle/relationship",operation_id="getOrbitRelationship",
 params(("organization"=String,Path),("year"=u32,Query),("counterparty"=String,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=Inheritance),(status=401,description="Sign in"),(status=404,description="Scope unavailable"),(status=503,description="Unconfirmed")))]
// verus-boundary 136e25956c6a65ce6a70dcac0a80b81d87bf954831dea3f2204be74373449105 Resolves both current bindings once and releases only matching permitted reference names. No underlying record, credential or grant crosses tenants.
pub(super) async fn relationship(
    State(app): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    query: std::result::Result<
        axum::extract::Query<PeerPeriod>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Outcome<impl axum::response::IntoResponse> {
    let Ok(axum::extract::Query(q)) = query else {
        annual_member(&app, &h, &Method::GET, &org).await?;
        return Err(Failure::Auth(crate::invalid("missing_counterparty")));
    };
    let (a, b) = companies::authorize_pair(&app, &h, &Method::GET, &org, &q.counterparty)
        .await
        .map_err(Failure::Auth)?;
    let left = register(&app, &a).load::<LifecycleBook>().await?.records;
    let right = register(&app, &b).load::<LifecycleBook>().await?.records;
    let x = ledger(&app, &a).load().await?;
    let y = ledger(&app, &b).load().await?;
    let at = now();
    let first = left.link(
        &q.counterparty,
        q.year,
        relationship_scope(&x, &a, q.year, &q.counterparty, at)?,
    )?;
    let second = right.link(&org, q.year, relationship_scope(&y, &b, q.year, &org, at)?)?;
    let t = first.terms.as_ref().ok_or(Failure::Missing)?;
    let u = second.terms.as_ref().ok_or(Failure::Missing)?;
    if !policy::succession_match(
        crate::company_policy::same_account(a.issuer == b.issuer, a.subject == b.subject),
        org != q.counterparty,
        first.directive == second.directive
            && t.source == u.source
            && t.destination == u.destination,
        t.permit == u.permit && t.until == u.until,
        left.state() == Active && right.state() == Active,
        t.until,
        at,
    ) {
        return Err(Failure::Missing);
    }
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(Inheritance {
            issuer: a.issuer,
            subject: a.subject,
            organization_id: org,
            counterparty: q.counterparty,
            year: q.year,
            directive: first.directive,
            terms: t.clone(),
            first_motion: first.motion,
            second_motion: second.motion,
        }),
    ))
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/lifecycle",operation_id="getOrbitLifecycle",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=LifecycleView),(status=401,description="Sign in"),(status=403,description="Missing annual mandate"),(status=404,description="Not a member"),(status=503,description="Unavailable")))]
// verus-boundary 0a4845c8d4137dd91a908dc986ba8aaf2dc5deaa7854996d1781195d87c71aa7 Reads restricted evidence independently, then resolves the current charter and filters the HTTP projection.
pub(super) async fn lifecycle_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<impl axum::response::IntoResponse> {
    let member = annual_member(&a, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or_else(|| Failure::Auth(crate::invalid("missing_year")))?;
    let book = register(&a, &member).load::<LifecycleBook>().await?;
    let workspace = ledger(&a, &member).load().await?;
    let actor = Officer {
        action: "lifecycle",
        member: &member,
        workspace: &workspace,
        year,
        at: now(),
    };
    actor.roles()?;
    let mut blockers = remaining(&a, &member, actor.at).await?;
    blockers.extend(outstanding(&workspace, actor.at)?);
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(actor.lifecycle_view(book.records, book.revision, blockers)?),
    ))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/lifecycle",operation_id="commitOrbitLifecycle",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),request_body=LifecycleCommand,security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Missing personal mandate"),(status=404,description="Not a member"),(status=409,description="Unresolved dependency or stale command"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed")))]
// verus-boundary 56f1416b9c29b8a7aa64c7daf117a3845a62ea8a5e6bcb67043936aa641b059d Authenticates the original request once and submits a private CAS with fresh typed authorization on replay.
pub(super) async fn lifecycle_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let member = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd: LifecycleCommand = parse(&h, &bytes)?;
    let year = cmd.year;
    let cabinet = register(&a, &member);
    let mut checks = vec![];
    if matches!(
        cmd.action,
        Decide {
            directive: Archive,
            ..
        }
    ) {
        let workspace = ledger(&a, &member).load().await?;
        Officer {
            action: "lifecycle",
            member: &member,
            workspace: &workspace,
            year,
            at: now(),
        }
        .authorize(Approve, cmd.edition)?;
        // A caller may have guessed a future revision. Never carry an inventory
        // read while still active into a later wind-down and archive.
        let observed = cabinet.load::<LifecycleBook>().await?;
        if !policy::inventory_observed(observed.revision, cmd.expected_revision) {
            return Err(Failure::Conflict("revision_conflict"));
        }
        checks = remaining(&a, &member, now()).await?;
    }
    cabinet
        .commit(
            request_key(&h)?,
            cmd.expected_revision,
            &cmd,
            |workspace, at| {
                Officer {
                    action: "lifecycle",
                    member: &member,
                    workspace,
                    year,
                    at,
                }
                .authorize(cmd.action.role(), cmd.edition)
            },
            |records: &mut LifecycleBook, workspace, revision, at| {
                if matches!(
                    cmd.action,
                    Decide {
                        directive: Archive,
                        ..
                    }
                ) {
                    checks.extend(outstanding(workspace, at)?)
                }
                records.apply(
                    &Officer {
                        action: "lifecycle",
                        member: &member,
                        workspace,
                        year,
                        at,
                    },
                    &cmd,
                    revision,
                    &checks,
                )
            },
        )
        .await
        .map(Json)
}

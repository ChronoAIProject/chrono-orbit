//! Restricted incident records. Eligibility is evaluated on each operation and replay.
use super::EffectPhase;
use super::{
    accounting::check_text,
    annual_member, ledger,
    model::identifier,
    parse, policy,
    private::{Cabinet, Officer, Precommit},
    request_key, App, Bytes, DutyRole, Failure, FiscalYear, HeaderMap, Json, Method, Outcome, Path,
    Receipt, State,
};
use crate::identity::now;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use utoipa::ToSchema;
use DutyRole::{Approve, Handle, Review};
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IncidentCommand {
    pub year: u32,
    pub edition: i64,
    pub expected_revision: i64,
    pub action: IncidentAction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum Damage {
    Outage,
    Misdirection,
    Misuse,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IncidentLine {
    pub key: String,
    pub owner: String,
    pub reference: Option<String>,
    pub resolved: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IncidentPlan {
    pub factors: String,
    pub owner: String,
    pub due: u64,
    pub task: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ResponseEvent {
    pub at: u64,
    pub who: String,
    pub action: String,
    pub note: String,
    pub on_time: Option<bool>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IncidentRow {
    pub key: String,
    pub impact: Damage,
    pub level: u32,
    pub customers: Vec<String>,
    pub started: u64,
    pub due: u64,
    pub commander: String,
    pub offer: Option<String>,
    pub escalated: bool,
    pub notice: Option<String>,
    pub healthy: bool,
    pub closed: bool,
    pub lines: Vec<IncidentLine>,
    pub timeline: Vec<ResponseEvent>,
    pub follow_up: Option<IncidentPlan>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IncidentView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub edition: i64,
    pub revision: i64,
    pub roles: Vec<DutyRole>,
    pub cases: Vec<IncidentRow>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IncidentBook {
    cases: Vec<IncidentRow>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum IncidentAction {
    Signal {
        key: String,
        impact: Damage,
        level: u32,
        customers: Vec<String>,
        effects: Vec<String>,
        evidence: String,
    },
    Offer {
        key: String,
        successor: String,
    },
    Take {
        key: String,
    },
    Escalate {
        key: String,
        evidence: String,
    },
    Authorize {
        key: String,
        notice: String,
    },
    Health {
        key: String,
        healthy: bool,
        evidence: String,
    },
    Reconcile {
        key: String,
    },
    ReviewCase {
        key: String,
        follow_up: IncidentPlan,
    },
    Rehearse {
        key: String,
        evidence: String,
        passed: bool,
    },
}
// verus-boundary b3b07db920c7ef07cacdea8711a1362ec5d85799b0e3503944786c8823bbe967 Maps a missing or unresolved dependency to a stable error without returning protected input.
fn pending() -> Failure {
    Failure::Conflict("incident_pending")
}
use IncidentAction::*;
impl Damage {
    // verus-boundary b24020cc9d6e7fb01c4e7a519d867185a662eb2c1fbcff62a029a54229258dd0 Decodes the three named exercise scope bindings in the #38 decision contract.
    fn action(self) -> &'static str {
        match self {
            Self::Outage => "simulate_order",
            Self::Misdirection => "simulate_publish",
            Self::Misuse => "simulate_blind",
        }
    }
}
impl IncidentAction {
    // verus-boundary 4d8c1102389cfe062a718c98e012f8c1ca32088b37e0139cb4a6c9e4a8a17d1c Maps incident commands to live personal duties.
    fn role(&self) -> DutyRole {
        match self {
            Authorize { .. } => Approve,
            ReviewCase { .. } | Rehearse { .. } => Review,
            _ => Handle,
        }
    }
    // verus-boundary d40d47e5fbf717c960dca0dca839724f8774554e7562351ca71396122a7c41de Reads the stable incident reference from each typed action.
    fn key(&self) -> &str {
        match self {
            Signal { key, .. }
            | Offer { key, .. }
            | Take { key }
            | Escalate { key, .. }
            | Authorize { key, .. }
            | Health { key, .. }
            | Reconcile { key }
            | ReviewCase { key, .. }
            | Rehearse { key, .. } => key,
        }
    }
}
impl Officer<'_> {
    // verus-boundary 1a1d74ea1c9d5f8576f33511c972217d4253f91f941f006f94ae0aa14447144f Returns the authorized annual response log after deriving each operation status from server-side proof records.
    fn incident_view(&self, mut book: IncidentBook, revision: i64) -> Outcome<IncidentView> {
        let (edition, roles) = self.roles()?;
        for case in &mut book.cases {
            if !case.closed {
                case.observe(self)
            }
        }
        Ok(IncidentView {
            issuer: self.member.issuer.clone(),
            organization_id: self.member.organization_id.clone(),
            subject: self.member.subject.clone(),
            year: self.year,
            edition,
            revision,
            roles,
            cases: book.cases,
        })
    }
}
impl IncidentRow {
    // verus-boundary d091fb1cf436790d68064ba7006a31f37efb57a878ca7d3ddbc1eab21306191c Selects all in-scope attempts during the incident plus the original operation set, joining only #38 persisted proofs.
    fn observe(&mut self, a: &Officer) {
        for line in &mut self.lines {
            line.resolved = false;
            line.reference = None
        }
        for e in &a.workspace.workflows.effects {
            if e.binding.action != self.impact.action() {
                continue;
            }
            if !self.lines.iter().any(|l| l.key == e.key)
                && e.attempts.iter().any(|x| x.started >= self.started)
            {
                self.lines.push(IncidentLine {
                    key: e.key.clone(),
                    owner: e.owner.clone(),
                    reference: None,
                    resolved: false,
                });
            }
            if let Some(l) = self.lines.iter_mut().find(|l| l.key == e.key) {
                l.reference = e.proofs.last().map(|p| p.reference.clone());
                l.resolved = policy::recovered_effect(
                    e.phase == EffectPhase::Confirmed,
                    matches!(e.phase, EffectPhase::Corrected | EffectPhase::Reversed),
                    self.impact != Damage::Outage,
                    l.reference.is_some(),
                );
            }
        }
    }
    // verus-boundary 854f49760c6be22dac3540b6a462165356e6bcb4c1ed3b380d0a5a7a9f0df6bd Applies incident_restart to the stored lead, pending offer and deadline before clearing recovery state.
    fn reopen(&mut self, at: u64, who: &str) {
        let (reset_command, due) =
            policy::incident_restart(self.closed, self.due, at + u64::from(self.level) * 900);
        if reset_command {
            self.commander = who.into();
            self.offer = None;
        }
        self.due = due;
        self.closed = false;
        self.healthy = false;
        self.notice = None;
        self.escalated = false;
        self.follow_up = None;
    }
    // verus-boundary 80e55aea5b286dedf96833e384a79d55b6221f30167622a9c39b871168658019 Applies handoff, notification and recovery policy to a single incident and records the server clock and responsible subject.
    fn record(&mut self, a: &Officer, action: &IncidentAction) -> Outcome<()> {
        let who = &a.member.subject;
        let at = a.at;
        let command = who == &self.commander;
        let resolved = self.lines.iter().all(|x| x.resolved);
        let mut timing = None;
        let (name, note) = match action {
            Signal {
                level,
                customers,
                effects,
                evidence,
                ..
            } => {
                if self.closed || *level < self.level || self.follow_up.is_some() {
                    self.level = self.level.min(*level);
                    self.reopen(at, who);
                }
                for id in customers {
                    if !self.customers.contains(id) {
                        self.customers.push(id.clone());
                        self.notice = None
                    }
                }
                for key in effects {
                    let e = a
                        .workspace
                        .workflows
                        .effects
                        .iter()
                        .find(|e| &e.key == key && e.binding.action == self.impact.action())
                        .ok_or_else(pending)?;
                    if !self.lines.iter().any(|l| &l.key == key) {
                        self.lines.push(IncidentLine {
                            key: key.clone(),
                            owner: e.owner.clone(),
                            reference: None,
                            resolved: false,
                        });
                        self.notice = None;
                        self.healthy = false
                    }
                }
                ("signal", evidence.clone())
            }
            Offer { successor, .. } if command && successor != who && check_text(successor) => {
                self.offer = Some(successor.clone());
                ("offer", successor.clone())
            }
            Take { .. }
                if policy::response_take(
                    self.offer.as_ref() == Some(who),
                    !command,
                    a.grant(Handle).is_ok(),
                    !self.commander.is_empty(),
                    !self.closed,
                ) =>
            {
                self.offer = None;
                self.commander = who.clone();
                ("take", who.clone())
            }
            Escalate { evidence, .. } if command && check_text(evidence) && !self.escalated => {
                timing = Some(policy::incident_window(self.started, at, self.due));
                self.escalated = true;
                ("escalate", evidence.clone())
            }
            Authorize { notice, .. }
                if !command && self.escalated && check_text(notice) && self.notice.is_none() =>
            {
                timing = Some(policy::incident_window(self.started, at, self.due));
                self.notice = Some(notice.clone());
                ("authorize", notice.clone())
            }
            Health {
                healthy, evidence, ..
            } if command && check_text(evidence) => {
                if !healthy {
                    self.reopen(at, who)
                }
                self.healthy = *healthy;
                (if *healthy { "healthy" } else { "worse" }, evidence.clone())
            }
            Reconcile { .. } if command => (
                if resolved { "matched" } else { "pending" },
                self.lines.len().to_string(),
            ),
            ReviewCase { follow_up: f, .. }
                if !command
                    && self.follow_up.is_none()
                    && policy::incident_review(
                        resolved,
                        self.escalated,
                        self.notice.is_some(),
                        self.healthy,
                        check_text(&f.factors) && identifier(&f.task) && f.owner == self.commander,
                        f.due,
                        at,
                    ) =>
            {
                self.follow_up = Some(f.clone());
                (
                    "review",
                    format!("{} / {} / {} / {}", f.factors, f.task, f.owner, f.due),
                )
            }
            Rehearse {
                passed, evidence, ..
            } if !command
                && self.follow_up.as_ref().is_some_and(|f| &f.owner != who)
                && check_text(evidence) =>
            {
                let pass = policy::rehearsal_clear(
                    *passed,
                    !command,
                    resolved,
                    self.healthy,
                    !self.escalated || self.notice.is_none(),
                );
                if pass {
                    self.closed = true;
                    self.offer = None
                } else {
                    self.follow_up = None;
                    self.healthy = false;
                    self.notice = None;
                    self.escalated = false
                }
                (if pass { "closed" } else { "reopened" }, evidence.clone())
            }
            _ => return Err(pending()),
        };
        self.timeline.push(ResponseEvent {
            at,
            who: who.clone(),
            action: name.into(),
            note,
            on_time: timing,
        });
        Ok(())
    }
}
impl IncidentBook {
    // verus-boundary 3d47ba6f917a6a3bdda3d1f9a5602584470bb78b187a8e787b77015e2a6777a7 Validates authorized signal references, merges duplicates by key and preserves the server-side timeline.
    fn apply(&mut self, a: &Officer, cmd: &IncidentCommand, _revision: i64) -> Outcome<()> {
        let key = cmd.action.key();
        if let Signal {
            level,
            impact,
            customers,
            effects,
            evidence,
            ..
        } = &cmd.action
        {
            let distinct = customers.iter().collect::<BTreeSet<_>>().len() == customers.len()
                && effects.iter().collect::<BTreeSet<_>>().len() == effects.len();
            if !policy::response_setup(
                identifier(key) && check_text(evidence),
                customers.iter().all(|x| identifier(x)),
                customers.len(),
                distinct,
                effects.len(),
                *level,
            ) {
                return Err(pending());
            }
            if let Some(case) = self.cases.iter().find(|c| c.key == key) {
                if case.impact != *impact {
                    return Err(pending());
                }
            } else {
                self.cases.push(IncidentRow {
                    key: key.into(),
                    impact: *impact,
                    level: *level,
                    started: a.at,
                    due: a.at + u64::from(*level) * 900,
                    commander: a.member.subject.clone(),
                    customers: vec![],
                    offer: None,
                    escalated: false,
                    notice: None,
                    healthy: false,
                    closed: false,
                    lines: vec![],
                    timeline: vec![],
                    follow_up: None,
                });
            }
        }
        let case = self
            .cases
            .iter_mut()
            .find(|c| c.key == key)
            .ok_or(Failure::Missing)?;
        if case.closed && !matches!(cmd.action, Signal { .. } | Health { healthy: false, .. }) {
            return Err(pending());
        }
        case.observe(a);
        case.record(a, &cmd.action)
    }
}
// verus-boundary 6e9858e53b3117b610d6c85139ebfbd302e1fbd30e6ae3112699bdadcd0bae17 Queries all fiscal years in the exact tenant for outstanding containment orders before a new synthetic external delivery.
pub(super) async fn admit_effect(
    ledger: &super::Ledger<'_>,
    item: &super::EffectIntent,
    step: super::EffectStep,
) -> Outcome<()> {
    if step == super::EffectStep::Original && !ledger.operating(None).await? {
        return Err(Failure::Conflict("company_paused"));
    }
    use futures_util::TryStreamExt;
    use mongodb::bson::doc;
    let mut cursor = ledger
        .store
        .durable_collection("orbitIncident")
        .find(doc! {"_id.issuer":ledger.issuer,"_id.organization":ledger.organization})
        .await?;
    while let Some(mut row) = cursor.try_next().await? {
        row.remove("_id");
        let book: super::private::PrivateBook<IncidentBook> =
            mongodb::bson::deserialize_from_document(row).map_err(|_| Failure::Unavailable)?;
        if book.records.cases.iter().any(|c| {
            policy::response_stop(
                !c.closed,
                c.impact.action() == item.binding.action,
                step == super::EffectStep::Original,
            )
        }) {
            return Err(Failure::Conflict("incident_pending"));
        }
    }
    Ok(())
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/incident",operation_id="getOrbitIncident",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=IncidentView),(status=401,description="Sign in"),(status=403,description="Missing annual mandate"),(status=404,description="Not a member"),(status=503,description="Unavailable")))]
// verus-boundary 520d5673b58343becf5cc8c62d687ad8518fe32aeb6cf6e1d9635ac781ce5b67 Reads restricted evidence independently, then resolves the current charter and filters the HTTP projection.
pub(super) async fn incident_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<impl axum::response::IntoResponse> {
    let member = annual_member(&a, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or_else(|| Failure::Auth(crate::invalid("missing_year")))?;
    let book = Cabinet {
        app: &a,
        member: &member,
        year,
        collection: "orbitIncident",
    }
    .load::<IncidentBook>()
    .await?;
    let workspace = ledger(&a, &member).load().await?;
    let actor = Officer {
        action: "incident",
        member: &member,
        workspace: &workspace,
        year,
        at: now(),
    };
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(actor.incident_view(book.records, book.revision)?),
    ))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/incident",operation_id="commitOrbitIncident",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),request_body=IncidentCommand,security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Missing personal mandate"),(status=404,description="Not a member"),(status=409,description="Unresolved dependency or stale command"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed")))]
// verus-boundary cdae6f501c67d3d3f11dafd09465fa8b9a9c7b47edc8ad78e61014441f2ee93e Retains one authenticated principal for incident_actor and submits the annual duty check and incident mutation together.
pub(super) async fn incident_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let (member, account) = super::companies::authorize_retained(
        &a,
        &h,
        &Method::POST,
        &org,
        super::CompanyAction::Read,
    )
    .await
    .map_err(Failure::Auth)?;
    if !matches!(member.role.as_str(), "admin" | "member") {
        return Err(Failure::Auth(crate::DENIED));
    }
    let cmd: IncidentCommand = parse(&h, &bytes)?;
    let year = cmd.year;
    let cabinet = Cabinet {
        app: &a,
        member: &member,
        year,
        collection: "orbitIncident",
    };
    cabinet
        .commit_checked(
            request_key(&h)?,
            cmd.expected_revision,
            &cmd,
            Precommit::Incident(&account),
            |workspace, at| {
                Officer {
                    action: "incident",
                    member: &member,
                    workspace,
                    year,
                    at,
                }
                .authorize(cmd.action.role(), cmd.edition)
            },
            |records: &mut IncidentBook, workspace, revision, at| {
                records.apply(
                    &Officer {
                        action: "incident",
                        member: &member,
                        workspace,
                        year,
                        at,
                    },
                    &cmd,
                    revision,
                )
            },
        )
        .await
        .map(Json)
}

//! Immutable meeting records and constitution history. Only an original creation receipt may initiate a founding agreement.
use super::{
    model::{identifier, issue, label},
    policy, Failure, Outcome, Receipt, Workspace,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use utoipa::ToSchema;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Statute,
    Charter,
    Department,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Limit {
    Delegable,
    Reserved,
    Qualified,
    Prohibited,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BallotChoice {
    Yes,
    No,
    Abstain,
    Recuse,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Holding {
    pub subject: String,
    pub class: String,
    pub units: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Assembly {
    pub key: String,
    pub convener: String,
    pub seats: Vec<String>,
    pub procedure: Procedure,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Procedure {
    pub weighted: bool,
    pub numerator: u32,
    pub denominator: u32,
    pub quorum: u32,
    pub notice_seconds: u32,
    pub count_window_seconds: u32,
    pub written: bool,
    pub proxy: bool,
    pub veto_class: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Article {
    pub key: String,
    pub text: String,
    pub source: String,
    pub owner: String,
    pub level: Level,
    pub action: String,
    pub limit: Limit,
    pub assembly: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Charter {
    pub purpose: String,
    pub scope: String,
    pub jurisdiction: String,
    pub legal_basis: String,
    pub reviewer: String,
    pub holdings: Vec<Holding>,
    pub assemblies: Vec<Assembly>,
    pub articles: Vec<Article>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controls: Option<super::ControlPlan>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Governance {
    pub motions: Vec<Motion>,
    pub editions: Vec<Edition>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Edition {
    pub version: i64,
    pub motion: i64,
    pub published_at: u64,
    pub effective_at: u64,
    pub charter: Charter,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Motion {
    pub id: i64,
    pub base: Option<i64>,
    pub author: String,
    pub at: u64,
    pub opens: u64,
    pub closes: u64,
    pub written: bool,
    pub assembly: Option<String>,
    pub proposal: Proposal,
    pub procedure: Procedure,
    pub electorate: Vec<Elector>,
    pub proxies: Vec<ProxyVote>,
    pub votes: Vec<Ballot>,
    pub review: Option<Minute>,
    pub withdrawn_at: Option<u64>,
    pub outcome: Option<Resolution>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Elector {
    pub subject: String,
    pub weight: u32,
    pub class: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ProxyVote {
    pub principal: String,
    pub agent: String,
    pub at: u64,
    pub until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Ballot {
    pub principal: String,
    pub actor: String,
    pub choice: BallotChoice,
    pub at: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Count {
    pub yes: u32,
    pub no: u32,
    pub eligible: u32,
    pub participants: u32,
    pub veto: bool,
    pub passed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Minute {
    pub actor: String,
    pub at: u64,
    pub evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Resolution {
    pub version: i64,
    pub at: u64,
    pub count: Count,
    pub task: Option<ExecutionTask>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ExecutionTask {
    pub id: i64,
    pub executor: String,
    pub report: Option<Minute>,
    pub signature_verified: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum Proposal {
    Charter {
        document: Box<Charter>,
        effective_at: u64,
    },
    Issue {
        to: String,
        units: u32,
    },
    Transfer {
        from: String,
        to: String,
        units: u32,
    },
    Mandate {
        action: String,
        text: String,
        executor: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum GovernanceAction {
    Convene {
        base: Option<i64>,
        opens: u64,
        closes: u64,
        written: bool,
        proposal: Proposal,
    },
    Review {
        motion: i64,
        evidence: String,
    },
    Delegate {
        motion: i64,
        agent: String,
        until: u64,
    },
    Vote {
        motion: i64,
        principal: String,
        choice: BallotChoice,
    },
    Withdraw {
        motion: i64,
    },
    Conclude {
        motion: i64,
    },
    Report {
        motion: i64,
        evidence: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GovernanceCommand {
    pub expected_revision: i64,
    pub action: GovernanceAction,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GovernanceView {
    pub issuer: String,
    pub subject: String,
    pub organization_id: String,
    pub creator: bool,
    pub revision: i64,
    pub at: u64,
    pub active: Option<i64>,
    pub book: Governance,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GovernanceQuery {
    pub at: Option<u64>,
}

// verus-boundary 8e732d232654da275e9e7e91f78d664612521f28403a0f443667f0bac5f935b6 Forwards the canonical subject bytes to the permissions verification root.
pub(super) fn person(id: &str) -> bool {
    crate::permissions::decision::service_account_bytes(id.as_bytes())
}

impl Charter {
    // verus-boundary 7412950fd6e4102ad870b8b52a27591e148a9d5f98d113d7f5d3416f23abe261 Looks up the most specific aligned clause after constitutional_limit checks every pair.
    pub(super) fn article(&self, action: &str) -> Option<&Article> {
        self.articles
            .iter()
            .filter(|c| c.action == action)
            .max_by_key(|c| c.level)
    }
    // verus-boundary 29c4fc67e12bde1f9c730ab9cc56c62e8faa9496c6c865822c7ecf61bab7ccb9 Indexes the current document by holder, named reviewer, convener and seat for governance_access.
    pub(super) fn holds(&self, actor: &str) -> bool {
        self.reviewer == actor
            || self.holdings.iter().any(|h| h.subject == actor)
            || self
                .assemblies
                .iter()
                .any(|b| b.convener == actor || b.seats.iter().any(|s| s == actor))
    }
    // verus-boundary 36f5ece0297a40bc5e6a05229f622323d3d3a25189b3434441052b091bbd08f2 Accumulates validated wire holdings with checked arithmetic for capital_update.
    pub(super) fn equity(&self) -> Outcome<u32> {
        self.holdings.iter().try_fold(0u32, |n, h| {
            n.checked_add(h.units)
                .ok_or(Failure::Conflict("capital_invalid"))
        })
    }
    // verus-boundary 14b9d1704ace7c191bfcfafd71c144a5a331a96313e4f86a35bf4dee7fae7db0 Maps jurisdiction, original article and assembly references to charter_terms, assembly_rule and constitutional_limit and emits both conflicting JSON locations.
    pub(super) fn charter_valid(&self, author: &str) -> Outcome<()> {
        let invalid = || Failure::Conflict("charter_invalid");
        let mut owners = BTreeSet::new();
        let holdings = self.holdings.iter().all(|h| {
            person(&h.subject) && h.units > 0 && identifier(&h.class) && owners.insert(&h.subject)
        }) && !owners.is_empty()
            && owners.len() <= 256
            && self.equity().is_ok();
        let mut bodies = BTreeSet::new();
        let valid = self.assemblies.iter().all(|b| {
            let p = &b.procedure;
            let unique = b.seats.iter().collect::<BTreeSet<_>>();
            identifier(&b.key)
                && bodies.insert(&b.key)
                && person(&b.convener)
                && policy::assembly_rule(
                    b.seats.len(),
                    unique.len(),
                    p.quorum,
                    p.numerator,
                    p.denominator,
                    p.count_window_seconds > 0
                        && b.seats
                            .iter()
                            .all(|s| person(s) && (!p.weighted || owners.contains(s)))
                        && p.veto_class.as_ref().is_none_or(|v| {
                            self.holdings
                                .iter()
                                .any(|h| h.class == *v && unique.contains(&h.subject))
                        }),
                )
        });
        let mut ids = BTreeSet::new();
        let mut problems = vec![];
        for (i, c) in self.articles.iter().enumerate() {
            let address = format!("/action/proposal/document/articles/{i}");
            let bound = match c.limit {
                Limit::Reserved | Limit::Delegable => {
                    c.assembly.as_ref().is_some_and(|a| bodies.contains(a))
                }
                Limit::Qualified | Limit::Prohibited => c.assembly.is_none(),
            };
            if !identifier(&c.key)
                || !ids.insert(&c.key)
                || !identifier(&c.action)
                || !person(&c.owner)
                || !label(&c.text)
                || !label(&c.source)
                || !bound
            {
                problems.push(issue(&address, "article_unbound"));
            }
            let mut parent = false;
            for (j, other) in self
                .articles
                .iter()
                .enumerate()
                .filter(|(_, o)| o.action == c.action)
            {
                if j == i || other.level > c.level || (other.level == c.level && j > i) {
                    continue;
                }
                parent = true;
                if !policy::constitutional_limit(
                    other.level != c.level,
                    other.limit as u8,
                    c.limit as u8,
                    other.assembly == c.assembly,
                ) {
                    problems.push(issue(
                        format!("/action/proposal/document/articles/{j}"),
                        "article_upper",
                    ));
                    problems.push(issue(&address, "article_conflict"));
                }
            }
            if c.level == Level::Department && !parent {
                problems.push(issue(address, "article_unbound"))
            }
        }
        if !problems.is_empty() {
            return Err(Failure::Invalid(problems));
        }
        if let Some(plan) = &self.controls {
            plan.validate_plan(self)?;
        }
        if !policy::charter_terms(
            label(&self.purpose) && label(&self.scope),
            self.jurisdiction.len() == 2
                && self.jurisdiction != "ZZ"
                && self.jurisdiction.bytes().all(|c| c.is_ascii_uppercase())
                && label(&self.legal_basis)
                && self.articles.iter().any(|a| a.level == Level::Statute),
            person(&self.reviewer)
                && self.reviewer != author
                && !owners.contains(&self.reviewer)
                && !self
                    .assemblies
                    .iter()
                    .any(|a| a.seats.contains(&self.reviewer) || a.convener == self.reviewer),
            holdings,
            valid,
            self.article("amend")
                .is_some_and(|a| a.limit == Limit::Reserved && a.level != Level::Department),
        ) {
            return Err(invalid());
        }
        Ok(())
    }
}

impl Motion {
    // verus-boundary d1d0563d394d9b90dcc7678ddc02c2020b6b35acfe62e69f8a156d167e682f69 Extracts explicit assignments and active voting principals for the governance_access filter.
    pub(super) fn interested(&self, actor: &str, at: u64, latest: Option<i64>) -> bool {
        self.withdrawn_at.is_none()
            && (self
                .outcome
                .as_ref()
                .and_then(|o| o.task.as_ref())
                .is_some_and(|t| t.executor == actor && t.report.is_none())
                || (self.outcome.is_none()
                    && self.base == latest
                    && (self.author == actor
                        || self.electorate.iter().any(|v| v.subject == actor)
                        || self
                            .proxies
                            .iter()
                            .any(|p| p.agent == actor && at < p.until)
                        || matches!(&self.proposal,Proposal::Charter{document,..} if document.reviewer==actor))))
    }
}

impl Governance {
    // verus-boundary 06a3a23312e0d6aa8df611812bab41c3826d58f1b6e0e7ad4e0e1671b9da677c Selects the most recent already effective immutable edition for constitution_authority.
    pub(super) fn effective(&self, at: u64) -> Option<&Edition> {
        self.editions
            .iter()
            .rev()
            .find(|e| policy::valid_edition(e.published_at, e.effective_at, at))
    }
    // verus-boundary baa8f42006134ed63f132218e2117bd096e2d7970ce9650b558682f1222eddc2 Indexes the effective signatories and individually addressed records for governance_access.
    pub(super) fn party(&self, actor: &str, at: u64) -> bool {
        self.effective(at).is_some_and(|e| e.charter.holds(actor))
            || self
                .motions
                .iter()
                .any(|m| m.interested(actor, at, self.editions.last().map(|e| e.version)))
    }
}

impl Workspace {
    // verus-boundary 56ae70c9fa3ffceb61c976209a4547782b27103050087c9b113f69867601112e Maps stored versions, time and reviews to next_revision and resolution_ready, appending only the original ballot result and task.
    pub(super) fn govern(
        &mut self,
        actor: &str,
        creator: bool,
        cmd: GovernanceCommand,
        now: u64,
    ) -> Outcome<Receipt> {
        let revision = policy::next_revision(self.revision, cmd.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let g = &mut self.governance;
        let id = match cmd.action {
            GovernanceAction::Convene { .. } => {
                let m = g.convene(cmd.action, actor, creator, revision, now)?;
                g.motions.push(m);
                revision
            }
            GovernanceAction::Review { motion, .. }
            | GovernanceAction::Vote { motion, .. }
            | GovernanceAction::Withdraw { motion }
            | GovernanceAction::Delegate { motion, .. }
            | GovernanceAction::Conclude { motion }
            | GovernanceAction::Report { motion, .. } => {
                let active = g.editions.last();
                let m = g
                    .motions
                    .iter_mut()
                    .find(|m| m.id == motion)
                    .ok_or(Failure::Missing)?;
                let report = matches!(cmd.action, GovernanceAction::Report { .. });
                if !policy::motion_current(
                    m.withdrawn_at.is_some(),
                    m.outcome.is_some(),
                    m.base == active.map(|v| v.version),
                    report,
                ) {
                    return Err(Failure::Conflict("motion_stale"));
                }
                if matches!(cmd.action, GovernanceAction::Conclude { .. }) {
                    let approved =
                        m.review.is_some() || !matches!(m.proposal, Proposal::Charter { .. });
                    let settled = m.votes.len() == m.electorate.len() || now >= m.closes;
                    if !policy::resolution_ready(
                        m.author == actor,
                        settled,
                        active.is_none_or(|e| e.effective_at <= now),
                        approved,
                        m.outcome.is_some(),
                        policy::governance_count_time(
                            m.opens,
                            m.closes,
                            now,
                            m.procedure.count_window_seconds,
                        ),
                    ) {
                        return Err(Failure::Conflict("motion_pending"));
                    }
                    let count = m.tally();
                    let mut task = None;
                    if count.passed {
                        let effective_at = match &m.proposal {
                            Proposal::Charter { effective_at, .. } if *effective_at != 0 => {
                                *effective_at
                            }
                            _ => now,
                        };
                        if effective_at < now {
                            return Err(Failure::Conflict("motion_stale"));
                        }
                        let next = match active {
                            Some(e) => m.proposal.revised(&e.charter)?,
                            None => match &m.proposal {
                                Proposal::Charter { document, .. } => Some(*document.clone()),
                                _ => return Err(Failure::Missing),
                            },
                        };
                        if let Some(charter) = next {
                            g.editions.push(Edition {
                                version: revision,
                                motion,
                                published_at: now,
                                effective_at,
                                charter,
                            })
                        }
                        let executor = match &m.proposal {
                            Proposal::Mandate { executor, .. } => executor.clone(),
                            _ => m.author.clone(),
                        };
                        task = Some(ExecutionTask {
                            id: motion,
                            executor,
                            report: None,
                            signature_verified: false,
                        });
                    }
                    m.outcome = Some(Resolution {
                        version: revision,
                        at: now,
                        count,
                        task,
                    })
                } else {
                    m.ballot_change(actor, cmd.action, now)?
                }
                motion
            }
        };
        self.revision = revision;
        Ok(Receipt {
            revision,
            version: id,
            instance: None,
        })
    }
}

use super::{
    companies, ledger, parse, App, Bytes, CompanyAction, CompanyMember, HeaderMap, Json, Method,
    Path, State,
};
use axum::extract::Query;
use mongodb::bson::doc;

// verus-boundary 54ad0273d93e51945d4ac9915899e6a0c93056cfba7563e88af16b540c474441 Checks company membership and reads the exact companyOpenings journal match to supply governance_access and constitution_authority.
async fn governing_member(
    a: &App,
    h: &HeaderMap,
    method: &Method,
    org: &str,
) -> Outcome<(CompanyMember, bool)> {
    let m = companies::authorize(a, h, method, org, CompanyAction::Read)
        .await
        .map_err(Failure::Auth)?;
    if m.role == "viewer" {
        return Err(Failure::Auth(crate::DENIED));
    }
    let created=a.store.durable_collection("companyOpenings").find_one(doc!{
        "issuer":&m.issuer,"subject":&m.subject,"organizationId":&m.organization_id,"state":"created"
    }).await?.is_some();
    Ok((m, created))
}

/// Read the current governance journal and select its effective version by Unix second.
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/governance",operation_id="getOrbitGovernance",
    params(("organization"=String,Path),("at"=Option<u64>,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    responses((status=200,body=GovernanceView),(status=401,description="Sign in"),(status=403,description="No mandate"),(status=404,description="Not a member"),(status=503,description="Unconfirmed")))]
// verus-boundary e2a9953faa2b39d2cb6fd6caf5603a292f55894239a2088c1093440a65e75357 Projects a fresh role and the requested business date using governance_access and the scoped journal.
pub(super) async fn governance_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    Query(q): Query<GovernanceQuery>,
) -> Outcome<Json<GovernanceView>> {
    let (m, creator) = governing_member(&a, &h, &Method::GET, &org).await?;
    let w = ledger(&a, &m).load().await?;
    let now = crate::identity::now();
    let mut book = w.governance;
    let at = q.at.unwrap_or(now);
    let full = book
        .effective(now)
        .is_some_and(|e| e.charter.holds(&m.subject));
    if !policy::governance_access(
        m.role != "viewer",
        creator && book.editions.is_empty(),
        book.party(&m.subject, now),
    ) {
        return Err(Failure::Auth(crate::DENIED));
    }
    let active = book.effective(at).map(|e| e.version);
    if !full {
        book.motions.retain(|motion| {
            motion.interested(&m.subject, now, book.editions.last().map(|e| e.version))
        });
        book.editions.retain(|e| {
            book.motions
                .iter()
                .any(|m| m.base == Some(e.version) || m.id == e.motion)
        });
    }
    Ok(Json(GovernanceView {
        issuer: m.issuer,
        subject: m.subject,
        organization_id: m.organization_id,
        creator,
        revision: w.revision,
        at,
        active,
        book,
    }))
}

/// Act only under the original founding receipt or an explicit role. Replay with identical key and body.
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/governance",operation_id="commitOrbitGovernance",
    params(("organization"=String,Path),("Idempotency-Key"=String,Header)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    request_body=GovernanceCommand,responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="No mandate"),(status=404,description="Not a member"),(status=409,description="Motion or authority conflict"),(status=422,description="Invalid clauses"),(status=503,description="Unconfirmed")))]
// verus-boundary 8f304b454f6f040ba0a04a1a66af7dd43947153ee495b6370bdb8dd2e6e4b7f7 Passes authenticated command bytes and the original creation receipt to the tenant CAS after governance_access.
pub(super) async fn governance_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let (m, creator) = governing_member(&a, &h, &Method::POST, &org).await?;
    let key = super::request_key(&h)?;
    let cmd: GovernanceCommand = parse(&h, &bytes)?;
    let bytes = serde_json::to_vec(&cmd).map_err(|_| Failure::Unavailable)?;
    ledger(&a, &m)
        .transact(key, &bytes, |w| {
            let now = crate::identity::now();
            if !policy::governance_access(
                m.role != "viewer",
                creator && w.governance.editions.is_empty(),
                w.governance.party(&m.subject, now),
            ) {
                return Err(Failure::Auth(crate::DENIED));
            }
            w.govern(&m.subject, creator, cmd, now)
        })
        .await
        .map(Json)
}

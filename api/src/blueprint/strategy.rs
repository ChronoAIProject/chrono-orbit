//! Planning amounts are allocations, never reservations, cash or accounting entries.
use super::{
    companies,
    governance::person,
    ledger,
    model::{identifier, issue, label},
    parse, policy, request_key, AnnualDuty, App, Bytes, CompanyAction, CompanyMember, DutyGrant,
    DutyRole, Failure, HeaderMap, Json, Method, Outcome, Path, Receipt, State, Workspace,
};
use crate::identity::now;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CapacityBasis {
    pub year: u32,
    pub plan_version: i64,
    pub baseline: i64,
    pub edition: i64,
    pub demand: u32,
    pub currency: String,
}
// verus-boundary 4b97e269b3474212654463a9cc6447d756e5fab41b6ee549fb67e0dee95c3411 Read the latest same-company plan after checking the active charter against the actor and exact fiscal year. Never infer physical units from its demand score.
pub(crate) async fn capacity_basis(
    a: &App,
    m: &CompanyMember,
    year: u32,
    publish: bool,
) -> crate::Result<CapacityBasis> {
    let w = ledger(a, m)
        .load()
        .await
        .map_err(|_| crate::ApiError(crate::StatusCode::SERVICE_UNAVAILABLE, "plan_unconfirmed"))?;
    basis_for(&w, m, year, publish)
}
// verus-boundary 5888550ab762d8fc30b331a86191f8b40bfc1ca0ca1b09ce25346ba5fd68b421 Use the exact same charter, annual authority and plan for scheduling and order reconciliation.
pub(super) fn basis_for(
    w: &Workspace,
    m: &CompanyMember,
    year: u32,
    publish: bool,
) -> crate::Result<CapacityBasis> {
    let (edition, _) = w
        .annual_duty(
            &m.subject,
            &m.role,
            AnnualDuty {
                action: "annual_plan",
                year,
                role: publish.then_some(DutyRole::Handle),
                amount: 0,
                at: now(),
            },
        )
        .map_err(|e| match e {
            Failure::Auth(error) => error,
            _ => crate::DENIED,
        })?;
    let plan = w
        .strategy
        .iter()
        .rev()
        .find(|v| v.plan.year == year)
        .ok_or(crate::ApiError(
            crate::StatusCode::CONFLICT,
            "annual_plan_required",
        ))?;
    Ok(CapacityBasis {
        year,
        plan_version: plan.version,
        baseline: plan.baseline,
        edition,
        demand: plan.plan.demand,
        currency: plan.plan.currency.clone(),
    })
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AnnualPlan {
    pub year: u32,
    pub mission: String,
    pub framework: String,
    pub customer: String,
    pub assumption: String,
    pub evidence: String,
    pub gap: String,
    pub demand: u32,
    pub currency: String,
    pub capital_minor: u64,
    pub risk_limit: u32,
    pub goals: Vec<TargetGoal>,
    pub projects: Vec<Investment>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TargetGoal {
    pub key: String,
    pub parent: Option<String>,
    pub result: String,
    pub baseline: i64,
    pub target: i64,
    pub unit: String,
    pub due: String,
    pub owner: String,
    pub source: String,
    pub readings: Vec<MetricReading>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MetricReading {
    pub event: String,
    pub department: String,
    pub value: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Investment {
    pub key: String,
    pub goal: String,
    pub department: String,
    pub cost_minor: u64,
    pub mandatory: bool,
    pub reason: String,
    pub risk: u32,
    pub base_score: u32,
    pub per_unit: u32,
    pub milestone: String,
    pub stop: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Allocation {
    pub key: String,
    pub score: u64,
    pub selected: bool,
    pub reason: String,
    pub allocated_minor: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GoalTotal {
    pub goal: String,
    pub observed: Option<i64>,
    pub events: usize,
    pub duplicate_reports: usize,
    pub projects: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlanEvaluation {
    pub allocations: Vec<Allocation>,
    pub totals: Vec<GoalTotal>,
    pub remaining_minor: u64,
    pub blocked: Vec<String>,
    pub affected_departments: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlanEdition {
    pub version: i64,
    pub baseline: i64,
    pub parent: Option<i64>,
    pub edition: i64,
    pub author: String,
    pub at: u64,
    pub authority: Vec<DutyGrant>,
    pub plan: AnnualPlan,
    pub evaluation: PlanEvaluation,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlanSubmission {
    pub expected_revision: i64,
    pub edition: i64,
    pub base: Option<i64>,
    pub plan: AnnualPlan,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StrategyView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub revision: i64,
    pub edition: i64,
    pub versions: Vec<PlanEdition>,
}

#[derive(Deserialize)]
pub(super) struct FiscalYear {
    pub year: Option<u32>,
}

impl AnnualPlan {
    // verus-boundary b1f457c654f54dfec53eae09efc440aa184693140028e6e1542c133c75801efd Indexes named parents, detects cycles and parses calendar dates before goal_path.
    fn goal_paths(&self) -> Outcome<BTreeMap<&str, Vec<&str>>> {
        let invalid =
            |i: usize| Failure::Invalid(vec![issue(format!("/plan/goals/{i}"), "goal_invalid")]);
        let mut paths = BTreeMap::new();
        if self.goals.iter().filter(|g| g.parent.is_none()).count() != 1 {
            return Err(invalid(0));
        }
        for (i, g) in self.goals.iter().enumerate() {
            let mut current = Some(g);
            let mut path = vec![];
            while let Some(node) = current {
                if path.contains(&node.key.as_str()) {
                    return Err(invalid(i));
                }
                path.push(node.key.as_str());
                current = match &node.parent {
                    None => None,
                    Some(p) => Some(
                        self.goals
                            .iter()
                            .find(|x| x.key == *p)
                            .ok_or_else(|| invalid(i))?,
                    ),
                }
            }
            let valid_date = NaiveDate::parse_from_str(&g.due, "%Y-%m-%d")
                .is_ok_and(|date| date.year() == self.year as i32);
            if !policy::goal_path(
                identifier(&g.key) && label(&g.result),
                !paths.contains_key(g.key.as_str()),
                g.baseline != g.target
                    && policy::safe_minor(g.baseline.unsigned_abs())
                    && policy::safe_minor(g.target.unsigned_abs()),
                person(&g.owner),
                label(&g.source) && label(&g.unit),
                valid_date,
            ) {
                return Err(invalid(i));
            }
            paths.insert(g.key.as_str(), path);
        }
        Ok(paths)
    }
    // verus-boundary 781d20643d4a7c6419ad8b8a7e823be6ddfa810f2258dedde52d52f242450ef6 Maps project, evidence and event indexes into plan_preserved, unique_reading, demand_score and allocate_project, joining affected departments.
    fn evaluate_plan(&self, prior: Option<&PlanEdition>) -> Outcome<PlanEvaluation> {
        if !policy::plan_ready(
            (1000..=9999).contains(&self.year),
            [
                &self.mission,
                &self.framework,
                &self.customer,
                &self.assumption,
                &self.gap,
            ]
            .iter()
            .all(|s| label(s))
                && policy::currency_code(
                    self.currency.len(),
                    self.currency.bytes().all(|b| b.is_ascii_uppercase()),
                ),
            label(&self.evidence),
            !self.goals.is_empty() && policy::safe_minor(self.capital_minor),
            !self.projects.is_empty(),
        ) {
            return Err(Failure::Invalid(vec![issue("/plan", "plan_incomplete")]));
        }
        let paths = self.goal_paths()?;
        let mut keys = BTreeSet::new();
        let mut ranked = vec![];
        for (i, p) in self.projects.iter().enumerate() {
            let score = policy::demand_score(p.base_score, p.per_unit, self.demand);
            if !policy::safe_minor(score)
                || !policy::safe_minor(p.cost_minor)
                || !policy::project_ready(
                    paths.contains_key(p.goal.as_str()),
                    identifier(&p.key) && keys.insert(&p.key),
                    label(&p.department),
                    label(&p.reason),
                    label(&p.stop),
                    label(&p.milestone),
                )
            {
                return Err(Failure::Invalid(vec![issue(
                    format!("/plan/projects/{i}"),
                    "project_invalid",
                )]));
            }
            ranked.push((p, score));
        }
        // An obligation cannot be removed or reclassified by lowering demand.
        if let Some(old) = prior {
            if !policy::plan_preserved(
                old.plan.currency == self.currency,
                old.plan.year == self.year,
                old.plan.projects.iter().filter(|p| p.mandatory).all(|p| {
                    self.projects
                        .iter()
                        .any(|n| n.key == p.key && n.mandatory && n.goal == p.goal)
                }),
                old.plan.goals.iter().all(|g| {
                    self.goals
                        .iter()
                        .filter(|n| g.key == n.key)
                        .all(|n| n.unit == g.unit && n.source == g.source)
                }),
            ) {
                return Err(Failure::Conflict("plan_obligation_changed"));
            }
        }
        let mut totals = vec![];
        for (i, g) in self.goals.iter().enumerate() {
            let linked: Vec<_> = self
                .projects
                .iter()
                .filter(|p| paths[p.goal.as_str()].contains(&g.key.as_str()))
                .collect();
            if linked.is_empty() {
                return Err(Failure::Invalid(vec![issue(
                    format!("/plan/goals/{i}"),
                    "orphan_metric",
                )]));
            }
            let mut events = BTreeMap::new();
            for (j, s) in g.readings.iter().enumerate() {
                let prior = events.insert(&s.event, s.value);
                if !policy::safe_minor(s.value.unsigned_abs())
                    || !label(&s.event)
                    || s.event.trim() != s.event
                    || !linked.iter().any(|p| p.department == s.department)
                    || !policy::unique_reading(prior.is_some(), prior == Some(s.value))
                {
                    return Err(Failure::Invalid(vec![issue(
                        format!("/plan/goals/{i}/readings/{j}"),
                        "metric_conflict",
                    )]));
                }
            }
            let sum = events
                .values()
                .try_fold(0i64, |n, v| n.checked_add(*v))
                .ok_or(Failure::Capacity)?;
            if !policy::safe_minor(sum.unsigned_abs()) {
                return Err(Failure::Capacity);
            }
            totals.push(GoalTotal {
                goal: g.key.clone(),
                observed: (!events.is_empty()).then_some(sum),
                events: events.len(),
                duplicate_reports: g.readings.len() - events.len(),
                projects: linked.iter().map(|p| p.key.clone()).collect(),
            })
        }
        ranked.sort_by_key(|(p, score)| (!p.mandatory, std::cmp::Reverse(*score), &p.key));
        let mut remaining = self.capital_minor;
        let mut blocked = vec![];
        let mut allocations = vec![];
        for (p, score) in ranked {
            let (selected, blocked_item, allocated_minor, left) = policy::allocate_project(
                p.mandatory,
                p.risk,
                self.risk_limit,
                p.cost_minor,
                remaining,
            );
            let reason = if p.risk > self.risk_limit {
                "risk"
            } else if !selected {
                "funds"
            } else if p.mandatory {
                "mandatory"
            } else {
                "rank"
            };
            if blocked_item {
                blocked.push(p.key.clone())
            }
            remaining = left;
            allocations.push(Allocation {
                key: p.key.clone(),
                score,
                selected,
                reason: reason.into(),
                allocated_minor,
            });
        }
        let mut affected = BTreeSet::new();
        if let Some(old) = prior {
            let old_paths = old.plan.goal_paths()?;
            for (plan, tree, choices, other, other_choices) in [
                (
                    self,
                    &paths,
                    &allocations,
                    &old.plan,
                    &old.evaluation.allocations,
                ),
                (
                    &old.plan,
                    &old_paths,
                    &old.evaluation.allocations,
                    self,
                    &allocations,
                ),
            ] {
                for p in &plan.projects {
                    if !other.projects.contains(p)
                        || tree[p.goal.as_str()].iter().any(|key| {
                            plan.goals.iter().find(|g| g.key == *key)
                                != other.goals.iter().find(|g| g.key == *key)
                        })
                        || choices.iter().find(|a| a.key == p.key)
                            != other_choices.iter().find(|a| a.key == p.key)
                    {
                        affected.insert(p.department.clone());
                    }
                }
            }
        } else {
            affected.extend(self.projects.iter().map(|p| p.department.clone()))
        }
        Ok(PlanEvaluation {
            allocations,
            totals,
            remaining_minor: remaining,
            blocked,
            affected_departments: affected.into_iter().collect(),
        })
    }
}

impl Workspace {
    // verus-boundary 55332bd9c0d739859c71ad4b61ea6c30b3b1b0ca952ed7c11224d169cec20a84 Combines the scoped annual_duty and prior year index with next_revision and forecast_base.
    pub(super) fn project_plan(
        &self,
        actor: &str,
        role: &str,
        cmd: PlanSubmission,
        at: u64,
    ) -> Outcome<PlanEdition> {
        let (edition, authority) = self.annual_duty(
            actor,
            role,
            AnnualDuty {
                action: "annual_plan",
                year: cmd.plan.year,
                role: Some(DutyRole::Handle),
                amount: cmd.plan.capital_minor,
                at,
            },
        )?;
        let version = policy::next_revision(self.revision, cmd.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let prior = self
            .strategy
            .iter()
            .rev()
            .find(|v| v.plan.year == cmd.plan.year);
        let parent = prior.map(|v| v.version);
        if !policy::forecast_base(edition == cmd.edition, parent == cmd.base) {
            return Err(Failure::Conflict("plan_stale"));
        }
        let evaluation = cmd.plan.evaluate_plan(prior)?;
        Ok(PlanEdition {
            version,
            parent,
            baseline: prior.map_or(version, |p| p.baseline),
            edition,
            author: actor.into(),
            at,
            authority,
            plan: cmd.plan,
            evaluation,
        })
    }
    // verus-boundary 71415fe3c058c7b9c2589653013617f8a442e38479b9e7d0a2ba2a3f1b9feff2 Appends the evaluated snapshot and receipt only when no allocate_project obligation is blocked.
    pub(super) fn freeze_plan(
        &mut self,
        actor: &str,
        role: &str,
        cmd: PlanSubmission,
        at: u64,
    ) -> Outcome<Receipt> {
        let plan = self.project_plan(actor, role, cmd, at)?;
        if !plan.evaluation.blocked.is_empty() {
            return Err(Failure::Conflict("plan_blocked"));
        }
        let revision = plan.version;
        self.strategy.push(plan);
        self.revision = revision;
        Ok(Receipt {
            revision,
            version: revision,
            instance: None,
        })
    }
}

// verus-boundary fca7e909dc9d093fb8823c419cd90a101164cc8570b373ec2a610dfeb97c2b79 Requests fresh company membership before narrowing to personal charter grants.
pub(super) async fn annual_member(
    a: &App,
    h: &HeaderMap,
    method: &Method,
    org: &str,
) -> Outcome<CompanyMember> {
    let m = companies::authorize(a, h, method, org, CompanyAction::Read)
        .await
        .map_err(Failure::Auth)?;
    if !matches!(m.role.as_str(), "admin" | "member") {
        return Err(Failure::Auth(crate::DENIED));
    }
    Ok(m)
}

#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/strategy",operation_id="getOrbitStrategy",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=StrategyView),(status=401,description="Sign in"),(status=403,description="Missing annual mandate"),(status=404,description="Not a member"),(status=503,description="Unconfirmed")))]
// verus-boundary 7ef8b060e34c48e142b25519e2ebac5ed0a8435db0b1f3d8f8dadfde5fad917a Serializes the authorized year and its edition chain from MongoDB.
pub(super) async fn strategy_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<Json<StrategyView>> {
    let m = annual_member(&a, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or(Failure::Auth(crate::invalid("missing_year")))?;
    let w = ledger(&a, &m).load().await?;
    let (edition, _) = w.annual_duty(
        &m.subject,
        &m.role,
        AnnualDuty {
            action: "annual_plan",
            year,
            role: None,
            amount: 0,
            at: now(),
        },
    )?;
    Ok(Json(StrategyView {
        issuer: m.issuer,
        subject: m.subject,
        organization_id: m.organization_id,
        year,
        revision: w.revision,
        edition,
        versions: w
            .strategy
            .into_iter()
            .filter(|v| v.plan.year == year)
            .collect(),
    }))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/strategy/preview",operation_id="previewOrbitStrategy",
 params(("organization"=String,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=PlanSubmission,
 responses((status=200,body=PlanEvaluation),(status=403,description="No mandate"),(status=409,description="Stale forecast"),(status=422,description="Invalid plan")))]
// verus-boundary 0a966a13eb968eecd41629c5e609545a9796d21f28a77fd15c2172dccd1fe2d9 Deserializes the candidate and returns the projected allocation without any mutation.
pub(super) async fn strategy_preview(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<PlanEvaluation>> {
    let m = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd = parse(&h, &b)?;
    let w = ledger(&a, &m).load().await?;
    Ok(Json(
        w.project_plan(&m.subject, &m.role, cmd, now())?.evaluation,
    ))
}
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/strategy",operation_id="commitOrbitStrategy",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=PlanSubmission,
 responses((status=200,body=Receipt),(status=403,description="No mandate"),(status=409,description="Stale or unfunded obligation"),(status=422,description="Invalid plan")))]
// verus-boundary 2c12d91f0f704cb9cfc0307703fe27eaba76e3ea56358b824b81b23e92e8bfc9 Binds the original key and typed plan to a tenant-scoped MongoDB transaction.
pub(super) async fn strategy_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd = parse::<PlanSubmission>(&h, &b)?;
    let data = serde_json::to_vec(&cmd).map_err(|_| Failure::Unavailable)?;
    ledger(&a, &m)
        .transact(request_key(&h)?, &data, |w| {
            w.freeze_plan(&m.subject, &m.role, cmd, now())
        })
        .await
        .map(Json)
}

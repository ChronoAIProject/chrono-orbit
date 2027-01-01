//! Duty limits come from an effective charter. Input never carries role, presence or proof.
use super::{
    companies,
    governance::{person, Charter, Edition, Limit},
    ledger,
    model::{identifier, label},
    parse, policy, request_key, App, Bytes, CompanyMember, Failure, HeaderMap, Json, Method,
    Outcome, Path, Receipt, State, Workspace,
};
use crate::identity::now;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DutyNeed {
    pub workspace: Option<String>,
    pub position: Option<String>,
    pub scope: String,
    pub agent: Option<String>,
    pub node: Option<String>,
    pub edge: Option<String>,
    pub version: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DutyFacts {
    pub chart: Option<i64>,
    pub staffing: Option<i64>,
    pub present: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ControlPlan {
    pub officers: Vec<String>,
    pub rules: Vec<DutyRule>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DutyRule {
    pub action: String,
    pub obligation: Obligation,
    pub low_impact: bool,
    pub reversible: bool,
    pub separate: bool,
    pub review: bool,
    pub per_item: u64,
    pub total: u64,
    pub emergency_max: u64,
    pub grants: Vec<DutyGrant>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DutyGrant {
    pub key: String,
    pub subject: String,
    pub role: DutyRole,
    pub via: Option<String>,
    pub objects: Vec<String>,
    pub amount_minor: u64,
    pub from: u64,
    pub until: u64,
    pub delegate: bool,
    pub need: DutyNeed,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BusinessObject {
    pub object: String,
    pub amount_minor: u64,
    pub run: Option<String>,
    pub emergency: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DutyStep {
    pub revision: i64,
    pub edition: i64,
    pub actor: String,
    pub at: u64,
    pub chain: Vec<DutyGrant>,
    pub facts: DutyFacts,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DutyCase {
    pub action: String,
    pub item: BusinessObject,
    pub stage: DispositionStage,
    pub steps: Vec<DutyStep>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ControlBook {
    pub cases: Vec<DutyCase>,
    pub stops: Vec<StopOrder>,
    pub emergencies: Vec<Emergency>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StopOrder {
    pub id: i64,
    pub edition: i64,
    pub actor: String,
    pub at: u64,
    pub target: StopTarget,
    pub reason: String,
    pub recovery: Option<Recovery>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Recovery {
    pub revision: i64,
    pub actor: String,
    pub at: u64,
    pub disposition: String,
    pub open: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Emergency {
    pub id: i64,
    pub edition: i64,
    pub actor: String,
    pub at: u64,
    pub action: String,
    pub subject: String,
    pub object: String,
    pub reason: String,
    pub amount_minor: u64,
    pub until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Exposure {
    pub key: String,
    pub status: String,
    pub references: Vec<String>,
    pub unresolved: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum StopTarget {
    Company,
    Flow { flow: String },
    Employee { agent: String },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum ControlAction {
    Process {
        action: String,
        grant: String,
        entries: Vec<BusinessObject>,
    },
    Stop {
        target: StopTarget,
        reason: String,
    },
    Resume {
        stop: i64,
        disposition: String,
        open: Vec<String>,
    },
    Emergency {
        action: String,
        subject: String,
        object: String,
        reason: String,
        amount_minor: u64,
        until: u64,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ControlCommand {
    pub expected_revision: i64,
    pub edition: i64,
    pub need: DutyNeed,
    pub action: ControlAction,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ControlView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub revision: i64,
    pub edition: i64,
    pub officer: bool,
    pub selectors: Vec<DutyNeed>,
    pub next: Vec<DutyChoice>,
    pub rules: Vec<DutyRule>,
    pub book: ControlBook,
    pub exposures: Vec<Exposure>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DutyRole {
    Handle,
    Approve,
    Review,
    Consult,
    Inform,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Obligation {
    Internal,
    Signature,
    Medical,
    Delivery,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DispositionStage {
    AwaitApproval,
    AwaitReview,
    Authorized,
    Handoff,
    Prohibited,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DutyChoice {
    pub action: String,
    pub object: Option<String>,
    pub grant: String,
}

impl DutyNeed {
    // verus-boundary a5f130929c16b4c38b0a7f5211a09bf9e5e27b0453bf680e587de8855273e602 Decodes the absence of all external evidence selectors on a named personal assignment.
    pub(crate) fn personal(&self) -> bool {
        self.node.is_none()
            && self.edge.is_none()
            && self.version.is_none()
            && self.workspace.is_none()
            && self.position.is_none()
            && self.agent.is_none()
    }
    // verus-boundary 2f1998e72d73df2c76a93310e19c04c73e834a3a7d397ab6f2893dc21e06e942 Matches the three wire shapes for membership, chart and staffing before requesting live facts.
    fn well_formed(&self) -> bool {
        let staffed = self.workspace.is_some() && self.position.is_some() && self.agent.is_some();
        let plain = self.workspace.is_none() && self.position.is_none() && self.agent.is_none();
        policy::duty_shape(
            self.personal(),
            self.node.is_some(),
            self.version.is_some_and(|v| v > 0),
            staffed,
            plain,
            [
                &self.workspace,
                &self.position,
                &self.agent,
                &self.node,
                &self.edge,
            ]
            .into_iter()
            .flatten()
            .all(|v| label(v)),
            label(&self.scope),
        )
    }
    // verus-boundary b5c88435d3b9664400d8e6c6862cee47da13f7c47c7b686aeab5b013aac2007c Projects the requested chart and staffing versions into duty_observed.
    fn observed(&self, facts: &DutyFacts) -> bool {
        policy::duty_observed(
            facts.present,
            self.version == facts.chart,
            self.agent.is_some(),
            facts.staffing.is_some(),
            facts.staffing.is_none_or(|r| r > 0),
        )
    }
}

impl DutyRule {
    // Keep each ancestor. A descendant cannot widen any field on the path.
    // verus-boundary 2246a916c348d59925dbe9a46cc13fd6c1e82c611c4cd00b06d999d5d5402a1a Indexes grants in an effective charter, enumerating the distinct subjects and links supplied to duty_link.
    fn lineage(&self, key: &str) -> Outcome<Vec<&DutyGrant>> {
        let bad = || Failure::Conflict("invalid_delegation");
        let mut path = Vec::new();
        let mut seen = BTreeSet::new();
        let mut g = self.grants.iter().find(|g| g.key == key).ok_or_else(bad)?;
        loop {
            if !seen.insert(&g.subject) {
                return Err(bad());
            }
            path.push(g);
            let Some(parent) = &g.via else { break };
            let p = self
                .grants
                .iter()
                .find(|x| x.key == *parent)
                .ok_or_else(bad)?;
            if !policy::duty_link(
                p.delegate,
                p.role == g.role,
                p.need == g.need,
                !seen.contains(&p.subject),
            ) {
                return Err(bad());
            }
            g = p;
        }
        Ok(path)
    }
    // verus-boundary 8bd01e978bdb344294d0f2eb08f3966df117594836e8a0f9bacf3b1d656dedbc Filters explicit assignments by the intersection of the displayed chain's Unix intervals.
    fn named(&self, actor: &str, at: u64) -> bool {
        self.grants.iter().any(|g| {
            g.subject == actor
                && self.lineage(&g.key).is_ok_and(|path| {
                    path.iter()
                        .all(|p| policy::duty_path_time(p.from, p.until, at))
                })
        })
    }
}

impl ControlPlan {
    // verus-boundary 4f78c46566bc27e4e2326230f602063c600bcb82013891c9365fcacf15b44971 Decodes charter article references, canonical subjects and distinct grant keys before resolving each duty_link.
    pub(super) fn validate_plan(&self, c: &Charter) -> Outcome<()> {
        let invalid = || Failure::Conflict("invalid_matrix");
        let mut actions = BTreeSet::new();
        if self.officers.is_empty() || !self.officers.iter().all(|s| person(s)) {
            return Err(invalid());
        }
        for r in &self.rules {
            let limit = c.article(&r.action).ok_or_else(invalid)?.limit;
            if !policy::matrix_rule(
                actions.insert(&r.action),
                limit == Limit::Reserved,
                matches!(r.action.as_str(), "amend" | "issue" | "transfer"),
                r.grants.len(),
            ) {
                return Err(invalid());
            }
            let mut keys = BTreeSet::new();
            for g in &r.grants {
                if !policy::assignment_key(
                    keys.insert(&g.key),
                    identifier(&g.key),
                    person(&g.subject),
                    g.from < g.until,
                    g.need.well_formed(),
                    !g.objects.is_empty() && g.objects.iter().all(|o| label(o) && o.trim() == o),
                ) {
                    return Err(invalid());
                }
                r.lineage(&g.key)?;
            }
        }
        Ok(())
    }
}

use DispositionStage::*;
use DutyRole::*;

impl DutyGrant {
    // verus-boundary 19752a5a26863f86474dcc4ee6fbc24eb503ba27912c97bc77e56cae353dd0dd Maps the object allowlist, amount and clock to duty_covers.
    fn covers(&self, item: &BusinessObject, at: u64) -> bool {
        policy::duty_covers(
            self.from,
            self.until,
            at,
            item.amount_minor,
            self.amount_minor,
            self.objects.contains(&item.object),
        )
    }
}
impl DutyCase {
    // verus-boundary c1cc1cf8b506bdde00eb90abe28f7976db455fb5ed9b582b1a55ca85193b353f Compares stored subject and employee identifiers across ancestor lists for duty_step.
    fn independent<'a>(&self, mut chain: impl Iterator<Item = &'a DutyGrant>) -> bool {
        chain.all(|g| {
            self.steps.iter().flat_map(|s| &s.chain).all(|previous| {
                policy::duty_distinct(
                    previous.subject == g.subject,
                    g.need.agent.is_some() && g.need.agent == previous.need.agent,
                )
            })
        })
    }
}

impl ControlBook {
    // verus-boundary 5d1c9c5ae2a4317f1a4bd1650d5b0d5ffaad8b45b40f3b2cd814e6044aa1be91 Converts tagged stop scopes and known employee identifiers into stop_applies.
    pub(super) fn halted(&self, flow: &str, agent: Option<&str>) -> bool {
        self.stops.iter().any(|s| {
            let employee = match &s.target {
                StopTarget::Employee { agent } => Some(agent.as_str()),
                _ => None,
            };
            policy::stop_applies(
                s.recovery.is_none(),
                s.target == StopTarget::Company,
                matches!(&s.target,StopTarget::Flow{flow:f} if f==flow),
                employee.is_some(),
                agent.is_some(),
                agent == employee,
            )
        })
    }
    // verus-boundary 8be5fec5afec8acc7d0e92044e5ad29a38acdaac5503f103718f65744ba786f8 Aggregates internal cases for within_allowance and resolves the exact emergency record for exception_live.
    fn spendable(&self, r: &DutyRule, item: &BusinessObject, step: &DutyStep) -> Outcome<bool> {
        let routine = policy::routine_allowed(r.low_impact, r.reversible, r.separate, r.review);
        if let Some(id) = item.emergency {
            let valid = self.emergencies.iter().any(|e| {
                policy::exception_live(
                    e.id == id
                        && e.edition == step.edition
                        && e.subject == step.actor
                        && e.action == r.action
                        && e.object == item.object,
                    !self.cases.iter().any(|c| c.item.emergency == Some(id)),
                    step.at,
                    e.until,
                    item.amount_minor,
                    e.amount_minor,
                )
            });
            if !valid || !routine {
                return Err(Failure::Conflict("exception_inactive"));
            }
            return Ok(true);
        }
        let used = self
            .cases
            .iter()
            .filter(|c| {
                c.action == r.action
                    && c.stage == Authorized
                    && c.steps.len() == 1
                    && c.item.emergency.is_none()
            })
            .try_fold(0u64, |n, c| n.checked_add(c.item.amount_minor))
            .ok_or(Failure::Capacity)?;
        Ok(routine && policy::within_allowance(used, item.amount_minor, r.per_item, r.total))
    }
    // verus-boundary 1263070117de8076cb03a51ff1c719b40f8816a23d8c710da581857a006b128a Indexes a tenant case and serializes duty_step, allowed_internal and routine_allowed into its step journal.
    fn advance_case(
        &mut self,
        r: &DutyRule,
        limit: Limit,
        item: BusinessObject,
        step: DutyStep,
    ) -> Outcome<()> {
        let g = step.chain.first().ok_or(Failure::Missing)?;
        let pos = self
            .cases
            .iter()
            .position(|c| c.action == r.action && c.item.object == item.object);
        let prior = pos.map(|i| &self.cases[i]);
        let required = match prior.map(|c| c.stage) {
            None => Handle,
            Some(AwaitApproval) => Approve,
            Some(AwaitReview) => Review,
            _ => return Err(Failure::Conflict("case_closed")),
        };
        if !policy::duty_step(
            required == g.role,
            step.chain.iter().all(|a| a.covers(&item, step.at)),
            prior.is_none_or(|c| c.independent(step.chain.iter())),
            prior.is_none_or(|c| c.item == item),
        ) {
            return Err(Failure::Conflict("duty_conflict"));
        }
        let permitted = policy::allowed_internal(
            limit == Limit::Delegable,
            r.obligation == Obligation::Internal,
        );
        let autonomous = permitted && required == Handle && self.spendable(r, &item, &step)?;
        let stage = match policy::duty_outcome(
            limit == Limit::Prohibited,
            permitted,
            required == Handle,
            autonomous,
            required == Approve,
            r.review,
        ) {
            0 => Prohibited,
            1 => Handoff,
            2 => AwaitApproval,
            3 => AwaitReview,
            4 => Authorized,
            _ => return Err(Failure::Unavailable),
        };
        if let Some(index) = pos {
            let case = &mut self.cases[index];
            case.stage = stage;
            case.steps.push(step);
        } else {
            self.cases.push(DutyCase {
                action: r.action.clone(),
                item,
                stage,
                steps: vec![step],
            });
        }
        Ok(())
    }
}

impl Edition {
    // verus-boundary fda8c910e594d4238cfb2f491e02dfaeb614e75257aa10767fffdf3a71bbd250 Projects current member, named grant and officer identifiers into control_actor.
    fn controls_for(
        &self,
        actor: &str,
        role: &str,
        process: bool,
        at: u64,
    ) -> Outcome<(&ControlPlan, bool)> {
        let denied = || Failure::Auth(crate::DENIED);
        let plan = self.charter.controls.as_ref().ok_or_else(denied)?;
        let officer = plan.officers.iter().any(|s| s == actor);
        if !policy::control_actor(
            matches!(role, "admin" | "member"),
            plan.rules.iter().any(|r| r.named(actor, at)),
            officer,
            process,
        ) {
            return Err(denied());
        }
        Ok((plan, officer))
    }
}
impl Workspace {
    // verus-boundary ce95db1e6a1d671bff89f7ca329c114d882c3840470795ea95f4cc83897100d9 Builds the recovery inventory from provider proofs, Guild reports, live nodes and unresolved duty cases.
    fn exposures(&self) -> Vec<Exposure> {
        use super::EffectPhase::*;
        let mut out: Vec<_> = self
            .workflows
            .effects
            .iter()
            .map(|e| Exposure {
                key: format!("effect:{}", e.key),
                status: format!("{:?}", e.phase),
                references: e.proofs.iter().map(|p| p.reference.clone()).collect(),
                unresolved: !matches!(e.phase, Confirmed | Reversed | Corrected),
            })
            .collect();
        for run in &self.workflows.runs {
            out.extend(run.reports.iter().map(|p| Exposure {
                key: format!("guild:{}", p.key),
                status: format!("{:?}", p.state),
                references: vec![p.ticket.clone()],
                unresolved: false,
            }));
            if run.result.is_none()
                && matches!(
                    run.action(&self.workflows.versions),
                    Ok(super::Action::Guild { .. })
                )
            {
                out.push(Exposure {
                    key: format!("guild:flow-{}-{}", run.id, run.activation),
                    status: "Unconfirmed".into(),
                    references: vec![],
                    unresolved: true,
                });
            }
        }
        out.extend(
            self.controls
                .cases
                .iter()
                .filter(|c| matches!(c.stage, AwaitApproval | AwaitReview | Handoff))
                .map(|c| Exposure {
                    key: format!("case:{}:{}", c.action, c.item.object),
                    status: format!("{:?}", c.stage),
                    references: vec![],
                    unresolved: true,
                }),
        );
        out
    }

    // verus-boundary 68d21cd215da9d8c67a541419d7688f27f491f2ba11b8f4bec9fa5186dec23b4 Maps scoped CAS state, duty observations, pending inventory and immutable charter to duty_step, exception_window, stop_applies and resume_ready.
    pub(super) fn control(
        &mut self,
        actor: &str,
        role: &str,
        cmd: ControlCommand,
        facts: DutyFacts,
        at: u64,
    ) -> Outcome<Receipt> {
        let revision = policy::next_revision(self.revision, cmd.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let e = self
            .governance
            .effective(at)
            .ok_or(Failure::Auth(crate::DENIED))?;
        let process = matches!(cmd.action, ControlAction::Process { .. });
        let (plan, _) = e.controls_for(actor, role, process, at)?;
        let edition = e.version;
        if edition != cmd.edition
            || !cmd.need.observed(&facts)
            || (!process && !cmd.need.personal())
        {
            return Err(Failure::Conflict("duty_unconfirmed"));
        }
        match cmd.action {
            ControlAction::Process {
                action,
                grant,
                entries,
            } => {
                let r = plan
                    .rules
                    .iter()
                    .find(|r| r.action == action)
                    .ok_or(Failure::Auth(crate::DENIED))?;
                let limit = e.charter.article(&action).ok_or(Failure::Missing)?.limit;
                let chain = r.lineage(&grant)?;
                let g = chain[0];
                if !policy::duty_identity(
                    g.subject == actor,
                    g.need == cmd.need,
                    !matches!(g.role, Consult | Inform),
                ) {
                    return Err(Failure::Auth(crate::DENIED));
                }
                if entries.is_empty() || entries.len() > 100 {
                    return Err(Failure::Conflict("invalid_batch"));
                }
                let step = DutyStep {
                    revision,
                    edition,
                    actor: actor.into(),
                    at,
                    chain: chain.into_iter().cloned().collect(),
                    facts,
                };
                // Stage the batch as a whole. The CAS writes all cases or none of them.
                let mut staged = self.controls.clone();
                for item in entries {
                    let flow = if let Some(run) = &item.run {
                        let run = self
                            .workflows
                            .runs
                            .iter()
                            .find(|x| x.id == *run)
                            .ok_or(Failure::Missing)?;
                        if !run.permitted(&self.workflows.versions, at)
                            || (g.role == Handle && run.author != actor)
                            || !run.decisions.iter().any(|d| {
                                d.binding.action == action
                                    && d.binding.amount_minor == item.amount_minor
                                    && d.binding.object == item.object
                            })
                        {
                            return Err(Failure::Conflict("duty_binding_changed"));
                        }
                        &run.flow
                    } else {
                        &action
                    };
                    if staged.halted(flow, Some(cmd.need.agent.as_deref().unwrap_or(actor))) {
                        return Err(Failure::Conflict("control_stopped"));
                    }
                    staged.advance_case(r, limit, item, step.clone())?;
                }
                self.controls = staged;
            }
            ControlAction::Stop { target, reason } => {
                let valid = match &target {
                    StopTarget::Company => true,
                    StopTarget::Flow { flow } => identifier(flow),
                    StopTarget::Employee { agent } => label(agent) && agent.trim() == agent,
                };
                if !policy::stop_target(valid, label(&reason)) {
                    return Err(Failure::Conflict("invalid_stop"));
                }
                self.controls.stops.push(StopOrder {
                    id: revision,
                    edition,
                    actor: actor.into(),
                    at,
                    target,
                    reason,
                    recovery: None,
                })
            }
            ControlAction::Resume {
                stop,
                disposition,
                open,
            } => {
                let pending: Vec<_> = self
                    .exposures()
                    .into_iter()
                    .filter(|x| x.unresolved)
                    .map(|x| x.key)
                    .collect();
                let s = self
                    .controls
                    .stops
                    .iter_mut()
                    .find(|s| s.id == stop)
                    .ok_or(Failure::Missing)?;
                if !policy::resume_ready(s.recovery.is_none(), label(&disposition), pending == open)
                {
                    return Err(Failure::Conflict("review_exposure"));
                }
                s.recovery = Some(Recovery {
                    revision,
                    actor: actor.into(),
                    at,
                    disposition,
                    open,
                })
            }
            ControlAction::Emergency {
                action,
                subject,
                object,
                reason,
                amount_minor,
                until,
            } => {
                let r = plan
                    .rules
                    .iter()
                    .find(|r| r.action == action)
                    .ok_or(Failure::Missing)?;
                if !policy::exception_window(
                    label(&reason),
                    amount_minor,
                    r.emergency_max,
                    at,
                    until,
                    subject != actor,
                ) || !policy::routine_allowed(r.low_impact, r.reversible, r.separate, r.review)
                    || !policy::allowed_internal(
                        e.charter
                            .article(&action)
                            .is_some_and(|a| a.limit == Limit::Delegable),
                        r.obligation == Obligation::Internal,
                    )
                    || !r.grants.iter().any(|g| {
                        g.subject == subject && g.role == Handle && g.objects.contains(&object)
                    })
                {
                    return Err(Failure::Conflict("invalid_exception"));
                }
                self.controls.emergencies.push(Emergency {
                    id: revision,
                    edition,
                    actor: actor.into(),
                    at,
                    action,
                    subject,
                    object,
                    reason,
                    amount_minor,
                    until,
                })
            }
        }
        self.revision = revision;
        Ok(Receipt {
            revision,
            version: edition,
            instance: None,
        })
    }
}

impl Workspace {
    // #36 and #38 call this at dispatch. A membership-bound post cannot be
    // inferred from a stored step, so unattended sends requiring it stay frozen.
    // verus-boundary dc745457b289fc15f16554a2cf60778cb1df8e93909a588578d98e377b9b1792 Indexes pinned decisions, emergency records and case steps for duty_gate and stop_applies immediately before a send.
    pub(super) fn send_allowed(&self, run: &super::FlowRun, at: u64) -> bool {
        if self.controls.halted(&run.flow, None) {
            return false;
        }
        let Some(e) = self.governance.effective(at) else {
            return true;
        };
        if e.charter.controls.is_none() {
            return !self
                .governance
                .editions
                .iter()
                .any(|v| v.effective_at <= at && v.charter.controls.is_some());
        }
        !run.decisions.is_empty()
            && run.decisions.iter().all(|d| {
                let b = &d.binding;
                self.controls.cases.iter().any(|c| {
                    policy::duty_gate(
                        c.item.run.as_ref() == Some(&run.id),
                        c.stage == Authorized,
                        c.action == b.action
                            && c.item.object == b.object
                            && c.item.amount_minor == b.amount_minor,
                        c.steps.iter().all(|s| {
                            s.edition == e.version
                                && s.chain
                                    .iter()
                                    .all(|g| g.need.personal() && g.covers(&c.item, at))
                        }),
                        c.item.emergency.is_none_or(|id| {
                            self.controls
                                .emergencies
                                .iter()
                                .any(|x| x.id == id && at < x.until)
                        }),
                    )
                })
            })
    }
    // verus-boundary d33e9607af24447d793d936b30ae788058525bb33bc8a45b9510112a9aa860dd Supplies case stage, grant lineage, prior actors and the flow stop record to control_choice.
    fn next_control(&self, c: &DutyCase, g: &DutyGrant, path: &[&DutyGrant], at: u64) -> bool {
        let needed = matches!(
            (c.stage, g.role),
            (AwaitApproval, Approve) | (AwaitReview, Review)
        );
        let flow = c
            .item
            .run
            .as_deref()
            .and_then(|id| self.workflows.runs.iter().find(|r| r.id == id))
            .map_or(&c.action, |r| &r.flow);
        policy::control_choice(
            needed,
            path.iter().all(|a| a.covers(&c.item, at)),
            c.independent(path.iter().copied()),
            self.controls
                .halted(flow, Some(g.need.agent.as_deref().unwrap_or(&g.subject))),
        )
    }

    // An agenda does not confer Review. Join the original decision and control case
    // before projecting the existing personal authority. No staffing inference.
    // verus-boundary b5d3c3096036d41fa1c40b81e8ddf69f919b559f5bb2f00cdc5691146a7f412a Joins the effective charter, original decision and case with desk_review, control_choice and review_action. Projects public meeting fields only.
    pub(super) fn meeting_review(
        &self,
        actor: &str,
        role: &str,
        job: &super::Assignment,
        run: &super::FlowRun,
        at: u64,
    ) -> Option<super::DeskReview> {
        let (plan, _) = self
            .governance
            .effective(at)?
            .controls_for(actor, role, true, at)
            .ok()?;
        let mut visible = None;
        for c in &self.controls.cases {
            if c.item.run.as_ref() != Some(&run.id) || c.item.object != run.key {
                continue;
            }
            let bound = run.decisions.iter().any(|d| {
                let b = &d.binding;
                b.run == run.id
                    && b.action == c.action
                    && b.object == c.item.object
                    && b.amount_minor == c.item.amount_minor
            });
            let Some(rule) = plan.rules.iter().find(|r| r.action == c.action) else {
                continue;
            };
            for g in rule
                .grants
                .iter()
                .filter(|g| g.subject == actor && g.role == Review)
            {
                let Ok(path) = rule.lineage(&g.key) else {
                    continue;
                };
                if policy::desk_review(
                    role == "member",
                    job.subject == actor,
                    job.run == run.id && job.version == run.version,
                    bound,
                    path.iter().all(|p| p.need.personal()),
                    path.iter().all(|p| p.covers(&c.item, at)),
                    self.controls.halted(&run.flow, Some(actor)),
                ) {
                    let review = super::DeskReview {
                        decision: job.decision.clone(),
                        responsible: job.subject.clone(),
                        action: c.action.clone(),
                        object: c.item.object.clone(),
                        can_review: policy::review_action(
                            self.next_control(c, g, &path, at),
                            run.permitted(&self.workflows.versions, at),
                        ),
                    };
                    if review.can_review {
                        return Some(review);
                    }
                    visible = Some(review);
                }
            }
        }
        visible
    }

    // verus-boundary 1b8e6f60a1427a628b7e52a461d0d5066f87b960ef26a11b22fd807f2bf66ffe Projects the current member's cases, emergency grants and officer-only inventory after control_actor.
    fn control_view(&self, m: CompanyMember, at: u64, selected: &DutyNeed) -> Outcome<ControlView> {
        let e = self
            .governance
            .effective(at)
            .ok_or(Failure::Auth(crate::DENIED))?;
        let (plan, officer) = e.controls_for(&m.subject, &m.role, true, at)?;
        let mut selectors = vec![];
        let mut rules = vec![];
        let mut book = self.controls.clone();
        let mut next = vec![];
        for rule in &plan.rules {
            let mut visible = BTreeSet::new();
            for g in &rule.grants {
                if g.subject != m.subject {
                    continue;
                }
                let path = rule.lineage(&g.key)?;
                let active = path
                    .iter()
                    .all(|p| policy::duty_path_time(p.from, p.until, at));
                if active && !g.need.personal() && !selectors.contains(&g.need) {
                    selectors.push(g.need.clone())
                }
                if !policy::duty_visible(
                    g.subject == m.subject,
                    g.need.personal(),
                    g.need == *selected,
                    active,
                ) {
                    continue;
                }
                for o in &g.objects {
                    if path.iter().all(|a| a.objects.contains(o)) {
                        visible.insert(o.clone());
                    }
                }
                if g.role == Handle
                    && !self.controls.halted(
                        &rule.action,
                        Some(g.need.agent.as_deref().unwrap_or(&m.subject)),
                    )
                {
                    next.push(DutyChoice {
                        action: rule.action.clone(),
                        object: None,
                        grant: g.key.clone(),
                    });
                }
                for c in book.cases.iter().filter(|c| c.action == rule.action) {
                    if self.next_control(c, g, &path, at) {
                        next.push(DutyChoice {
                            action: rule.action.clone(),
                            object: Some(c.item.object.clone()),
                            grant: g.key.clone(),
                        });
                    }
                }
            }
            if officer {
                rules.push(rule.clone())
            } else if !visible.is_empty() {
                let mut scoped = rule.clone();
                for g in &mut scoped.grants {
                    g.objects.retain(|o| visible.contains(o))
                }
                scoped.grants.retain(|g| !g.objects.is_empty());
                rules.push(scoped);
            }
        }
        if !officer {
            book.cases.retain(|c| {
                plan.rules.iter().any(|r| {
                    r.action == c.action
                        && r.grants.iter().any(|g| {
                            g.subject == m.subject
                                && (g.need.personal() || g.need == *selected)
                                && r.lineage(&g.key)
                                    .is_ok_and(|p| p.iter().all(|a| a.covers(&c.item, at)))
                        })
                })
            });
            for case in &mut book.cases {
                for step in &mut case.steps {
                    for g in &mut step.chain {
                        g.objects.retain(|o| *o == case.item.object)
                    }
                }
            }
            book.emergencies.retain(|e| {
                e.subject == m.subject
                    && rules.iter().any(|r| {
                        r.action == e.action
                            && r.grants.iter().any(|g| g.objects.contains(&e.object))
                    })
            });
            book.stops.clear();
        }
        Ok(ControlView {
            issuer: m.issuer,
            organization_id: m.organization_id,
            subject: m.subject,
            revision: self.revision,
            edition: e.version,
            officer,
            selectors,
            next,
            rules,
            book,
            exposures: if officer { self.exposures() } else { vec![] },
        })
    }
}

#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/controls",operation_id="getOrbitControls",
    params(("organization"=String,Path),("need"=Option<String>,Query,description="A DutyNeed selector from the initial read, JSON encoded. Staffing facts are obtained by the server.")),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    responses((status=200,body=ControlView),(status=401,description="Sign in"),(status=403,description="No active duty"),(status=404,description="Not a member"),(status=503,description="Unconfirmed")))]
// verus-boundary e19b2ee1283d2f8c19b3804a0da60d1ff41b6accc0e5ef4a31608dd2f3504978 Requests one live company context and serializes the filtered tenant view.
pub(super) async fn control_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<std::collections::BTreeMap<String, String>>,
) -> Outcome<Json<ControlView>> {
    let need = match q.get("need") {
        None => DutyNeed {
            scope: "controls".into(),
            ..Default::default()
        },
        Some(value) => serde_json::from_str::<DutyNeed>(value)
            .ok()
            .filter(DutyNeed::well_formed)
            .ok_or(Failure::Conflict("duty_unconfirmed"))?,
    };
    let (m, facts) = companies::responsibility_context(&a, &h, &Method::GET, &org, &need)
        .await
        .map_err(Failure::Auth)?;
    if !need.observed(&facts) {
        return Err(Failure::Auth(crate::DENIED));
    }
    ledger(&a, &m)
        .load()
        .await?
        .control_view(m, now(), &need)
        .map(Json)
}

/// Obtain fresh facts from the company authority. Only a charter names the actor.
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/controls",operation_id="commitOrbitControls",
    params(("organization"=String,Path),("Idempotency-Key"=String,Header)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    request_body=ControlCommand,responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="No mandate"),(status=404,description="Not a member"),(status=409,description="Obligation or authority conflict"),(status=422,description="Invalid command"),(status=503,description="Unconfirmed")))]
// verus-boundary 13139b91b0f79e3949e5978bebebbd4f86fbd10354b477297446e2a96d190dd5 Decodes a typed command, obtains one personal context and supplies the observation to a scoped MongoDB CAS.
pub(super) async fn control_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let decoded = parse::<ControlCommand>(&h, &bytes);
    let fallback = DutyNeed {
        scope: "controls".into(),
        ..Default::default()
    };
    let requested = decoded
        .as_ref()
        .ok()
        .map(|c| &c.need)
        .filter(|n| n.well_formed())
        .unwrap_or(&fallback);
    let (m, facts) = companies::responsibility_context(&a, &h, &Method::POST, &org, requested)
        .await
        .map_err(Failure::Auth)?;
    let cmd = decoded?;
    if !cmd.need.well_formed() {
        return Err(Failure::Conflict("duty_unconfirmed"));
    }
    if !matches!(m.role.as_str(), "admin" | "member") || !cmd.need.observed(&facts) {
        return Err(Failure::Auth(crate::DENIED));
    }
    let data = serde_json::to_vec(&cmd).map_err(|_| Failure::Unavailable)?;
    ledger(&a, &m)
        .transact(request_key(&h)?, &data, |w| {
            w.control(&m.subject, &m.role, cmd, facts, now())
        })
        .await
        .map(Json)
}

pub(super) struct AnnualDuty<'a> {
    pub action: &'a str,
    pub year: u32,
    pub role: Option<DutyRole>,
    pub amount: u64,
    pub at: u64,
}

impl Workspace {
    // A named personal mandate is required. A position or an employee ID never proves human identity.
    // verus-boundary f57625c4a5c4592a359dd890cea1972ae82d519b8e685bf30d6cc5a5111352c7 Resolves effective charter and personal grant lineage for finance_duty, routine_allowed and duty_covers.
    pub(super) fn annual_duty(
        &self,
        actor: &str,
        membership: &str,
        request: AnnualDuty<'_>,
    ) -> Outcome<(i64, Vec<DutyGrant>)> {
        self.scoped_duty(actor, membership, request, None)
    }
    // verus-boundary 76424fabb2075c03f444695ade9489cfb22dd90f3ac2921f7c6052e0ac73d8c9 Checks the charter grant lineage, optional peer scope and annual effective dates using finance_duty and duty_covers.
    pub(super) fn scoped_duty(
        &self,
        actor: &str,
        membership: &str,
        request: AnnualDuty<'_>,
        extra: Option<&String>,
    ) -> Outcome<(i64, Vec<DutyGrant>)> {
        let denied = || Failure::Auth(crate::DENIED);
        let e = self.governance.effective(request.at).ok_or_else(denied)?;
        let r = e
            .charter
            .controls
            .as_ref()
            .and_then(|p| p.rules.iter().find(|r| r.action == request.action))
            .ok_or_else(denied)?;
        let internal = policy::allowed_internal(
            e.charter
                .article(request.action)
                .is_some_and(|a| a.limit == Limit::Delegable),
            r.obligation == Obligation::Internal,
        );
        let object = request.year.to_string();
        // The yearly plan replaces a single ceiling. Forecasts never accumulate as new spending.
        if request.action == "annual_plan"
            && request.role.is_some()
            && !(policy::routine_allowed(r.low_impact, r.reversible, r.separate, r.review)
                && policy::within_allowance(0, request.amount, r.per_item, r.total))
        {
            return Err(denied());
        }
        for g in &r.grants {
            if g.subject != actor {
                continue;
            }
            let path = r.lineage(&g.key)?;
            if policy::finance_duty(
                matches!(membership, "member" | "admin"),
                g.subject == actor,
                internal && request.role.is_none_or(|role| role == g.role),
                g.need.personal() && g.need.scope == request.action,
                path.iter().all(|p| {
                    policy::duty_covers(
                        p.from,
                        p.until,
                        request.at,
                        request.amount,
                        p.amount_minor,
                        p.objects.contains(&object)
                            && extra.is_none_or(|scope| p.objects.contains(scope)),
                    )
                }),
                request.role.is_some() && self.controls.halted(request.action, Some(actor)),
            ) {
                return Ok((e.version, path.into_iter().cloned().collect()));
            }
        }
        Err(denied())
    }
}

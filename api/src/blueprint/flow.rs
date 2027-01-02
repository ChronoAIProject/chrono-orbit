use super::{
    decision::DecisionTable,
    effect::{EffectIntent, EffectRequest},
    execution::*,
    model::{identifier, instance_id, issue, keys, label},
    policy,
    timers::*,
    workspace::Receipt,
    Failure, Outcome,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowBook {
    #[serde(default)]
    pub effects: Vec<EffectIntent>,
    pub versions: Vec<FlowVersion>,
    pub runs: Vec<FlowRun>,
    pub schedules: Vec<Schedule>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowVersion {
    pub revision: i64,
    pub base: Option<i64>,
    pub author: String,
    pub published: bool,
    pub graph: FlowGraph,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowGraph {
    pub key: String,
    pub entry: String,
    pub fields: Vec<String>,
    pub triggers: Vec<Trigger>,
    pub limits: Limits,
    pub nodes: Vec<FlowNode>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Limits {
    pub depth: u32,
    pub starts: u32,
    pub budget_minor: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowNode {
    pub key: String,
    pub cost_minor: u64,
    pub action: Action,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Branch {
    pub key: String,
    pub role: String,
    pub subject: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowInput {
    pub amount_minor: u64,
    pub values: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub facts: BTreeMap<String, Option<String>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum Trigger {
    Manual,
    Event,
    Callback,
    Daily,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum JoinMode {
    All,
    Any,
    Quorum,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum Action {
    Step {
        next: String,
    },
    Condition {
        threshold_minor: u64,
        below: String,
        otherwise: String,
    },
    Decision {
        table: DecisionTable,
        allow: String,
        deny: String,
        evidence: String,
        escalate: String,
        expired: String,
        timeout: String,
    },
    Join {
        branches: Vec<Branch>,
        mode: JoinMode,
        required: u32,
        distinct: bool,
        seconds: u32,
        success: String,
        failure: String,
        timeout: String,
    },
    Call {
        version: i64,
        times: u32,
        success: String,
        failure: String,
    },
    Wait {
        event: String,
        seconds: u32,
        next: String,
        timeout: String,
    },
    Guild {
        role: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        assignee_node: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reviewer_node: Option<String>,
        goal: String,
        acceptance: String,
        parent: Option<String>,
        blockers: Vec<String>,
        seconds: u32,
        completed: String,
        failed: String,
        rejected: String,
        canceled: String,
        timeout: String,
    },
    Exit {
        ok: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum FlowAction {
    Effect {
        request: EffectRequest,
    },
    Save {
        base: Option<i64>,
        graph: FlowGraph,
    },
    Publish {
        draft: i64,
    },
    Start {
        version: i64,
        trigger: Trigger,
        key: String,
        sequence: Option<u64>,
        input: FlowInput,
    },
    Signal {
        run: String,
        activation: u32,
        key: String,
        signal: Signal,
    },
    Revoke {
        run: String,
        activation: u32,
    },
    Migrate {
        run: String,
        version: i64,
    },
    Resume {
        run: String,
    },
    Schedule {
        version: i64,
        calendar: Calendar,
        input: FlowInput,
    },
}

impl FlowGraph {
    // verus-boundary 85c9f69d845c079d93445a8f6072c8debd891d1254174517218046bc9c072579 mechanical: resolves a key in an immutable node list.
    pub(super) fn node(&self, key: &str) -> Outcome<&FlowNode> {
        self.nodes
            .iter()
            .find(|n| n.key == key)
            .ok_or(Failure::Missing)
    }
    // verus-boundary a84e9f9ce2f56736c0105609aa87eab29df748f5ab3866c55cb24d9978a49e0d Extracts required wire fields and sizes for policy::flow_form.
    pub(super) fn accepts(&self, input: &FlowInput) -> bool {
        policy::plan_items(
            input.facts.len(),
            true,
            input.facts.iter().all(|(k, v)| {
                identifier(k) && !input.values.contains_key(k) && v.as_deref().is_none_or(label)
            }),
        ) && policy::flow_form(
            input.amount_minor,
            self.fields.len(),
            input.values.len(),
            self.fields
                .iter()
                .all(|key| input.values.get(key).is_some_and(|s| label(s))),
        )
    }
    // verus-boundary 58d4fe135b8cca793941ff176a015156f95c69acac3482cba4d27fe238a06b64 Indexes node references and computes graph reachability and termination for policy::path_problem, policy::flow_limits, policy::join_possible and policy::deadline_valid.
    pub(super) fn validate_flow(&self, versions: &[FlowVersion]) -> Outcome<()> {
        let mut errors = vec![];
        let mut error = |path: &str, code| errors.push(issue(format!("/graph/{path}"), code));
        if !identifier(&self.key) {
            error("key", "invalid_identifier")
        }
        if !policy::flow_limits(
            self.nodes.len(),
            self.fields.len(),
            self.limits.depth,
            self.limits.starts,
            self.limits.budget_minor,
        ) {
            error("limits", "invalid_limits")
        }
        if !policy::plan_items(
            self.fields.len(),
            true,
            self.fields.iter().all(|n| identifier(n))
                && self.fields.iter().collect::<BTreeSet<_>>().len() == self.fields.len(),
        ) {
            error("fields", "invalid_form")
        }
        if self.triggers.is_empty()
            || self.triggers.iter().collect::<BTreeSet<_>>().len() != self.triggers.len()
        {
            error("triggers", "invalid_triggers")
        }
        let names = keys(
            self.nodes.iter().map(|n| n.key.as_str()),
            "/graph/nodes",
            &mut errors,
        );
        if !names.contains(self.entry.as_str()) {
            errors.push(issue("/graph/entry", "unknown_node"))
        }
        if !errors.is_empty() {
            return Err(Failure::Invalid(errors));
        }
        let mut outbound = BTreeMap::new();
        for (i, node) in self.nodes.iter().enumerate() {
            let path = format!("/graph/nodes/{i}/action");
            if !policy::safe_minor(node.cost_minor) {
                errors.push(issue(format!("/graph/nodes/{i}/costMinor"), "invalid_cost"))
            }
            let mut invalid = |attr: &str, code| errors.push(issue(format!("{path}/{attr}"), code));
            let links = match &node.action {
                Action::Exit { .. } => vec![],
                Action::Step { next } => vec![("next", next)],
                Action::Condition {
                    threshold_minor,
                    below,
                    otherwise,
                } => {
                    if !policy::safe_minor(*threshold_minor) || *threshold_minor == 0 {
                        invalid("thresholdMinor", "invalid_threshold")
                    }
                    vec![("below", below), ("otherwise", otherwise)]
                }
                Action::Decision {
                    table,
                    allow,
                    deny,
                    evidence,
                    escalate,
                    expired,
                    timeout,
                } => {
                    if !table.valid_table() {
                        invalid("table", "invalid_decision_table")
                    }
                    vec![
                        ("allow", allow),
                        ("deny", deny),
                        ("evidence", evidence),
                        ("escalate", escalate),
                        ("expired", expired),
                        ("timeout", timeout),
                    ]
                }
                Action::Join {
                    branches,
                    mode,
                    required,
                    distinct,
                    seconds,
                    success,
                    failure,
                    timeout,
                } => {
                    let unique = branches
                        .iter()
                        .map(|b| &b.key)
                        .collect::<BTreeSet<_>>()
                        .len()
                        == branches.len();
                    let actors: Vec<_> =
                        branches.iter().filter_map(|b| b.subject.as_ref()).collect();
                    let possible =
                        !distinct || actors.iter().collect::<BTreeSet<_>>().len() == actors.len();
                    if !policy::join_possible(
                        branches.len(),
                        *required as usize,
                        *mode == JoinMode::All,
                        *mode == JoinMode::Any,
                        unique && possible,
                    ) || !branches.iter().all(|b| {
                        identifier(&b.key)
                            && label(&b.role)
                            && b.subject.as_ref().is_none_or(|s| label(s))
                    }) {
                        invalid("branches", "impossible_join")
                    }
                    if !policy::deadline_valid(*seconds) {
                        invalid("seconds", "invalid_deadline")
                    }
                    vec![
                        ("success", success),
                        ("failure", failure),
                        ("timeout", timeout),
                    ]
                }
                Action::Wait {
                    event,
                    seconds,
                    next,
                    timeout,
                } => {
                    if !identifier(event) {
                        invalid("event", "invalid_identifier")
                    }
                    if !policy::deadline_valid(*seconds) {
                        invalid("seconds", "invalid_deadline")
                    }
                    vec![("next", next), ("timeout", timeout)]
                }
                Action::Call {
                    version,
                    times,
                    success,
                    failure,
                } => {
                    if !policy::simulation_limit(*times as usize) {
                        invalid("times", "unbounded_call")
                    }
                    if !versions.iter().any(|v| {
                        v.revision == *version && v.published && v.graph.fields == self.fields
                    }) {
                        invalid("version", "missing_dependency")
                    }
                    vec![("success", success), ("failure", failure)]
                }
                Action::Guild {
                    role,
                    assignee_node,
                    reviewer_node,
                    goal,
                    acceptance,
                    parent,
                    blockers,
                    seconds,
                    completed,
                    failed,
                    rejected,
                    canceled,
                    timeout,
                } => {
                    if !matches!((assignee_node, reviewer_node), (None, None))
                        && !matches!((assignee_node,reviewer_node),(Some(a),Some(r)) if identifier(a) && identifier(r) && a!=r)
                    {
                        invalid("reviewerNode", "invalid_dispatch")
                    }
                    if !label(role)
                        || !label(goal)
                        || !label(acceptance)
                        || !parent.as_ref().is_none_or(|s| label(s))
                        || !policy::plan_items(
                            blockers.len(),
                            true,
                            blockers.iter().all(|id| label(id))
                                && blockers.iter().collect::<BTreeSet<_>>().len() == blockers.len(),
                        )
                    {
                        invalid("role", "invalid_dispatch")
                    }
                    if !policy::deadline_valid(*seconds) {
                        invalid("seconds", "invalid_deadline")
                    }
                    vec![
                        ("completed", completed),
                        ("failed", failed),
                        ("rejected", rejected),
                        ("canceled", canceled),
                        ("timeout", timeout),
                    ]
                }
            };
            for (attr, target) in &links {
                if !names.contains(target.as_str()) {
                    invalid(attr, "unknown_node")
                }
            }
            outbound.insert(node.key.as_str(), links);
        }
        if !errors.is_empty() {
            return Err(Failure::Invalid(errors));
        }
        // Bounded repetition is only possible via Call of an immutable earlier publication.
        let mut pending = vec![self.entry.as_str()];
        let mut reached = BTreeSet::new();
        while let Some(name) = pending.pop() {
            if reached.insert(name) {
                pending.extend(outbound[name].iter().map(|(_, s)| s.as_str()));
            }
        }
        let mut finished = BTreeSet::new();
        for _ in 0..self.nodes.len() {
            let before = finished.len();
            for (name, links) in &outbound {
                if links.iter().all(|(_, s)| finished.contains(s.as_str())) {
                    finished.insert(*name);
                }
            }
            if finished.len() == before {
                break;
            }
        }
        for (i, node) in self.nodes.iter().enumerate() {
            let path = format!("/graph/nodes/{i}");
            match policy::path_problem(
                reached.contains(node.key.as_str()),
                finished.contains(node.key.as_str()),
            ) {
                1 => errors.push(issue(path, "unreachable_node")),
                2 => errors.push(issue(path, "unbounded_cycle")),
                _ => {}
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(Failure::Invalid(errors))
        }
    }
}

// verus-boundary dc2e0854aaea8479ba289424cde4990f097c7aa202b7ffb65aaeafb19e0b815a mechanical: resolves an immutable published revision in one tenant.
pub(super) fn publication(versions: &[FlowVersion], version: i64) -> Outcome<&FlowVersion> {
    versions
        .iter()
        .find(|v| v.published && v.revision == version)
        .ok_or(Failure::Missing)
}

impl FlowBook {
    // verus-boundary fd2a5c7d58c315f4a20bca69e87121f42eb53d06d8d4162e2bb958017463bc0a Project the pinned graph and prior attempts into accept_trigger. Bind any reviewed input before the interpreter records its first decision.
    pub(super) fn start(
        &self,
        author: &str,
        version: i64,
        event: (Trigger, Option<u64>, String),
        input: FlowInput,
        work: Option<super::WorkBinding>,
        now: u64,
    ) -> Outcome<FlowRun> {
        let (trigger, sequence, key) = event;
        let graph = self.latest(version)?;
        let prior = self
            .runs
            .iter()
            .filter(|r| r.flow == graph.key && r.trigger == trigger);
        let fresh = !prior.clone().any(|r| r.key == key);
        let previous = prior.filter_map(|r| r.sequence).max().unwrap_or_default();
        if !policy::accept_trigger(
            trigger != Trigger::Daily && graph.triggers.contains(&trigger),
            fresh,
            trigger == Trigger::Manual,
            sequence.is_some(),
            sequence.unwrap_or_default(),
            previous,
        ) {
            return Err(Failure::Conflict("trigger_conflict"));
        }
        if !label(&key) {
            return Err(Failure::Invalid(vec![issue("/key", "invalid_key")]));
        }
        let mut run = FlowRun::begin(
            graph,
            version,
            author,
            key,
            (trigger, sequence),
            input,
            instance_id(),
        )?;
        run.work = work;
        run.advance(&self.versions, now)?;
        Ok(run)
    }

    // verus-boundary 6bb31dd06c83c18d5dc859bd7b2672fa1f06a260c38b1a878bcf1d4623a40994 Looks up the most recent published graph with the same key for policy::current_publication.
    pub(super) fn latest(&self, version: i64) -> Outcome<&FlowGraph> {
        let g = &publication(&self.versions, version)?.graph;
        let current = self
            .versions
            .iter()
            .rev()
            .find(|v| v.published && v.graph.key == g.key)
            .ok_or(Failure::Missing)?;
        if !policy::current_publication(current.revision, version) {
            return Err(Failure::Conflict("publication_changed"));
        }
        Ok(g)
    }
    // verus-boundary 168f79c790f478ee7596c1a5de50f6a721305c6d8a6bcf9beb088a3f23e217b3 Decodes the action and extracts revision, input and sequence facts for policy::can_publish, policy::daily_allowed, policy::accept_trigger and the pinned interpreter.
    pub(super) fn change(
        &mut self,
        author: &str,
        action: FlowAction,
        receipt: &mut Receipt,
        now: u64,
    ) -> Outcome<()> {
        let revision = receipt.revision;
        match action {
            FlowAction::Effect { request } => self.effect_request(author, request, receipt, now)?,
            FlowAction::Save { base, graph } => {
                graph.validate_flow(&self.versions)?;
                if self
                    .versions
                    .iter()
                    .rev()
                    .find(|v| v.graph.key == graph.key)
                    .map(|v| v.revision)
                    != base
                {
                    return Err(Failure::Conflict("draft_changed"));
                }
                self.versions.push(FlowVersion {
                    revision,
                    base,
                    author: author.into(),
                    graph,
                    published: false,
                });
            }
            FlowAction::Publish { draft } => {
                let prior = self
                    .versions
                    .iter()
                    .find(|v| v.revision == draft)
                    .ok_or(Failure::Missing)?;
                let key = &prior.graph.key;
                if !policy::can_publish(
                    !prior.published,
                    self.versions
                        .iter()
                        .rev()
                        .find(|v| v.graph.key == *key)
                        .is_some_and(|v| v.revision == draft),
                ) {
                    return Err(Failure::Conflict("draft_changed"));
                }
                prior.graph.validate_flow(&self.versions)?;
                // A future slot is a new run. Suspend incompatible calendars instead of starting stale work.
                for schedule in self
                    .schedules
                    .iter_mut()
                    .filter(|s| s.flow == *key && (s.consumed as usize) < s.slots.len())
                {
                    schedule.paused = !policy::daily_allowed(
                        prior.graph.accepts(&schedule.input),
                        prior.graph.triggers.contains(&Trigger::Daily),
                        true,
                        false,
                    );
                    if !schedule.paused {
                        schedule.version = revision
                    }
                }
                self.versions.push(FlowVersion {
                    revision,
                    base: Some(draft),
                    author: author.into(),
                    graph: prior.graph.clone(),
                    published: true,
                });
            }
            FlowAction::Schedule {
                version,
                calendar,
                input,
            } => {
                let graph = self.latest(version)?;
                let slots = calendar.slots()?;
                if !policy::daily_allowed(
                    graph.accepts(&input),
                    graph.triggers.contains(&Trigger::Daily),
                    slots.first().is_some_and(|t| *t > now),
                    false,
                ) {
                    return Err(Failure::Invalid(vec![issue(
                        "/calendar",
                        "invalid_schedule",
                    )]));
                }
                if self
                    .schedules
                    .iter()
                    .any(|s| s.flow == graph.key && s.slots.iter().any(|t| slots.contains(t)))
                {
                    return Err(Failure::Conflict("duplicate_schedule"));
                }
                self.schedules.push(Schedule {
                    version,
                    flow: graph.key.clone(),
                    author: author.into(),
                    calendar,
                    slots,
                    input,
                    paused: false,
                    consumed: 0,
                });
                receipt.version = version;
            }
            FlowAction::Start {
                version,
                trigger,
                key,
                sequence,
                input,
            } => {
                let run =
                    self.start(author, version, (trigger, sequence, key), input, None, now)?;
                receipt.instance = Some(run.id.clone());
                receipt.version = version;
                self.runs.push(run);
            }
            action => {
                let id = match &action {
                    FlowAction::Signal { run, .. }
                    | FlowAction::Revoke { run, .. }
                    | FlowAction::Migrate { run, .. }
                    | FlowAction::Resume { run } => run,
                    _ => unreachable!(),
                };
                let row = self
                    .runs
                    .iter()
                    .position(|r| r.id == *id)
                    .ok_or(Failure::Missing)?;
                let mut item = self.runs[row].clone();
                match action {
                    FlowAction::Signal {
                        activation,
                        key,
                        signal,
                        ..
                    } => item.wake(&self.versions, now, author, activation, key, signal)?,
                    FlowAction::Revoke { activation, .. } => {
                        item.revoke_decision(&self.versions, activation, author, now)?
                    }
                    FlowAction::Migrate { version, .. } => {
                        let target = self.latest(version)?;
                        item.migrate(&self.versions, target, version, now, author)?
                    }
                    FlowAction::Resume { .. } => item.resume(now, author)?,
                    _ => unreachable!(),
                }
                receipt.instance = Some(item.id.clone());
                receipt.version = item.version;
                self.runs[row] = item;
            }
        }
        Ok(())
    }
}

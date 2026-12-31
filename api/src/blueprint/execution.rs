use super::{
    dispatch::DispatchReport,
    flow::*,
    model::{issue, label},
    policy, Failure, Outcome,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowRun {
    pub id: String,
    pub flow: String,
    pub version: i64,
    pub author: String,
    pub trigger: Trigger,
    pub key: String,
    pub sequence: Option<u64>,
    pub input: FlowInput,
    pub stack: Vec<Frame>,
    pub activation: u32,
    pub starts: u32,
    pub spent_minor: u64,
    pub deadline: Option<u64>,
    pub votes: Vec<Vote>,
    pub trace: Vec<Trace>,
    pub reports: Vec<DispatchReport>,
    pub paused: Vec<String>,
    pub result: Option<bool>,
    pub reason: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Frame {
    pub version: i64,
    pub step: String,
    pub iteration: u32,
    pub start_base: u32,
    pub cost_base: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Vote {
    pub branch: String,
    pub approved: bool,
    pub subject: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Trace {
    pub at: u64,
    pub version: i64,
    pub step: String,
    pub activation: u32,
    pub outcome: String,
    pub author: String,
    pub key: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum Signal {
    Event { name: String },
    Vote { branch: String, approved: bool },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FlowSample {
    pub graph: FlowGraph,
    pub input: FlowInput,
    pub events: Vec<SampleEvent>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum SampleEvent {
    Signal { subject: String, signal: Signal },
    Timeout {},
}

impl FlowRun {
    // verus-boundary 109ab2d563abf5de9f7e875b6949448647d307c7ac3d8704e8d6d76693544bf5 Encodes a root frame and initial counters after policy::flow_form validates the wire input.
    pub(super) fn begin(
        g: &FlowGraph,
        version: i64,
        author: &str,
        key: String,
        event: (Trigger, Option<u64>),
        input: FlowInput,
        id: String,
    ) -> Outcome<Self> {
        if !g.accepts(&input) {
            return Err(Failure::Invalid(vec![issue("/input", "invalid_form")]));
        }
        Ok(Self {
            id,
            flow: g.key.clone(),
            version,
            author: author.into(),
            key,
            trigger: event.0,
            sequence: event.1,
            input,
            stack: vec![Frame {
                version,
                step: g.entry.clone(),
                iteration: 0,
                start_base: 0,
                cost_base: 0,
            }],
            activation: 0,
            starts: 1,
            spent_minor: 0,
            deadline: None,
            votes: vec![],
            trace: vec![],
            reports: vec![],
            paused: vec![],
            result: None,
            reason: None,
        })
    }
    // verus-boundary ea41a9d22823e9ba8d78ce90a70352b6def29759bdc2c4d576daf39f54bbfbd3 mechanical: reads the current frame from the nonempty persisted stack.
    pub(super) fn current(&self) -> &Frame {
        self.stack.last().expect("run keeps its root")
    }
    // verus-boundary c0960a072ad1e89d06253ead6fe825a2365cf2fc042749f1a0f454abe207169d mechanical: resolves the persisted frame to its pinned node action.
    pub(super) fn action<'a>(&self, versions: &'a [FlowVersion]) -> Outcome<&'a Action> {
        let f = self.current();
        Ok(&publication(versions, f.version)?
            .graph
            .node(&f.step)?
            .action)
    }
    // verus-boundary d0228d556d074b023f6c39f9db0afdae7502dc29bafae9ef33b6af3956774a29 mechanical: encodes the activation, actor, timestamp and outcome in a trace row.
    pub(super) fn log_step(&mut self, now: u64, author: &str, outcome: &str, key: Option<String>) {
        let f = self.current();
        self.trace.push(Trace {
            at: now,
            version: f.version,
            step: f.step.clone(),
            activation: self.activation,
            outcome: outcome.into(),
            author: author.into(),
            key,
        })
    }
    // verus-boundary e3af0a140bdf2a3e73bb70b049066861db6cf17831bfd8c59204586d036bad36 mechanical: installs the chosen target and clears branch state belonging to the previous activation.
    pub(super) fn route(&mut self, to: &str) {
        let f = self.stack.last_mut().expect("run keeps its root");
        f.step = to.into();
        f.iteration = 0;
        self.deadline = None;
        self.votes.clear();
    }
    // verus-boundary 38f903f7016e17d7f63f4ec4833fa9a3e4442d2fce42b5e4d95d8a8927533fe1 mechanical: encodes the failure result and trace for the resource exhaustion reported by the interpreter.
    fn exhausted(&mut self, now: u64, code: &str) {
        self.log_step(now, "system", code, None);
        self.result = Some(false);
        self.reason = Some(code.into())
    }
    // Acyclic local edges, previously published dependencies and the per-root launch ceiling bound this loop.
    // verus-boundary 2b8e0a7605faf49f71a4367cc8bd6f7491ff96c1eda6ad49fc0d017e22ca973d Maps the pinned stack to policy::affordable, policy::lower_path, policy::can_call and policy::return_from_call and records their selected edges.
    pub(super) fn advance(&mut self, versions: &[FlowVersion], now: u64) -> Outcome<()> {
        loop {
            let current = self.current();
            let node = publication(versions, current.version)?
                .graph
                .node(&current.step)?;
            if current.iteration == 0 {
                let total = self.spent_minor + node.cost_minor;
                for f in &self.stack {
                    let limits = &publication(versions, f.version)?.graph.limits;
                    if !policy::affordable(total - f.cost_base, limits.budget_minor) {
                        self.exhausted(now, "budget_exhausted");
                        return Ok(());
                    }
                }
                self.spent_minor = total;
                self.activation += 1;
                self.log_step(now, "system", "enter", None);
            }
            match &node.action {
                Action::Step { next } => self.route(next),
                Action::Condition {
                    threshold_minor,
                    below,
                    otherwise,
                } => {
                    let low = policy::lower_path(self.input.amount_minor, *threshold_minor);
                    self.log_step(now, "system", if low { "below" } else { "otherwise" }, None);
                    self.route(if low { below } else { otherwise })
                }
                Action::Join { seconds, .. }
                | Action::Wait { seconds, .. }
                | Action::Guild { seconds, .. } => {
                    self.deadline = Some(now + u64::from(*seconds));
                    return Ok(());
                }
                Action::Call { version, .. } => {
                    for (i, f) in self.stack.iter().enumerate() {
                        let limits = &publication(versions, f.version)?.graph.limits;
                        if !policy::can_call(
                            self.stack.len() - i,
                            limits.depth,
                            self.starts - f.start_base,
                            limits.starts,
                        ) {
                            self.exhausted(now, "launch_limit");
                            return Ok(());
                        }
                    }
                    let entry = publication(versions, *version)?.graph.entry.clone();
                    self.stack.last_mut().unwrap().iteration += 1;
                    self.stack.push(Frame {
                        version: *version,
                        step: entry,
                        iteration: 0,
                        start_base: self.starts,
                        cost_base: self.spent_minor,
                    });
                    self.starts += 1;
                }
                Action::Exit { ok } => {
                    self.log_step(now, "system", if *ok { "success" } else { "failure" }, None);
                    if self.stack.len() == 1 {
                        self.result = Some(*ok);
                        return Ok(());
                    }
                    self.stack.pop();
                    let Action::Call {
                        times,
                        success,
                        failure,
                        ..
                    } = self.action(versions)?
                    else {
                        return Err(Failure::Unavailable);
                    };
                    match policy::return_from_call(*ok, self.current().iteration, *times) {
                        1 => self.route(success),
                        2 => self.route(failure),
                        _ => {}
                    }
                }
            }
        }
    }

    // verus-boundary 6bf1de5473d421e5fde215641e9fc03c4dc0558a164be4f5be253529261d592b Projects persisted vote and event facts into policy::can_wake, policy::branch_allowed, policy::remaining_branch and policy::resolve_join and records the selected edge.
    pub(super) fn wake(
        &mut self,
        versions: &[FlowVersion],
        now: u64,
        author: &str,
        activation: u32,
        key: String,
        signal: Signal,
    ) -> Outcome<()> {
        let fresh = label(&key) && !self.trace.iter().any(|e| e.key.as_ref() == Some(&key));
        if !policy::can_wake(
            self.deadline.is_some(),
            !self.paused.is_empty(),
            activation,
            self.activation,
            now,
            self.deadline.unwrap_or_default(),
            fresh,
        ) {
            return Err(Failure::Conflict("stale_signal"));
        }
        let next = match (self.action(versions)?, signal) {
            (Action::Wait { event, next, .. }, Signal::Event { name }) if name == *event => {
                self.log_step(now, author, &name, Some(key));
                next
            }
            (
                Action::Join {
                    branches,
                    required,
                    success,
                    failure,
                    distinct,
                    ..
                },
                Signal::Vote { branch, approved },
            ) => {
                let assigned = branches
                    .iter()
                    .find(|b| b.key == branch)
                    .is_some_and(|b| b.subject.as_deref().is_none_or(|s| s == author));
                if !policy::branch_allowed(
                    !self.votes.iter().any(|v| v.branch == branch),
                    assigned,
                    *distinct,
                    !self.votes.iter().any(|v| v.subject == author),
                ) {
                    return Err(Failure::Conflict("branch_unavailable"));
                }
                self.log_step(now, author, &format!("{branch}:{approved}"), Some(key));
                self.votes.push(Vote {
                    branch,
                    subject: author.into(),
                    approved,
                });
                match policy::resolve_join(
                    self.votes.iter().filter(|v| v.approved).count(),
                    branches
                        .iter()
                        .filter(|b| {
                            policy::remaining_branch(
                                !self.votes.iter().any(|v| v.branch == b.key),
                                *distinct,
                                self.votes
                                    .iter()
                                    .any(|v| Some(&v.subject) == b.subject.as_ref()),
                            )
                        })
                        .count(),
                    *required as usize,
                ) {
                    1 => {
                        self.log_step(now, "system", "joined", None);
                        success
                    }
                    2 => {
                        self.log_step(now, "system", "join_failed", None);
                        failure
                    }
                    _ => return Ok(()),
                }
            }
            _ => return Err(Failure::Conflict("unexpected_signal")),
        };
        self.route(next);
        self.advance(versions, now)
    }
    // verus-boundary fd18356ab89209fd6c082d061dea9dfd60e74218d4c90e13475bcf746470a0c7 mechanical: extracts the typed timeout target after policy::time_due or a simulated deadline.
    pub(super) fn expire(&mut self, versions: &[FlowVersion], now: u64) -> Outcome<()> {
        let target = match self.action(versions)? {
            Action::Wait { timeout, .. }
            | Action::Join { timeout, .. }
            | Action::Guild { timeout, .. } => timeout,
            _ => return Err(Failure::Conflict("not_waiting")),
        };
        self.log_step(now, "clock", "timeout", None);
        self.route(target);
        self.advance(versions, now)
    }
    // verus-boundary 59928811acba99dde88f45ecbf15f64215064935fbf790e85adf806af95233f9 Projects the pinned and proposed step into policy::migration_requested and policy::can_migrate and records affected frames.
    pub(super) fn migrate(
        &mut self,
        versions: &[FlowVersion],
        target: &FlowGraph,
        version: i64,
        now: u64,
        author: &str,
    ) -> Outcome<()> {
        let current = &publication(versions, self.version)?.graph;
        let same = target
            .node(&self.current().step)
            .is_ok_and(|n| Some(&n.action) == self.action(versions).ok());
        let dispatched = matches!(self.action(versions)?, Action::Guild { .. });
        let expired = now >= self.deadline.unwrap_or_default();
        if !policy::migration_requested(
            self.flow == target.key,
            version,
            self.version,
            self.deadline.is_some(),
            dispatched,
            expired,
        ) {
            return Err(Failure::Conflict("migration_unavailable"));
        }
        if !policy::can_migrate(
            same,
            target.fields == current.fields && target.limits == current.limits,
            self.stack.len() > 1,
            dispatched,
            expired,
        ) {
            self.paused = self
                .stack
                .iter()
                .map(|f| format!("v{}/{}", f.version, f.step))
                .collect();
            self.log_step(now, author, &format!("paused_for_v{version}"), None);
        } else {
            self.log_step(now, author, &format!("migrated_to_v{version}"), None);
            self.version = version;
            self.stack[0].version = version;
            self.paused.clear();
            self.activation += 1;
        }
        Ok(())
    }
    // verus-boundary 754b33bf2ab2bb7a9d43c5274efcbc5c29f62f85368cf97341252f105793c643 mechanical: clears the recorded migration hold on the original frame and appends its audit event.
    pub(super) fn resume(&mut self, now: u64, author: &str) -> Outcome<()> {
        if self.paused.is_empty() {
            return Err(Failure::Conflict("not_paused"));
        }
        self.paused.clear();
        self.log_step(now, author, "resumed_original", None);
        Ok(())
    }
}

impl FlowBook {
    // verus-boundary d0bb928aa727eb3f9c384f5f56a80b1c65055e00d712cfe5b2e5d1107ff3fd8f Decodes bounded synthetic events and runs the same interpreter with policy::can_wake on an isolated in-memory version.
    pub(super) fn simulate_flow(mut self, sample: FlowSample) -> Outcome<FlowRun> {
        let FlowSample {
            graph,
            input,
            events,
        } = sample;
        graph.validate_flow(&self.versions)?;
        if events.len() > 64 {
            return Err(Failure::Invalid(vec![issue("/events", "too_many_events")]));
        }
        let mut run = FlowRun::begin(
            &graph,
            0,
            "preview",
            "sample".into(),
            (Trigger::Manual, None),
            input,
            "preview".into(),
        )?;
        self.versions.push(FlowVersion {
            revision: 0,
            base: None,
            author: "preview".into(),
            published: true,
            graph,
        });
        let mut now = 0;
        run.advance(&self.versions, now)?;
        for (i, event) in events.into_iter().enumerate() {
            match event {
                SampleEvent::Signal { subject, signal } => {
                    if !label(&subject) {
                        return Err(Failure::Invalid(vec![issue("/events", "invalid_subject")]));
                    }
                    run.wake(
                        &self.versions,
                        now,
                        &subject,
                        run.activation,
                        format!("sample{i}"),
                        signal,
                    )?
                }
                SampleEvent::Timeout {} => {
                    now = run.deadline.ok_or(Failure::Conflict("not_waiting"))?;
                    run.expire(&self.versions, now)?
                }
            }
        }
        Ok(run)
    }
}

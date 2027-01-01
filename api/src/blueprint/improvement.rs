//! Annual meeting decisions. The workflow owns the ticket. Only a separate
//! measurement can establish whether that intervention improved the metric.
use super::{
    accounting::check_text, annual_member, ledger, parse, policy, request_key, AnnualDuty, App,
    Bytes, Change, DeskRequest, DispatchReport, DispatchState, DutyRole, Failure, FiscalYear,
    FlowAction, FlowInput, HeaderMap, JournalStamp, Json, Method, Outcome, Path, Receipt, State,
    Workspace,
};
use crate::identity::now;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Cadence {
    Weekly,
    Monthly,
    Quarterly,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MetricVerdict {
    Pending,
    OnTarget,
    Correction,
    Reopen,
    Pass,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Learning {
    Adopt,
    Withdraw,
    Continue,
    Reopen,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ImprovementAction {
    Launch {
        plan: i64,
        goal: String,
        rule: MeasureRule,
        before: SampleWindow,
        order: TrialOrder,
    },
    Revise {
        previous: String,
        order: TrialOrder,
    },
    Study {
        key: String,
        meeting: String,
        lesson: String,
        decision: Learning,
        after: SampleWindow,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RevenueEvent {
    /// Stable ID in the pinned source. Identical repeats count once. A changed repeat conflicts.
    pub event: String,
    pub at: u64,
    /// Gross order revenue in plan currency minor units. Sum of unique events is the denominator.
    pub revenue: u64,
    /// Refunds for this order in the same unit. Their sum is the numerator.
    pub refund: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SampleWindow {
    /// Inclusive UTC epoch second. A retest starts strictly after the verified execution.
    pub start: u64,
    /// Exclusive UTC epoch second. Keep the same duration for each retest.
    pub end: u64,
    pub evidence: String,
    pub events: Vec<RevenueEvent>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MeasureRule {
    pub cadence: Cadence,
    /// No decision before window.end + delaySeconds.
    pub delay_seconds: u32,
    pub minimum: u32,
    /// Inclusive limit. Compare refund * 10000 <= revenue * refundBps without rounding.
    pub refund_bps: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RevenueGoal {
    pub plan: i64,
    pub goal: String,
    pub result: String,
    pub owner: String,
    pub source: String,
    pub unit: String,
    pub target: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Measure {
    pub verdict: MetricVerdict,
    pub sample: SampleWindow,
    pub duplicates: usize,
    pub revenue: u64,
    pub refund: u64,
    pub mature: bool,
    pub known: bool,
    pub met: bool,
    pub within: bool,
    pub stable: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrialOrder {
    pub key: String,
    pub meeting: String,
    pub cause: String,
    pub hypothesis: String,
    pub strategy: String,
    pub due: u64,
    pub version: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrialOutcome {
    pub stamp: JournalStamp,
    pub meeting: String,
    pub lesson: String,
    pub decision: Learning,
    pub after: Measure,
    pub ticket: String,
    pub executed_at: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Experiment {
    pub stamp: JournalStamp,
    pub order: TrialOrder,
    pub run: String,
    pub dispatch: String,
    pub outcome: Option<TrialOutcome>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Improvement {
    pub year: u32,
    pub target: RevenueGoal,
    pub rule: MeasureRule,
    pub baseline: Measure,
    pub rounds: Vec<Experiment>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrialStatus {
    pub key: String,
    pub escalated_at: Option<u64>,
    pub ready: bool,
    pub report: Option<DispatchReport>,
    pub executed_at: Option<u64>,
    pub failed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ImprovementView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub revision: i64,
    pub edition: i64,
    pub can_open: bool,
    pub can_review: bool,
    pub targets: Vec<RevenueGoal>,
    pub cases: Vec<Improvement>,
    pub jobs: Vec<TrialStatus>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ImprovementCommand {
    pub year: u32,
    pub edition: i64,
    pub expected_revision: i64,
    pub action: ImprovementAction,
}

impl Improvement {
    // All later rounds start from the last checked observation, never from a new user-supplied baseline.
    // verus-boundary 8c789f3981de1b5c9bf816425f7e46cd3fc378aa88858ab1b3e4c65d35c24652 Finds the last sealed observation for comparison with refund_stable.
    fn prior_measure(&self) -> &Measure {
        self.rounds
            .iter()
            .rev()
            .find_map(|r| r.outcome.as_ref())
            .map_or(&self.baseline, |o| &o.after)
    }
}

impl Workspace {
    // verus-boundary 34e65a8fcdaa70f91784c61d33ba4ae88de3f0f552183ada35fc40f3f94e4891 Projects the latest fiscal plan into trial_goal without exposing unrelated readings or projects.
    fn revenue_targets(&self, year: u32) -> Vec<RevenueGoal> {
        let Some(p) = self.strategy.iter().rev().find(|p| p.plan.year == year) else {
            return vec![];
        };
        let unit = format!("{} minor", p.plan.currency);
        p.plan
            .goals
            .iter()
            .filter(|g| policy::trial_goal(g.unit == unit, g.target, check_text(&g.source)))
            .map(|g| RevenueGoal {
                plan: p.version,
                goal: g.key.clone(),
                result: g.result.clone(),
                owner: g.owner.clone(),
                source: g.source.clone(),
                unit: g.unit.clone(),
                target: g.target as u64,
            })
            .collect()
    }

    // verus-boundary 33029b256fdef1a21fdbc9490e3eae1425db061c8ae2be443dc4e1c9b5e56513 Indexes source events and maps checked sums to metric_event, unique_reading, metric_known, refund_within and refund_stable.
    fn measure(
        &self,
        target: &RevenueGoal,
        rule: &MeasureRule,
        mut sample: SampleWindow,
        prior: Option<&Measure>,
        at: u64,
    ) -> Outcome<Measure> {
        let invalid = || Failure::Conflict("metric_invalid");
        if !policy::trial_input(
            sample.start < sample.end,
            sample.end,
            check_text(&sample.evidence),
            rule.minimum,
            rule.refund_bps,
        ) {
            return Err(invalid());
        }
        // A source event may contribute to one sealed observation only, across meetings and retries.
        let mut existing = BTreeSet::new();
        for case in self
            .improvements
            .iter()
            .filter(|c| c.target.source == target.source)
        {
            for m in std::iter::once(&case.baseline).chain(
                case.rounds
                    .iter()
                    .filter_map(|r| r.outcome.as_ref().map(|o| &o.after)),
            ) {
                if sample.evidence == m.sample.evidence {
                    return Err(Failure::Conflict("sample_reused"));
                }
                existing.extend(m.sample.events.iter().map(|o| o.event.as_str()));
            }
        }
        let mut unique = BTreeMap::new();
        let count = sample.events.len();
        let (mut revenue, mut refund) = (0u64, 0u64);
        for event in sample.events.drain(..) {
            if !check_text(&event.event)
                || !policy::metric_event(
                    sample.start,
                    sample.end,
                    event.at,
                    event.revenue,
                    event.refund,
                    !existing.contains(event.event.as_str()),
                )
            {
                return Err(invalid());
            }
            let old = unique.get(&event.event);
            if !policy::unique_reading(old.is_some(), old == Some(&event)) {
                return Err(Failure::Conflict("metric_conflict"));
            }
            if old.is_none() {
                revenue = revenue
                    .checked_add(event.revenue)
                    .filter(|v| policy::safe_minor(*v))
                    .ok_or(Failure::Capacity)?;
                refund = refund.checked_add(event.refund).ok_or(Failure::Capacity)?;
                unique.insert(event.event.clone(), event);
            }
        }
        let mature = policy::metric_window(
            sample.start,
            sample.end,
            rule.delay_seconds,
            at,
            rule.minimum,
            rule.refund_bps,
        );
        let known = policy::metric_known(mature, unique.len(), rule.minimum);
        let duplicates = count - unique.len();
        sample.events = unique.into_values().collect();
        let met = known && revenue >= target.target;
        let within = known && policy::refund_within(revenue, refund, rule.refund_bps);
        let stable = known
            && prior.is_none_or(|m| policy::refund_stable(revenue, refund, m.revenue, m.refund));
        let verdict = if !known {
            MetricVerdict::Pending
        } else if prior.is_some() {
            if policy::improvement_pass(known, met, within, stable) {
                MetricVerdict::Pass
            } else {
                MetricVerdict::Reopen
            }
        } else if policy::improvement_due(known, met, within) {
            MetricVerdict::Correction
        } else {
            MetricVerdict::OnTarget
        };
        Ok(Measure {
            verdict,
            sample,
            duplicates,
            revenue,
            refund,
            mature,
            known,
            met,
            within,
            stable,
        })
    }

    // verus-boundary 8fc6775daa567f04043490e989198a6cc641c606cd3852de4ba9dfc2f4589681 Joins the original desk assignment, decision, control steps and Guild trace for trial_execution and trial_clearance.
    fn trial_status(&self, r: &Experiment, at: u64) -> Outcome<TrialStatus> {
        let agenda = self
            .workflows
            .desk
            .agenda
            .iter()
            .find(|a| a.key == r.order.key)
            .ok_or(Failure::Unavailable)?;
        let assignment = agenda.assignment.as_ref().ok_or(Failure::Unavailable)?;
        let run = self
            .workflows
            .runs
            .iter()
            .find(|run| run.id == r.run)
            .ok_or(Failure::Unavailable)?;
        let report = run.reports.iter().find(|p| p.key == r.dispatch);
        let observed = run
            .trace
            .iter()
            .find(|x| x.key.as_ref() == Some(&r.dispatch) && x.outcome == "guild:Completed");
        let exact = assignment.run == r.run
            && assignment.dispatch == r.dispatch
            && run.version == r.order.version;
        let verified = policy::trial_execution(
            exact,
            observed.is_some_and(|trace| {
                self.send_allowed(run, trace.at)
                    && self.controls.cases.iter().any(|case| {
                        policy::trial_clearance(
                            case.item.run.as_ref() == Some(&r.run) && case.item.object == run.key,
                            case.action == "correct" && case.item.amount_minor == 0,
                            case.stage == super::DispositionStage::Authorized,
                            case.steps.first().is_some_and(|s| {
                                s.actor == r.stamp.subject && s.revision > r.stamp.revision
                            }),
                            case.steps.iter().all(|s| s.at <= trace.at),
                        )
                    })
            }),
            report.is_some_and(|p| p.state == DispatchState::Completed),
            run.result == Some(true),
            !run.decisions.is_empty() && run.decisions.iter().all(|d| d.revoked_by.is_none()),
            report.is_some_and(|p| check_text(&p.ticket) && check_text(&p.evidence)),
        );
        let ready = run
            .dispatch(&self.workflows.versions, at)?
            .is_some_and(|d| d.key == r.dispatch)
            && self.send_allowed(run, at)
            && run.permitted(&self.workflows.versions, at);
        Ok(TrialStatus {
            key: r.order.key.clone(),
            escalated_at: agenda.escalated_at,
            ready,
            report: report.cloned(),
            executed_at: observed.filter(|_| verified).map(|e| e.at),
            failed: exact
                && run.result == Some(false)
                && report.is_some_and(|p| p.state != DispatchState::Completed),
        })
    }

    // verus-boundary e0fa7e746639b726cebf0f969431cfdd0ac5fa0562d085645d6ebfabca77f43b Stages two desk requests with the same revision and only retains the run after trial_dispatch.
    fn order_trial(
        &mut self,
        stamp: JournalStamp,
        order: TrialOrder,
        owner: &str,
    ) -> Outcome<Experiment> {
        if !check_text(&order.cause)
            || !check_text(&order.strategy)
            || !check_text(&order.hypothesis)
            || !check_text(&order.meeting)
        {
            return Err(Failure::Conflict("trial_invalid"));
        }
        let mut receipt = Receipt {
            revision: stamp.revision,
            version: stamp.revision,
            instance: None,
        };
        let requests = [
            DeskRequest::Propose {
                key: order.key.clone(),
                meeting: order.meeting.clone(),
                topic: order.cause.clone(),
            },
            DeskRequest::Resolve {
                key: order.key.clone(),
                decision: order.strategy.clone(),
                subject: owner.into(),
                due: order.due,
                version: order.version,
                input: FlowInput {
                    amount_minor: 0,
                    values: BTreeMap::from([("brief".into(), order.strategy.clone())]),
                    facts: BTreeMap::new(),
                },
            },
        ];
        // Failure drops the staged agenda together with the run. No external call is made here.
        let mut book = self.workflows.clone();
        for request in requests {
            self.templates.guard(&Change::Flow {
                action: FlowAction::Desk {
                    request: request.clone(),
                },
            })?;
            book.desk_change(&stamp.subject, request, &mut receipt, stamp.at)?;
        }
        let job = book
            .desk
            .agenda
            .last()
            .and_then(|a| a.assignment.as_ref())
            .ok_or(Failure::Unavailable)?;
        let run = book.runs.last().ok_or(Failure::Unavailable)?;
        if !policy::trial_dispatch(
            !run.decisions.is_empty(),
            run.decisions.iter().all(|d| d.binding.action == "correct"),
            run.id == job.run,
        ) {
            return Err(Failure::Conflict("correction_required"));
        }
        let trial = Experiment {
            stamp,
            order,
            run: job.run.clone(),
            dispatch: job.dispatch.clone(),
            outcome: None,
        };
        self.workflows = book;
        Ok(trial)
    }

    // verus-boundary 492b5fef698a43eb3bd7c7eb044e2d744f56bfefeca2b46825807b5e3b70c9db Resolves annual duty chains from the effective charter for trial_order and review capability.
    fn improvement_access(
        &self,
        subject: &str,
        role: &str,
        year: u32,
        at: u64,
    ) -> Outcome<(i64, bool, bool)> {
        let access = |action, required| {
            self.annual_duty(
                subject,
                role,
                AnnualDuty {
                    action,
                    year,
                    role: required,
                    amount: 0,
                    at,
                },
            )
        };
        let (edition, _) = access("improve", None)?;
        let open = policy::trial_order(
            role == "admin",
            access("improve", Some(DutyRole::Handle)).is_ok(),
            access("annual_plan", None).is_ok(),
        );
        Ok((
            edition,
            open,
            access("improve", Some(DutyRole::Review)).is_ok(),
        ))
    }

    // verus-boundary 6b2e2296f1a75500eebf347a55d8ff253df9b5ee4a5f89cb70528ea79471f47e Applies trial_order and scoped annual_duty to both fresh submissions and receipt recovery.
    fn trial_mandate(
        &self,
        subject: &str,
        role: &str,
        cmd: &ImprovementCommand,
        at: u64,
    ) -> Outcome<Vec<super::DutyGrant>> {
        let study = matches!(cmd.action, ImprovementAction::Study { .. });
        let grants = self.annual_duty(
            subject,
            role,
            AnnualDuty {
                action: "improve",
                year: cmd.year,
                role: Some(if study {
                    DutyRole::Review
                } else {
                    DutyRole::Handle
                }),
                amount: 0,
                at,
            },
        );
        if !study
            && !policy::trial_order(
                role == "admin",
                grants.is_ok(),
                self.annual_duty(
                    subject,
                    role,
                    AnnualDuty {
                        action: "annual_plan",
                        year: cmd.year,
                        role: None,
                        amount: 0,
                        at,
                    },
                )
                .is_ok(),
            )
        {
            return Err(Failure::Auth(crate::DENIED));
        }
        grants.map(|x| x.1)
    }

    // verus-boundary 5e8a95ed0655ecac07769a2ed5d029a90b8412d5ed76ecf2c3afecd890ee40c2 Joins annual plan, source windows and workflow evidence using next_revision, improvement_due, trial_revision, trial_reviewer, improvement_pass and trial_decision.
    pub(super) fn improve(
        &mut self,
        subject: &str,
        role: &str,
        cmd: ImprovementCommand,
        at: u64,
        preview: bool,
    ) -> Outcome<(Receipt, Measure)> {
        let chain = self.trial_mandate(subject, role, &cmd, at)?;
        let revision = policy::next_revision(self.revision, cmd.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let year = cmd.year;
        if self.governance.effective(at).map(|e| e.version) != Some(cmd.edition) {
            return Err(Failure::Conflict("duty_unconfirmed"));
        }
        let stamp = JournalStamp {
            subject: subject.into(),
            revision,
            edition: cmd.edition,
            at,
            chain,
        };
        let mut receipt = Receipt {
            revision,
            version: revision,
            instance: None,
        };
        let locate = |key: &str| {
            self.improvements
                .iter()
                .position(|c| c.year == year && c.rounds.last().is_some_and(|r| r.order.key == key))
                .ok_or(Failure::Conflict("trial_stale"))
        };
        let measure = match cmd.action {
            ImprovementAction::Launch {
                plan,
                goal,
                rule,
                before,
                order,
            } => {
                let target = self
                    .revenue_targets(year)
                    .into_iter()
                    .find(|t| t.plan == plan && t.goal == goal)
                    .ok_or(Failure::Conflict("plan_stale"))?;
                if self.improvements.iter().any(|c| {
                    c.year == year
                        && c.target.goal == goal
                        && c.rounds.last().is_some_and(|r| {
                            r.outcome.as_ref().is_none_or(|o| {
                                matches!(o.decision, Learning::Reopen | Learning::Continue)
                            })
                        })
                }) {
                    return Err(Failure::Conflict("trial_open"));
                }
                let baseline = self.measure(&target, &rule, before, None, at)?;
                if preview {
                    return Ok((receipt, baseline));
                }
                if baseline.verdict != MetricVerdict::Correction {
                    return Err(Failure::Conflict("deviation_required"));
                }
                let r = self.order_trial(stamp, order, &target.owner)?;
                receipt.instance = Some(r.run.clone());
                self.improvements.push(Improvement {
                    year,
                    target,
                    rule,
                    baseline: baseline.clone(),
                    rounds: vec![r],
                });
                baseline
            }
            ImprovementAction::Revise { previous, order } => {
                let i = locate(&previous)?;
                let c = &self.improvements[i];
                let last = c.rounds.last().ok_or(Failure::Missing)?;
                let open = match &last.outcome {
                    Some(o) => matches!(o.decision, Learning::Reopen | Learning::Continue),
                    None => self.trial_status(last, at)?.failed,
                };
                if !policy::trial_revision(
                    last.order.key == previous,
                    open,
                    last.order.hypothesis != order.hypothesis
                        && last.order.strategy != order.strategy,
                    last.order.key != order.key && last.order.meeting != order.meeting,
                ) {
                    return Err(Failure::Conflict("revision_required"));
                }
                let baseline = c.prior_measure().clone();
                if preview {
                    return Ok((receipt, baseline));
                }
                let owner = c.target.owner.clone();
                let r = self.order_trial(stamp, order, &owner)?;
                receipt.instance = Some(r.run.clone());
                self.improvements[i].rounds.push(r);
                baseline
            }
            ImprovementAction::Study {
                key,
                meeting,
                lesson,
                decision,
                after,
            } => {
                let i = locate(&key)?;
                let c = &self.improvements[i];
                let r = c.rounds.last().ok_or(Failure::Missing)?;
                if r.outcome.is_some() {
                    return Err(Failure::Conflict("trial_stale"));
                }
                let status = self.trial_status(r, at)?;
                let executed_at = status
                    .executed_at
                    .ok_or(Failure::Conflict("execution_unverified"))?;
                let ticket = status.report.ok_or(Failure::Unavailable)?.ticket;
                let prior = c.prior_measure();
                let independent = stamp.chain.iter().all(|g| {
                    g.subject != c.target.owner
                        && r.stamp.chain.iter().all(|a| a.subject != g.subject)
                });
                if !policy::trial_reviewer(
                    check_text(&meeting) && meeting != r.order.meeting,
                    independent,
                    check_text(&lesson),
                    executed_at,
                    after.start,
                    after.end.checked_sub(after.start)
                        == Some(prior.sample.end - prior.sample.start),
                ) {
                    return Err(Failure::Conflict("review_invalid"));
                }
                let after = self.measure(&c.target, &c.rule, after, Some(prior), at)?;
                if preview {
                    return Ok((receipt, after));
                }
                let passed = after.verdict == MetricVerdict::Pass;
                if !policy::trial_decision(after.known, passed, decision == Learning::Reopen) {
                    return Err(Failure::Conflict("study_blocked"));
                }
                // A checked outcome also settles this one execution follow-up.
                // Any separate meeting already recorded by the desk stays intact.
                if self
                    .workflows
                    .desk
                    .agenda
                    .iter()
                    .any(|a| a.key == key && a.follow_up.is_none())
                {
                    let mut follow = receipt.clone();
                    self.workflows.desk_change(
                        subject,
                        DeskRequest::Close {
                            key,
                            meeting: meeting.clone(),
                        },
                        &mut follow,
                        at,
                    )?;
                }
                receipt.instance = Some(r.run.clone());
                let outcome = TrialOutcome {
                    stamp,
                    meeting,
                    lesson,
                    decision,
                    after: after.clone(),
                    ticket,
                    executed_at,
                };
                self.improvements[i]
                    .rounds
                    .last_mut()
                    .ok_or(Failure::Unavailable)?
                    .outcome = Some(outcome);
                after
            }
        };
        self.revision = revision;
        Ok((receipt, measure))
    }
}

#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/improvement",operation_id="getOrbitImprovement",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=ImprovementView),(status=401,description="Sign in"),(status=403,description="No annual improve grant"),(status=404,description="No access"),(status=503,description="Unconfirmed")))]
// verus-boundary b333331b9286904bf6f4f95fca72a08425916e9688a47e9e8a1910d0da8132b1 Reads a single tenant and serializes authorized annual measurements and original dispatch records.
pub(super) async fn improvement_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<Json<ImprovementView>> {
    let m = annual_member(&a, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or(Failure::Auth(crate::invalid("missing_year")))?;
    let mut w = ledger(&a, &m).load().await?;
    let at = now();
    let (edition, can_open, can_review) = w.improvement_access(&m.subject, &m.role, year, at)?;
    let targets = if can_open {
        w.revenue_targets(year)
    } else {
        vec![]
    };
    w.improvements.retain(|c| c.year == year);
    let jobs = w
        .improvements
        .iter()
        .flat_map(|c| &c.rounds)
        .map(|r| w.trial_status(r, at))
        .collect::<Outcome<_>>()?;
    Ok(Json(ImprovementView {
        issuer: m.issuer,
        organization_id: m.organization_id,
        subject: m.subject,
        year,
        revision: w.revision,
        edition,
        can_open,
        can_review,
        targets,
        cases: w.improvements,
        jobs,
    }))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/improvement/preview",operation_id="previewOrbitImprovement",
 params(("organization"=String,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=ImprovementCommand,
 responses((status=200,body=Measure),(status=403,description="Missing duty"),(status=409,description="Missing proof or conflicting observation"),(status=422,description="Invalid command")))]
// verus-boundary ce86fee488350807e7db44813a258e9fc0e2a9cbbd419d07e06255a3cee2596d Deserializes a request and recomputes the proposed observation on a disposable MongoDB read.
pub(super) async fn improvement_preview(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Measure>> {
    let m = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd = parse(&h, &b)?;
    let mut w = ledger(&a, &m).load().await?;
    Ok(Json(w.improve(&m.subject, &m.role, cmd, now(), true)?.1))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/improvement",operation_id="commitOrbitImprovement",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=ImprovementCommand,
 responses((status=200,body=Receipt),(status=403,description="Missing duty"),(status=409,description="Stale, missing execution or failed guardrail"),(status=422,description="Invalid command"),(status=503,description="Retry original key")))]
// verus-boundary 31f3a9cf46b27a0271410f3663a4c94d3757bf0432ab63b6bc977a92f2d68c7d Checks the active member and binds the original improvement command to the tenant CAS.
pub(super) async fn improvement_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd = parse::<ImprovementCommand>(&h, &b)?;
    let data = serde_json::to_vec(&cmd).map_err(|_| Failure::Unavailable)?;
    let db = ledger(&a, &m);
    // Also require current authority for a replay, which does not enter the CAS callback.
    db.load()
        .await?
        .trial_mandate(&m.subject, &m.role, &cmd, now())?;
    if !matches!(cmd.action, ImprovementAction::Study { .. }) {
        db.admit_command(request_key(&h)?, &data).await?;
    }
    db.transact(request_key(&h)?, &data, |w| {
        w.improve(&m.subject, &m.role, cmd, now(), false)
            .map(|x| x.0)
    })
    .await
    .map(Json)
}

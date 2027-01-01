//! The product of a rollout is a tenant-local version assignment. No external deployment or payment.
use super::*;
use crate::blueprint::accounting::check_text;

const STOP: Failure = Failure::Conflict("release_blocked");

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildPlan {
    order: i64,
    feedback: i64,
    sku: String,
    hypothesis: String,
    risk: String,
    workflow: i64,
    candidate: String,
    cohort: BTreeSet<i64>,
    minimum: u32,
    max_error_bps: u32,
    baseline: ReleaseBaseline,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseBaseline {
    event: String,
    requests: u32,
    failures: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseMark {
    revision: i64,
    actor: String,
    at: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildCheck {
    mark: ReleaseMark,
    report: DispatchReport,
    test: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthSample {
    mark: ReleaseMark,
    event: String,
    order: i64,
    requests: u32,
    failures: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseNotice {
    order: i64,
    contact: Option<i64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseIncident {
    fault: HealthSample,
    rollback: Option<String>,
    notices: Vec<ReleaseNotice>,
    recovery: Option<HealthSample>,
    seconds: Option<u64>,
    review: Option<ReleaseMark>,
    correction: Option<String>,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RolloutPhase {
    Proposed,
    Canary,
    Adopted,
    Stopped,
    RolledBack,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rollout {
    opened: ReleaseMark,
    plan: BuildPlan,
    run: String,
    dispatch: String,
    phase: RolloutPhase,
    check: Option<BuildCheck>,
    observations: Vec<HealthSample>,
    decision: Option<ReleaseMark>,
    reason: Option<String>,
    incident: Option<ReleaseIncident>,
}
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SoftwareChange {
    expected_revision: i64,
    step: SoftwareStep,
}
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind",
    deny_unknown_fields
)]
pub enum SoftwareStep {
    Propose {
        plan: Box<BuildPlan>,
    },
    Inspect {
        release: i64,
        test: String,
    },
    Observe {
        release: i64,
        order: i64,
        event: String,
        requests: u32,
        failures: u32,
    },
    Decide {
        release: i64,
        adopt: bool,
        reason: String,
    },
    FollowUp {
        release: i64,
        order: i64,
        contact: i64,
    },
    Recover {
        release: i64,
        event: String,
        requests: u32,
        failures: u32,
    },
    Review {
        release: i64,
        correction: String,
    },
}
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AvailableBuild {
    order: i64,
    prior: Option<i64>,
    renewed: bool,
    sku: Option<String>,
    entitled: bool,
    release: Option<i64>,
    candidate: Option<String>,
}
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServiceCredit {
    fault: i64,
    order: i64,
    voucher: i64,
    amount: u64,
    currency: String,
}
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SoftwareView {
    releases: Vec<Rollout>,
    assignments: Vec<AvailableBuild>,
    credits: Vec<ServiceCredit>,
}

impl ServiceStatus {
    // verus-boundary 9f0703ee8e4ee761b5654f22f7bd25f4b5cfaea32f356a6bd027510b38872cff Translate the canonical #53 state into the software_entitled predicate shared with support dispatch.
    pub(in crate::blueprint) fn entitled(&self) -> bool {
        policy::software_entitled(
            self.status == AccessState::Trial,
            self.status == AccessState::Grace,
            self.status == AccessState::Active,
        )
    }
    // verus-boundary 905312e07433c81c3e4ffb0837b801f019391a5abef13c7535e46a9a753e4ec9 During the trial the first signed period identifies the product. Suspensions and uncertain states grant no version.
    fn product(&self) -> Option<&str> {
        if !self.entitled() {
            return None;
        }
        if self.status == AccessState::Trial {
            self.periods.first().map(|p| p.sku.as_str())
        } else {
            self.current_sku.as_deref()
        }
    }
}

impl Workspace {
    // verus-boundary 887ce70f8260419feb8c3bc5a3066ad45c28fd517f631615a8d2bec079da2bef The original contract and live product select a single most recent eligible build. A rollback removes the candidate even for earlier canary members.
    fn available_build(&self, order: i64, at: u64) -> Outcome<AvailableBuild> {
        let service = self.service_status(order, at)?;
        let signed = self
            .sales
            .orders
            .iter()
            .find(|o| o.revision == order)
            .ok_or(STOP)?;
        let quote = self
            .sales
            .quotes
            .iter()
            .find(|q| q.revision == signed.quote)
            .ok_or(STOP)?;
        let sku = service.product();
        let selected = self.releases.iter().rev().find(|r| {
            policy::version_visible(
                sku == Some(r.plan.sku.as_str()),
                r.phase == RolloutPhase::Adopted,
                r.phase == RolloutPhase::Canary
                    && !self.releases.iter().any(|older| {
                        older.plan.sku == r.plan.sku
                            && older.opened.revision < r.opened.revision
                            && older.incident.as_ref().is_some_and(|i| i.review.is_none())
                    }),
                r.plan.cohort.contains(&order),
            )
        });
        Ok(AvailableBuild {
            order,
            prior: quote.basis,
            renewed: quote.terms.kind == QuoteKind::Renew && quote.basis.is_some(),
            sku: sku.map(str::to_owned),
            entitled: service.entitled(),
            release: selected.map(|r| r.opened.revision),
            candidate: selected.map(|r| r.plan.candidate.clone()),
        })
    }
    // verus-boundary 1a4a5e69aea2d8675b394c7cf13f10f49a8092441fc9d0693040956fdb06cf32 Match a single active journal return to the named outage and exact service cycle. Exclude reversals, other fiscal periods, duplicate references and inaccessible journals.
    fn incident_credit(
        &self,
        actor: &str,
        at: u64,
        fault: i64,
        order: i64,
    ) -> Option<ServiceCredit> {
        use chrono::Datelike;
        let status = self.service_status(order, at).ok()?;
        let start = chrono::DateTime::from_timestamp(status.trial_end as i64, 0)?;
        let year = start.year() as u32;
        self.annual_duty(
            actor,
            "admin",
            AnnualDuty {
                action: "journal",
                year,
                role: None,
                amount: 0,
                at,
            },
        )
        .ok()?;
        let journal = self.journals.iter().find(|j| j.year == year)?;
        let name = format!("outage-{fault}-{order}");
        let mut matches = journal
            .active_entries()
            .filter(|v| v.input.evidence == name);
        let line = matches.next()?;
        let JournalEvent::Return { sale, amount } = line.input.entry else {
            return None;
        };
        let original = journal.active_entries().find(|v| v.id() == sale)?;
        let JournalEvent::Sale {
            obligation,
            currency,
            ..
        } = &original.input.entry
        else {
            return None;
        };
        let sum = journal.schedule(sale).ok()?;
        if !policy::service_credit(
            obligation == &status.obligation
                && sum.currency == *currency
                && original.input.month == start.month()
                && line.input.month == start.month(),
            line.posted.is_some(),
            status.refunded && status.paid,
            amount,
            sum.returned,
            matches.next().is_none(),
            line.id() > fault,
        ) {
            return None;
        }
        Some(ServiceCredit {
            fault,
            order,
            voucher: line.id(),
            amount,
            currency: currency.clone(),
        })
    }
    // verus-boundary 02c142932e4bf2bf91f41c821722cb54aabdfbfaff81dfacf725ac323dcfbd61 Project assignments and authorized postings at one server timestamp before moving the case and workflow histories to the admin snapshot.
    pub(in crate::blueprint) fn software_view(&mut self, actor: &str, at: u64) -> SoftwareView {
        let assignments = self
            .sales
            .orders
            .iter()
            .filter_map(|o| self.available_build(o.revision, at).ok())
            .collect();
        let credits = self
            .releases
            .iter()
            .filter_map(|r| r.incident.as_ref())
            .flat_map(|i| {
                i.notices
                    .iter()
                    .filter_map(|n| self.incident_credit(actor, at, i.fault.mark.revision, n.order))
                    .collect::<Vec<_>>()
            })
            .collect();
        SoftwareView {
            releases: std::mem::take(&mut self.releases),
            assignments,
            credits,
        }
    }
    // verus-boundary 3ad2292e9881e16ff140093cb18d5f656e8907f6ab8c15f07f21eaf7fb75f81c Validate the server-side feedback, source SKU and cohort via software_plan. Pin both the workflow and the candidate in the actual #36 brief.
    fn propose_build(
        &mut self,
        plan: BuildPlan,
        mark: ReleaseMark,
        receipt: &mut Receipt,
    ) -> Outcome<()> {
        let fresh = self.releases.iter().all(|r| {
            r.plan.candidate != plan.candidate
                && (r.plan.sku != plan.sku
                    || (!matches!(r.phase, RolloutPhase::Proposed | RolloutPhase::Canary)
                        && r.incident.as_ref().is_none_or(|i| i.review.is_some())))
        });
        if !self.fresh_sample(&plan.baseline.event)
            || plan.baseline.requests < plan.minimum
            || plan.baseline.failures > plan.baseline.requests
        {
            return Err(STOP);
        }
        let coherent = self.sales.orders.iter().any(|o| {
            o.revision == plan.order
                && self.sales.quotes.iter().any(|q| {
                    q.revision == o.quote
                        && q.terms.subscription.is_some()
                        && q.terms.lines.iter().any(|l| l.sku == plan.sku)
                })
        });
        if !policy::software_plan(
            self.feedback(plan.order, plan.feedback),
            plan.candidate.len() == 64
                && plan
                    .candidate
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            plan.cohort.contains(&plan.order)
                && plan.cohort.len() <= 100
                && plan
                    .cohort
                    .iter()
                    .all(|id| self.service_status(*id, mark.at).is_ok()),
            plan.minimum,
            plan.max_error_bps,
            fresh,
            coherent && check_text(&plan.hypothesis) && check_text(&plan.risk),
        ) {
            return Err(STOP);
        }
        let key = format!("experiment-{}", mark.revision);
        let start = FlowAction::Start {
            version: plan.workflow,
            trigger: Trigger::Manual,
            key,
            sequence: None,
            input: FlowInput {
                amount_minor: 0,
                values: BTreeMap::from([(
                    "brief".into(),
                    format!("accept {} {}", plan.sku, plan.candidate),
                )]),
                facts: BTreeMap::new(),
            },
        };
        self.templates.guard(&Change::Flow {
            action: start.clone(),
        })?;
        self.workflows
            .change(&mark.actor, start, receipt, mark.at)?;
        let run = self.workflows.runs.last().ok_or(STOP)?;
        let job = run
            .dispatch(&self.workflows.versions, mark.at)?
            .ok_or(STOP)?;
        self.releases.push(Rollout {
            opened: mark,
            plan,
            run: run.id.clone(),
            dispatch: job.key,
            phase: RolloutPhase::Proposed,
            check: None,
            observations: vec![],
            decision: None,
            reason: None,
            incident: None,
        });
        Ok(())
    }
    // verus-boundary 68e753d5ac127d03a0971656fa3c1ea87dfee577e05d6b7ce19c945581d70807 Only a finished and traced Guild step for the pinned build can enter the canary. Tests are attributed to an independent manager, not a client-supplied pass flag.
    fn inspect_build(&self, r: &Rollout, mark: ReleaseMark, test: String) -> Outcome<BuildCheck> {
        let run = self
            .workflows
            .runs
            .iter()
            .find(|x| x.id == r.run)
            .ok_or(STOP)?;
        let report = run
            .reports
            .iter()
            .find(|p| p.key == r.dispatch)
            .ok_or(STOP)?;
        if r.phase != RolloutPhase::Proposed
            || !policy::build_evidence(
                r.check.is_none(),
                r.opened.actor != mark.actor,
                run.result == Some(true)
                    && self.send_allowed(run, mark.at)
                    && run.permitted(&self.workflows.versions, mark.at),
                report.state == DispatchState::Completed && report.result_digest().is_some(),
                run.trace.iter().any(|t| {
                    t.key.as_ref() == Some(&r.dispatch)
                        && t.outcome == "guild:Completed"
                        && t.at >= r.opened.at
                        && t.at <= mark.at
                }),
                run.version == r.plan.workflow
                    && run.key == format!("experiment-{}", r.opened.revision)
                    && run.input.values.get("brief")
                        == Some(&format!("accept {} {}", r.plan.sku, r.plan.candidate)),
                check_text(&test)
                    && self.cohort_live(&r.plan, mark.at)
                    && self.releases.iter().all(|v| {
                        v.plan.sku != r.plan.sku
                            || (v.check.as_ref().is_none_or(|c| c.test != test)
                                && v.incident.as_ref().is_none_or(|i| i.review.is_some()))
                    }),
            )
        {
            return Err(STOP);
        }
        Ok(BuildCheck {
            mark,
            report: report.clone(),
            test,
        })
    }
    // verus-boundary 62d7636993cecf70a2c75a4b2f3090e2515ee613349c3d5098452dbbc668becc Every named canary order must still belong to this SKU under its current #53 cycle.
    fn cohort_live(&self, plan: &BuildPlan, at: u64) -> bool {
        plan.cohort.iter().all(|id| {
            self.service_status(*id, at)
                .is_ok_and(|v| v.product() == Some(&plan.sku))
        })
    }
}

impl Workspace {
    // verus-boundary 4a543564441e68452fc78bf45806109c8d97c73a63a2cd5ea29af3affda62ee3 The same event cannot be reused as a healthy observation, fault or recovery, including for later builds.
    fn fresh_sample(&self, event: &str) -> bool {
        identifier(event)
            && self.releases.iter().all(|r| {
                r.plan.baseline.event != event
                    && r.observations.iter().all(|s| s.event != event)
                    && r.incident
                        .as_ref()
                        .and_then(|i| i.recovery.as_ref())
                        .is_none_or(|s| s.event != event)
                    && r.incident.as_ref().is_none_or(|i| i.fault.event != event)
            })
    }
    // verus-boundary 2fb055249518ab7f419c85a42b5c3963c6384f04cdd0497d304d9ab793da6ee0 Derive eligibility, exact sample denominator and threshold from persisted observations. A threshold violation and its assignment rollback share one CAS.
    fn observe_build(&self, r: &mut Rollout, sample: HealthSample) -> Outcome<()> {
        let at = sample.mark.at;
        if !self.fresh_sample(&sample.event)
            || sample.requests == 0
            || sample.failures > sample.requests
            || self.available_build(sample.order, at)?.release != Some(r.opened.revision)
            || r.check.as_ref().is_none_or(|t| t.mark.at > at)
            || r.observations.last().is_some_and(|s| s.mark.at > at)
        {
            return Err(STOP);
        }
        if !policy::healthy_sample(sample.requests, sample.failures, r.plan.max_error_bps) {
            let notices = self
                .sales
                .orders
                .iter()
                .filter(|o| {
                    self.available_build(o.revision, at)
                        .is_ok_and(|a| a.release == Some(r.opened.revision))
                })
                .map(|o| ReleaseNotice {
                    order: o.revision,
                    contact: None,
                })
                .collect();
            let rollback = self
                .releases
                .iter()
                .rev()
                .find(|v| {
                    v.opened.revision < r.opened.revision
                        && v.plan.sku == r.plan.sku
                        && v.phase == RolloutPhase::Adopted
                })
                .map(|v| v.plan.candidate.clone());
            r.phase = RolloutPhase::RolledBack;
            r.incident = Some(ReleaseIncident {
                fault: sample,
                rollback,
                notices,
                recovery: None,
                seconds: None,
                review: None,
                correction: None,
            });
        } else {
            r.observations.push(sample);
        }
        Ok(())
    }
    // verus-boundary f1f31e3bd31116facf98c032fa31be5e37c7256cb2b68f98c71c7feefb8df867 A reviewer may promote only after every canary has a current observation. A stop cannot abandon a pending Guild order.
    fn decide_build(
        &self,
        r: &mut Rollout,
        mark: ReleaseMark,
        adopt: bool,
        reason: String,
    ) -> Outcome<()> {
        if mark.at < r.opened.at
            || !check_text(&reason)
            || !matches!(r.phase, RolloutPhase::Proposed | RolloutPhase::Canary)
            || !self
                .workflows
                .runs
                .iter()
                .any(|x| x.id == r.run && x.result.is_some())
        {
            return Err(STOP);
        }
        if adopt {
            let count = r
                .observations
                .iter()
                .try_fold(0u64, |n, v| n.checked_add(u64::from(v.requests)))
                .ok_or(STOP)?;
            let failures = r
                .observations
                .iter()
                .try_fold(0u64, |n, v| n.checked_add(u64::from(v.failures)))
                .ok_or(STOP)?;
            let before = &r.plan.baseline;
            if !policy::release_comparison(
                before.requests,
                before.failures,
                count,
                failures,
                r.observations
                    .iter()
                    .any(|s| s.mark.actor != r.opened.actor),
            ) {
                return Err(STOP);
            }
            let observed = r.plan.cohort.iter().all(|id| {
                r.observations
                    .iter()
                    .any(|m| m.order == *id && m.mark.at <= mark.at)
            });
            let stable = !self.releases.iter().any(|other| {
                other.plan.sku == r.plan.sku
                    && other.incident.as_ref().is_some_and(|i| i.review.is_none())
            });
            let current = self.workflows.runs.iter().any(|run| {
                run.id == r.run
                    && run.result == Some(true)
                    && self.send_allowed(run, mark.at)
                    && run.permitted(&self.workflows.versions, mark.at)
                    && r.check
                        .as_ref()
                        .is_some_and(|check| run.reports.contains(&check.report))
            });
            if !policy::promote_build(
                r.phase == RolloutPhase::Canary,
                r.opened.actor != mark.actor && current,
                self.cohort_live(&r.plan, mark.at),
                count,
                r.plan.minimum,
                observed && r.observations.iter().all(|m| m.mark.at <= mark.at),
                stable,
            ) {
                return Err(STOP);
            }
        }
        r.phase = if adopt {
            RolloutPhase::Adopted
        } else {
            RolloutPhase::Stopped
        };
        r.decision = Some(mark);
        r.reason = Some(reason);
        Ok(())
    }
    // verus-boundary 0f4625f3f03e1f2338a128deec411eb17bfd5459b2d7df53dad74f65bfd8e3e8 Attribute all transitions to a fresh company manager. Resolve the case, flow, receipt, cohort, communication and incident from one workspace revision.
    pub(in crate::blueprint) fn change_software(
        &mut self,
        actor: &str,
        cmd: SoftwareChange,
        at: u64,
    ) -> Outcome<Receipt> {
        let revision = policy::next_revision(self.revision, cmd.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let mut receipt = Receipt {
            revision,
            version: revision,
            instance: None,
        };
        let mark = ReleaseMark {
            revision,
            actor: actor.into(),
            at,
        };
        let id = match &cmd.step {
            SoftwareStep::Propose { .. } => None,
            SoftwareStep::Inspect { release, .. }
            | SoftwareStep::Observe { release, .. }
            | SoftwareStep::Decide { release, .. }
            | SoftwareStep::Recover { release, .. }
            | SoftwareStep::FollowUp { release, .. }
            | SoftwareStep::Review { release, .. } => Some(*release),
        };
        if let Some(id) = id {
            let index = self
                .releases
                .iter()
                .position(|r| r.opened.revision == id)
                .ok_or(STOP)?;
            let mut r = self.releases[index].clone();
            receipt.version = id;
            receipt.instance = Some(r.run.clone());
            match cmd.step {
                SoftwareStep::Inspect { test, .. } => {
                    r.check = Some(self.inspect_build(&r, mark, test)?);
                    r.phase = RolloutPhase::Canary;
                }
                SoftwareStep::Observe {
                    order,
                    event,
                    requests,
                    failures,
                    ..
                } => self.observe_build(
                    &mut r,
                    HealthSample {
                        order,
                        event,
                        requests,
                        failures,
                        mark,
                    },
                )?,
                SoftwareStep::Decide { adopt, reason, .. } => {
                    self.decide_build(&mut r, mark, adopt, reason)?
                }
                SoftwareStep::FollowUp { order, contact, .. } => {
                    let i = r.incident.as_mut().ok_or(STOP)?;
                    let fault = i.fault.mark.revision;
                    let pending = i
                        .notices
                        .iter_mut()
                        .find(|n| n.order == order && n.contact.is_none())
                        .ok_or(STOP)?;
                    if contact <= fault || !self.incident_reply(order, contact, fault) {
                        return Err(STOP);
                    }
                    pending.contact = Some(contact);
                }
                SoftwareStep::Recover {
                    event,
                    requests,
                    failures,
                    ..
                } => {
                    let i = r.incident.as_mut().ok_or(STOP)?;
                    let order = i.fault.order;
                    let view = self.available_build(order, at)?;
                    let elapsed = policy::recovery_seconds(
                        i.fault.mark.at,
                        at,
                        policy::healthy_sample(requests, failures, r.plan.max_error_bps)
                            && requests >= r.plan.minimum,
                        view.sku.as_ref() == Some(&r.plan.sku)
                            && i.rollback.is_some()
                            && view.candidate == i.rollback
                            && view.release != Some(id),
                        i.recovery.is_none() && self.fresh_sample(&event),
                    )
                    .ok_or(STOP)?;
                    i.seconds = Some(elapsed);
                    i.recovery = Some(HealthSample {
                        mark,
                        event,
                        order,
                        requests,
                        failures,
                    });
                }
                SoftwareStep::Review { correction, .. } => {
                    let i = r.incident.as_mut().ok_or(STOP)?;
                    if i.review.is_some()
                        || !check_text(&correction)
                        || i.recovery
                            .as_ref()
                            .is_none_or(|s| s.mark.at > at || s.mark.actor == actor)
                        || i.notices.iter().any(|n| n.contact.is_none())
                    {
                        return Err(STOP);
                    }
                    i.review = Some(mark);
                    i.correction = Some(correction);
                }
                SoftwareStep::Propose { .. } => return Err(STOP),
            }
            self.releases[index] = r;
        } else if let SoftwareStep::Propose { plan } = cmd.step {
            self.propose_build(*plan, mark, &mut receipt)?;
            receipt.version = revision;
        }
        self.revision = revision;
        Ok(receipt)
    }
}

#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/software/{order}",operation_id="getOrbitSoftware",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("order"=i64,Path)),
 responses((status=200,body=AvailableBuild),(status=401,description="Sign in"),(status=404,description="No current reader mandate"),(status=503,description="Unconfirmed")))]
// verus-boundary c7c4937ab4a18c5cd92ed8dfe0dcb0e98860b66b22ce565e7b6af80d031ad909 Share #54's current buyer mandate, then project only this order's assigned build and effective service state.
pub(in crate::blueprint) async fn software_read(
    State(a): State<App>,
    Path((org, order)): Path<(String, i64)>,
    h: HeaderMap,
) -> Outcome<Json<AvailableBuild>> {
    let m = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Read)
        .await
        .map_err(Failure::Auth)?;
    let w = ledger(&a, &m).load().await?;
    let at = crate::identity::now();
    w.check_reader(&a.signatories, &m, order, at)?;
    w.available_build(order, at)
        .map(Json)
        .map_err(|_| Failure::Missing)
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/software",operation_id="commitOrbitSoftware",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("Idempotency-Key"=String,Header)),request_body=SoftwareChange,
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Manager required"),(status=404,description="Unavailable"),(status=409,description="Stale or missing release evidence"),(status=422,description="Invalid command"),(status=503,description="Reconcile by original key")))]
// verus-boundary 220fb55c308341f84508b8dc71aa4ffb47f0217890a6049dfe183bed3cec8c56 Commit a canonical action and its actor-scoped receipt under the tenant ledger revision fence.
pub(in crate::blueprint) async fn software_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let cmd = parse::<SoftwareChange>(&h, &b)?;
    let db = ledger(&a, &m);
    let bytes = serde_json::to_vec(&("software", &cmd)).map_err(|_| Failure::Unavailable)?;
    let key = request_key(&h)?;
    if matches!(
        cmd.step,
        SoftwareStep::Propose { .. }
            | SoftwareStep::Inspect { .. }
            | SoftwareStep::Decide { adopt: true, .. }
    ) {
        db.admit_command(key, &bytes).await?;
    }
    db.transact(key, &bytes, |w| {
        w.change_software(&m.subject, cmd, crate::identity::now())
    })
    .await
    .map(Json)
}

#[cfg(test)]
#[path = "../../tests/blueprint_software.rs"]
mod tests;

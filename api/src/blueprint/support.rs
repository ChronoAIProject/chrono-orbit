//! Order-scoped complaints. No customer text is copied into a workflow, trial or knowledge article.
use super::*;
use crate::blueprint::accounting::check_text;
use chrono::{DateTime, Datelike, NaiveDate};

const BLOCK: Failure = Failure::Conflict("support_conflict");

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SupportChannel {
    Email,
    Phone,
    Chat,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RootCause {
    Access,
    Delivery,
    Billing,
    Reliability,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    Normal,
    Urgent,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DutyCalendar {
    open: u32,
    close: u32,
    holidays: BTreeSet<String>,
    duty: BTreeSet<String>,
    first: u32,
    solve: u32,
}
impl DutyCalendar {
    // verus-boundary a461f233569dbbc939370f68c78f0880a36f250df572afa9af603f3be8f169f2 Resolve ISO dates with chrono. service_window bounds minute budgets and the number of exceptions.
    fn validate(&self) -> Outcome<()> {
        if !policy::service_window(
            self.open,
            self.close,
            self.first,
            self.solve,
            self.holidays.len() + self.duty.len(),
        ) || self
            .holidays
            .iter()
            .chain(&self.duty)
            .any(|x| x.parse::<NaiveDate>().is_err() || x.len() != 10)
        {
            return Err(BLOCK);
        }
        Ok(())
    }
    // verus-boundary 2c67112b4078c1cd4071d32db01a5e099a2a9db95c5711442d081de907a50e4d Convert a UTC day to its half-open shift using on_duty. Explicit shifts override holidays.
    fn shift(&self, day: u64) -> Outcome<(u64, u64)> {
        let d = DateTime::from_timestamp(i64::try_from(day).map_err(|_| BLOCK)?, 0)
            .ok_or(BLOCK)?
            .date_naive();
        let date = d.to_string();
        if !policy::on_duty(
            d.weekday().number_from_monday() <= 5,
            self.holidays.contains(&date),
            self.duty.contains(&date),
        ) {
            return Ok((day, day));
        }
        Ok((
            day + u64::from(self.open) * 60,
            day + u64::from(self.close) * 60,
        ))
    }
    // verus-boundary b229acd2e62f63520d130a5be32691ac0b24cf7a00d7bef15f793c84b946c1b3 Subtract only duty_left per shift. A minimum one-hour shift and finite holiday set bound each service budget.
    fn due(&self, at: u64, mut remaining: u64) -> Outcome<u64> {
        let mut day = at - at % 86400;
        while remaining > 0 {
            let (start, end) = self.shift(day)?;
            let available = policy::duty_left(at, start, end);
            if remaining <= available {
                return Ok(end - (available - remaining));
            }
            remaining -= available;
            day = day.checked_add(86400).ok_or(BLOCK)?;
        }
        Ok(at)
    }
    // verus-boundary 3073bb3d01f97cdcabf6dc8874636b3f1e0a5cb46a0da89b420dda45a740968e Rebuild unspent seconds from the previous deadline and the original pause time using duty_left, even on a holiday.
    fn resume(&self, from: u64, due: u64, at: u64) -> Outcome<u64> {
        if from >= due {
            return Ok(due);
        }
        let mut day = from - from % 86400;
        let mut rest = 0;
        while day < due {
            let (start, end) = self.shift(day)?;
            rest += policy::duty_left(from, start, end.min(due));
            day = day.checked_add(86400).ok_or(BLOCK)?;
        }
        self.due(at, rest)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Contact {
    channel: SupportChannel,
    reference: String,
    text: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Conversation {
    revision: i64,
    actor: String,
    at: u64,
    contact: Contact,
    reply: bool,
    wait: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Escalation {
    first: bool,
    due: u64,
    at: u64,
    owner: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Remedy {
    cause: RootCause,
    ticket: String,
    payload: String,
    contact_revision: i64,
    at: u64,
    by: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Confirmation {
    at: u64,
    actor: String,
    proof: SignatureProof,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Lesson {
    trial: String,
    reviewer: String,
    owner: String,
    at: u64,
    ticket: String,
    assessment: i64,
    cause: RootCause,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SupportRound {
    revision: i64,
    opened: u64,
    contacts: Vec<Conversation>,
    first_due: u64,
    solve_due: u64,
    first: Option<u64>,
    waiting: Option<u64>,
    escalations: Vec<Escalation>,
    runs: Vec<String>,
    remedies: Vec<Remedy>,
    confirmation: Option<Confirmation>,
    proposal: Option<String>,
    related: Option<i64>,
    lesson: Option<Lesson>,
    claim: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SupportCase {
    order: i64,
    incident: String,
    owner: String,
    priority: Priority,
    calendar: DutyCalendar,
    rounds: Vec<SupportRound>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SupportCommand {
    expected_revision: i64,
    order: i64,
    incident: String,
    action: SupportAction,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase", tag = "kind")]
pub enum SupportAction {
    Open {
        priority: Priority,
        calendar: DutyCalendar,
        contact: Contact,
    },
    Receive {
        contact: Contact,
    },
    Reply {
        contact: Contact,
        wait: bool,
    },
    Reopen {
        contact: Contact,
    },
    Investigate {
        workflow: i64,
    },
    Repair {
        cause: RootCause,
    },
    Confirm {
        signature: String,
    },
    Refund {
        payment: i64,
    },
    Learn {
        trial: String,
    },
}
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupportView {
    cases: Vec<SupportCase>,
    refunds: Vec<RefundCheck>,
    knowledge: Vec<RootCause>,
}
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CustomerThread {
    incident: String,
    messages: Vec<CustomerMessage>,
    resolved: bool,
}

impl SupportRound {
    // verus-boundary e0e82ca0a25dd4d087bc4310d14701159b73ac04f218244dffcdda6a1f7bdeb5 Construct a new clock pair with the same immutable service calendar. Reopening cannot mutate earlier contacts or deadlines.
    fn begin(cal: &DutyCalendar, rev: i64, at: u64) -> Outcome<Self> {
        Ok(Self {
            revision: rev,
            opened: at,
            contacts: vec![],
            first_due: cal.due(at, u64::from(cal.first) * 60)?,
            solve_due: cal.due(at, u64::from(cal.solve) * 60)?,
            first: None,
            waiting: None,
            escalations: vec![],
            runs: vec![],
            remedies: vec![],
            confirmation: None,
            proposal: None,
            related: None,
            lesson: None,
            claim: None,
        })
    }
    // verus-boundary 86ca0d73c77e62ead64908bee27a752b883d88ae84b4e8583f0ecd696f2d0fd1 Enumerate just the two still-actionable clocks through service_late. An escalation is keyed by round and target.
    fn targets(&self, at: u64) -> impl Iterator<Item = (bool, u64)> + '_ {
        [(true, self.first_due), (false, self.solve_due)]
            .into_iter()
            .filter(move |&(first, due)| {
                policy::service_late(
                    at,
                    due,
                    self.confirmation.is_some() || (first && self.first.is_some()),
                    !first && self.waiting.is_some(),
                    self.escalations.iter().any(|x| x.first == first),
                )
            })
    }
    // verus-boundary 119033bef2f5ed44df8ba81d7ccfd784426464739416e0881d03cb72b0b5d827 Persist every due escalation before any customer response can change its clock.
    fn escalate(&mut self, at: u64, owner: &str) {
        let actions: Vec<_> = self
            .targets(at)
            .map(|(first, due)| Escalation {
                first,
                due,
                at,
                owner: owner.into(),
            })
            .collect();
        self.escalations.extend(actions);
    }
}
impl Workspace {
    // verus-boundary 20fd1766cbafab611b26923d498e20022bc5171e0b9bdb1e3542bde3a381847f Select the earliest active service target for the existing durable wakeAt index.
    pub(in crate::blueprint) fn support_due(&self) -> Option<u64> {
        self.support
            .iter()
            .filter_map(|c| c.rounds.last())
            .flat_map(|r| r.targets(u64::MAX))
            .map(|(_, d)| d)
            .min()
    }
    // verus-boundary cb03dd1504695cd8d2bb0a398863a63cf2742eaaef2d09b64cd1599ed857edd5 A single revision advances all overdue support targets under the workspace clock CAS.
    pub(in crate::blueprint) fn escalate_support(&mut self, at: u64) {
        for c in &mut self.support {
            if let Some(r) = c.rounds.last_mut() {
                r.escalate(at, &c.owner)
            }
        }
    }
    // verus-boundary 74f065578bb01b70611719bd30cad0996f5fbe210fcd3bd91dbca28d65ceef18 Ordinary contracts require a current delivery obligation. Signed subscriptions also require the live service_status entitlement.
    pub(in crate::blueprint) fn support_live(&self, order: i64, at: u64) -> bool {
        self.sales.active_order(order, at).is_some_and(|q| {
            q.terms.subscription.is_none()
                || self.service_status(order, at).is_ok_and(|v| v.entitled())
        })
    }
    // verus-boundary 7108919619d24541d70ea218fce81d97cd6a3fbc93973a318d1cadf81ffca181 Join the exact persisted support run to the live order at handoff. Detached or superseded attempts cannot dispatch.
    pub(in crate::blueprint) fn support_dispatch(&self, run: &str, at: u64) -> bool {
        self.support.iter().all(|c| {
            c.rounds.iter().all(|r| {
                !r.runs.iter().any(|id| id == run)
                    || (r.runs.last().is_some_and(|id| id == run)
                        && policy::support_start(
                            self.support_live(c.order, at),
                            r.confirmation.is_some(),
                            r.waiting.is_some(),
                            false,
                            false,
                        ))
            })
        })
    }
}

impl SupportCase {
    // verus-boundary c07e2521a475e65fed303efb53a3043818048b6f6f7e8822cf61cfbf073b0dfc Validate the channel's source reference before storing the authenticated actor, direction and server time. An inbound follow-up restores only the unexpired service seconds.
    fn contact(
        &mut self,
        action: SupportAction,
        actor: &str,
        revision: i64,
        at: u64,
    ) -> Outcome<()> {
        let previously = self.rounds.last();
        let closed = previously.is_some_and(|r| r.confirmation.is_some());
        let initial = matches!(action, SupportAction::Open { .. });
        let reopen = matches!(action, SupportAction::Reopen { .. });
        let (contact, reply, wait) = match action {
            SupportAction::Open { contact, .. }
            | SupportAction::Receive { contact }
            | SupportAction::Reopen { contact } => (contact, false, false),
            SupportAction::Reply { contact, wait } => (contact, true, wait),
            _ => return Err(BLOCK),
        };
        let duplicate = self.rounds.iter().flat_map(|r| &r.contacts).any(|m| {
            m.contact.channel == contact.channel && m.contact.reference == contact.reference
        });
        let monotone = previously.is_none_or(|r| {
            r.contacts.last().map_or(r.opened, |m| m.at) <= at
                && r.confirmation.as_ref().is_none_or(|c| c.at <= at)
        });
        if !policy::service_contact(
            check_text(&contact.reference),
            duplicate,
            !contact.text.trim().is_empty(),
            contact.text.len(),
            monotone,
            previously.is_some(),
            (initial, reopen, closed),
        ) {
            return Err(BLOCK);
        }
        if initial || reopen {
            let mut r = SupportRound::begin(&self.calendar, revision, at)?;
            if let Some(previous) = previously {
                r.related = Some(previous.revision);
                r.proposal = Some(format!("support-{revision}"));
            }
            self.rounds.push(r);
        }
        let r = self.rounds.last_mut().ok_or(BLOCK)?;
        if reply {
            r.first.get_or_insert(at);
            if wait {
                r.waiting.get_or_insert(at);
            }
        } else if let Some(from) = r.waiting.take() {
            r.solve_due = self.calendar.resume(from, r.solve_due, at)?;
        }
        r.contacts.push(Conversation {
            revision,
            actor: actor.into(),
            at,
            contact,
            reply,
            wait,
        });
        Ok(())
    }
}
impl Workspace {
    // verus-boundary 3755c1b63f6e18d0a9e0480fdb58b9f375f5666e69d8d1289b1bbe0d67a13a53 Select an inbound feedback round from the named order without transferring conversation text.
    pub(super) fn feedback(&self, order: i64, round: i64) -> bool {
        self.support.iter().any(|c| {
            c.order == order
                && c.rounds
                    .iter()
                    .any(|r| r.revision == round && r.contacts.first().is_some_and(|m| !m.reply))
        })
    }
    // verus-boundary b5059bd968522c79c95f43b6cec5e993b0a329298e78e26b9c7702b2a3fc8c74  Join a recorded outgoing contact to its original order after the incident.
    pub(super) fn incident_reply(&self, order: i64, revision: i64, fault: i64) -> bool {
        self.support
            .iter()
            .filter(|c| c.order == order)
            .flat_map(|c| &c.rounds)
            .flat_map(|r| &r.contacts)
            .any(|m| {
                m.reply
                    && m.revision == revision
                    && m.contact.reference == format!("outage-{fault}-{order}")
            })
    }
    // verus-boundary 84d8d82fe20d773a15b5ef649c0480f3464fd95aa10653b1b27b8fc60413ac19  Resolve the original order and immutable quote by tenant revision.
    fn support_order(&self, order: i64) -> Outcome<(&OrderRecord, &QuoteRecord)> {
        let signed = self
            .sales
            .orders
            .iter()
            .find(|x| x.revision == order)
            .ok_or(BLOCK)?;
        let q = self
            .sales
            .quotes
            .iter()
            .find(|q| q.revision == signed.quote)
            .ok_or(BLOCK)?;
        Ok((signed, q))
    }
    // verus-boundary 95776c0629fb8dce814181f191b292bbab39edf8b7dc98b8b2fd4701ea149aee Join the #47 debit using the signed agreement, customer, currency and exact round document.
    fn support_refund(&self, order: i64, round: i64, id: i64) -> Outcome<(u32, RefundCheck)> {
        let (_, q) = self.support_order(order)?;
        self.check_refund(
            id,
            round,
            &q.terms.customer,
            &q.terms.agreement,
            &q.currency,
            q.total,
        )
        .ok_or(BLOCK)
    }
    // verus-boundary 77bcf42f04c15953402c9ed53094bdae784c20526e2787737e70d5e9ea943abd Rebuild the manager view from the current finance book. Knowledge is a closed classification and contains no ticket or customer strings.
    pub(in crate::blueprint) fn support_view(&mut self, actor: &str, at: u64) -> SupportView {
        let mut refunds = vec![];
        let mut knowledge = vec![];
        for c in &self.support {
            for r in &c.rounds {
                if let Some(payment) = r.claim {
                    if let Ok((year, status)) = self.support_refund(c.order, r.revision, payment) {
                        if self
                            .annual_duty(
                                actor,
                                "admin",
                                AnnualDuty {
                                    action: "settlement",
                                    year,
                                    role: None,
                                    amount: 0,
                                    at,
                                },
                            )
                            .is_ok()
                        {
                            refunds.push(status)
                        }
                    }
                }
            }
            if let Some(lesson) = c.rounds.last().and_then(|r| r.lesson.as_ref()) {
                if !knowledge.contains(&lesson.cause) {
                    knowledge.push(lesson.cause)
                }
            }
        }
        SupportView {
            cases: std::mem::take(&mut self.support),
            refunds,
            knowledge,
        }
    }

    // verus-boundary 414372957028b697e49d385f7931af5051b1a00b4f0a66c6557fc6f650d81ad3 Resolve an existing #49 study with its own scoped authority. A revision-bound cause and a later adopted independent assessment are required by support_learning.
    fn support_lesson(
        &self,
        c: &SupportCase,
        actor: &str,
        key: String,
        at: u64,
    ) -> Outcome<Lesson> {
        let r = c.rounds.last().ok_or(BLOCK)?;
        let (study, trial) = self
            .improvements
            .iter()
            .find_map(|s| {
                s.rounds
                    .last()
                    .filter(|t| t.order.key == key && Some(&t.order.cause) == r.proposal.as_ref())
                    .map(|t| (s, t))
            })
            .ok_or(BLOCK)?;
        self.annual_duty(
            actor,
            "admin",
            AnnualDuty {
                action: "improve",
                year: study.year,
                role: None,
                amount: 0,
                at,
            },
        )?;
        let out = trial.outcome.as_ref().ok_or(BLOCK)?;
        let remedy = r.remedies.last().ok_or(BLOCK)?;
        if r.lesson.is_some()
            || !policy::support_learning(
                r.related.is_some_and(|prev| prev < r.revision),
                trial.stamp.revision > r.revision && out.stamp.revision > trial.stamp.revision,
                actor == study.target.owner,
                out.stamp.subject != actor && out.stamp.subject != trial.stamp.subject,
                out.after.verdict == MetricVerdict::Pass && out.after.known && out.after.stable,
                out.decision == Learning::Adopt,
                r.confirmation.is_some(),
            )
        {
            return Err(BLOCK);
        }
        Ok(Lesson {
            trial: key,
            owner: actor.into(),
            reviewer: out.stamp.subject.clone(),
            ticket: out.ticket.clone(),
            assessment: out.stamp.revision,
            at,
            cause: remedy.cause,
        })
    }
    // verus-boundary 9f518f6d0671dab123ad6509373ccce0b64270bb14dcf4bbd95fc1b65a70a658 Bind the command to the exact order and service round. Only support_start can create an internal dispatch intent. repair_ready requires a traced report from that intent, and support_resolved also requires the buyer proof.
    pub(in crate::blueprint) fn support_change(
        &mut self,
        db: &Ledger<'_>,
        trust: &Signatories,
        cmd: SupportCommand,
        at: u64,
    ) -> Outcome<Receipt> {
        let SupportCommand {
            order,
            incident,
            expected_revision,
            action,
        } = cmd;
        let revision = policy::next_revision(self.revision, expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let actor = db.author;
        if !identifier(&incident) {
            return Err(BLOCK);
        }
        let mut receipt = Receipt {
            revision,
            version: order,
            instance: None,
        };
        let index = self
            .support
            .iter()
            .position(|c| c.order == order && c.incident == incident);
        let mut c = match (index, &action) {
            (
                None,
                SupportAction::Open {
                    priority, calendar, ..
                },
            ) => {
                self.support_order(order)?;
                calendar.validate()?;
                SupportCase {
                    order,
                    incident,
                    owner: actor.into(),
                    priority: *priority,
                    calendar: calendar.clone(),
                    rounds: vec![],
                }
            }
            (Some(i), _) => self.support[i].clone(),
            _ => return Err(BLOCK),
        };
        if let Some(r) = c.rounds.last_mut() {
            r.escalate(at, &c.owner);
        }
        match action {
            SupportAction::Open { .. }
            | SupportAction::Receive { .. }
            | SupportAction::Reply { .. }
            | SupportAction::Reopen { .. } => {
                c.contact(action, actor, revision, at)?;
            }
            SupportAction::Investigate { workflow } => {
                let r = c.rounds.last_mut().ok_or(BLOCK)?;
                let failed = r.runs.last().is_some_and(|id| {
                    self.workflows
                        .runs
                        .iter()
                        .any(|x| x.id == *id && x.result == Some(false))
                });
                if !policy::support_start(
                    self.support_live(order, at),
                    r.confirmation.is_some(),
                    r.waiting.is_some(),
                    !r.runs.is_empty(),
                    failed,
                ) {
                    return Err(BLOCK);
                }
                let brief = format!("support-{} {:?}", r.revision, c.priority);
                self.workflows.change(
                    actor,
                    FlowAction::Start {
                        version: workflow,
                        trigger: Trigger::Manual,
                        key: format!("support-{}-{}", r.revision, r.runs.len()),
                        sequence: None,
                        input: FlowInput {
                            amount_minor: 0,
                            values: BTreeMap::from([("brief".into(), brief)]),
                            facts: BTreeMap::new(),
                        },
                    },
                    &mut receipt,
                    at,
                )?;
                let run = self.workflows.runs.last().ok_or(BLOCK)?;
                if run.dispatch(&self.workflows.versions, at)?.is_none()
                    || receipt.instance.as_ref() != Some(&run.id)
                {
                    return Err(BLOCK);
                }
                r.runs.push(run.id.clone());
                receipt.version = order;
            }
            SupportAction::Repair { cause } => {
                let first_round = c.rounds.len() == 1;
                let r = c.rounds.last_mut().ok_or(BLOCK)?;
                let run = self
                    .workflows
                    .runs
                    .iter()
                    .find(|x| Some(&x.id) == r.runs.last())
                    .ok_or(BLOCK)?;
                let report = run.reports.last().ok_or(BLOCK)?;
                let contact_revision = r.contacts.last().ok_or(BLOCK)?.revision;
                if !policy::repair_ready(
                    run.result == Some(true),
                    report.state == DispatchState::Completed,
                    run.trace.iter().any(|t| {
                        t.key.as_ref() == Some(&report.key)
                            && t.outcome == "guild:Completed"
                            && t.at >= r.opened
                            && t.at <= at
                    }),
                    report.result_digest().is_some(),
                    r.first.is_some(),
                    r.waiting.is_some(),
                    r.confirmation.is_some(),
                ) {
                    return Err(BLOCK);
                }
                // Link a separate incident only for the same order and confirmed root cause.
                if first_round {
                    r.related = self
                        .support
                        .iter()
                        .flat_map(|other| other.rounds.iter().map(move |prior| (other, prior)))
                        .filter(|(other, prior)| {
                            policy::repeat_incident(
                                other.order == order,
                                other.incident != c.incident,
                                prior.revision < r.revision,
                                prior.confirmation.is_some(),
                                prior.remedies.last().is_some_and(|m| m.cause == cause),
                            )
                        })
                        .map(|(_, prior)| prior.revision)
                        .max();
                    r.proposal = r.related.map(|_| format!("support-{}", r.revision));
                }
                let payload = serde_json::to_string(&(
                    "orbit.support.v1",
                    db.issuer,
                    db.organization,
                    order,
                    &self.support_order(order)?.0.buyer.signature,
                    &c.incident,
                    r.revision,
                    contact_revision,
                    revision,
                    &run.id,
                    report,
                    cause,
                    at,
                    "resolved",
                ))
                .map_err(|_| Failure::Unavailable)?;
                r.remedies.push(Remedy {
                    cause,
                    ticket: report.ticket.clone(),
                    payload,
                    contact_revision,
                    at,
                    by: actor.into(),
                });
            }
            SupportAction::Confirm { signature } => {
                let r = c.rounds.last_mut().ok_or(BLOCK)?;
                let remedy = r.remedies.last().ok_or(BLOCK)?;
                let (signed, q) = self.support_order(order)?;
                let proof = trust.check(
                    db,
                    &q.terms.customer,
                    &q.terms.buyer_signer,
                    &remedy.payload,
                    signature,
                    at,
                );
                if !policy::support_resolved(
                    proof.is_ok(),
                    proof
                        .as_ref()
                        .is_ok_and(|p| p.public_key == signed.buyer.public_key),
                    r.contacts
                        .last()
                        .is_some_and(|x| x.revision == remedy.contact_revision),
                    r.confirmation.is_some(),
                    r.waiting.is_some(),
                ) {
                    return Err(SIGNATURE);
                }
                r.confirmation = Some(Confirmation {
                    at,
                    actor: actor.into(),
                    proof: proof?,
                });
            }
            SupportAction::Refund { payment } => {
                let r = c.rounds.last_mut().ok_or(BLOCK)?;
                if r.claim.is_some() {
                    return Err(BLOCK);
                }
                let (year, _) = self.support_refund(order, r.revision, payment)?;
                self.annual_duty(
                    actor,
                    "admin",
                    AnnualDuty {
                        action: "settlement",
                        year,
                        role: None,
                        amount: 0,
                        at,
                    },
                )?;
                r.claim = Some(payment);
            }
            SupportAction::Learn { trial } => {
                let lesson = self.support_lesson(&c, actor, trial, at)?;
                c.rounds.last_mut().ok_or(BLOCK)?.lesson = Some(lesson);
            }
        }
        if let Some(i) = index {
            self.support[i] = c;
        } else {
            self.support.push(c);
        }
        self.revision = revision;
        Ok(receipt)
    }
}

// The reader must be a current company member with the deployment's exact order-party grant.
// A signer label from a proposal is never treated as a NyxID subject.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CustomerMessage {
    channel: SupportChannel,
    text: String,
    at: u64,
    reply: bool,
}

#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/support/{order}",operation_id="getOrbitSupport",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("order"=i64,Path)),
 responses((status=200,body=Vec<CustomerThread>),(status=401,description="Sign in"),(status=404,description="No matching reader mandate"),(status=503,description="Unconfirmed")))]
// verus-boundary bc1f61353368b752a3df303943132c43bde6ead08acebae94fa6f52bcacb1bf8 Check the live NyxID membership and a unique deployment mandate through support_reader. Return only this order's communications.
pub(in crate::blueprint) async fn customer_read(
    State(a): State<App>,
    Path((org, order)): Path<(String, i64)>,
    h: HeaderMap,
) -> Outcome<Json<Vec<CustomerThread>>> {
    let m = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Read)
        .await
        .map_err(Failure::Auth)?;
    let w = ledger(&a, &m).load().await?;
    w.check_reader(&a.signatories, &m, order, crate::identity::now())?;
    Ok(Json(
        w.support
            .into_iter()
            .filter(|c| c.order == order)
            .map(|c| CustomerThread {
                incident: c.incident,
                resolved: c.rounds.last().is_some_and(|r| r.confirmation.is_some()),
                messages: c
                    .rounds
                    .into_iter()
                    .flat_map(|r| r.contacts)
                    .map(|m| CustomerMessage {
                        channel: m.contact.channel,
                        text: m.contact.text,
                        at: m.at,
                        reply: m.reply,
                    })
                    .collect(),
            })
            .collect(),
    ))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/support",operation_id="commitOrbitSupport",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("Idempotency-Key"=String,Header)),
 request_body=SupportCommand,responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Manager required"),(status=404,description="Unavailable"),(status=409,description="Stale or missing support evidence"),(status=422,description="Invalid command"),(status=503,description="Reconcile by original key")))]
// verus-boundary 7710752c25e08ad5c16b9e1d28951774245c6aafdd7e6cf3436d35e4817133d0 Verify company management and serialize one typed action for the shared journaled receipt.
pub(in crate::blueprint) async fn support_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let cmd = parse::<SupportCommand>(&h, &b)?;
    let db = ledger(&a, &m);
    let bytes = serde_json::to_vec(&("support", &cmd)).map_err(|_| Failure::Unavailable)?;
    let key = request_key(&h)?;
    if matches!(cmd.action, SupportAction::Investigate { .. }) {
        db.admit_command(key, &bytes).await?;
    }
    db.transact(key, &bytes, |w| {
        w.support_change(&db, &a.signatories, cmd, crate::identity::now())
    })
    .await
    .map(Json)
}

#[cfg(test)]
#[path = "../../tests/blueprint_support.rs"]
mod tests;

impl Workspace {
    // verus-boundary e919cb8b21076af9f2513ac32ae2cb36722965993deebe8c355412ad2f3abb8a Require a unique live order-party mandate through support_reader for both the thread and product view.
    pub(super) fn check_reader(
        &self,
        trust: &Signatories,
        m: &CompanyMember,
        order: i64,
        at: u64,
    ) -> Outcome<()> {
        let (o, q) = self.support_order(order).map_err(|_| Failure::Missing)?;

        let mut grants = trust.0.iter().filter(|g| {
            g.issuer == m.issuer
                && g.organization == m.organization_id
                && g.subject == q.terms.buyer_signer
                && g.party == q.terms.customer
                && g.start <= at
                && at < g.until
        });
        let g = grants.next().ok_or(Failure::Missing)?;
        if !policy::support_reader(
            g.issuer == m.issuer && g.organization == m.organization_id,
            grants.next().is_none()
                && g.party == q.terms.customer
                && g.subject == q.terms.buyer_signer,
            g.public_key == o.buyer.public_key,
            g.support_reader.as_deref() == Some(&m.subject),
            g.start,
            g.until,
            at,
        ) {
            return Err(Failure::Missing);
        }

        Ok(())
    }
}

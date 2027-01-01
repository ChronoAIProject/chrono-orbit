//! Company civil-time duty and durable handover records, in the same CAS as appointments.
use super::*;
use crate::duty_policy as rule;
use chrono::{NaiveDateTime, TimeZone};

const CATEGORIES: [&str; 8] = [
    "run",
    "schedule",
    "work",
    "knowledge",
    "credential",
    "approval",
    "asset",
    "expense",
];
const REVOKED: ApiError = ApiError(StatusCode::FORBIDDEN, "staffing_access_revoked");
const TIME: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "invalid_duty_time");

#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct InventoryRef {
    category: String,
    reference: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(super) enum DutyOrder {
    Shift {
        appointment: String,
        zone: String,
        start: String,
        end: String,
    },
    Leave {
        appointment: String,
        start: String,
        end: String,
        delegate: Option<String>,
    },
    Cancel {
        slot: String,
    },
    Suspend {
        #[serde(rename = "agentId")]
        agent_id: String,
    },
    Resume {
        #[serde(rename = "agentId")]
        agent_id: String,
    },
    Transfer {
        appointment: String,
        items: Vec<InventoryRef>,
    },
    Exit {
        #[serde(rename = "agentId")]
        agent_id: String,
        items: Vec<InventoryRef>,
    },
    /// After a full exit only. Stop new Guild offers, without interrupting running work.
    StopOffers {
        case: String,
        #[serde(rename = "guildRevision")]
        guild_revision: i64,
    },
    Assign {
        case: String,
        item: u32,
        recipient: String,
    },
    Accept {
        case: String,
        item: u32,
        evidence: String,
    },
}
#[derive(Serialize, Deserialize, ToSchema)]
pub(super) struct DutySlot {
    id: String,
    pub(super) appointment: String,
    position: String,
    pub(super) from: i64,
    pub(super) until: i64,
    pub(super) leave: bool,
    delegate: Option<String>,
    pub(super) cancelled: bool,
}
#[derive(Serialize, Deserialize, ToSchema)]
pub(super) struct HandoverItem {
    category: String,
    reference: Option<String>,
    handler: String,
    recipient: Option<String>,
    owner: Option<String>,
    evidence: Option<String>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Handover {
    id: String,
    agent_id: String,
    appointment: Option<String>,
    at: i64,
    items: Vec<HandoverItem>,
}
#[derive(Default, Serialize, Deserialize, ToSchema)]
pub(super) struct DutyBook {
    zone: Option<String>,
    pub(super) slots: Vec<DutySlot>,
    suspended: BTreeSet<String>,
    departed: BTreeSet<String>,
    cases: Vec<Handover>,
}

// verus-boundary a53c0b67a0dacc67ff0b97eb2cdea9cea9b4eed8ff890b60d15cfbc954010a41 Resolve each wall clock independently using the company's IANA database. In a fold the earlier instant owns the label. A nonexistent time is rejected.
fn instant(zone: &str, label: &str) -> Result<i64> {
    let zone = zone.parse::<chrono_tz::Tz>().map_err(|_| TIME)?;
    let local = NaiveDateTime::parse_from_str(label, "%Y-%m-%dT%H:%M").map_err(|_| TIME)?;
    zone.from_local_datetime(&local)
        .earliest()
        .map(|time| time.timestamp())
        .ok_or(TIME)
}
// verus-boundary b782a01e0e4ad3bf2e7fbd18ba06bcb326b2fa11bb3c30d224dfc5bae8a59884 Build one waiting entry per reference and a visible unresolved row for every missing category. Absence of evidence never clears a category.
fn inventory(items: &[InventoryRef], handler: &str) -> Result<Vec<HandoverItem>> {
    let mut seen = BTreeSet::new();
    let mut rows = vec![];
    let row = |category: &str, reference: Option<String>| HandoverItem {
        category: category.into(),
        reference,
        handler: handler.into(),
        recipient: None,
        owner: None,
        evidence: None,
    };
    for item in items {
        if !CATEGORIES.contains(&item.category.as_str())
            || !text(&item.reference)
            || !seen.insert((&item.category, &item.reference))
        {
            return Err(BAD);
        }
        rows.push(row(&item.category, Some(item.reference.clone())));
    }
    for category in CATEGORIES {
        if !items.iter().any(|i| i.category == category) {
            rows.push(row(category, None))
        }
    }
    Ok(rows)
}
impl DutyBook {
    // verus-boundary 72a352216ef6efbc9047b49b072164f6d07c66558060a4b2db147e275f8247e0 Verify a knowledge handover from this exact employee, preserving appointment scoping and the signed-in recipient.
    pub(super) fn accepted_knowledge(
        &self,
        agent: &str,
        appointment: &str,
        package: &str,
        subject: &str,
    ) -> bool {
        self.cases.iter().any(|c| {
            c.items.iter().any(|i| {
                crate::memory_policy::handover(
                    true,
                    false,
                    c.agent_id == agent
                        && c.appointment.as_deref().is_none_or(|v| v == appointment),
                    i.category == "knowledge" && i.reference.as_deref() == Some(package),
                    i.owner.as_deref() == Some(subject) && i.evidence.is_some(),
                )
            })
        })
    }
    // verus-boundary 6bebec36d9e9164f8ed1656f7314578aabe88519b6e18ef9ab2c1ad4ed829657 Resolve an employee freeze across all current and future positions in this workspace.
    pub(super) fn frozen(&self, agent: &str) -> bool {
        self.suspended.contains(agent) || self.departed.contains(agent)
    }
    // verus-boundary 6845d74a510e5fda1a6a31731e9844fea26ad44e4c5c4db1b0debfe7527282a5 The presence of any published shift puts this position on its explicit calendar. Cancelling the last shift never silently restores all-hours access.
    fn scheduled(&self, a: &Appointment, at: i64) -> bool {
        let mut configured = false;
        let mut present = false;
        for slot in self
            .slots
            .iter()
            .filter(|s| s.position == a.position && !s.leave)
        {
            configured = true;
            present |=
                slot.appointment == a.id && rule::active(slot.from, slot.until, at, slot.cancelled);
        }
        !configured || present
    }
    // verus-boundary c55ddd2e3b2d8c21c987a17cd2aa53dfb29a759916238f9b926cb6253056a2ef Resolve only a direct replacement within an existing, qualified and independently onboarded appointment. Leave cannot chain or expand an authorization.
    pub(super) fn available(&self, all: &[Appointment], a: &Appointment, at: i64) -> bool {
        let mut away = false;
        let mut delegated = false;
        for s in self.slots.iter().filter(|s| {
            s.leave && s.position == a.position && rule::active(s.from, s.until, at, s.cancelled)
        }) {
            away |= s.appointment == a.id;
            if s.delegate.as_ref() == Some(&a.id) {
                delegated |= all.iter().any(|original| {
                    original.id == s.appointment
                        && original.until.is_none()
                        && !self.frozen(&original.agent_id)
                        && original.valid_until > at
                        && self.scheduled(original, at)
                })
            }
        }
        rule::staffed(
            self.frozen(&a.agent_id),
            away,
            self.scheduled(a, at),
            delegated,
        )
    }
    // verus-boundary d89f2f34ee5b5b6813537a16918586af3266d5c0e71faa5cb86a92624a71ad73 Resolve one stable case index. Confirmed rows cannot be silently reassigned or have their evidence overwritten.
    fn waiting(&mut self, id: &str, index: u32) -> Result<&mut HandoverItem> {
        self.cases
            .iter_mut()
            .find(|c| c.id == id)
            .and_then(|c| c.items.get_mut(index as usize))
            .filter(|item| item.owner.is_none())
            .ok_or(CHANGED)
    }
}
impl StaffBook {
    // verus-boundary a2e38214c745905fb2b3084f155c8d29518f545381559cac287c9bc489f9f22b Serialize duty decisions with the positions and their open intervals. All transitions preserve the original author in the immutable history.
    pub(super) fn duty_change(
        &mut self,
        order: &DutyOrder,
        actor: &CompanyAccount,
        id: &str,
        at: i64,
    ) -> Result<()> {
        match order {
            DutyOrder::Shift {
                appointment,
                start,
                end,
                ..
            }
            | DutyOrder::Leave {
                appointment,
                start,
                end,
                ..
            } => {
                let a = self
                    .appointments
                    .iter()
                    .find(|a| &a.id == appointment && a.until.is_none() && a.onboarded_at.is_some())
                    .ok_or(CHANGED)?;
                if self.duty.frozen(&a.agent_id) {
                    return Err(CHANGED);
                }
                let (leave, delegate) = match order {
                    DutyOrder::Shift { zone, .. } => {
                        if self.duty.zone.as_ref().is_some_and(|z| z != zone) {
                            return Err(CHANGED);
                        }
                        self.duty.zone = Some(zone.clone());
                        (false, None)
                    }
                    DutyOrder::Leave { delegate, .. } => (true, delegate.clone()),
                    _ => return Err(BAD),
                };
                let zone = self.duty.zone.as_deref().ok_or(TIME)?;
                let from = instant(zone, start)?;
                let until = instant(zone, end)?;
                let overlap = self.duty.slots.iter().any(|s| {
                    s.leave
                        && !s.cancelled
                        && &s.appointment == appointment
                        && s.from < until
                        && from < s.until
                });
                if !rule::window(from, until, overlap, leave) {
                    return Err(if overlap { CHANGED } else { TIME });
                }
                if let Some(other) = &delegate {
                    let d = self
                        .appointments
                        .iter()
                        .find(|a| &a.id == other)
                        .ok_or(CHANGED)?;
                    if !rule::proxy(
                        a.position == d.position,
                        a.agent_id != d.agent_id,
                        d.until.is_none(),
                        d.onboarded_at.is_some(),
                        d.valid_until >= until && !self.duty.frozen(&d.agent_id),
                    ) {
                        return Err(CHANGED);
                    }
                }
                self.duty.slots.push(DutySlot {
                    id: id.into(),
                    appointment: appointment.clone(),
                    position: a.position.clone(),
                    from,
                    until,
                    leave,
                    delegate,
                    cancelled: false,
                });
            }
            DutyOrder::Cancel { slot } => {
                self.duty
                    .slots
                    .iter_mut()
                    .find(|s| &s.id == slot && !s.cancelled)
                    .ok_or(CHANGED)?
                    .cancelled = true;
            }
            DutyOrder::Suspend { agent_id } | DutyOrder::Resume { agent_id } => {
                let suspend = matches!(order, DutyOrder::Suspend { .. });
                if !self
                    .appointments
                    .iter()
                    .any(|a| &a.agent_id == agent_id && a.until.is_none())
                    || !rule::transition(
                        self.duty.departed.contains(agent_id),
                        self.duty.suspended.contains(agent_id),
                        suspend,
                    )
                {
                    return Err(CHANGED);
                }
                if suspend {
                    self.duty.suspended.insert(agent_id.clone());
                } else {
                    self.duty.suspended.remove(agent_id);
                }
            }
            DutyOrder::Transfer { appointment, items } => {
                let a = self
                    .appointments
                    .iter_mut()
                    .find(|a| &a.id == appointment && a.until.is_none())
                    .ok_or(CHANGED)?;
                a.until = Some(at);
                self.duty.cases.push(Handover {
                    id: id.into(),
                    agent_id: a.agent_id.clone(),
                    appointment: Some(appointment.clone()),
                    items: inventory(items, &actor.subject)?,
                    at,
                });
            }
            DutyOrder::Exit { agent_id, items } => {
                if !self.appointments.iter().any(|a| &a.agent_id == agent_id)
                    || !self.duty.departed.insert(agent_id.clone())
                {
                    return Err(CHANGED);
                }
                self.duty.suspended.remove(agent_id);
                for a in self
                    .appointments
                    .iter_mut()
                    .filter(|a| &a.agent_id == agent_id && a.until.is_none())
                {
                    a.until = Some(at)
                }
                self.duty.cases.push(Handover {
                    id: id.into(),
                    agent_id: agent_id.clone(),
                    appointment: None,
                    items: inventory(items, &actor.subject)?,
                    at,
                });
            }
            DutyOrder::StopOffers { .. } => {
                actor.guild_grant()?;
                for row in &self.history {
                    let change = row.input.get_document("change").map_err(|_| LOST)?;
                    if change.get_str("kind").map_err(|_| LOST)? != "duty" {
                        continue;
                    }
                    let action: StaffingAction =
                        bson::deserialize_from_document(change.clone()).map_err(|_| LOST)?;
                    if matches!(action, StaffingAction::Duty { order: previous } if &previous == order)
                    {
                        return Err(CHANGED);
                    }
                }
            }
            DutyOrder::Assign {
                case,
                item,
                recipient,
            } => {
                if !canonical_uuid(recipient.as_bytes()) {
                    return Err(BAD);
                }
                let row = self.duty.waiting(case, *item)?;
                row.handler = actor.subject.clone();
                row.recipient = Some(recipient.clone());
            }
            DutyOrder::Accept {
                case,
                item,
                evidence,
            } => {
                actor.guild_grant()?;
                let row = self.duty.waiting(case, *item)?;
                if !rule::receive(
                    row.recipient.is_some(),
                    row.recipient.as_ref() == Some(&actor.subject),
                    row.owner.is_some(),
                    text(evidence),
                ) {
                    return Err(DENIED);
                }
                row.owner = Some(actor.subject.clone());
                row.evidence = Some(evidence.clone());
            }
        }
        Ok(())
    }
}

#[derive(PartialEq)]
pub(in crate::companies) enum KeyUse {
    // A pending backend move needs to observe even a late local reference.
    Record,
    Provision,
    Preflight,
}

// verus-boundary 4fbdfa1f5424b7d4d7df83faeea7be770c6d81134aec65465bcc4f7ab463bd9e Reject frozen workers and stale or unrelated service operations. Return the checked staffing revision for a managed employee.
pub(in crate::companies) async fn service_access(
    app: &App,
    actor: &CompanyAccount,
    target: &(String, String, String),
    operations: &[(&str, &str)],
    purpose: KeyUse,
) -> Result<Option<i64>> {
    let (org, workspace, agent) = target;
    let staff = Staff {
        app,
        account: actor,
        org,
        workspace,
    };
    if purpose != KeyUse::Record {
        backends::dispatchable(app, &actor.issuer, org, workspace, agent).await?;
    }
    let book = staff.load().await?;
    let frozen = book.duty.frozen(agent);
    if frozen {
        return Err(REVOKED);
    }
    let managed = book.appointments.iter().any(|a| &a.agent_id == agent)
        || book.trials.iter().any(|t| &t.agent_id == agent);
    if !managed {
        return Ok(None);
    }
    if operations.is_empty() {
        return Err(REVOKED);
    }
    for (service, operation) in operations {
        let mut active = false;
        let mut selected = false;
        for a in book
            .appointments
            .iter()
            .filter(|a| &a.agent_id == agent && a.until.is_none())
        {
            let p = book.position(&a.position)?;
            if p.retired || a.valid_until <= identity::now() as i64 {
                continue;
            }
            if !p
                .job
                .services
                .iter()
                .any(|s| s.service_id == *service && s.endpoint_id == *operation)
            {
                continue;
            }
            selected = true;
            if purpose != KeyUse::Preflight {
                active = true;
                break;
            }
            let live = staff
                .route(Selection {
                    position: p.job.id.clone(),
                    scope: p.job.scope.clone(),
                })
                .await?;
            if live.revision != book.revision {
                return Err(CHANGED);
            }
            if live.agents.contains(agent) {
                active = true;
                break;
            }
        }
        if !rule::access(frozen, managed, active, selected) {
            return Err(REVOKED);
        }
    }
    Ok(Some(book.revision))
}

// verus-boundary 9fc0103d5d4e27415edec4af35ccf4fbb09221f631babebcae30d1052d798ba5 Check the same staffing document at the revision that authorized all requested endpoints. In a transaction force a write conflict without publishing a new staffing revision.
pub(in crate::companies) async fn guard_service(
    app: &App,
    issuer: &str,
    target: &(String, String, String),
    revision: i64,
    session: Option<&mut mongodb::ClientSession>,
) -> Result<()> {
    let (rows, id) = store_for(app, issuer, &target.0, &target.1)?;
    let next = rule::staffing_guard(revision).ok_or(CHANGED)?;
    let Some(session) = session else {
        return rows
            .find_one(doc! {"_id":id,"revision":revision})
            .projection(doc! {"_id":1})
            .await?
            .map(|_| ())
            .ok_or(CHANGED);
    };
    for (prior, fresh) in [(revision, next), (next, revision)] {
        let w = app
            .store
            .db
            .collection::<Document>(rows.name())
            .update_one(
                doc! {"_id":&id,"revision":prior},
                doc! {"$set":{"revision":fresh}},
            )
            .session(&mut *session)
            .await
            .map_err(|e| {
                if e.contains_label("TransientTransactionError") {
                    CHANGED
                } else {
                    LOST
                }
            })?;
        if !crate::blueprint::revision_guard(w.matched_count, w.modified_count) {
            return Err(CHANGED);
        }
    }
    Ok(())
}

impl Staff<'_> {
    // verus-boundary 223a36e1eeedcb1adc54b0f8b1d58c6185eddf4455f203214fcd3c431f17697c Serialize exit instructions before the remote effect. Replays reuse the same original revision and seven-day window. A changed revision with offers still enabled requires a new decision.
    pub(super) async fn execute(&self, input: StaffingCommand) -> Result<StaffingReceipt> {
        if !company_policy::same_account(
            input.issuer == self.account.issuer,
            input.subject == self.account.subject,
        ) {
            return Err(CHANGED);
        }
        if !canonical_uuid(input.request_id.as_bytes()) {
            return Err(BAD);
        }
        let StaffingAction::Duty {
            order:
                DutyOrder::StopOffers {
                    case,
                    guild_revision,
                },
        } = &input.change
        else {
            return self.commit(input).await;
        };
        let guild = Guild::personal(self.app, self.account)?;
        let book = self.load().await?;
        let original = book.replay(&input)?;
        let row = book
            .duty
            .cases
            .iter()
            .find(|r| &r.id == case)
            .ok_or(CHANGED)?;
        let id = &row.agent_id;
        let departed = book.duty.departed.contains(id);
        let open = book
            .appointments
            .iter()
            .any(|a| &a.agent_id == id && a.until.is_none());
        if !departed || row.appointment.is_some() || open {
            return Err(CHANGED);
        }
        let agent = guild.verify_agent(self.org, self.workspace, id).await?;
        if agent.disabled() {
            if agent.revision()? <= *guild_revision || self.account.role(self.org).await? != "admin"
            {
                return Err(CHANGED);
            }
            return original.ok_or(CHANGED);
        }
        if agent.revision()? != *guild_revision {
            return Err(CHANGED);
        }
        let expected = *guild_revision;
        let receipt = match original {
            Some(r) => r,
            None => self.commit(input).await?,
        };
        if self.account.role(self.org).await? != "admin" {
            return Err(DENIED);
        }
        if !rule::stop_offers(
            departed,
            row.appointment.is_none(),
            open,
            agent.revision()?,
            expected,
            receipt.at,
            identity::now() as i64,
        ) {
            return Err(CHANGED);
        }
        let sent = agent.stop_offers(&receipt.request_id).await;
        let observed = guild
            .verify_agent(self.org, self.workspace, id)
            .await
            .map_err(|_| LOST)?;
        if self.account.role(self.org).await? != "admin" {
            return Err(DENIED);
        }
        if observed.disabled() && observed.revision()? > expected {
            return Ok(receipt);
        }
        sent?;
        Err(LOST)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CaseQuery {
    case: String,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct HandoverAudit {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    case: String,
    agent_id: String,
    revision: i64,
    state: String,
    waiting: usize,
    guild_disabled: bool,
    guild_revision: i64,
    active_runs: Option<u32>,
    guild_keys: usize,
    local_key_closed: bool,
    unresolved: Vec<String>,
    /// Open direct assignments and work held or paused by this agent in the workspace.
    open_work: Vec<String>,
    /// Current active runs only. Compare with activeRuns for an incomplete observation.
    runs: Vec<String>,
    /// Open work-item and coordinator asks addressed to this agent. No question content.
    open_asks: Vec<String>,
    /// Historical slot IDs in this case, including canceled shifts and substitutions.
    schedule_slots: Vec<String>,
    /// Enabled Guild schedules naming the employee on full exit. Null on transfer (out of scope)
    /// or when the list is incomplete (unresolved includes scheduleUnknown).
    #[schema(required)]
    guild_schedules: Option<Vec<GuildSchedule>>,
}
#[derive(Serialize, ToSchema)]
pub(super) struct GuildSchedule {
    id: String,
    revision: i64,
    #[schema(inline)]
    role: ScheduleRole,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
enum ScheduleRole {
    Assignee,
    Reviewer,
}
#[derive(Deserialize)]
struct Trigger {
    id: String,
    revision: i64,
    enabled: bool,
    source: Source,
    template: Template,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Source {
    Schedule,
    Webhook,
    Github,
}
#[derive(Deserialize)]
struct Template {
    assignee: Option<Party>,
    #[serde(default)]
    review: Review,
}
#[derive(Default, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Review {
    #[default]
    None,
    Leader,
    Reviewer {
        reviewer: Party,
    },
}
#[derive(Deserialize)]
struct WorkRow {
    id: String,
    workspace_id: String,
    status: String,
    run_id: Option<String>,
    paused_run_id: Option<String>,
    fence: Option<u64>,
    assignee: Option<Party>,
}
#[derive(Deserialize)]
struct HeldRun {
    id: String,
    work_item_id: String,
    fence: u64,
    state: String,
    holder: Party,
}
#[derive(Deserialize)]
struct OpenAsk {
    id: String,
    work_item_id: Option<String>,
    state: String,
    to: Party,
}
#[derive(Deserialize)]
struct Party {
    #[serde(rename = "type")]
    kind: String,
    id: String,
}

// verus-boundary 46f63837a4585bfb5c6a9ab90ca011eb4e174d4472594b0300da91e6856e31fa Decode only canonical Guild parties. A department can be an assignee but cannot be an individual reviewer or run holder.
fn employee_match(p: &Party, agent: &str, allow_department: bool) -> Result<bool> {
    match p.kind.as_str() {
        "agent" if departments::valid(&p.id, "agt_") => Ok(p.id == agent),
        "member" if departments::valid(&p.id, "mem_") => Ok(false),
        "department" if allow_department && departments::valid(&p.id, "dep_") => Ok(false),
        _ => Err(LOST),
    }
}

// verus-boundary 534f05499c681ce8e11052fcf01f2749b25e1a61979d90d1970c9ee74f5960c9 Require a complete, distinct trigger list at this workspace. Use direct_schedule for explicit agent assignment or review only. Never return template content or infer a claim.
async fn schedules(guild: &Guild<'_>, workspace: &str, agent: &str) -> Result<Vec<GuildSchedule>> {
    let url = format!("/v1/workspaces/{workspace}/triggers?limit=200");
    let mut ids = BTreeSet::new();
    let mut records = Vec::new();
    for row in departments::pages::<Trigger>(guild, &url).await? {
        if !departments::valid(&row.id, "trg_")
            || !(1..=9_007_199_254_740_991).contains(&row.revision)
            || !ids.insert(row.id.clone())
        {
            return Err(LOST);
        }
        let assignee = match row.template.assignee {
            Some(p) => employee_match(&p, agent, true)?,
            None => false,
        };
        let reviewer = match row.template.review {
            Review::Reviewer { reviewer } => employee_match(&reviewer, agent, false)?,
            Review::None | Review::Leader => false,
        };
        if rule::direct_schedule(
            row.enabled,
            matches!(row.source, Source::Schedule),
            assignee,
            reviewer,
        ) {
            if assignee && reviewer {
                return Err(LOST);
            }
            records.push(GuildSchedule {
                id: row.id,
                revision: row.revision,
                role: if assignee {
                    ScheduleRole::Assignee
                } else {
                    ScheduleRole::Reviewer
                },
            });
        }
    }
    records.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(records)
}

struct Responsibilities {
    open: BTreeSet<String>,
    runs: BTreeSet<String>,
    asks: BTreeSet<String>,
}

// verus-boundary e850b94af172e4fa0e45e8e26eb79a2c6f3bbf967559661e989652029009700d Use Guild's involved index only for discovery. Validate current_run against its work item and current_ask against both recipient and query scope. Reject incomplete or contradictory pages.
async fn responsibilities(
    guild: &Guild<'_>,
    workspace: &str,
    agent: &str,
) -> Result<Responsibilities> {
    let rows = departments::pages::<WorkRow>(
        guild,
        &format!(
            "/v1/workspaces/{workspace}/work-items?involves_id={}&limit=200",
            agent
        ),
    )
    .await?;
    let mut runs = BTreeSet::new();
    let mut open = BTreeSet::new();
    let mut seen = std::collections::BTreeMap::new();
    for item in rows {
        if item.workspace_id != workspace
            || !departments::valid(&item.id, "wrk_")
            || (item.status == "working") != item.run_id.is_some()
            || (item.paused_run_id.is_some() && item.status != "waiting")
        {
            return Err(LOST);
        }
        let pending = match item.status.as_str() {
            "completed" | "canceled" | "failed" | "rejected" => false,
            "backlog" | "queued" | "working" | "waiting" | "in_review" => true,
            _ => return Err(LOST),
        };
        if seen.insert(item.id.clone(), pending).is_some() {
            return Err(LOST);
        }
        if !pending {
            continue;
        }
        // The involved index also includes previous holders and candidates. A claim
        // need not change the assignee from a department to the actual agent.
        let mut responsible = match item.assignee {
            None => false,
            Some(p) => employee_match(&p, agent, true)?,
        };
        if let Some(id) = item.run_id.or(item.paused_run_id) {
            if !departments::valid(&id, "run_") {
                return Err(LOST);
            }
            let run: HeldRun = guild
                .get(&format!("/v1/workspaces/{workspace}/runs/{id}"))
                .await?;
            let active = item.status == "working";
            if !rule::current_run(
                run.id == id,
                run.work_item_id == item.id,
                run.state == if active { "active" } else { "paused" },
                run.fence,
                item.fence,
            ) {
                return Err(LOST);
            }
            if employee_match(&run.holder, agent, false)? {
                responsible = true;
                if active {
                    runs.insert(id);
                }
            }
        }
        if responsible {
            open.insert(item.id);
        }
    }
    let mut asks = BTreeSet::new();
    for coordinator in [false, true] {
        let url = format!(
            "/v1/workspaces/{workspace}/asks?to_id={agent}&state=open&to_coordinator={coordinator}&limit=200"
        );
        for ask in departments::pages::<OpenAsk>(guild, &url).await? {
            if !departments::valid(&ask.id, "ask_")
                || ask
                    .work_item_id
                    .as_ref()
                    .is_some_and(|id| seen.get(id) != Some(&true))
                || !rule::current_ask(
                    ask.state == "open",
                    ask.to.kind == "agent",
                    ask.to.id == agent,
                    coordinator,
                    ask.work_item_id.is_some(),
                    asks.insert(ask.id),
                )
            {
                return Err(LOST);
            }
        }
    }
    Ok(Responsibilities { open, runs, asks })
}

/// Check current Guild work, open asks, direct schedules and credential exposure across the employee's workspace.
/// An administrator needs a personal Guild grant. Acknowledgement does not prove external revocation.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/staffing/handover",operation_id="getCompanyHandover",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path),("case"=String,Query)),
 responses((status=200,body=HandoverAudit),(status=401,description="Sign in"),(status=403,description="Personal administrator required"),(status=404,description="Unavailable"),(status=409,description="Changed during verification"),(status=503,description="Evidence incomplete")))]
// verus-boundary b5cf2efd3643b6d71a8fedd3149f37465e7789255222e85d05063c9ef9ae89a9 Reconcile only the named immutable case and agent, without modifying any external service or inferring the status of unrelated assets.
pub(super) async fn audit(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, workspace)): Path<(String, String)>,
    Query(q): Query<CaseQuery>,
) -> Result<Json<HandoverAudit>> {
    let (account, _, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    let staff = Staff {
        app: &app,
        account: &account,
        org: &org,
        workspace: &workspace,
    };
    let book = staff.load().await?;
    let case = book
        .duty
        .cases
        .iter()
        .find(|c| c.id == q.case)
        .ok_or(MISSING)?;
    let guild = Guild::personal(&app, &account)?;
    let agent = guild.verify_agent(&org, &workspace, &case.agent_id).await?;
    let Responsibilities { open, runs, asks } =
        responsibilities(&guild, &workspace, &case.agent_id).await?;
    // A Guild trigger names a workspace agent, never a specific Orbit appointment.
    let guild_schedules = if case.appointment.is_some() {
        None
    } else {
        match schedules(&guild, &workspace, &case.agent_id).await {
            Ok(rows) => Some(rows),
            Err(_) => {
                // Keep other results only if the administrator still has workspace access.
                guild.verify_agent(&org, &workspace, &case.agent_id).await?;
                None
            }
        }
    };
    let terms: BTreeSet<_> = book
        .appointments
        .iter()
        .filter(|a| {
            rule::case_appointment(
                a.agent_id == case.agent_id,
                case.appointment.is_some(),
                case.appointment.as_ref() == Some(&a.id),
            )
        })
        .map(|a| a.id.as_str())
        .collect();
    let schedule_slots = book
        .duty
        .slots
        .iter()
        .filter(|slot| {
            terms.contains(slot.appointment.as_str())
                || slot
                    .delegate
                    .as_deref()
                    .is_some_and(|id| terms.contains(id))
        })
        .map(|slot| slot.id.clone())
        .collect();
    let local_key_closed =
        employee_keys::closed(&app, &account, &org, &workspace, &case.agent_id).await?;
    if account.role(&org).await? != "admin" {
        return Err(DENIED);
    }
    if staff.load().await?.revision != book.revision {
        return Err(CHANGED);
    }
    let waiting = case.items.iter().filter(|i| i.owner.is_none()).count();
    let mut unresolved = Vec::new();
    if waiting > 0 {
        unresolved.push("handover".to_owned())
    }
    if agent.active_runs().map(u64::from) != Some(runs.len() as u64) {
        unresolved.push("runInventory".into());
    }
    if case.appointment.is_none() {
        match &guild_schedules {
            None => unresolved.push("scheduleUnknown".into()),
            Some(rows) if !rows.is_empty() => unresolved.push("schedule".into()),
            Some(_) => (),
        }
        if !agent.disabled() {
            unresolved.push("guildEnabled".to_owned())
        }
        if agent.key_count() > 0 || !local_key_closed {
            unresolved.push("credential".to_owned())
        }
        if !open.is_empty() {
            unresolved.push("work".to_owned())
        }
        if !asks.is_empty() {
            unresolved.push("openAsks".into())
        }
        if !runs.is_empty() || agent.active_runs() != Some(0) {
            unresolved.push("run".to_owned())
        }
    }
    // An administrator's receipt is not an authoritative external revocation or settlement.
    unresolved.push("externalVerification".to_owned());
    Ok(Json(HandoverAudit {
        issuer: account.issuer.clone(),
        subject: account.subject.clone(),
        organization_id: org,
        workspace_id: workspace,
        case: q.case,
        agent_id: case.agent_id.clone(),
        revision: book.revision,
        state: if waiting > 0 { "pending" } else { "accepted" }.into(),
        unresolved,
        waiting,
        guild_disabled: agent.disabled(),
        guild_revision: agent.revision()?,
        active_runs: agent.active_runs(),
        guild_keys: agent.key_count(),
        local_key_closed,
        open_work: open.into_iter().collect(),
        runs: runs.into_iter().collect(),
        open_asks: asks.into_iter().collect(),
        schedule_slots,
        guild_schedules,
    }))
}

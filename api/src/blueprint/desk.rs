use super::{
    dispatch::DispatchState,
    flow::*,
    model::{identifier, label},
    policy,
    workspace::{Receipt, Workspace},
    Failure, Outcome,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Clone, Copy, Debug, Ord, PartialOrd, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum Panel {
    Organization,
    Goals,
    Board,
    Calendar,
    Load,
    Decisions,
    Forecast,
    Details,
    Inbox,
    Meetings,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DeskLayout {
    pub version: i64,
    pub author: String,
    pub published: bool,
    pub panels: Vec<Panel>,
    pub objective: String,
    pub forecast_minor: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Agenda {
    pub key: String,
    pub meeting: String,
    pub topic: String,
    pub author: String,
    pub at: u64,
    pub assignment: Option<Assignment>,
    pub escalated_at: Option<u64>,
    pub follow_up: Option<FollowUp>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Assignment {
    pub decision: String,
    pub subject: String,
    pub due: u64,
    pub author: String,
    pub at: u64,
    pub version: i64,
    pub run: String,
    pub dispatch: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FollowUp {
    pub meeting: String,
    pub author: String,
    pub at: u64,
    pub ticket: String,
    pub evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DeskBook {
    pub versions: Vec<DeskLayout>,
    pub agenda: Vec<Agenda>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum DeskRequest {
    Design {
        base: Option<i64>,
        panels: Vec<Panel>,
        objective: String,
        forecast_minor: Option<u64>,
    },
    Release {
        draft: i64,
    },
    Propose {
        key: String,
        meeting: String,
        topic: String,
    },
    Resolve {
        key: String,
        decision: String,
        subject: String,
        due: u64,
        version: i64,
        input: FlowInput,
    },
    Close {
        key: String,
        meeting: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct InboxNote {
    pub key: String,
    pub topic: String,
    pub meeting: String,
    pub run: String,
    pub escalated_at: Option<u64>,
    pub follow_up_meeting: Option<String>,
    pub ticket: Option<String>,
    pub review: Option<DeskReview>,
    pub due: u64,
    pub escalated: bool,
    pub closed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DeskReview {
    pub decision: String,
    pub responsible: String,
    pub action: String,
    pub object: String,
    pub can_review: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ActivityStep {
    pub step: String,
    pub activation: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Activity {
    pub run: String,
    pub agenda_key: Option<String>,
    pub version: i64,
    pub object: String,
    pub author: String,
    pub step: String,
    pub activation: u32,
    pub at: u64,
    pub deadline: Option<u64>,
    pub result: Option<bool>,
    pub estimate_minor: u64,
    pub decisions: Vec<String>,
    pub tickets: Vec<String>,
    pub entries: Vec<ActivityStep>,
    pub simulations: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DeskSnapshot {
    pub cursor: String,
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub role: String,
    pub revision: Option<i64>,
    pub layout_version: Option<i64>,
    pub panels: Vec<Panel>,
    pub inbox: Vec<InboxNote>,
    pub activities: Vec<Activity>,
    pub admin: Option<DeskBook>,
}

impl Assignment {
    // verus-boundary febfd07501537135f4c36b264284a6a630bc178f89cbfa5f1c56a1ecf65d6195 Matches the stored workflow entry and generated dispatch key for meeting_link.
    fn linked(&self, key: &str, run: &super::FlowRun) -> bool {
        policy::meeting_link(
            self.run == run.id,
            self.version == run.version,
            run.key == format!("meeting-{key}"),
            run.trace.iter().any(|e| {
                e.outcome == "enter" && self.dispatch == format!("flow-{}-{}", run.id, e.activation)
            }),
        )
    }

    // verus-boundary 031a17487983b0970556857de2b7a9715f6b548bc38bf1cf15684fa3199315a5 Decodes the exact persisted Guild completion trace and report for meeting_report.
    fn completed<'a>(
        &self,
        key: &str,
        run: &'a super::FlowRun,
    ) -> Option<&'a super::DispatchReport> {
        let report = run.reports.iter().find(|p| p.key == self.dispatch)?;
        policy::meeting_report(
            self.linked(key, run),
            report.state == DispatchState::Completed,
            run.trace.iter().any(|e| {
                e.outcome == "guild:Completed"
                    && e.key.as_ref() == Some(&report.key)
                    && report.key == format!("flow-{}-{}", run.id, e.activation)
            }),
            label(&report.ticket),
        )
        .then_some(report)
    }
}

/// Change events are wake-ups only. Never return the event document or advance
/// the visible cursor for another person's changes.
// verus-boundary caccc2eca5aad4d29496911f158c0ac79be38e20ec80731f7dc9308b6ec7517e Registers tenant and session change streams, reauthorizes the browser with same_account and rebuilds a fresh projection on data and clock events.
pub(super) async fn changed(
    a: &crate::App,
    m: &super::CompanyMember,
    h: &super::HeaderMap,
    after: &str,
) -> Outcome<DeskSnapshot> {
    use futures_util::TryStreamExt;
    use mongodb::bson::doc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    if !policy::desk_cursor(
        after.len(),
        after
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
    ) {
        return Err(Failure::Auth(crate::invalid("invalid_cursor")));
    }
    let mut stop = a.stream_shutdown.subscribe();
    let end = crate::auth::browser_invalidation(a, h)
        .await
        .map_err(Failure::Auth)?;
    let scope = super::ledger(a, m);
    let observe = async {
        let mut events = scope
            .store
            .durable_collection("orbitBlueprints")
            .watch()
            .pipeline(vec![
                doc! { "$match": { "$or": [
                    {"documentKey._id":scope.tenant()},
                    {"operationType":{"$in":["drop","rename","invalidate","dropDatabase"]}}
                ] } },
                doc! { "$project":{"operationType":1} },
            ])
            .await?;
        loop {
            let live = super::companies::authorize(
                a,
                h,
                &super::Method::GET,
                &m.organization_id,
                super::CompanyAction::Read,
            )
            .await
            .map_err(Failure::Auth)?;
            if !crate::company_policy::same_account(
                live.issuer == m.issuer,
                live.subject == m.subject,
            ) {
                return Err(Failure::Conflict("account_changed"));
            }
            let w = scope.load().await?;
            let at = crate::identity::now();
            let next = w.review_boundary(at, &live.role);
            let view = w.desk_snapshot(
                live.issuer,
                live.organization_id,
                live.subject,
                live.role,
                at,
            );
            if view.cursor != after {
                return Ok(view);
            }
            let deadline = async {
                if let Some(when) =
                    next.and_then(|t| UNIX_EPOCH.checked_add(Duration::from_secs(t)))
                {
                    tokio::time::sleep(when.duration_since(SystemTime::now()).unwrap_or_default())
                        .await
                } else {
                    std::future::pending().await
                }
            };
            tokio::select! {
                event=events.try_next()=>{event?.ok_or(Failure::Unavailable)?;},
                _=deadline=>{}
            }
        }
    };
    tokio::select! {
        biased;
        _=stop.wait_for(|stopped|*stopped)=>Err(Failure::Unavailable),
        err=end=>Err(Failure::Auth(err)),
        changed=observe=>changed,
    }
}

impl Workspace {
    // verus-boundary 22f0f9b71674e9295f203d709a90efca77d9307cb9e2bb3d307b9497844f1c23 Indexes future edition, duty, decision and delegation timestamps for the next Tokio deadline.
    fn review_boundary(&self, at: u64, role: &str) -> Option<u64> {
        if role != "member" || self.workflows.desk.agenda.is_empty() {
            return None;
        }
        let book = &self.governance;
        let editions = book
            .editions
            .iter()
            .map(|e| e.effective_at.max(e.published_at));
        let grants = book
            .effective(at)
            .and_then(|e| e.charter.controls.as_ref())
            .into_iter()
            .flat_map(|plan| &plan.rules)
            .flat_map(|r| &r.grants)
            .flat_map(|g| [g.from, g.until]);
        let decisions = self
            .workflows
            .runs
            .iter()
            .flat_map(|r| &r.decisions)
            .map(|d| d.binding.deadline);
        let delegates = self
            .workflows
            .versions
            .iter()
            .filter(|v| v.published)
            .flat_map(|v| &v.graph.nodes)
            .filter_map(|node| match &node.action {
                Action::Decision { table, .. } => Some(&table.rows),
                _ => None,
            })
            .flatten()
            .filter_map(|row| match &row.verdict {
                super::Verdict::Review { seats, .. } => Some(seats),
                _ => None,
            })
            .flatten()
            .filter_map(|s| s.delegate.as_ref())
            .flat_map(|d| [d.start, d.until]);
        editions
            .chain(grants)
            .chain(decisions)
            .chain(delegates)
            .filter(|t| *t > at)
            .min()
    }
}

impl DeskBook {
    // verus-boundary d9abbb57008da38597d3585bcd3f360815e6770f512bdc5b89c0427cf2b3c782 Indexes pending follow-up deadlines for the existing durable timer.
    pub(super) fn agenda_due(&self) -> Option<u64> {
        self.agenda
            .iter()
            .filter(|a| a.escalated_at.is_none() && a.follow_up.is_none())
            .filter_map(|a| a.assignment.as_ref().map(|r| r.due))
            .min()
    }
    // verus-boundary 7bc439d1990a46467ecdd3eca01b71603611274b1f58ed04a87ae083b1b6cc99 Maps one pending due agenda item to policy::agenda_escalate and the original run receipt.
    pub(super) fn escalate(&mut self, due: u64, at: u64, revision: i64) -> Option<Receipt> {
        for a in &mut self.agenda {
            if let Some(r) = &a.assignment {
                if r.due == due
                    && policy::agenda_escalate(
                        a.follow_up.is_none(),
                        a.escalated_at.is_some(),
                        r.due,
                        at,
                    )
                {
                    a.escalated_at = Some(at);
                    return Some(Receipt {
                        revision,
                        version: r.version,
                        instance: Some(r.run.clone()),
                    });
                }
            }
        }
        None
    }
}

impl FlowBook {
    // verus-boundary 3cfd024ee2b5a5fa01a0871894dd2c9f6c2fe6e54463e0166752a7edb73976de Projects layout, meeting and original workflow dispatch facts into desk_design, can_publish, agenda_resolution, agenda_job, agenda_close and agenda_escalate.
    pub(super) fn desk_change(
        &mut self,
        author: &str,
        request: DeskRequest,
        receipt: &mut Receipt,
        at: u64,
    ) -> Outcome<()> {
        let conflict = || Failure::Conflict("agenda_changed");
        let invalid = || Failure::Conflict("desk_invalid");
        let revision = receipt.revision;
        match request {
            DeskRequest::Design {
                base,
                panels,
                objective,
                forecast_minor,
            } => {
                if !policy::desk_design(
                    self.desk.versions.last().map(|v| v.version) == base,
                    panels.len(),
                    panels.iter().collect::<BTreeSet<_>>().len() == panels.len(),
                    label(&objective),
                    forecast_minor.is_none_or(policy::safe_minor),
                ) {
                    return Err(invalid());
                }
                self.desk.versions.push(DeskLayout {
                    version: revision,
                    author: author.into(),
                    published: false,
                    panels,
                    objective,
                    forecast_minor,
                });
            }
            DeskRequest::Release { draft } => {
                let latest = self.desk.versions.last().ok_or(Failure::Missing)?;
                if !policy::can_publish(!latest.published, latest.version == draft) {
                    return Err(invalid());
                }
                self.desk.versions.push(DeskLayout {
                    version: revision,
                    author: author.into(),
                    published: true,
                    ..latest.clone()
                });
            }
            DeskRequest::Propose {
                key,
                meeting,
                topic,
            } => {
                if !identifier(&key) || !label(&meeting) || !label(&topic) {
                    return Err(invalid());
                }
                if self.desk.agenda.iter().any(|a| a.key == key) {
                    return Err(conflict());
                }
                self.desk.agenda.push(Agenda {
                    key,
                    meeting,
                    topic,
                    author: author.into(),
                    at,
                    assignment: None,
                    follow_up: None,
                    escalated_at: None,
                });
            }
            DeskRequest::Resolve {
                key,
                decision,
                subject,
                due,
                version,
                input,
            } => {
                let pos = self
                    .desk
                    .agenda
                    .iter()
                    .position(|a| a.key == key)
                    .ok_or(Failure::Missing)?;
                if !policy::agenda_resolution(
                    self.desk.agenda[pos].assignment.is_none(),
                    label(&decision),
                    at < due,
                    policy::safe_minor(due),
                    crate::permissions::decision::service_account_bytes(subject.as_bytes()),
                ) {
                    return Err(conflict());
                }
                let start = FlowAction::Start {
                    version,
                    trigger: Trigger::Manual,
                    key: format!("meeting-{key}"),
                    sequence: None,
                    input,
                };
                self.change(author, start, receipt, at)?;
                let row = self.runs.last().ok_or(Failure::Unavailable)?;
                let job = row.dispatch(&self.versions, at)?;
                if !policy::agenda_job(
                    row.result.is_none(),
                    row.permitted(&self.versions, at),
                    row.deadline.is_some_and(|d| due <= d),
                    job.is_some(),
                ) {
                    self.runs.pop();
                    return Err(Failure::Conflict("dispatch_required"));
                }
                let job = job.ok_or(Failure::Unavailable)?;
                self.desk.agenda[pos].assignment = Some(Assignment {
                    decision,
                    subject,
                    due,
                    version,
                    run: job.run,
                    dispatch: job.key,
                    author: author.into(),
                    at,
                });
            }
            DeskRequest::Close { key, meeting } => {
                let agenda = self
                    .desk
                    .agenda
                    .iter_mut()
                    .find(|a| a.key == key)
                    .ok_or(Failure::Missing)?;
                let assignment = agenda.assignment.as_ref().ok_or_else(conflict)?;
                let run = self
                    .runs
                    .iter()
                    .find(|r| r.id == assignment.run)
                    .ok_or(Failure::Missing)?;
                let report = assignment
                    .completed(&key, run)
                    .ok_or(Failure::Conflict("agenda_unverified"))?;
                if !policy::agenda_close(
                    agenda.follow_up.is_none(),
                    report.state == DispatchState::Completed,
                    run.result == Some(true),
                    run.decisions.iter().all(|d| d.revoked_by.is_none()),
                    label(&meeting) && meeting.trim() != agenda.meeting.trim(),
                    label(&report.evidence),
                ) {
                    return Err(Failure::Conflict("agenda_unverified"));
                }
                if policy::agenda_escalate(true, agenda.escalated_at.is_some(), assignment.due, at)
                {
                    agenda.escalated_at = Some(at)
                }
                agenda.follow_up = Some(FollowUp {
                    meeting,
                    author: author.into(),
                    at,
                    ticket: report.ticket.clone(),
                    evidence: report.evidence.clone(),
                });
                receipt.instance = Some(assignment.run.clone());
                receipt.version = assignment.version;
            }
        }
        Ok(())
    }
}

impl Workspace {
    // verus-boundary 0631c1cc1281677568dff1d4cf3811e47766b28d9ea3199fc3a0c57cb2fd588c Projects current role and explicit addresses with desk_access into a member-scoped view, retaining the last published layout.
    pub(super) fn desk_snapshot(
        self,
        issuer: String,
        organization_id: String,
        subject: String,
        role: String,
        at: u64,
    ) -> DeskSnapshot {
        let w = &self.workflows;
        let admin = policy::desk_access(role == "admin", role == "member", false) == 2;
        let current = w.desk.versions.iter().rev().find(|v| v.published);
        let panels = current.map_or_else(
            || vec![Panel::Board, Panel::Inbox, Panel::Meetings],
            |v| v.panels.clone(),
        );
        let mut inbox = vec![];
        let runs: BTreeMap<_, _> = w.runs.iter().map(|r| (&r.id, r)).collect();
        let mut links = BTreeMap::new();
        for a in &w.desk.agenda {
            if let Some(r) = &a.assignment {
                let Some(&run) = runs.get(&r.run).filter(|row| r.linked(&a.key, row)) else {
                    continue;
                };
                links.insert(&r.run, &a.key);
                let review = if role == "member" && r.subject != subject {
                    self.meeting_review(&subject, &role, r, run, at)
                } else {
                    None
                };
                if review.is_some()
                    || (policy::desk_access(admin, role == "member", r.subject == subject) > 0
                        && r.subject == subject)
                {
                    inbox.push(InboxNote {
                        key: a.key.clone(),
                        topic: a.topic.clone(),
                        meeting: a.meeting.clone(),
                        run: r.run.clone(),
                        escalated_at: a.escalated_at,
                        follow_up_meeting: a.follow_up.as_ref().map(|f| f.meeting.clone()),
                        ticket: r.completed(&a.key, run).map(|p| p.ticket.clone()),
                        review,
                        due: r.due,
                        escalated: a.escalated_at.is_some(),
                        closed: a.follow_up.is_some(),
                    });
                }
            }
        }
        let activities = if admin {
            w.runs
                .iter()
                .map(|r| Activity {
                    run: r.id.clone(),
                    agenda_key: links.get(&r.id).map(|k| (*k).clone()),
                    version: r.version,
                    object: r.key.clone(),
                    author: r.author.clone(),
                    step: r.current().step.clone(),
                    activation: r.activation,
                    at: r.trace.last().map_or(0, |e| e.at),
                    deadline: r.deadline,
                    result: r.result,
                    estimate_minor: r.spent_minor,
                    decisions: r.decisions.iter().map(|d| d.reason.clone()).collect(),
                    tickets: r.reports.iter().map(|p| p.ticket.clone()).collect(),
                    entries: r
                        .trace
                        .iter()
                        .filter(|e| e.outcome == "enter")
                        .map(|e| ActivityStep {
                            step: e.step.clone(),
                            activation: e.activation,
                        })
                        .collect(),
                    simulations: w
                        .effects
                        .iter()
                        .filter(|e| {
                            e.binding.run == r.id && e.provider != super::Provider::Unavailable
                        })
                        .map(|e| e.key.clone())
                        .collect(),
                })
                .collect()
        } else {
            vec![]
        };
        let mut view = DeskSnapshot {
            cursor: String::new(),
            issuer,
            organization_id,
            subject,
            role,
            revision: admin.then_some(self.revision),
            layout_version: current.map(|v| v.version),
            panels,
            inbox,
            activities,
            admin: admin.then_some(self.workflows.desk),
        };
        // Version only what this viewer may see. Hidden edits cannot advance this cursor.
        use ring::digest::{digest, SHA256};
        let bytes = serde_json::to_vec(&view).expect("desk projection contains JSON values");
        view.cursor = base64::Engine::encode(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD,
            digest(&SHA256, &bytes),
        );
        view
    }
}

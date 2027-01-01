use super::{
    dispatch::DispatchState,
    flow::*,
    model::{identifier, label},
    policy,
    workspace::{Receipt, Workspace},
    Failure, Outcome,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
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
    pub due: u64,
    pub escalated: bool,
    pub closed: bool,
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
    // verus-boundary 93b280021941a7c3c3b5199b30ffafc6b39eade836be74ca2c9a6eea10084a47 Projects layout, meeting and original workflow dispatch facts into desk_design, can_publish, agenda_resolution, agenda_job, agenda_close and agenda_escalate.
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
                let report = run
                    .reports
                    .iter()
                    .find(|p| p.key == assignment.dispatch)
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
    // verus-boundary b8ef9185bef585ace23aaba8f6041dc1f8f351e45f9fddcfd58add17c9a84746 Projects current role and explicit addresses with desk_access into a member-scoped view, retaining the last published layout.
    pub(super) fn desk_snapshot(
        self,
        issuer: String,
        organization_id: String,
        subject: String,
        role: String,
    ) -> DeskSnapshot {
        let w = self.workflows;
        let admin = policy::desk_access(role == "admin", role == "member", false) == 2;
        let current = w.desk.versions.iter().rev().find(|v| v.published);
        let panels = current.map_or_else(
            || vec![Panel::Board, Panel::Inbox, Panel::Meetings],
            |v| v.panels.clone(),
        );
        let mut inbox = vec![];
        for a in &w.desk.agenda {
            if let Some(r) = &a.assignment {
                if policy::desk_access(admin, role == "member", r.subject == subject) > 0
                    && r.subject == subject
                {
                    inbox.push(InboxNote {
                        key: a.key.clone(),
                        topic: a.topic.clone(),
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
        DeskSnapshot {
            issuer,
            organization_id,
            subject,
            role,
            revision: admin.then_some(self.revision),
            layout_version: current.map(|v| v.version),
            panels,
            inbox,
            activities,
            admin: admin.then_some(w.desk),
        }
    }
}

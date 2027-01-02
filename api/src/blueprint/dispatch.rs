//! Server-only handoff. #36 obtains fresh company authorization and verifies Guild before reporting.
use super::{
    execution::FlowRun,
    flow::*,
    model::label,
    policy,
    workspace::{Receipt, Workspace},
    Failure, Ledger, ObservedDispatch, Outcome,
};
use crate::{companies::CompanyMember, identity::now, ApiError, App};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Dispatch {
    pub key: String,
    pub run: String,
    pub version: i64,
    pub step: String,
    pub attempt: u32,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee_node: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewer_node: Option<String>,
    pub goal: String,
    pub acceptance: String,
    pub parent: Option<String>,
    pub blockers: Vec<String>,
    pub deadline: u64,
    pub subject: String,
    pub values: BTreeMap<String, String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DispatchReport {
    pub key: String,
    pub ticket: String,
    pub state: DispatchState,
    pub evidence: String,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DispatchState {
    Completed,
    Rejected,
    Failed,
    Canceled,
}

impl FlowRun {
    // verus-boundary 44a66f785e4930f427b189d749accd424e5be3978e3067ae68dd90c7ae457a41 Projects a typed Guild node and its persisted frame after policy::can_wake filters expired and paused waits.
    pub(super) fn dispatch(&self, versions: &[FlowVersion], at: u64) -> Outcome<Option<Dispatch>> {
        let Some(deadline) = self.deadline else {
            return Ok(None);
        };
        if !policy::can_wake(
            self.result.is_none(),
            !self.paused.is_empty(),
            self.activation,
            self.activation,
            at,
            deadline,
            true,
        ) {
            return Ok(None);
        }
        let Action::Guild {
            role,
            assignee_node,
            reviewer_node,
            goal,
            acceptance,
            parent,
            blockers,
            ..
        } = self.action(versions)?
        else {
            return Ok(None);
        };
        let f = self.current();
        Ok(Some(Dispatch {
            key: format!("flow-{}-{}", self.id, self.activation),
            run: self.id.clone(),
            version: f.version,
            step: f.step.clone(),
            attempt: self.activation,
            role: role.clone(),
            assignee_node: assignee_node.clone(),
            reviewer_node: reviewer_node.clone(),
            goal: goal.clone(),
            acceptance: acceptance.clone(),
            parent: parent.clone(),
            blockers: blockers.clone(),
            deadline,
            subject: self.author.clone(),
            values: self.input.values.clone(),
        }))
    }
}

impl Workspace {
    // verus-boundary d312bda9494787eb42d6e2a05d716d42bd6fc70611e317723733e642a54532bf Maps the server-only report to policy::guild_receipt and policy::next_revision and encodes the selected Guild exit.
    pub(super) fn record_guild(
        &mut self,
        author: &str,
        admin: bool,
        observed: impl Into<ObservedDispatch>,
        at: u64,
    ) -> Outcome<Receipt> {
        let observed = observed.into();
        let report = &observed.report;
        let revision =
            policy::next_revision(self.revision, self.revision).ok_or(Failure::Capacity)?;
        let book = &self.workflows;
        let index = book
            .runs
            .iter()
            .position(|r| format!("flow-{}-{}", r.id, r.activation) == report.key)
            .ok_or(Failure::Missing)?;
        let run = &book.runs[index];
        if !policy::guild_receipt(
            admin,
            run.dispatch(&book.versions, at)?.is_some(),
            !run.reports.iter().any(|r| r.key == report.key),
            label(&report.ticket) && label(&report.evidence),
        ) {
            return Err(Failure::Conflict("guild_receipt_conflict"));
        }
        let output = self.checked_output(author, run, &observed, at)?;
        let book = &mut self.workflows;
        let run = &mut book.runs[index];
        let Action::Guild {
            completed,
            failed,
            rejected,
            canceled,
            ..
        } = run.action(&book.versions)?
        else {
            return Err(Failure::Missing);
        };
        let target = match report.state {
            DispatchState::Completed => completed,
            DispatchState::Failed => failed,
            DispatchState::Rejected => rejected,
            DispatchState::Canceled => canceled,
        };
        run.log_step(
            at,
            author,
            &format!("guild:{:?}", report.state),
            Some(report.key.clone()),
        );
        run.reports.push(observed.report);
        run.route(target);
        run.advance(&book.versions, at)?;
        if let Some((artifact, output)) = output {
            run.work.as_mut().ok_or(Failure::Missing)?.artifact = Some(artifact);
            self.outputs.push(output);
        }
        self.revision = revision;
        Ok(Receipt {
            revision,
            version: run.version,
            instance: Some(run.id.clone()),
        })
    }
}

// verus-boundary 79b4c2a5f75a2c201f39814246c51dba445f0bdf07353e6c49cf66a5aae29ad0 mechanical: converts scoped ledger failures into API status codes.
fn dispatch_error(failure: Failure) -> ApiError {
    match failure {
        Failure::Conflict(code) => ApiError(StatusCode::CONFLICT, code),
        Failure::Missing => crate::MISSING,
        Failure::Capacity => ApiError(StatusCode::PAYLOAD_TOO_LARGE, "blueprint_capacity"),
        _ => ApiError(StatusCode::SERVICE_UNAVAILABLE, "blueprint_unavailable"),
    }
}
// verus-boundary 2f8a99155145875d2099d2cfaac8d0b9dadea6c8f43a8bf25c55c3616913c8c8 Requests the MongoDB tenant document after crate::company_policy::allowed and renders pending Guild steps.
pub(crate) async fn pending_dispatches(
    app: &App,
    member: &CompanyMember,
) -> crate::Result<Vec<Dispatch>> {
    if !crate::company_policy::allowed(
        crate::companies::CompanyAction::Manage,
        member.role == "admin",
        false,
        false,
    ) {
        return Err(crate::DENIED);
    }
    if !super::ledger(app, member)
        .operating(None)
        .await
        .map_err(dispatch_error)?
    {
        return Ok(Vec::new());
    }
    let workspace = super::ledger(app, member)
        .load()
        .await
        .map_err(dispatch_error)?;
    let book = &workspace.workflows;
    let at = now();
    let mut out = vec![];
    for run in &book.runs {
        if !workspace.send_allowed(run, at) || !run.permitted(&book.versions, at) {
            continue;
        }
        if let Some(next) = workspace
            .scoped_dispatch(&member.subject, run, at)
            .map_err(dispatch_error)?
        {
            out.push(next)
        }
    }
    Ok(out)
}

// verus-boundary bd2f1ff501dacdcdc847b414abb1559007487f4c7546e8504d1708cda5b55f0a Serializes a trusted Guild result after crate::company_policy::allowed and performs scoped journaled receipt reconciliation.
pub(crate) async fn record_dispatch(
    app: &App,
    member: &CompanyMember,
    observed: impl Into<ObservedDispatch>,
) -> crate::Result<Receipt> {
    let observed = observed.into();
    let report = &observed.report;
    let admin = crate::company_policy::allowed(
        crate::companies::CompanyAction::Manage,
        member.role == "admin",
        false,
        false,
    );
    if !admin {
        return Err(crate::DENIED);
    }
    let scope = Ledger {
        author: "orbit:guild",
        ..super::ledger(app, member)
    };
    // A retry can arrive after the blueprint committed, before the ticket
    // view was saved. Bind the review and original job as well as the result.
    // The journal stores only the fingerprint. Preserve ordinary #36 keys.
    let bytes = match &observed.reviewed {
        Some(reviewed) => serde_json::to_vec(&(report, reviewed)),
        None => serde_json::to_vec(report),
    }
    .map_err(|_| crate::invalid("invalid_report"))?;
    scope
        .transact(&report.key.clone(), &bytes, |w| {
            w.record_guild(&member.subject, admin, observed, now())
        })
        .await
        .map_err(dispatch_error)
}

impl DispatchReport {
    // verus-boundary 648f47b01c6a4109f041d0b85d76e05acf27e919b8b223bb936849a46ad9b286 Decode the #36 verified result envelope for a reviewed work artifact.
    pub(super) fn result_digest(&self) -> Option<&str> {
        let mut fields = self.evidence.split(':');
        let (Some("guild"), Some(workspace), Some(revision), Some(hash), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return None;
        };
        (label(workspace)
            && revision.parse::<i64>().is_ok_and(|v| v > 0)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some(hash)
    }
}

//! A narrow handoff between a published definition and one reviewed Guild step.
//! Keep records in the company ledger. Only the projection crosses the dispatch boundary.
use super::*;
use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct WorkRequest {
    pub workflow: i64,
    pub key: String,
    pub version: i64,
    pub source: String,
    pub view: String,
    pub fields: Vec<String>,
    pub output: String,
    pub skill: String,
    pub skill_version: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct WorkBinding {
    pub request: WorkRequest,
    pub source_revision: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artifact: Option<WorkArtifact>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkSource {
    pub id: String,
    pub version: i64,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkArtifact {
    pub id: String,
    pub source: WorkSource,
    pub holder: String,
    pub reviewer: String,
    pub run: String,
    pub fence: u64,
    pub approval: String,
}

// This is deliberately separate from BlueprintSnapshot and portable definitions.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WorkOutput {
    id: String,
    record: RecordInput,
}

impl std::fmt::Debug for WorkOutput {
    // verus-boundary ff6864164cc0fc95fc1a44414ed0b6e638f1dcea8304f917f4a4c7522b162dbb mechanical: excludes private values when formatting a workspace for diagnostics.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkOutput")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    values: BTreeMap<String, Value>,
    source: WorkSource,
}

// Server-only observations, never decoded from a command or stored as a raw message.
pub(crate) struct ObservedDispatch {
    pub report: DispatchReport,
    pub reviewed: Option<ReviewedWork>,
}

#[derive(Serialize)]
pub(crate) struct ReviewedWork {
    pub job: Dispatch,
    pub result: Value,
    pub review_digest: String,
    pub holder: String,
    pub reviewer: String,
    pub run: String,
    pub fence: u64,
    pub approval: String,
}

#[cfg(test)]
impl From<DispatchReport> for ObservedDispatch {
    fn from(report: DispatchReport) -> Self {
        Self {
            report,
            reviewed: None,
        }
    }
}

// verus-boundary 725025e53d37e50169f86c1edc5bc6879d0dca17537478ffc295e2c758ac27d2 mechanical: identifies a contract error without disclosing raw input or model output.
fn invalid_work(code: &'static str) -> Failure {
    Failure::Invalid(vec![issue("/change/request", code)])
}

// verus-boundary 9cb963792727e24cd0fe57a1353a53a95fa6b013a9d8b7805644a2e71d760126 mechanical: extracts a data field kind without following references or opening attachments.
fn scalar(field: &Field) -> bool {
    !matches!(
        field.field_type,
        FieldType::Reference { .. } | FieldType::Attachment { .. }
    )
}

impl Workspace {
    // verus-boundary 86d6529a3bde0f8aacdb4e7e4dbb3c4d2a41654837832ed575a3dd2842d8f634 Lookup a tenant record or an earlier artifact of the same principal. Check the immutable publication with view_member.
    fn work_source(&self, author: &str, q: &WorkRequest) -> Outcome<(&RecordInput, i64)> {
        let publication = self.published().ok_or(Failure::Missing)?;
        let view = publication
            .definition
            .views
            .iter()
            .find(|v| v.key == q.view)
            .ok_or(Failure::Missing)?;
        let (record, version, revision) =
            if let Some(item) = self.instances.iter().find(|i| i.id == q.source) {
                (
                    &item.record,
                    item.version,
                    item.history.last().map_or(0, |s| s.revision),
                )
            } else {
                let prior = self
                    .workflows
                    .runs
                    .iter()
                    .filter(|run| !run.archived && run.author == author && run.result == Some(true))
                    .filter_map(|run| run.work.as_ref())
                    .find(|b| b.artifact.as_ref().is_some_and(|a| a.id == q.source))
                    .ok_or(Failure::Missing)?;
                let output = self
                    .outputs
                    .iter()
                    .find(|o| o.id == q.source)
                    .ok_or(Failure::Missing)?;
                (&output.record, prior.request.version, 0)
            };
        if !policy::current_publication(publication.revision, q.version)
            || !policy::view_member(q.version, version, view.object == record.object)
        {
            return Err(Failure::Conflict("work_source_changed"));
        }
        Ok((record, revision))
    }

    // verus-boundary 43893c39ed72cbe14ed89ee7a78280371209e60be0d2fe905fbf37d257189000 Project only explicitly named fields in this published view through work_field. Resolve the output schema and source history without exposing other records.
    fn work_packet(&self, author: &str, binding: &WorkBinding, job: &Dispatch) -> Outcome<String> {
        let q = &binding.request;
        let (record, revision) = self.work_source(author, q)?;
        if revision != binding.source_revision || self.templates.open_job().is_some() {
            return Err(Failure::Conflict("work_source_changed"));
        }
        let definition = &self.version(q.version)?.definition;
        let view = definition
            .views
            .iter()
            .find(|v| v.key == q.view)
            .ok_or(Failure::Missing)?;
        let input = definition
            .objects
            .iter()
            .find(|o| o.key == view.object)
            .ok_or(Failure::Missing)?;
        let output = definition
            .objects
            .iter()
            .find(|o| o.key == q.output)
            .ok_or(Failure::Missing)?;
        if !policy::plan_items(q.fields.len(), false, true)
            || !output.fields.iter().all(scalar)
            || output.fields.is_empty()
        {
            return Err(invalid_work("invalid_work_shape"));
        }
        let mut values = BTreeMap::new();
        for key in &q.fields {
            let value = record.values.get(key);
            if !policy::work_field(
                view.columns.contains(key),
                value.is_some(),
                input.fields.iter().any(|f| f.key == *key && scalar(f)),
                values.contains_key(key),
            ) {
                return Err(invalid_work("unavailable_work_field"));
            }
            values.insert(key, value.ok_or(Failure::Missing)?);
        }
        let graph = &publication(&self.workflows.versions, job.version)?.graph;
        Ok(json!({
            "run":job.run,"workflow":job.version,"role":job.role,
            "purpose":job.goal,"acceptance":job.acceptance,"budgetMinor":graph.limits.budget_minor,
            "skill":q.skill,"skillVersion":q.skill_version,"tools":[],
            "source":{"id":q.source,"version":q.version,"values":values},
            "output":{"object":output.key,"fields":output.fields}
        })
        .to_string())
    }

    // verus-boundary f754909d0b4eb971863f261dcac4324b276b62d58de322b6e05bf172c37562e4 Bind one current manual graph to an explicit source. work_entry requires a single review with terminal exits, no inherited form or nested run. The original workflow owns the key, limits, deadline and role.
    pub(super) fn request_work(
        &mut self,
        author: &str,
        request: WorkRequest,
        receipt: &mut Receipt,
        at: u64,
    ) -> Outcome<()> {
        let (_, source_revision) = self.work_source(author, &request)?;
        let graph = self.workflows.latest(request.workflow)?;
        let entry = graph.node(&graph.entry)?;
        let Action::Guild {
            role,
            completed,
            failed,
            rejected,
            canceled,
            timeout,
            ..
        } = &entry.action
        else {
            return Err(invalid_work("work_entry_required"));
        };
        let exits = [completed, failed, rejected, canceled, timeout]
            .into_iter()
            .all(|key| {
                graph.node(key).is_ok_and(|node| {
                    matches!(node.action,Action::Exit{ok} if ok==(*key==*completed))
                        && node.cost_minor
                            <= graph.limits.budget_minor.saturating_sub(entry.cost_minor)
                })
            })
            && [failed, rejected, canceled, timeout]
                .into_iter()
                .all(|key| key != completed);
        if !policy::work_entry(
            graph.triggers.contains(&Trigger::Manual),
            graph.fields.is_empty(),
            exits,
            graph
                .nodes
                .iter()
                .any(|node| matches!(node.action, Action::Call { .. })),
            entry.cost_minor <= graph.limits.budget_minor,
            label(role) && label(&request.skill) && label(&request.skill_version),
        ) {
            return Err(invalid_work("invalid_work_flow"));
        }
        self.workflows.change(
            author,
            FlowAction::Start {
                version: request.workflow,
                trigger: Trigger::Manual,
                key: request.key.clone(),
                sequence: None,
                input: FlowInput {
                    amount_minor: 0,
                    values: BTreeMap::new(),
                    facts: BTreeMap::new(),
                },
            },
            receipt,
            at,
        )?;
        let run = self.workflows.runs.last().ok_or(Failure::Missing)?;
        let job = run
            .dispatch(&self.workflows.versions, at)?
            .ok_or(Failure::Missing)?;
        let binding = WorkBinding {
            request,
            source_revision,
            artifact: None,
        };
        self.work_packet(author, &binding, &job)?;
        self.workflows.runs.last_mut().ok_or(Failure::Missing)?.work = Some(binding);
        Ok(())
    }

    // verus-boundary 165558f404fef968ddddbb36c8d4f1b39dd686337df49fa8db35203542d76146 Rebuild the current projection for the authorized dispatcher. A stale selection blocks only its own job.
    pub(super) fn scoped_dispatch(
        &self,
        author: &str,
        run: &FlowRun,
        at: u64,
    ) -> Outcome<Option<Dispatch>> {
        let Some(mut job) = run.dispatch(&self.workflows.versions, at)? else {
            return Ok(None);
        };
        if let Some(binding) = &run.work {
            if author != run.author {
                return Ok(None);
            }
            let Ok(packet) = self.work_packet(author, binding, &job) else {
                return Ok(None);
            };
            job.values = BTreeMap::from([("_work".into(), packet)]);
        }
        Ok(Some(job))
    }

    // verus-boundary 06af69cd902359b82d3045fa96b638a94f265d95303d385992a6b58bc8f1ba8f Recompute the Guild result digest, check the live projection, parse the approved summary and use work_receipt, work_lineage and record to admit an immutable output.
    pub(super) fn checked_output(
        &self,
        author: &str,
        run: &FlowRun,
        observed: &ObservedDispatch,
        at: u64,
    ) -> Outcome<Option<(WorkArtifact, WorkOutput)>> {
        let Some(binding) = &run.work else {
            return Ok(None);
        };
        let report = &observed.report;
        if report.state != DispatchState::Completed {
            return Ok(None);
        }
        let proof = observed
            .reviewed
            .as_ref()
            .ok_or(Failure::Conflict("work_unverified"))?;
        let raw = serde_json::to_vec(&proof.result).map_err(|_| Failure::Unavailable)?;
        let hash = digest(&SHA256, &raw)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        if !policy::work_receipt(
            binding.artifact.is_none() && report.key == proof.job.key,
            self.scoped_dispatch(author, run, at)?.as_ref() == Some(&proof.job),
            report.result_digest() == Some(&hash),
            label(&proof.approval) && label(&proof.run),
            label(&proof.holder) && label(&proof.reviewer) && proof.holder != proof.reviewer,
            proof.fence,
            self.send_allowed(run, at) && run.permitted(&self.workflows.versions, at),
        ) {
            return Err(Failure::Conflict("work_unverified"));
        }
        let answer: Answer =
            serde_json::from_str(proof.result["summary"].as_str().unwrap_or_default())
                .map_err(|_| Failure::Conflict("work_invalid_result"))?;
        let q = &binding.request;
        let s = &answer.source;
        let record_input = RecordInput {
            object: q.output.clone(),
            values: answer.values,
            links: vec![],
        };
        let (_, references) = record(&self.version(q.version)?.definition, &record_input)
            .map_err(|_| Failure::Conflict("work_invalid_result"))?;
        let mut cited = BTreeSet::new();
        if !policy::work_lineage(
            s.id == q.source,
            s.version == q.version,
            policy::plan_items(
                s.fields.len(),
                false,
                s.fields
                    .iter()
                    .all(|k| q.fields.contains(k) && cited.insert(k)),
            ),
            !record_input.values.is_empty(),
            !references.is_empty(),
        ) {
            return Err(Failure::Conflict("work_invalid_source"));
        }
        let id = instance_id();
        Ok(Some((
            WorkArtifact {
                id: id.clone(),
                source: answer.source,
                holder: proof.holder.clone(),
                reviewer: proof.reviewer.clone(),
                run: proof.run.clone(),
                fence: proof.fence,
                approval: proof.approval.clone(),
            },
            WorkOutput {
                id,
                record: record_input,
            },
        )))
    }
}

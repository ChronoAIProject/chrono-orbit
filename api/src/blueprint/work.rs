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

// verus-boundary 2dad0da7850cb7cc21d0d08bad5ec9f8b430d787a77e922fe873c1ba40de0c47 mechanical: extracts a data field kind without following references or opening attachments.
pub(super) fn scalar(field: &Field) -> bool {
    !matches!(
        field.field_type,
        FieldType::Reference { .. } | FieldType::Attachment { .. }
    )
}

// verus-boundary 03ac8f68ddb17117b2fa88269432e3f9deb445b8829b298f75605d4acd0f2f94 Read one company ledger. Only expose an immutable reviewed output from the caller's completed run, workspace and pinned workflow.
pub(crate) async fn reviewed_output(
    store: &crate::store::Store,
    issuer: &str,
    organization: &str,
    author: &str,
    workspace: &str,
    workflow: i64,
    id: &str,
) -> crate::Result<(WorkArtifact, BTreeMap<String, Value>)> {
    let ledger = Ledger {
        store,
        issuer,
        organization,
        author,
    };
    let w = ledger
        .load()
        .await
        .map_err(|_| crate::ApiError(StatusCode::SERVICE_UNAVAILABLE, "blueprint_unavailable"))?;
    let mut matches = w.workflows.runs.iter().filter_map(|r| {
        let link = r.work.as_ref()?;
        let a = link.artifact.as_ref()?;
        let [report] = r.reports.as_slice() else {
            return None;
        };
        policy::work_receipt(
            r.author == author && a.id == id,
            r.version == workflow
                && link.request.workflow == workflow
                && a.source.id == link.request.source
                && a.source.version == link.request.version,
            report.state == DispatchState::Completed
                && report.result_digest().is_some()
                && report.evidence.split(':').nth(1) == Some(workspace),
            label(&a.run) && label(&a.approval),
            a.holder != a.reviewer
                && crate::guild::employee_ids(workspace, &a.holder)
                && crate::guild::employee_ids(workspace, &a.reviewer),
            a.fence,
            r.result == Some(true),
        )
        .then_some((a, &link.request.output))
    });
    let (artifact, object) = matches.next().ok_or(crate::MISSING)?;
    let mut outputs = w.outputs.into_iter().filter(|o| o.id == id);
    let output = outputs.next().ok_or(crate::MISSING)?;
    if matches.next().is_some() || outputs.next().is_some() || output.record.object != *object {
        return Err(crate::MISSING);
    }
    Ok((artifact.clone(), output.record.values))
}

impl Workspace {
    // verus-boundary 9ccd9e8602697d02f3698c82e377a3805dc804bf888ffb6be18b211bf4dbe081 Lookup a tenant record or an earlier artifact of the same principal. Check the immutable publication with view_member.
    fn work_source(
        &self,
        author: &str,
        q: &WorkRequest,
    ) -> Outcome<(&RecordInput, i64, Option<&str>)> {
        let publication = self.published().ok_or(Failure::Missing)?;
        let view = publication
            .definition
            .views
            .iter()
            .find(|v| v.key == q.view)
            .ok_or(Failure::Missing)?;
        let (record, version, revision, producer) =
            if let Some(item) = self.instances.iter().find(|i| i.id == q.source) {
                (
                    &item.record,
                    item.version,
                    item.history.last().map_or(0, |s| s.revision),
                    None,
                )
            } else {
                let (prior, origin) = self
                    .workflows
                    .runs
                    .iter()
                    .filter(|run| run.author == author && run.result == Some(true))
                    .filter_map(|run| Some((run.work.as_ref()?, run.flow.as_str())))
                    .find(|(b, _)| b.artifact.as_ref().is_some_and(|a| a.id == q.source))
                    .ok_or(Failure::Missing)?;
                let output = self
                    .outputs
                    .iter()
                    .find(|o| o.id == q.source)
                    .ok_or(Failure::Missing)?;
                (&output.record, prior.request.version, 0, Some(origin))
            };
        if !policy::current_publication(publication.revision, q.version)
            || !policy::view_member(q.version, version, view.object == record.object)
        {
            return Err(Failure::Conflict("work_source_changed"));
        }
        Ok((record, revision, producer))
    }

    // verus-boundary 01452ffb31a04e9410f91ef7dfd5de85474a11578787f9290f93c93264478263 Project only explicitly named fields in this published view through work_field, handoff_source and handoff_matches. Resolve the output schema and source history without exposing other records.
    fn work_packet(&self, author: &str, binding: &WorkBinding, job: &Dispatch) -> Outcome<String> {
        let q = &binding.request;
        let (record, revision, producer) = self.work_source(author, q)?;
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
        if let Some(actions) = &definition.handoffs {
            let matched = actions.iter().any(|a| {
                policy::handoff_source(
                    a.from_workflow.is_some(),
                    producer.is_none(),
                    producer == a.from_workflow.as_deref(),
                ) && policy::handoff_matches(
                    a.workflow == graph.key,
                    a.role == job.role,
                    a.view == q.view,
                    a.fields == q.fields,
                    a.output == q.output,
                    a.skill == q.skill,
                    a.skill_version == q.skill_version,
                )
            });
            if !matched {
                return Err(invalid_work("handoff_mismatch"));
            }
        }
        Ok(json!({
            "run":job.run,"workflow":job.version,"role":job.role,
            "purpose":job.goal,"acceptance":job.acceptance,"budgetMinor":graph.limits.budget_minor,
            "skill":q.skill,"skillVersion":q.skill_version,"tools":[],
            "source":{"id":q.source,"version":q.version,"values":values},
            "output":{"object":output.key,"fields":output.fields}
        })
        .to_string())
    }

    // verus-boundary 86022fb31f85e467d653ac2871d7815eecdc8fc51804c7e122278f7fc92a78dd Read the entry and terminal edge facts from a graph for policy::work_entry at installation and at dispatch.
    pub(super) fn reviewed_entry(graph: &FlowGraph, skill: &str, version: &str) -> Outcome<()> {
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
            label(role) && label(skill) && label(version),
        ) {
            return Err(invalid_work("invalid_work_flow"));
        }
        Ok(())
    }

    // verus-boundary 04817eeedb36dc585c06ed8311258bf3d89cb5acfe6b672dd437c22ff28cac9c mechanical: resolve the source and current graph, delegate to reviewed_entry and work_packet, then attach the binding to the new run.
    pub(super) fn request_work(
        &mut self,
        author: &str,
        request: WorkRequest,
        receipt: &mut Receipt,
        at: u64,
    ) -> Outcome<()> {
        let (_, source_revision, _) = self.work_source(author, &request)?;
        let graph = self.workflows.latest(request.workflow)?;
        Self::reviewed_entry(graph, &request.skill, &request.skill_version)?;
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

    // verus-boundary 7d1cfc0b4b924cf4022cf791ef5c616a4dee049d028f954cc806f3d3ed6cb603 Use handoff_required to block raw jobs in a configured company, then rebuild the scoped projection. A stale selection blocks only its own job.
    pub(super) fn scoped_dispatch(
        &self,
        author: &str,
        run: &FlowRun,
        at: u64,
    ) -> Outcome<Option<Dispatch>> {
        let Some(mut job) = run.dispatch(&self.workflows.versions, at)? else {
            return Ok(None);
        };
        if !policy::handoff_required(
            self.published()
                .is_some_and(|v| v.definition.handoffs.is_some()),
            run.work.is_some(),
        ) {
            return Ok(None);
        }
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

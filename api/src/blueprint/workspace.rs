use super::{flow::*, model::*, planning::*, policy, upgrade::*, Failure, Outcome};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Command {
    pub expected_revision: i64,
    pub change: Change,
}

/// A portable schema and its reviewed work graphs, without tenant credentials or assignments.
#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkPackage {
    pub format: String,
    pub definition: Definition,
    pub workflows: Vec<FlowGraph>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "camelCase")]
pub enum Change {
    InstallWork {
        package: WorkPackage,
    },
    RequestWork {
        request: super::WorkRequest,
    },
    Template {
        action: TemplateAction,
    },
    Flow {
        action: FlowAction,
    },
    RequestPlan {
        request: PlanRequest,
    },
    ClaimPlan {
        id: i64,
        claim: String,
    },
    CompletePlan {
        id: i64,
        claim: String,
        model: String,
        usage: PlanUsage,
        outline: Outline,
    },
    RevisePlan {
        base: i64,
        outline: Outline,
    },
    Edit {
        base: i64,
        definition: Definition,
    },
    Draft {
        definition: Definition,
    },
    Import {
        definition: Definition,
    },
    Publish {
        draft: i64,
    },
    Create {
        version: i64,
        record: RecordInput,
    },
    Advance {
        id: String,
        transition: String,
    },
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    #[serde(default)]
    pub plan: Option<GeneratedPlan>,
    #[serde(default)]
    pub parent: Option<i64>,
    pub revision: i64,
    pub author: String,
    pub source: String,
    pub draft: Option<i64>,
    pub namespace: String,
    pub definition: Definition,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub version: i64,
    pub record: RecordInput,
    pub state: String,
    pub history: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
pub struct Step {
    pub revision: i64,
    pub author: String,
    pub transition: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
pub struct Receipt {
    pub revision: i64,
    pub version: i64,
    pub instance: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Operation {
    pub author: String,
    pub key: String,
    pub fingerprint: String,
    pub receipt: Receipt,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) outputs: Vec<super::WorkOutput>,
    // Kept outside both command decoding and the public snapshot.
    #[serde(skip)]
    pub(super) archive: super::storage::Archive,
    #[serde(default)]
    pub governance: super::governance::Governance,
    #[serde(default)]
    pub controls: super::ControlBook,
    #[serde(default)]
    pub templates: TemplateBook,
    #[serde(default)]
    pub workflows: FlowBook,
    #[serde(default, rename = "generationJobs")]
    pub plans: Vec<PlanJob>,
    pub revision: i64,
    pub versions: Vec<Version>,
    pub instances: Vec<Instance>,
    // Pre-fence writers require "operations" and would silently drop later modules.
    // Read their receipts, but make those writers fail closed after the first new CAS.
    #[serde(rename = "operationsV2", alias = "operations")]
    pub operations: Vec<Operation>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintSnapshot {
    templates: TemplateBook,
    workflows: FlowBook,
    revision: i64,
    pending_plans: Vec<i64>,
    published: Option<i64>,
    versions: Vec<Version>,
    instances: Vec<Instance>,
    views: Vec<BlueprintView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BlueprintView {
    key: String,
    counts: BTreeMap<String, usize>,
    rows: Vec<BlueprintRow>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BlueprintRow {
    id: String,
    state: String,
    values: BTreeMap<String, Value>,
}

// verus-boundary 52dc8f44d5c7f749386b64a95a1b3c99423bba26a7ce8b8d5869d2ae04cebc72 Extract stored JSON values, reference identity, pause and state from the same tenant snapshot for policy::reference_state, policy::entry_matches, policy::all_conditions and policy::can_advance.
pub fn enabled(
    step: &Transition,
    item: &Instance,
    state: &str,
    object: &BlueprintObject,
    instances: &[Instance],
    paused: &[String],
    entry_types: &[BlueprintObject],
) -> bool {
    let condition_met = match &step.when {
        Condition::Always {} => true,
        Condition::FieldPresent { field } => item.record.values.contains_key(field),
        Condition::AllOf { rules } => {
            let matched = rules
                .iter()
                .filter(|rule| match rule {
                    FieldRule::FieldPresent { field } => item.record.values.contains_key(field),
                    FieldRule::ChoiceIn { field, options } => item
                        .record
                        .values
                        .get(field)
                        .and_then(Value::as_str)
                        .is_some_and(|value| options.iter().any(|v| v == value)),
                    FieldRule::ReferenceStateIn { field, states, recheck_entry } => {
                        let Some(id) = item.record.values.get(field).and_then(Value::as_str) else {
                            return false;
                        };
                        let mut targets = instances.iter().filter(|row| row.id == id);
                        let Some(target) = targets.next() else { return false };
                        let available = policy::reference_state(
                            targets.next().is_none(),
                            target.version == item.version,
                            object.fields.iter().any(|f| f.key == *field && matches!(
                                &f.field_type, FieldType::Reference { object } if *object == target.record.object
                            )),
                            paused.contains(&target.id),
                            states.contains(&target.state),
                        );
                        if !available || *recheck_entry != Some(true) {
                            return available;
                        }
                        let Some((last, prior)) = target.history.split_last() else {
                            return false;
                        };
                        let Some(model) = entry_types.iter().find(|o| o.key == target.record.object) else {
                            return false;
                        };
                        let previous = prior.last().map_or(&model.initial, |s| &s.state);
                        // Only the original entry may read its direct targets. Passing
                        // no entry types makes a further recheck fail closed.
                        model.transitions.iter().any(|entry| {
                            policy::entry_matches(
                                entry.key == last.transition,
                                entry.to == target.state,
                                last.state == target.state,
                            ) && enabled(entry, target, previous, model, instances, paused, &[])
                        })
                    }
                })
                .count();
            policy::all_conditions(rules.len(), matched)
        }
    };
    policy::can_advance(step.from == state, condition_met)
}

impl Workspace {
    // verus-boundary 0fee4d59863b340bdcb22d827f0941bf2b17ec91879b76abd7eea97381382d8d mechanical: reads the latest version carrying a published draft reference.
    pub fn published(&self) -> Option<&Version> {
        self.versions.iter().rev().find(|v| v.draft.is_some())
    }

    // verus-boundary e7c4e919c81144453414b469da967a947426e284ea571cd0d8f5f87dae990b18 Reject retired plan metadata before looking up the immutable version in the tenant document.
    pub fn version(&self, id: i64) -> Outcome<&Version> {
        if self.archive.has_plan(id) {
            return Err(Failure::Conflict("archived_plan"));
        }
        self.versions
            .iter()
            .find(|v| v.revision == id)
            .ok_or(Failure::Missing)
    }

    // verus-boundary c9bb7a2a9754742cb9dfa600b8d6cdbaae9328699fa16078027343f03cc66793 Scopes the stored receipt lookup through crate::company_policy::own_receipt.
    pub fn operation(&self, author: &str, key: &str) -> Option<&Operation> {
        self.operations
            .iter()
            .find(|op| crate::company_policy::own_receipt(op.author == author, op.key == key))
    }

    // verus-boundary 0ec160748dc020766dd183d44c5ebcff408a36afd83d14fdadc6f1597bdc1fa9 Decodes the saved operation fingerprint and actor for policy::replay_matches.
    pub fn replay(&self, author: &str, key: &str, fingerprint: &str) -> Outcome<Option<Receipt>> {
        let Some(op) = self.operation(author, key) else {
            return Ok(None);
        };
        if policy::replay_matches(op.fingerprint == fingerprint, op.author == author) {
            Ok(Some(op.receipt.clone()))
        } else {
            Err(Failure::Conflict("idempotency_conflict"))
        }
    }

    // verus-boundary 2bc32083fa665d7fca92bc777bacde8da1aee0df5a025eb58220402f835b4898 Maps the stored version and command to policy::next_revision, policy::claim_plan, policy::complete_plan, policy::graph_edit, policy::can_publish, policy::current_publication and policy::valid_reference before encoding the updated document.
    pub fn apply(&mut self, author: &str, command: Command) -> Outcome<Receipt> {
        let revision = policy::next_revision(self.revision, command.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let mut receipt = Receipt {
            revision,
            version: revision,
            instance: None,
        };
        let imported = matches!(command.change, Change::Import { .. });
        self.templates.guard(&command.change)?;
        match command.change {
            Change::InstallWork { package } => return self.install_work(author, package),
            Change::RequestWork { request } => {
                self.request_work(author, request, &mut receipt, crate::identity::now())?
            }
            Change::Template { action } => self.template_change(author, action, &mut receipt)?,
            Change::Flow { action } => {
                self.workflows
                    .change(author, action, &mut receipt, crate::identity::now())?
            }
            Change::RequestPlan { request } => {
                request.check(self)?;
                self.plans.push(PlanJob {
                    id: revision,
                    author: author.into(),
                    request,
                    claim: None,
                    result: None,
                });
            }
            Change::ClaimPlan { id, claim } => {
                let current = self.work(author, id)?;
                if !policy::claim_plan(
                    current.job.claim.is_none(),
                    current.job.result.is_none()
                        && self.versions.last().is_none_or(|v| v.revision < id),
                    object_id(&claim),
                ) {
                    return Err(Failure::Conflict("plan_claimed"));
                }
                self.plans
                    .iter_mut()
                    .find(|job| job.id == id)
                    .ok_or(Failure::Missing)?
                    .claim = Some(claim);
                receipt.version = id;
            }
            Change::CompletePlan {
                id,
                claim,
                model,
                usage,
                outline,
            } => {
                let job = self.work(author, id)?.job;
                if !policy::complete_plan(
                    job.claim.as_deref() == Some(&claim),
                    job.result.is_none(),
                    self.versions.last().is_none_or(|v| v.revision < id),
                ) {
                    return Err(Failure::Conflict("plan_changed"));
                }
                let (definition, plan) = outline.compile(&job, &model, usage)?;
                let problems = validate(&definition);
                if !problems.is_empty() {
                    return Err(Failure::Invalid(problems));
                }
                plan.validate_sample(&definition)?;
                self.plans
                    .iter_mut()
                    .find(|j| j.id == id)
                    .ok_or(Failure::Missing)?
                    .result = Some(revision);
                self.versions.push(Version {
                    revision,
                    author: author.into(),
                    source: "codex".into(),
                    draft: None,
                    namespace: instance_id(),
                    definition,
                    parent: job.request.base,
                    plan: Some(plan),
                });
            }
            change @ (Change::Draft { .. }
            | Change::Import { .. }
            | Change::Edit { .. }
            | Change::RevisePlan { .. }) => {
                let (definition, parent, plan) = match change {
                    Change::RevisePlan { base, outline } => {
                        let prior = self.version(base)?;
                        let generated = prior
                            .plan
                            .as_ref()
                            .ok_or(Failure::Conflict("not_generated"))?;
                        let job = self.work(&generated.generator, generated.request_id)?.job;
                        let (definition, plan) =
                            outline.compile(&job, &generated.model, generated.usage.clone())?;
                        (definition, Some(base), Some(plan))
                    }
                    Change::Edit { base, definition } => {
                        let prior = self.version(base)?;
                        let managed = |object: &BlueprintObject| {
                            prior
                                .plan
                                .as_ref()
                                .is_some_and(|plan| object.key == plan.object)
                        };
                        let current = prior.definition.objects.iter().find(|o| managed(o));
                        let next = definition.objects.iter().find(|o| managed(o));
                        let same_steps = current.zip(next).is_some_and(|(a, b)| {
                            a.initial == b.initial
                                && a.states == b.states
                                && a.transitions == b.transitions
                        });
                        if !policy::graph_edit(prior.plan.is_some(), same_steps) {
                            return Err(Failure::Conflict("plan_object_changed"));
                        }
                        (definition, Some(base), prior.plan.clone())
                    }
                    Change::Draft { definition } | Change::Import { definition } => {
                        (definition, None, None)
                    }
                    _ => unreachable!(),
                };
                let problems = validate(&definition);
                if !problems.is_empty() {
                    return Err(Failure::Invalid(problems));
                }
                if let Some(p) = &plan {
                    p.validate_sample(&definition)?;
                }
                self.versions.push(Version {
                    plan,
                    parent,
                    revision,
                    author: author.into(),
                    source: if imported { "import" } else { "manual" }.into(),
                    draft: None,
                    namespace: instance_id(),
                    definition,
                });
            }
            Change::Publish { draft } => {
                let source = self.version(draft)?;
                if source.source == "upgradeDraft"
                    || source.source == "template" && self.published().is_some()
                {
                    return Err(Failure::Conflict("upgrade_required"));
                }
                if let Some(prior) = self.published() {
                    if let Some(problem) = self.role_problems(prior, &source.definition).first() {
                        return Err(Failure::Conflict(match problem.code.as_str() {
                            "handoffs_required" => "handoffs_required",
                            "reads_required" => "reads_required",
                            _ => "referenced_role",
                        }));
                    }
                }
                if !policy::can_publish(
                    source.draft.is_none(),
                    self.versions.last().map(|v| v.revision) == Some(draft),
                ) {
                    return Err(Failure::Conflict("draft_changed"));
                }
                self.versions.push(Version {
                    plan: source.plan.clone(),
                    parent: Some(draft),
                    revision,
                    author: author.into(),
                    source: "published".into(),
                    draft: Some(draft),
                    namespace: source.namespace.clone(),
                    definition: source.definition.clone(),
                });
            }
            Change::Create {
                version,
                record: input,
            } => {
                let published = self.published().ok_or(Failure::Conflict("not_published"))?;
                if self.archive.has_plan(version)
                    || !policy::current_publication(published.revision, version)
                {
                    return Err(Failure::Conflict("publication_changed"));
                }
                let (state, refs) =
                    record(&published.definition, &input).map_err(Failure::Invalid)?;
                let mut problems = Vec::new();
                for reference in refs {
                    // Only this tenant's immutable publication can supply a target.
                    let target = self.instances.iter().find(|entry| entry.id == reference.id);
                    if !policy::valid_reference(
                        target.is_some_and(|t| t.version == version),
                        target.is_some_and(|t| t.record.object == reference.object),
                        target.is_some(),
                    ) {
                        problems.push(issue(reference.path, "unavailable_reference"));
                    }
                }
                if !problems.is_empty() {
                    return Err(Failure::Invalid(problems));
                }
                let id = instance_id();
                receipt.instance = Some(id.clone());
                receipt.version = version;
                self.instances.push(Instance {
                    id,
                    version,
                    record: input,
                    state,
                    history: Vec::new(),
                });
            }
            Change::Advance { id, transition } => {
                let index = self
                    .instances
                    .iter()
                    .position(|item| item.id == id)
                    .ok_or(Failure::Missing)?;
                let item = &self.instances[index];
                let objects = &self.version(item.version)?.definition.objects;
                let step = objects
                    .iter()
                    .find(|o| o.key == item.record.object)
                    .and_then(|object| {
                        object.transitions.iter().find(|t| {
                            t.key == transition
                                && enabled(
                                    t,
                                    item,
                                    &item.state,
                                    object,
                                    &self.instances,
                                    &self.templates.paused,
                                    objects,
                                )
                        })
                    })
                    .ok_or_else(|| {
                        Failure::Invalid(vec![issue("/transition", "transition_unavailable")])
                    })?;
                let next = step.to.clone();
                let item = &mut self.instances[index];
                item.state = next.clone();
                item.history.push(Step {
                    revision,
                    author: author.into(),
                    transition,
                    state: next,
                });
                receipt.version = item.version;
                receipt.instance = Some(id);
            }
        }
        self.revision = revision;
        Ok(receipt)
    }

    // verus-boundary 5de5f652c34d9c75bfb49d553793962340b2393d0714460a9917fad986f66498 Resolve package-local graph references and extract entry facts for policy::package_format, policy::package_size, policy::empty_work_target and policy::portable_handoff. Stage existing commands privately before replacing the caller's workspace.
    fn install_work(&mut self, author: &str, package: WorkPackage) -> Outcome<Receipt> {
        if !policy::empty_work_target(
            self.versions.len(),
            self.workflows.versions.len(),
            self.instances.len(),
            self.workflows.runs.len(),
            self.workflows.schedules.len(),
        ) {
            return Err(Failure::Conflict("work_package_conflict"));
        }
        let invalid = |path: String| {
            Failure::Invalid(vec![issue(
                format!("/change/package/{path}"),
                "invalid_work_package",
            )])
        };
        let steps = package.definition.handoffs.as_deref().unwrap_or_default();
        let graphs: BTreeMap<_, _> = package.workflows.iter().map(|g| (&g.key, g)).collect();
        let format = policy::package_format(
            package.definition.reads.is_some(),
            package.format == "orbit.work/1",
            package.format == "orbit.work/2",
        );
        if !policy::package_size(format, package.workflows.len(), graphs.len(), steps.len()) {
            return Err(invalid(if format { "workflows" } else { "format" }.into()));
        }
        let mut staged = self.clone();
        let mut apply = |change| {
            staged.apply(
                author,
                Command {
                    expected_revision: staged.revision,
                    change,
                },
            )
        };
        let rebase = |err, prefix: &str| match err {
            Failure::Invalid(mut problems) => {
                for p in &mut problems {
                    p.path = format!(
                        "/change/package/{prefix}{}",
                        p.path.strip_prefix("/graph").unwrap_or(&p.path)
                    );
                }
                Failure::Invalid(problems)
            }
            other => other,
        };
        let draft = apply(Change::Import {
            definition: package.definition.clone(),
        })
        .map_err(|err| rebase(err, "definition"))?;
        let mut upstream = BTreeMap::new();
        for step in steps {
            upstream.insert(&step.workflow, step.from_workflow.as_ref());
        }
        let mut used = BTreeSet::new();
        for (i, step) in steps.iter().enumerate() {
            let path = || format!("definition/handoffs/{i}");
            let graph = graphs.get(&step.workflow).ok_or_else(|| invalid(path()))?;
            let mut chain = BTreeSet::new();
            let mut cursor = Some(&step.workflow);
            while let Some(name) = cursor {
                if !chain.insert(name) {
                    break;
                }
                cursor = *upstream.get(name).ok_or_else(|| invalid(path()))?;
            }
            let entry = graph.node(&graph.entry).map_err(|_| invalid(path()))?;
            let Action::Guild {
                role,
                parent,
                blockers,
                ..
            } = &entry.action
            else {
                return Err(invalid(path()));
            };
            if !policy::portable_handoff(
                used.insert(&step.workflow),
                role == &step.role,
                parent.is_none()
                    && blockers.is_empty()
                    && graph
                        .nodes
                        .iter()
                        .all(|n| n.key == graph.entry || matches!(n.action, Action::Exit { .. })),
                graph.triggers == [Trigger::Manual],
                Self::reviewed_entry(graph, &step.skill, &step.skill_version).is_ok(),
                cursor.is_none(),
            ) {
                return Err(invalid(path()));
            }
        }
        for (i, graph) in package.workflows.into_iter().enumerate() {
            let saved = apply(Change::Flow {
                action: FlowAction::Save { base: None, graph },
            })
            .map_err(|err| rebase(err, &format!("workflows/{i}")))?;
            apply(Change::Flow {
                action: FlowAction::Publish {
                    draft: saved.version,
                },
            })?;
        }
        let receipt = apply(Change::Publish {
            draft: draft.version,
        })?;
        *self = staged;
        Ok(receipt)
    }

    // verus-boundary e0d4be5af43d8215841a74202961122303a86b7bee54bb6edc9f7e66c6002b4a Maps policy::open_plan to owned pending request ids, and policy::view_member to the rows and state counts.
    pub fn snapshot(mut self, author: &str) -> BlueprintSnapshot {
        self.workflows.runs.retain(|r| !r.archived);
        self.workflows.schedules.retain(|s| s.input.admissible());
        let published = self.published();
        let mut views = Vec::new();
        if let Some(version) = published {
            for view in &version.definition.views {
                let mut counts = BTreeMap::new();
                let mut rows = Vec::new();
                for item in self.instances.iter().filter(|i| {
                    policy::view_member(version.revision, i.version, i.record.object == view.object)
                }) {
                    if view.count_by_state {
                        *counts.entry(item.state.clone()).or_default() += 1;
                    }
                    let values: BTreeMap<_, _> = view
                        .columns
                        .iter()
                        .filter_map(|key| {
                            item.record
                                .values
                                .get(key)
                                .map(|v| (key.clone(), v.clone()))
                        })
                        .collect();
                    rows.push(BlueprintRow {
                        id: item.id.clone(),
                        state: item.state.clone(),
                        values,
                    });
                }
                views.push(BlueprintView {
                    key: view.key.clone(),
                    counts,
                    rows,
                });
            }
        }
        BlueprintSnapshot {
            revision: self.revision,
            pending_plans: self
                .plans
                .iter()
                .filter(|p| {
                    policy::open_plan(
                        self.versions.last().is_none_or(|v| v.revision < p.id),
                        p.author == author,
                        p.result.is_none(),
                    )
                })
                .map(|p| p.id)
                .collect(),
            published: published.map(|v| v.revision),
            workflows: self.workflows,
            templates: self.templates,
            versions: self.versions,
            instances: self.instances,
            views,
        }
    }
}

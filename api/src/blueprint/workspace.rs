use super::{flow::*, model::*, planning::*, policy, upgrade::*, Failure, Outcome};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use utoipa::ToSchema;

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Command {
    pub expected_revision: i64,
    pub change: Change,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(tag = "kind", deny_unknown_fields, rename_all = "camelCase")]
pub enum Change {
    RequestWork {
        request: super::WorkRequest,
    },
    Market {
        action: super::MarketAction,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) editorial: Option<super::EditorialBook>,
    #[serde(default)]
    pub market: super::MarketBook,
    #[serde(default)]
    pub sales: super::SalesBook,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub support: Vec<super::SupportCase>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<super::Rollout>,
    #[serde(default)]
    pub delivery: super::DeliveryBook,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<super::ServiceEvent>,
    #[serde(default)]
    pub governance: super::governance::Governance,
    #[serde(default)]
    pub controls: super::ControlBook,
    #[serde(default)]
    pub strategy: Vec<super::PlanEdition>,
    #[serde(default)]
    pub improvements: Vec<super::Improvement>,
    #[serde(default)]
    pub journals: Vec<super::FiscalJournal>,
    #[serde(default)]
    pub settlements: Vec<super::SettlementBook>,
    #[serde(default)]
    pub reports: Vec<super::MonthlyReport>,
    #[serde(default)]
    pub templates: TemplateBook,
    #[serde(default)]
    pub workflows: FlowBook,
    #[serde(default)]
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
    sales: super::SalesBook,
    support: super::SupportView,
    software: super::SoftwareView,
    delivery: super::DeliveryBook,
    subscriptions: Option<Vec<super::ServiceStatus>>,
    services: Vec<super::ServiceEvent>,
    market: super::MarketBook,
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

// verus-boundary 8a8d4655f1e266c3e8ffdbe168c958a17ce04a52e13889e1edc7c1bf05034156 Extracts the state and condition facts of a stored record for policy::can_advance.
pub fn enabled(step: &Transition, item: &Instance) -> bool {
    let condition_met = match &step.when {
        Condition::Always {} => true,
        Condition::FieldPresent { field } => item.record.values.contains_key(field),
    };
    policy::can_advance(step.from == item.state, condition_met)
}

impl Workspace {
    // verus-boundary 0fee4d59863b340bdcb22d827f0941bf2b17ec91879b76abd7eea97381382d8d mechanical: reads the latest version carrying a published draft reference.
    pub fn published(&self) -> Option<&Version> {
        self.versions.iter().rev().find(|v| v.draft.is_some())
    }

    // verus-boundary 7bebf06df0fef685cd9b41edfe32a2db3f3254f38120bc09a13012e23ccf96c2 mechanical: looks up the requested immutable version in the tenant document.
    pub fn version(&self, id: i64) -> Outcome<&Version> {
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

    // verus-boundary 5a415ee773089b68949dc94e90b39007eda18b96d01fe6ee9af7fd77174700e6 Maps the stored version and command to policy::next_revision, policy::claim_plan, policy::complete_plan, policy::graph_edit, policy::can_publish, policy::current_publication and policy::valid_reference before encoding the updated document.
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
            Change::RequestWork { request } => {
                self.request_work(author, request, &mut receipt, crate::identity::now())?
            }
            Change::Market { action } => {
                self.market_change(author, action, &mut receipt, crate::identity::now())?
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
                let base = job.request.base.map(|n| self.version(n)).transpose()?;
                let (definition, plan) = outline.compile(&job, &model, usage, base)?;
                let problems = validate(&definition);
                if !problems.is_empty() {
                    return Err(Failure::Invalid(problems));
                }
                record(&definition, &plan.sample).map_err(Failure::Invalid)?;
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
                        let (definition, plan) = outline.compile(
                            &job,
                            &generated.model,
                            generated.usage.clone(),
                            Some(prior),
                        )?;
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
                    record(&definition, &p.sample).map_err(Failure::Invalid)?;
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
                if self
                    .published()
                    .is_some_and(|prior| !self.role_problems(prior, &source.definition).is_empty())
                {
                    return Err(Failure::Conflict("referenced_role"));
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
                if !policy::current_publication(published.revision, version) {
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
                let step = self
                    .version(item.version)?
                    .definition
                    .objects
                    .iter()
                    .find(|o| o.key == item.record.object)
                    .and_then(|object| {
                        object
                            .transitions
                            .iter()
                            .find(|t| t.key == transition && enabled(t, item))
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

    // verus-boundary d46785b6f54e5c3ba5373817ab983c62886f2ccc0b90cd38b60582f45ea5c5e8 Maps policy::open_plan to owned pending request ids, and policy::view_member to the rows and state counts.
    pub fn snapshot(mut self, author: &str) -> BlueprintSnapshot {
        let at = crate::identity::now();
        let software = self.software_view(author, at);
        let support = self.support_view(author, at);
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
            support,
            software,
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
            subscriptions: self.service_views(at),
            services: self.services,
            market: self.market,
            sales: self.sales,
            delivery: self.delivery,
            workflows: self.workflows,
            templates: self.templates,
            versions: self.versions,
            instances: self.instances,
            views,
        }
    }
}

use super::{model::*, policy, Failure, Outcome};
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
    Draft { definition: Definition },
    Import { definition: Definition },
    Publish { draft: i64 },
    Create { version: i64, record: RecordInput },
    Advance { id: String, transition: String },
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub revision: i64,
    pub author: String,
    pub source: String,
    pub draft: Option<i64>,
    pub namespace: String,
    pub definition: Definition,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub version: i64,
    pub record: RecordInput,
    pub state: String,
    pub history: Vec<Step>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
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
pub struct Workspace {
    pub revision: i64,
    pub versions: Vec<Version>,
    pub instances: Vec<Instance>,
    pub operations: Vec<Operation>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BlueprintSnapshot {
    revision: i64,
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

    // verus-boundary 1f8c609366fd14d4fbe46e8ff8fd975ed201870bb66c46c004040f9344d2fa38 Maps the stored version and command to policy::next_revision, policy::can_publish, policy::current_publication and policy::valid_reference before encoding the updated document.
    pub fn apply(&mut self, author: &str, command: Command) -> Outcome<Receipt> {
        let revision = policy::next_revision(self.revision, command.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let mut receipt = Receipt {
            revision,
            version: revision,
            instance: None,
        };
        let imported = matches!(command.change, Change::Import { .. });
        match command.change {
            Change::Draft { definition } | Change::Import { definition } => {
                let problems = validate(&definition);
                if !problems.is_empty() {
                    return Err(Failure::Invalid(problems));
                }
                self.versions.push(Version {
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
                if !policy::can_publish(
                    source.draft.is_none(),
                    self.versions.last().map(|v| v.revision) == Some(draft),
                ) {
                    return Err(Failure::Conflict("draft_changed"));
                }
                self.versions.push(Version {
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

    // verus-boundary 6fa1e7840017a3c8e9719715ebbd3f4ebddce2a1f8e03cad8ca41cc852fe88af Builds the JSON view rows and state counts from records selected by policy::view_member.
    pub fn snapshot(self) -> BlueprintSnapshot {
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
            published: published.map(|v| v.revision),
            versions: self.versions,
            instances: self.instances,
            views,
        }
    }
}

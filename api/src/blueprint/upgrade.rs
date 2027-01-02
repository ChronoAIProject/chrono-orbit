use super::{
    flow::{Action, FlowAction},
    model::*,
    policy,
    workspace::*,
    Failure, Outcome,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TemplateBook {
    pub origins: Vec<Origin>,
    pub retired: Vec<Retirement>,
    pub jobs: Vec<UpgradeJob>,
    pub paused: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Origin {
    pub revision: i64,
    pub source: String,
    pub release: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Retirement {
    pub revision: i64,
    pub version: i64,
    pub author: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpgradePlan {
    pub base: i64,
    pub local: i64,
    pub target: i64,
    pub choices: Vec<Choice>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Choice {
    pub id: String,
    pub disposition: Disposition,
    pub state: Option<String>,
    #[serde(default)]
    pub rename: BTreeMap<String, String>,
    #[serde(default)]
    pub fill: BTreeMap<String, Value>,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Disposition {
    Keep,
    Map,
    Pause,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Staged,
    Active,
    Finished,
    Reverted,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpgradeJob {
    pub id: i64,
    pub author: String,
    pub plan: UpgradePlan,
    pub phase: Phase,
    pub publication: Option<i64>,
    pub closed: Option<i64>,
    pub before: Vec<Instance>,
    pub copies: Vec<Instance>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpgradeReport {
    pub definition: Definition,
    pub changes: Vec<Difference>,
    pub problems: Vec<UpgradeProblem>,
    pub affected: usize,
    pub inventory: Vec<MemberRow>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Difference {
    pub path: String,
    pub origin: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MemberRow {
    pub id: String,
    pub version: i64,
    pub state: String,
    pub disposition: Option<Disposition>,
    pub destination: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpgradeProblem {
    pub path: String,
    pub code: String,
    pub instances: Vec<String>,
    pub runs: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum TemplateAction {
    Import {
        source: String,
        release: String,
        definition: Definition,
    },
    Fork {
        version: i64,
    },
    Deprecate {
        version: i64,
    },
    Stage {
        plan: UpgradePlan,
    },
    Activate {
        job: i64,
    },
    Backfill {
        job: i64,
        offset: usize,
        batch: usize,
    },
    Finish {
        job: i64,
    },
    Rollback {
        job: i64,
    },
    Resume {
        instance: String,
    },
}

// verus-boundary 29c123b0be055bc4dc4642f55a3f71aa7a6283468ea139017a530ec5b0f95ec3 mechanical: decodes the key shape of JSON definition arrays.
fn keyed(v: &Value) -> bool {
    v.as_array().is_some_and(|rows| {
        rows.iter()
            .all(|r| r.get("key").and_then(Value::as_str).is_some())
    })
}

// verus-boundary 95aa6b44bfc19788dde3ede81ec4db09820df7585023ca7cb21859568447ef43 Indexes typed JSON array entries and applies policy::merge_side to values and sequence order before rendering differences.
fn combine(
    path: &str,
    base: Option<&Value>,
    local: Option<&Value>,
    target: Option<&Value>,
    changes: &mut Vec<Difference>,
) -> Option<Value> {
    if base == local && local == target {
        return base.cloned();
    }
    let triple = base.zip(local).zip(target);
    let structured = triple.is_some_and(|((a, b), c)| {
        [a, b, c].iter().all(|v| v.is_object()) || [a, b, c].iter().all(|v| keyed(v))
    });
    let side = policy::merge_side(base == local, base == target, local == target, structured);
    if side != 2 {
        let origin = match side {
            0 => "incoming",
            1 if local == target => "both",
            1 => "local",
            _ => "conflict",
        };
        changes.push(Difference {
            path: path.into(),
            origin: origin.into(),
        });
        return if side == 0 { target } else { local }.cloned();
    }
    let ((a, b), c) = triple.unwrap();
    if a.is_object() {
        let mut result = serde_json::Map::new();
        let keys = [a, b, c]
            .into_iter()
            .flat_map(|v| v.as_object().unwrap().keys())
            .collect::<BTreeSet<_>>();
        for k in keys {
            if let Some(val) = combine(
                &format!("{path}/{k}"),
                a.get(k),
                b.get(k),
                c.get(k),
                changes,
            ) {
                result.insert(k.clone(), val);
            }
        }
        return Some(Value::Object(result));
    }
    // Keyed arrays retain order. Two different reorderings cannot be resolved by sorting.
    let order = |v: &Value| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|r| r["key"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let (old, left, right) = (order(a), order(b), order(c));
    let priority = policy::merge_side(left == old, right == old, left == right, false);
    if priority == 3 {
        changes.push(Difference {
            path: format!("{path}/@order"),
            origin: "conflict".into(),
        })
    }
    let mut order = if priority == 0 {
        right.clone()
    } else {
        left.clone()
    };
    for k in old.iter().chain(&left).chain(&right) {
        if !order.contains(k) {
            order.push(k.clone())
        }
    }
    let mut rows = vec![];
    for k in order {
        let [first, second, third] =
            [a, b, c].map(|v| v.as_array().unwrap().iter().find(|item| item["key"] == k));
        if let Some(row) = combine(&format!("{path}/{k}"), first, second, third, changes) {
            rows.push(row)
        }
    }
    Some(Value::Array(rows))
}

// verus-boundary d9bb1477173a04890af91e2ba9dace9b62adb5a751a49e4295747d4ef42760c3 mechanical: encodes the pointer and affected instance identifiers for an upgrade diagnostic.
fn problem(path: &str, code: &str, instances: Vec<String>, runs: Vec<String>) -> UpgradeProblem {
    UpgradeProblem {
        path: path.into(),
        code: code.into(),
        instances,
        runs,
    }
}

// verus-boundary 69c31aa7c303384b3ced1098d9e2107630e27b45dc0ceb8911c4b519061c3d36 mechanical: projects role references from a typed branch or Guild node.
fn referenced(action: &Action, role: &str) -> bool {
    match action {
        Action::Decision { table, .. } => table.requires_role(role),
        Action::Guild { role: r, .. } => r == role,
        Action::Join { branches, .. } => branches.iter().any(|b| b.role == role),
        _ => false,
    }
}

impl TemplateBook {
    // verus-boundary 3f0bff2eba2c76a240fb83a8e1a4f91efd0faa99f17f0233946912996cd95f9d mechanical: reads the most recent open migration checkpoint.
    pub(super) fn open_job(&self) -> Option<&UpgradeJob> {
        self.jobs
            .last()
            .filter(|j| matches!(j.phase, Phase::Staged | Phase::Active))
    }
    // verus-boundary 8e8e4b8f8063670092d88601fcc4e4f9a43415732dbe26d4d3b7c48afb33aba8 mechanical: looks up the immutable retirement record by version.
    pub(super) fn retired(&self, v: i64) -> bool {
        self.retired.iter().any(|r| r.version == v)
    }
    // verus-boundary 3fb82e879557ce074a8bae227eaf174e6d340b5d9455ceb459af2a3bd2a3ca1a Projects the active checkpoint, paused record and action for policy::during_upgrade and performs version retirement lookups.
    pub(super) fn guard(&self, change: &Change) -> Outcome<()> {
        let job = self.open_job();
        let active = job.is_some_and(|j| j.phase == Phase::Active);
        let (paused, new_record, keep) = match change {
            Change::Template { .. } => return Ok(()),
            Change::Flow { action }
                if job.is_none() || !matches!(action, FlowAction::Publish { .. }) =>
            {
                return Ok(())
            }
            Change::Create { version, .. } => (
                false,
                job.is_some_and(|j| j.publication == Some(*version)),
                false,
            ),
            Change::Advance { id, .. } => (
                self.paused.contains(id),
                job.is_some_and(|j| !j.plan.choices.iter().any(|c| c.id == *id)),
                job.is_some_and(|j| {
                    j.plan
                        .choices
                        .iter()
                        .any(|c| c.id == *id && c.disposition == Disposition::Keep)
                }),
            ),
            Change::Publish { draft } if self.retired(*draft) => {
                return Err(Failure::Conflict("retired_version"))
            }
            Change::Edit { base, .. } | Change::RevisePlan { base, .. } if self.retired(*base) => {
                return Err(Failure::Conflict("retired_version"))
            }
            _ => (false, false, false),
        };
        if !policy::during_upgrade(paused, job.is_some(), active, new_record, keep) {
            return Err(Failure::Conflict(if paused {
                "migration_paused"
            } else {
                "upgrade_in_progress"
            }));
        }
        Ok(())
    }
}

impl Workspace {
    // verus-boundary 5e5c5194c657a745014a242469b0b1a9ea5962d8897e4c8da8666c060fe1c866 mechanical: traces stored immutable version parents and completed template origins to the source revision.
    fn lineage(&self, mut current: i64, base: i64) -> bool {
        while let Ok(v) = self.version(current) {
            if let Some(job) = self
                .templates
                .jobs
                .iter()
                .find(|j| j.phase == Phase::Finished && j.publication == Some(current))
            {
                return base == job.plan.target;
            }
            let Some(parent) = v.parent.filter(|p| *p < current) else {
                return current == base;
            };
            current = parent;
        }
        false
    }

    // verus-boundary 691aa4939109ca89270541cb97cd962f4cb5d35df5f2ba872ec559173c486b50 Indexes transitive published dependencies and live run stacks for policy::role_preserved, preserving explicit handoffs and read declarations with policy::handoff_required.
    pub(super) fn role_problems(&self, prior: &Version, next: &Definition) -> Vec<UpgradeProblem> {
        let mut problems = vec![];
        if !policy::handoff_required(prior.definition.handoffs.is_some(), next.handoffs.is_some()) {
            problems.push(problem("/handoffs", "handoffs_required", vec![], vec![]));
        }
        if !policy::handoff_required(prior.definition.reads.is_some(), next.reads.is_some()) {
            problems.push(problem("/reads", "reads_required", vec![], vec![]));
        }
        for role in &prior.definition.roles {
            let removed = !next.roles.contains(role);
            if !removed {
                continue;
            }
            // Published dependencies point strictly backwards. Propagate their roles once in version order.
            let mut dependent = BTreeSet::new();
            for v in &self.workflows.versions {
                if v.published && v.graph.nodes.iter().any(|n|referenced(&n.action,role)||matches!(n.action,Action::Call{version,..} if dependent.contains(&version))){
                   dependent.insert(v.revision);
                }
            }
            let uses = |revision: i64| dependent.contains(&revision);
            let runs = self
                .workflows
                .runs
                .iter()
                .filter(|r| r.result.is_none() && r.stack.iter().any(|f| uses(f.version)))
                .map(|r| r.id.clone())
                .collect::<Vec<_>>();
            let mut found = BTreeSet::new();
            let active = self
                .workflows
                .versions
                .iter()
                .rev()
                .filter(|v| v.published && found.insert(&v.graph.key))
                .any(|v| uses(v.revision));
            let plan = self.archive.has_plan(prior.revision)
                || prior
                    .plan
                    .as_ref()
                    .is_some_and(|p| p.outline.definition.roles.contains(role));
            if !policy::role_preserved(removed, !runs.is_empty(), active || plan) {
                let rows = self
                    .instances
                    .iter()
                    .filter(|r| r.version == prior.revision && plan)
                    .map(|r| r.id.clone())
                    .collect();
                problems.push(problem(
                    &format!("/roles/{role}"),
                    "referenced_role",
                    rows,
                    runs,
                ))
            }
        }
        problems
    }

    // verus-boundary c19bfed410ac7a6cd4be530ce0a465ab3ac2be2c3fd8edaccc605d499140c813 Projects explicit field mappings and state keys into policy::map_instance and the production record decoder.
    fn project_row(
        &self,
        item: &Instance,
        choice: &Choice,
        definition: &Definition,
        version: i64,
    ) -> Result<Instance, Vec<Problem>> {
        let mut copy = item.clone();
        let mut errors = vec![];
        for (old, new) in &choice.rename {
            if !identifier(new)
                || copy.record.values.contains_key(new)
                || !item.record.values.contains_key(old)
            {
                errors.push(issue(format!("/rename/{old}"), "invalid_rename"));
                continue;
            }
            let value = copy.record.values.remove(old).unwrap();
            copy.record.values.insert(new.clone(), value);
        }
        for (key, value) in &choice.fill {
            if copy.record.values.contains_key(key) {
                errors.push(issue(format!("/fill/{key}"), "would_overwrite"))
            } else {
                copy.record.values.insert(key.clone(), value.clone());
            }
        }
        copy.version = version;
        let state = choice.state.as_deref().unwrap_or_default();
        let original = self
            .version(item.version)
            .ok()
            .and_then(|v| {
                v.definition
                    .objects
                    .iter()
                    .find(|o| o.key == item.record.object)
            })
            .and_then(|o| o.states.iter().find(|n| n.key == item.state));
        let next = definition
            .objects
            .iter()
            .find(|o| o.key == item.record.object)
            .and_then(|o| o.states.iter().find(|n| n.key == state));
        if !policy::map_instance(
            original.is_some() && next.is_some(),
            original.is_some_and(|s| s.terminal),
            next.is_some_and(|s| s.terminal),
            !state.is_empty(),
            item.id == choice.id,
        ) {
            errors.push(issue("/state", "state_mapping_required"))
        }
        copy.state = state.into();
        if let Err(issues) = record(definition, &copy.record) {
            errors.extend(issues)
        }
        if errors.is_empty() {
            Ok(copy)
        } else {
            Err(errors)
        }
    }

    // verus-boundary 63c9858186ac95340fb2df15c92ae1073576dc0692894e0e6f48c45470fdfb38 Maps the three immutable revisions to policy::upgrade_source, policy::direct_edit, policy::merge_side and policy::valid_reference over the projected inventory.
    pub(super) fn upgrade_report(&self, plan: &UpgradePlan) -> Outcome<UpgradeReport> {
        let local = self.published().ok_or(Failure::Conflict("not_published"))?;
        let base = self.version(plan.base)?;
        let target = self.version(plan.target)?;
        let origin = |id| self.templates.origins.iter().find(|o| o.revision == id);
        let same_source = origin(plan.base)
            .is_none_or(|old| origin(plan.target).is_some_and(|new| new.source == old.source));
        if !policy::upgrade_source(
            local.revision == plan.local,
            same_source && self.lineage(plan.local, plan.base),
            self.versions
                .last()
                .is_some_and(|v| v.revision == plan.target)
                && target.draft.is_none()
                && target.source != "upgradeDraft",
            self.templates.retired(plan.target),
            plan.target != plan.local && plan.target != plan.base,
        ) {
            return Err(Failure::Conflict("upgrade_source_changed"));
        }
        // An edit made directly against this publication has only one branch.
        // Its immutable parent is the merge base. Independent imports and edits
        // from older revisions still require the full three-way comparison.
        let ancestor = if policy::direct_edit(
            target.source == "manual",
            target.parent == Some(local.revision),
        ) {
            local
        } else {
            base
        };
        let [a, b, c] = [ancestor, local, target]
            .map(|v| serde_json::to_value(&v.definition).expect("serializable definition"));
        let mut changes = vec![];
        let merged =
            combine("", Some(&a), Some(&b), Some(&c), &mut changes).ok_or(Failure::Unavailable)?;
        let definition: Definition = serde_json::from_value(merged)
            .map_err(|_| Failure::Conflict("incompatible_definition"))?;
        let affected_rows = || {
            self.instances
                .iter()
                .filter(|r| r.version == plan.local)
                .map(|r| r.id.clone())
                .collect::<Vec<_>>()
        };
        let mut problems = self.role_problems(local, &definition);
        for c in changes.iter().filter(|d| d.origin == "conflict") {
            let object = c
                .path
                .strip_prefix("/objects/")
                .and_then(|p| p.split('/').next());
            let ids = self
                .instances
                .iter()
                .filter(|r| {
                    r.version == plan.local
                        && object.is_none_or(|k| k == r.record.object || k == "@order")
                })
                .map(|r| r.id.clone())
                .collect();
            problems.push(problem(&c.path, "override_conflict", ids, vec![]))
        }
        for err in validate(&definition) {
            problems.push(problem(&err.path, err.code, affected_rows(), vec![]))
        }
        if let Some(p) = &local.plan {
            let managed = |o: &&BlueprintObject| o.key == p.object;
            let same = local
                .definition
                .objects
                .iter()
                .find(managed)
                .zip(definition.objects.iter().find(managed))
                .is_some_and(|(a, b)| {
                    a.initial == b.initial && a.states == b.states && a.transitions == b.transitions
                });
            if !policy::graph_edit(true, same) || record(&definition, &p.sample).is_err() {
                problems.push(problem(
                    "/plan",
                    "plan_object_changed",
                    affected_rows(),
                    vec![],
                ))
            }
        }
        let mut choices = BTreeMap::new();
        for choice in &plan.choices {
            if choices.insert(&choice.id, choice).is_some()
                || !self.instances.iter().any(|r| r.id == choice.id)
            {
                problems.push(problem(
                    "/choices",
                    "unexpected_instance",
                    vec![choice.id.clone()],
                    vec![],
                ))
            }
        }
        let mut inventory = vec![];
        let mut projected = vec![];
        for row in &self.instances {
            let selected = choices.get(&row.id);
            inventory.push(MemberRow {
                id: row.id.clone(),
                version: row.version,
                state: row.state.clone(),
                disposition: selected.map(|c| c.disposition),
                destination: selected.and_then(|c| c.state.clone()),
            });
            let mut next = row.clone();
            let conflict =
                |path: &str, code: &str| problem(path, code, vec![row.id.clone()], vec![]);
            match selected {
                None => problems.push(conflict("/choices", "missing_instance")),
                Some(c) if c.disposition == Disposition::Map => {
                    if row.version != plan.local || self.templates.paused.contains(&row.id) {
                        problems.push(conflict("/choices", "wrong_source_version"))
                    }
                    match self.project_row(row, c, &definition, plan.target) {
                        Ok(mapped) => next = mapped,
                        Err(errors) => {
                            for err in errors {
                                problems.push(conflict(&err.path, err.code))
                            }
                        }
                    }
                }
                Some(c) if c.state.is_some() || !c.rename.is_empty() || !c.fill.is_empty() => {
                    problems.push(conflict("/choices", "unexpected_mapping"))
                }
                _ => {}
            }
            projected.push(next)
        }
        // A moved target must remain reachable from every referencing row, including kept rows.
        for item in &projected {
            let model = if item.version == plan.target {
                &definition
            } else {
                &self.version(item.version)?.definition
            };
            if let Ok((_, refs)) = record(model, &item.record) {
                for r in refs {
                    let linked = projected.iter().find(|row| row.id == r.id);
                    if !policy::valid_reference(
                        linked.is_some_and(|row| row.version == item.version),
                        linked.is_some_and(|row| row.record.object == r.object),
                        linked.is_some(),
                    ) {
                        problems.push(problem(
                            &r.path,
                            "unavailable_reference",
                            vec![item.id.clone()],
                            vec![],
                        ))
                    }
                }
            }
        }
        let affected = problems
            .iter()
            .flat_map(|p| p.instances.iter().chain(&p.runs))
            .collect::<BTreeSet<_>>()
            .len();
        Ok(UpgradeReport {
            definition,
            changes,
            inventory,
            problems,
            affected,
        })
    }

    // verus-boundary bc4985760f107d42223cf287a6ed96d5027cf967f900394dde7083177ab02a50 mechanical: retrieves the original row, saved mapping and pinned publication for the production row projection.
    fn checkpoint(&self, job: &UpgradeJob, index: usize) -> Outcome<Instance> {
        let row = job.before.get(index).ok_or(Failure::Missing)?;
        let choice = job
            .plan
            .choices
            .iter()
            .find(|c| c.id == row.id)
            .ok_or(Failure::Missing)?;
        let version = job.publication.ok_or(Failure::Conflict("not_active"))?;
        self.project_row(row, choice, &self.version(version)?.definition, version)
            .map_err(Failure::Invalid)
    }

    // verus-boundary d7339e0ef20c6bc4b2e7b10a8767e0e7fe9fb93965850aa2a7482cfed67b5db7 Projects stored checkpoint facts into policy::fill_batch, policy::reconcile_upgrade and policy::may_revert and encodes version copies and receipts.
    pub(super) fn template_change(
        &mut self,
        author: &str,
        action: TemplateAction,
        receipt: &mut Receipt,
    ) -> Outcome<()> {
        let revision = receipt.revision;
        let idle = self.templates.open_job().is_none();
        match action {
            TemplateAction::Import {
                source,
                release,
                definition,
            } if idle => {
                let mut errors = validate(&definition);
                if !label(&source) || !label(&release) {
                    errors.push(issue("/source", "invalid_source"))
                }
                if !errors.is_empty() {
                    return Err(Failure::Invalid(errors));
                }
                if self
                    .templates
                    .origins
                    .iter()
                    .any(|o| o.source == source && o.release == release)
                {
                    return Err(Failure::Conflict("duplicate_source"));
                }
                self.versions.push(Version {
                    revision,
                    source: "template".into(),
                    author: author.into(),
                    draft: None,
                    parent: None,
                    plan: None,
                    namespace: instance_id(),
                    definition,
                });
                self.templates.origins.push(Origin {
                    revision,
                    source,
                    release,
                });
            }
            TemplateAction::Fork { version } if idle => {
                let prior = self.version(version)?;
                if self.templates.retired(version) {
                    return Err(Failure::Conflict("retired_version"));
                }
                self.versions.push(Version {
                    revision,
                    source: "fork".into(),
                    author: author.into(),
                    draft: None,
                    parent: Some(version),
                    namespace: instance_id(),
                    ..prior.clone()
                });
            }
            TemplateAction::Deprecate { version } if idle => {
                self.version(version)?;
                if self.templates.retired(version)
                    || self.published().is_some_and(|v| v.revision == version)
                {
                    return Err(Failure::Conflict("current_or_retired"));
                }
                self.templates.retired.push(Retirement {
                    revision,
                    version,
                    author: author.into(),
                });
                receipt.version = version;
            }
            TemplateAction::Stage { plan } if idle => {
                let report = self.upgrade_report(&plan)?;
                if !report.problems.is_empty() {
                    return Err(Failure::Conflict("upgrade_blocked"));
                }
                let before = self
                    .instances
                    .iter()
                    .filter(|item| {
                        plan.choices
                            .iter()
                            .any(|c| c.id == item.id && c.disposition == Disposition::Map)
                    })
                    .cloned()
                    .collect();
                let prior = self.version(plan.local)?;
                self.versions.push(Version {
                    revision,
                    author: author.into(),
                    source: "upgradeDraft".into(),
                    parent: Some(plan.local),
                    draft: None,
                    namespace: instance_id(),
                    definition: report.definition,
                    plan: prior.plan.clone(),
                });
                self.templates.jobs.push(UpgradeJob {
                    id: revision,
                    author: author.into(),
                    plan,
                    phase: Phase::Staged,
                    publication: None,
                    closed: None,
                    before,
                    copies: vec![],
                });
            }
            TemplateAction::Resume { instance } if idle => {
                let index = self
                    .templates
                    .paused
                    .iter()
                    .position(|id| id == &instance)
                    .ok_or(Failure::Missing)?;
                self.templates.paused.remove(index);
                receipt.instance = Some(instance);
            }
            action => {
                let id = match action {
                    TemplateAction::Activate { job }
                    | TemplateAction::Backfill { job, .. }
                    | TemplateAction::Finish { job }
                    | TemplateAction::Rollback { job } => job,
                    _ => return Err(Failure::Conflict("upgrade_in_progress")),
                };
                let job = self
                    .templates
                    .open_job()
                    .filter(|j| j.id == id)
                    .ok_or(Failure::Conflict("upgrade_closed"))?;
                let active = job.phase == Phase::Active;
                receipt.version = job.publication.unwrap_or(job.id);
                match action {
                    TemplateAction::Activate { .. } if job.phase == Phase::Staged => {
                        let draft = self.version(job.id)?.clone();
                        self.versions.push(Version {
                            revision,
                            author: author.into(),
                            source: "upgrade".into(),
                            parent: Some(job.id),
                            draft: Some(job.id),
                            ..draft
                        });
                        let state = self.templates.jobs.last_mut().unwrap();
                        state.publication = Some(revision);
                        state.phase = Phase::Active;
                        receipt.version = revision;
                    }
                    TemplateAction::Backfill { offset, batch, .. } => {
                        if !policy::fill_batch(
                            active,
                            offset,
                            job.copies.len(),
                            batch,
                            job.before.len(),
                        ) {
                            return Err(Failure::Conflict("backfill_position"));
                        }
                        let copies = (offset..(offset + batch).min(job.before.len()))
                            .map(|i| self.checkpoint(job, i))
                            .collect::<Outcome<Vec<_>>>()?;
                        self.templates
                            .jobs
                            .last_mut()
                            .unwrap()
                            .copies
                            .extend(copies);
                    }
                    TemplateAction::Finish { .. } => {
                        let matches =
                            job.copies.iter().enumerate().all(|(i, copy)| {
                                self.checkpoint(job, i).is_ok_and(|row| row == *copy)
                            }) && job
                                .before
                                .iter()
                                .all(|saved| self.instances.contains(saved));
                        if !policy::reconcile_upgrade(
                            active,
                            job.copies.len(),
                            job.before.len(),
                            matches,
                        ) {
                            return Err(Failure::Conflict("unverified_rows"));
                        }
                        for item in &mut self.instances {
                            if let Some(copy) = job.copies.iter().find(|row| row.id == item.id) {
                                *item = copy.clone()
                            }
                        }
                        let paused = job
                            .plan
                            .choices
                            .iter()
                            .filter(|c| {
                                c.disposition == Disposition::Pause
                                    && !self.templates.paused.contains(&c.id)
                            })
                            .map(|c| c.id.clone())
                            .collect::<Vec<_>>();
                        self.templates.paused.extend(paused);
                        let state = self.templates.jobs.last_mut().unwrap();
                        state.phase = Phase::Finished;
                        state.closed = Some(revision);
                        state.copies.clear();
                    }
                    TemplateAction::Rollback { .. } => {
                        let written = self
                            .instances
                            .iter()
                            .any(|r| Some(r.version) == job.publication);
                        if !policy::may_revert(job.phase == Phase::Staged, active, written) {
                            return Err(Failure::Conflict("forward_repair_only"));
                        }
                        if active {
                            let prior = self.version(job.plan.local)?.clone();
                            let local = prior.revision;
                            self.versions.push(Version {
                                revision,
                                source: "rollback".into(),
                                parent: Some(local),
                                author: author.into(),
                                ..prior
                            });
                            for item in &mut self.instances {
                                if item.version == local {
                                    item.version = revision
                                }
                            }
                            receipt.version = revision;
                        } else {
                            receipt.version = job.plan.local
                        }
                        let state = self.templates.jobs.last_mut().unwrap();
                        state.phase = Phase::Reverted;
                        state.closed = Some(revision);
                        state.copies.clear();
                    }
                    _ => return Err(Failure::Conflict("wrong_upgrade_phase")),
                }
            }
        }
        Ok(())
    }
}

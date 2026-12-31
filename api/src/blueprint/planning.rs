use super::{
    model::*,
    policy,
    workspace::{Version, Workspace},
    Failure, Outcome,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Goal {
    pub mission: String,
    pub product: String,
    pub customers: Vec<String>,
    pub jurisdiction: String,
    pub timezone: String,
    pub resources: Vec<String>,
    pub reserved: Vec<String>,
    pub currency: String,
    pub budget_minor: u64,
    pub min_minor: Option<u64>,
    pub max_minor: Option<u64>,
    pub reviewer: Option<String>,
    pub qualification: bool,
    pub requested_permissions: Vec<String>,
    pub allowed_permissions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PlanMode {
    Blank,
    Template,
    Dialogue,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanRequest {
    pub mode: PlanMode,
    pub base: Option<i64>,
    pub instruction: Option<String>,
    pub goal: Goal,
    /// Operator attestation. Only synthetic data may enter the local generation workflow.
    pub synthetic: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Outline {
    pub charter: String,
    pub team: String,
    pub operator: String,
    pub reviewer: String,
    pub metric: String,
    pub skills: Vec<String>,
    pub services: Vec<String>,
    pub steps: Vec<String>,
    pub sample: String,
    pub assumptions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanUsage {
    pub turns: u32,
    pub tools: u32,
    pub input_tokens: u32,
    pub output_tokens: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedPlan {
    pub request_id: i64,
    pub generator: String,
    pub request: PlanRequest,
    pub model: String,
    /// Counts reported by the personal executor. They are not vendor billing evidence.
    pub usage: PlanUsage,
    pub outline: Outline,
    pub sample: RecordInput,
    pub object: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanJob {
    pub id: i64,
    pub author: String,
    pub request: PlanRequest,
    pub claim: Option<String>,
    pub result: Option<i64>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanWork {
    pub revision: i64,
    pub job: PlanJob,
    pub baseline: Option<Outline>,
    pub objects: Vec<String>,
}

// verus-boundary a0a93e4560f9a8eeb770fdf49e6fb66b374e45ff03d9111f85acb60523882064 Computes uniqueness and label validity for policy::plan_items.
fn items(values: &[String], optional: bool) -> bool {
    policy::plan_items(
        values.len(),
        optional,
        values.iter().all(|v| label(v))
            && values.iter().collect::<BTreeSet<_>>().len() == values.len(),
    )
}

impl PlanRequest {
    // verus-boundary e03a20f4d36ff5bad46cf5059590acef93673893f78268cdf79726378396648a Maps submitted goal values to policy::origin, policy::plan_source, policy::cost_range, policy::currency_code and policy::plan_items and looks up an immutable source version.
    pub fn check(&self, w: &Workspace) -> Outcome<()> {
        let dialogue = self.mode == PlanMode::Dialogue;
        let mut errors = Vec::new();
        if !policy::origin(
            self.mode != PlanMode::Blank,
            dialogue,
            self.base.is_some(),
            self.instruction.is_some(),
        ) {
            errors.push(issue("/request/mode", "invalid_plan_source"));
        }
        if !policy::plan_source(
            self.synthetic,
            self.instruction.as_ref().is_none_or(|s| label(s)),
            dialogue,
            self.base
                .and_then(|id| w.version(id).ok())
                .is_some_and(|version| version.plan.is_some()),
        ) {
            errors.push(issue("/request", "invalid_plan_source"));
        }
        let goal = &self.goal;
        if !policy::cost_range(
            goal.budget_minor,
            goal.min_minor.is_some(),
            goal.min_minor.unwrap_or(0),
            goal.max_minor.is_some(),
            goal.max_minor.unwrap_or(0),
        ) {
            errors.push(issue("/request/goal/minMinor", "invalid_range"));
        }
        if !policy::currency_code(
            goal.currency.len(),
            goal.currency.bytes().all(|b| b.is_ascii_uppercase()),
        ) {
            errors.push(issue("/request/goal/currency", "invalid_currency"));
        }
        for (key, value) in [
            ("mission", &goal.mission),
            ("product", &goal.product),
            ("jurisdiction", &goal.jurisdiction),
            ("timezone", &goal.timezone),
        ] {
            if !label(value) {
                errors.push(issue(format!("/request/goal/{key}"), "invalid_label"))
            }
        }
        if goal.reviewer.as_ref().is_some_and(|v| !label(v)) {
            errors.push(issue("/request/goal/reviewer", "invalid_label"));
        }
        for (key, values, optional) in [
            ("customers", &goal.customers, false),
            ("resources", &goal.resources, true),
            ("reserved", &goal.reserved, true),
            ("allowedPermissions", &goal.allowed_permissions, true),
            ("requestedPermissions", &goal.requested_permissions, true),
        ] {
            if !items(values, optional) {
                errors.push(issue(format!("/request/goal/{key}"), "invalid_plan_list"))
            }
        }
        if !errors.is_empty() {
            return Err(Failure::Invalid(errors));
        }
        if let Some(base) = self.base {
            w.version(base)?;
        }
        Ok(())
    }
}

impl Workspace {
    // verus-boundary 8c69add606929c3ef7eadec78bfedba7962bedcc5a9090ee1c408f1954621db2 Scopes the request through crate::company_policy::own_receipt and projects the immutable outline and object labels for its executor.
    pub fn work(&self, author: &str, id: i64) -> Outcome<PlanWork> {
        let job = self
            .plans
            .iter()
            .find(|job| crate::company_policy::own_receipt(job.author == author, job.id == id))
            .ok_or(Failure::Missing)?;
        let base = job.request.base.map(|n| self.version(n)).transpose()?;
        Ok(PlanWork {
            revision: self.revision,
            job: job.clone(),
            baseline: base.and_then(|v| v.plan.as_ref().map(|p| p.outline.clone())),
            objects: base
                .into_iter()
                .flat_map(|v| v.definition.objects.iter().map(|o| o.label.clone()))
                .collect(),
        })
    }
}

impl Outline {
    // verus-boundary cdcd744f910bda3605d34eac190803d819c32bbf827f40fd6dc2f85681b50a7e Encodes a validated policy::generation and policy::suggestion into a typed graph and synthetic record for the same graph and record validation as manual drafts.
    pub fn compile(
        &self,
        job: &PlanJob,
        model: &str,
        usage: PlanUsage,
        base: Option<&Version>,
    ) -> Outcome<(Definition, GeneratedPlan)> {
        let named = [
            &self.charter,
            &self.team,
            &self.operator,
            &self.reviewer,
            &self.metric,
            &self.sample,
        ]
        .into_iter()
        .all(|s| label(s));
        if !policy::generation(
            usage.turns,
            usage.tools,
            usage.input_tokens,
            usage.output_tokens,
        ) {
            return Err(Failure::Invalid(vec![issue("/usage", "invalid_usage")]));
        }
        if !policy::suggestion(
            self.steps.len(),
            named && self.operator != self.reviewer && items(&self.steps, false) && label(model),
            items(&self.skills, false),
            items(&self.services, false),
            items(&self.assumptions, false),
        ) {
            return Err(Failure::Invalid(vec![issue("/outline", "invalid_outline")]));
        }
        let mut definition = base.map(|v| v.definition.clone()).unwrap_or(Definition {
            roles: vec![],
            objects: vec![],
            edges: vec![],
            views: vec![],
        });
        // Preserve user-defined fields, views and edges. Only replace the managed lifecycle.
        let existing = base
            .and_then(|v| v.plan.as_ref())
            .map(|plan| plan.object.as_str());
        let key = existing.unwrap_or("plan_order").to_owned();
        let mut states = vec![Node {
            key: "start".into(),
            terminal: false,
        }];
        let mut transitions = Vec::new();
        for i in 0..self.steps.len() {
            let next = format!("stage_{}", i + 1);
            transitions.push(Transition {
                key: format!("step_{}", i + 1),
                from: states[i].key.clone(),
                to: next.clone(),
                when: Condition::Always {},
            });
            states.push(Node {
                key: next,
                terminal: i + 1 == self.steps.len(),
            });
        }
        if existing.is_some() {
            let item = definition
                .objects
                .iter_mut()
                .find(|v| v.key == key)
                .ok_or(Failure::Conflict("plan_object_changed"))?;
            item.initial = "start".into();
            item.states = states;
            item.transitions = transitions;
            if base.is_some_and(|v| {
                v.plan
                    .as_ref()
                    .is_some_and(|p| p.request.goal.product != job.request.goal.product)
            }) {
                item.label = job.request.goal.product.clone();
                if let Some(title) = item.fields.iter_mut().find(|field| field.key == "title") {
                    title.label = job.request.goal.product.clone();
                }
            }
        } else {
            let title = Field {
                key: "title".into(),
                label: job.request.goal.product.clone(),
                required: true,
                field_type: FieldType::Text {},
            };
            definition.objects.push(BlueprintObject {
                key: key.clone(),
                label: job.request.goal.product.clone(),
                initial: "start".into(),
                fields: vec![title],
                states,
                transitions,
            });
            definition.views.push(View {
                key: "plan_pipeline".into(),
                object: key.clone(),
                columns: vec!["title".into()],
                count_by_state: true,
            });
        }
        let sample = RecordInput {
            object: key.clone(),
            values: BTreeMap::from([(
                "title".into(),
                serde_json::Value::String(self.sample.clone()),
            )]),
            links: vec![],
        };
        let plan = GeneratedPlan {
            request_id: job.id,
            generator: job.author.clone(),
            request: job.request.clone(),
            model: model.into(),
            usage,
            outline: self.clone(),
            sample,
            object: key,
        };
        Ok((definition, plan))
    }
}

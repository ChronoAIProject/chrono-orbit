use super::{model::*, policy, workspace::Workspace, Failure, Outcome};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::ToSchema;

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
    pub input: BTreeMap<String, String>,
    /// Operator attestation. Only synthetic data may enter the local generation workflow.
    pub synthetic: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Outline {
    #[serde(serialize_with = "outline_definition")]
    pub definition: Definition,
    /// Encoded RecordInput; field names come from the submitted definition.
    pub sample_json: String,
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
    pub baseline: Option<Definition>,
    pub objects: Vec<String>,
}

// The strict executor schema requires an explicit empty role array. Keep the
// original Definition representation for existing commands and their hashes.
// verus-boundary 035d51e09b996fb18c4a8ddd88c03f9a818ceabe3f7518ee286f5904907b6038 mechanical: serialize the complete executor definition including empty roles and nullable handoffs, preserving an optional reads list.
fn outline_definition<S: serde::Serializer>(
    d: &Definition,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeStruct;
    let mut record =
        serializer.serialize_struct("Definition", 5 + usize::from(d.reads.is_some()))?;
    record.serialize_field("roles", &d.roles)?;
    record.serialize_field("objects", &d.objects)?;
    record.serialize_field("edges", &d.edges)?;
    record.serialize_field("views", &d.views)?;
    record.serialize_field("handoffs", &d.handoffs)?;
    // Omit absent declarations so replay hashes of older outlines stay unchanged.
    if let Some(reads) = &d.reads {
        record.serialize_field("reads", reads)?;
    }
    record.end()
}

impl GeneratedPlan {
    // verus-boundary b0298f79638f4f183840e9abd0acf4fdf42310d2006d47602519f61825d84e29 Validate the record against the candidate definition and map all unresolved references to the same diagnostics as preview::simulate.
    pub(super) fn validate_sample(&self, definition: &Definition) -> Outcome<()> {
        let (_, references) = record(definition, &self.sample).map_err(Failure::Invalid)?;
        if !references.is_empty() {
            return Err(Failure::Invalid(
                references
                    .into_iter()
                    .map(|r| issue(format!("/sample{}", r.path), "missing_sample_target"))
                    .collect(),
            ));
        }
        Ok(())
    }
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
    // verus-boundary e22acbe265d1d6e579c815e87eb825a2c29028c25adf64c3479b31802885134c Maps submitted input values to policy::origin, policy::plan_source, policy::plan_items and policy::text_value and looks up an immutable source version.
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
        if !policy::plan_items(
            self.input.len(),
            false,
            self.input.iter().all(|(key, value)| {
                identifier(key) && policy::text_value(!value.trim().is_empty(), value.len())
            }),
        ) {
            errors.push(issue("/request/input", "invalid_plan_input"));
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
    // verus-boundary 3ae39de8ab6aa57df632743c8260488ace4de7d0366d30f59d22c8a99c4a0963 Scopes the request through crate::company_policy::own_receipt and projects the immutable outline and object labels for its executor.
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
            baseline: base.map(|v| v.definition.clone()),
            objects: base
                .into_iter()
                .flat_map(|v| v.definition.objects.iter().map(|o| o.label.clone()))
                .collect(),
        })
    }
}

impl Outline {
    // verus-boundary 442f84ec72a4e91c78ec43ea33db4a248dd600965c357b8e63be5a64fa2e5e3a Validate executor counters with policy::generation. Decode an external graph and sample for the same validate and record checks as manual input.
    pub fn compile(
        &self,
        job: &PlanJob,
        model: &str,
        usage: PlanUsage,
    ) -> Outcome<(Definition, GeneratedPlan)> {
        if !policy::generation(
            usage.turns,
            usage.tools,
            usage.input_tokens,
            usage.output_tokens,
        ) {
            return Err(Failure::Invalid(vec![issue("/usage", "invalid_usage")]));
        }
        if !label(model) || !items(&self.assumptions, true) {
            return Err(Failure::Invalid(vec![issue("/outline", "invalid_outline")]));
        }
        let sample: RecordInput = serde_json::from_str(&self.sample_json)
            .map_err(|_| Failure::Invalid(vec![issue("/outline/sampleJson", "invalid_schema")]))?;
        let plan = GeneratedPlan {
            request_id: job.id,
            generator: job.author.clone(),
            request: job.request.clone(),
            model: model.into(),
            usage,
            outline: self.clone(),
            object: sample.object.clone(),
            sample,
        };
        Ok((self.definition.clone(), plan))
    }
}

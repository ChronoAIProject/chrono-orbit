use super::{
    model::*,
    policy,
    workspace::{enabled, Instance},
    Failure, Outcome,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scenario {
    pub definition: Definition,
    pub sample: RecordInput,
    pub budget_minor: u64,
    pub estimated_minor: Option<u64>,
    pub reviewer: Option<String>,
    pub qualification: bool,
    pub requested_permissions: Vec<String>,
    pub allowed_permissions: Vec<String>,
    pub step_limit: usize,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub status: &'static str,
    pub estimated_minor: Option<u64>,
    pub problems: Vec<Problem>,
    pub trace: Vec<String>,
}

/// No actor, network client, credential or storage handle enters this interpreter.
// verus-boundary 58e3f3636fc46b3c9b6788d1dcf11bcbb13ac8381456919a28c09f3590c90393 Maps synthetic inputs to policy::simulation_limit, policy::affordable and policy::allow_simulation and emits the trace bounded by policy::stop_simulation.
pub fn simulate(scenario: Scenario) -> Outcome<Preview> {
    let mut problems = validate(&scenario.definition);
    if !policy::simulation_limit(scenario.step_limit) {
        problems.push(issue("/stepLimit", "invalid_step_limit"));
    }
    if !policy::safe_minor(scenario.budget_minor) {
        problems.push(issue("/budgetMinor", "invalid_amount"));
    }
    if scenario
        .estimated_minor
        .is_some_and(|v| !policy::safe_minor(v))
    {
        problems.push(issue("/estimatedMinor", "invalid_amount"));
    }
    if !problems.is_empty() {
        return Err(Failure::Invalid(problems));
    }
    let (state, references) =
        record(&scenario.definition, &scenario.sample).map_err(Failure::Invalid)?;
    for reference in references {
        problems.push(issue(
            format!("/sample{}", reference.path),
            "missing_sample_target",
        ));
    }
    let reviewer = scenario
        .reviewer
        .as_deref()
        .is_some_and(|v| !v.trim().is_empty());
    let permission = scenario
        .requested_permissions
        .iter()
        .all(|p| scenario.allowed_permissions.contains(p));
    let within_budget = scenario
        .estimated_minor
        .is_some_and(|v| policy::affordable(v, scenario.budget_minor));
    if !within_budget {
        problems.push(issue(
            "/estimatedMinor",
            if scenario.estimated_minor.is_none() {
                "cost_unknown"
            } else {
                "over_budget"
            },
        ));
    }
    if !reviewer {
        problems.push(issue("/reviewer", "reviewer_missing"));
    }
    if !scenario.qualification {
        problems.push(issue("/qualification", "qualification_missing"));
    }
    if !permission {
        problems.push(issue("/requestedPermissions", "scope_too_broad"));
    }
    let mut preview = Preview {
        status: "rejected",
        estimated_minor: scenario.estimated_minor,
        problems,
        trace: vec![state.clone()],
    };
    if !policy::allow_simulation(
        scenario.estimated_minor.is_some(),
        within_budget,
        reviewer,
        scenario.qualification,
        permission,
    ) || !preview.problems.is_empty()
    {
        return Ok(preview);
    }
    let mut sample = Instance {
        id: String::new(),
        version: 0,
        record: scenario.sample,
        state,
        history: Vec::new(),
    };
    let object = scenario
        .definition
        .objects
        .iter()
        .find(|v| v.key == sample.record.object)
        .ok_or(Failure::Missing)?;
    loop {
        let terminal = object
            .states
            .iter()
            .any(|s| s.key == sample.state && s.terminal);
        if policy::stop_simulation(terminal, preview.trace.len() - 1, scenario.step_limit) {
            preview.status = if terminal { "completed" } else { "timeout" };
            return Ok(preview);
        }
        let Some(step) = object
            .transitions
            .iter()
            .find(|step| enabled(step, &sample))
        else {
            preview
                .problems
                .push(issue("/sample/values", "no_enabled_transition"));
            return Ok(preview);
        };
        sample.state.clone_from(&step.to);
        preview.trace.push(sample.state.clone());
    }
}

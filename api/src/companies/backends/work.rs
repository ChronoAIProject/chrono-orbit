//! Receipts for work that Guild already assigned. No submission, approval,
//! requeue, model invocation, spend reporting or transfer of result content.
use super::*;

#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct CheckedWork {
    pub(super) command: BackendCommand,
    #[serde(flatten)]
    pub(super) observation: WorkObservation,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct WorkObservation {
    move_sequence: String,
    claim_sequence: String,
    submission_sequence: Option<String>,
    agent_revision: i64,
    work_revision: i64,
    status: String,
    run_id: String,
    fence: i64,
    progress: Option<u8>,
    /// Count of supplied fields checked against Guild's declaration. Never a business verdict.
    checked_fields: Option<u32>,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    spend_source: Option<String>,
    spend_micros: Option<i64>,
    observed_at: i64,
}

#[derive(Deserialize)]
struct AgentPage {
    items: Vec<Change>,
    more: bool,
    through: String,
}
#[derive(Deserialize)]
struct Change {
    sequence: String,
    workspaceid: String,
    #[serde(rename = "type")]
    kind: String,
    data: Changed,
}
#[derive(Deserialize)]
struct Changed {
    id: String,
    revision: i64,
    fields: Vec<String>,
    runtime_id: String,
    external_id: String,
}
#[derive(Deserialize)]
struct Step {
    sequence: String,
    run_id: Option<String>,
    change: Transition,
}
#[derive(Deserialize)]
struct Transition {
    #[serde(rename = "type")]
    kind: String,
    cause: Option<String>,
    to: Option<String>,
}

// verus-boundary 6cd37c3709a6cdb2ddbac0eb0291e500ea5412da7d419ed41d2c7c6b2795bc4f Decode the fixed Guild 1.0 expected_values subset and apply policy::value. Reject future types instead of asserting support for them. No names or output leave this function.
fn check_values(item: &Work) -> Result<u32> {
    let mut names = BTreeSet::new();
    let mut present = 0;
    let output = &item.result.as_ref().ok_or(LOST)?["output"]["values"];
    for spec in &item.expected_values {
        let name = spec["name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .ok_or(LOST)?;
        if !names.insert(name) {
            return Err(LOST);
        }
        let required = match spec.get("required") {
            None => false,
            Some(v) => v.as_bool().ok_or(LOST)?,
        };
        let field = &output[name];
        let fits = match spec["type"].as_str() {
            Some("text") => Some(field.is_string()),
            Some("number") => Some(field.is_number()),
            Some("boolean") => Some(field.is_boolean()),
            Some("choice") => Some(
                field.is_string()
                    && spec["choices"]
                        .as_array()
                        .is_some_and(|v| v.contains(field)),
            ),
            _ => None,
        };
        if !policy::value(
            fits.is_some(),
            required,
            field.is_null(),
            field == "",
            fits.unwrap_or(false),
        ) {
            return Err(NOT_READY);
        }
        present += u32::from(!field.is_null());
    }
    Ok(present)
}

impl Context<'_> {
    // verus-boundary 7fcd06da353757dc7ab4ecd8bc68e3bc10f242644819d0a5669eb81f4f989fc4 Traverse Guild's newest-first filtered events, following its through cursor even for an empty page. Any newer rebind, tenant mismatch, missing move or retention gap leaves the attribution unknown.
    async fn moved_at(
        &self,
        g: &Guild<'_>,
        after: &BindingProof,
        live: &BindingProof,
    ) -> Result<String> {
        if live.agent_id != after.agent_id
            || live.runtime_id != after.runtime_id
            || live.external_id != after.external_id
            || live.revision < after.revision
        {
            return Err(STALE);
        }
        let base = format!(
            "{}/events?type=agent.updated&agent_id={}&order=newest&limit=200",
            self.root, self.agent
        );
        let mut path = base.clone();
        let mut previous = None;
        for _ in 0..100 {
            let page: AgentPage = g.get(&path).await?;
            if !policy::sequence(page.through.as_bytes())
                || previous
                    .as_ref()
                    .is_some_and(|cursor| cursor <= &page.through)
            {
                return Err(LOST);
            }
            for event in page.items {
                let data = event.data;
                if event.kind != "agent.updated"
                    || event.workspaceid != self.ws
                    || data.id != self.agent
                    || data.runtime_id != after.runtime_id
                    || data.external_id != after.external_id
                    || !policy::sequence(event.sequence.as_bytes())
                    || event.sequence < page.through
                    || previous
                        .as_ref()
                        .is_some_and(|cursor| cursor <= &event.sequence)
                    || data.revision > live.revision
                    || data.revision < after.revision
                {
                    return Err(STALE);
                }
                let binding = data.fields.iter().any(|f| f == "runtime_id");
                if data.revision == after.revision {
                    return if binding && data.fields.iter().any(|f| f == "external_id") {
                        Ok(event.sequence)
                    } else {
                        Err(STALE)
                    };
                }
                if binding || data.fields.iter().any(|f| f == "external_id") {
                    return Err(STALE);
                }
                previous = Some(event.sequence);
            }
            if !page.more {
                break;
            }
            path = format!("{base}&before={}", page.through);
            previous = Some(page.through);
        }
        Err(LOST)
    }
    // verus-boundary 9707a1b979a665c81ebde88f7a0f289a628e1c0464764e0023fabc54f93145e0 Compare the complete sorted work set. Keep each prior proof and allow only first claims after the exact move, with every new history entry explained by policy::arrived. Never write to Guild.
    pub(super) async fn arrivals(
        &self,
        g: &Guild<'_>,
        a: &Agent,
        prior: &[WorkProof],
        current: &mut [WorkProof],
    ) -> Result<()> {
        if prior.len() != current.len() {
            return Err(STALE);
        }
        let mut active = 0;
        for (old, new) in prior.iter().zip(current) {
            if old == new {
                continue;
            }
            let extra = new
                .history
                .strip_prefix(old.history.as_slice())
                .ok_or(STALE)?;
            if !policy::arrived(
                old.status == "queued" && old.fence.is_none() && old.run_id.is_none(),
                old.id == new.id,
                new.fence == Some(1),
                matches!(
                    (new.status.as_str(), extra.len()),
                    ("working", 1) | ("in_review", 2) | ("completed", 2 | 3)
                ),
                old.revision,
                new.revision,
                extra.len() as i64,
            ) {
                return Err(STALE);
            }
            let observation = self
                .verify_work(g, &a.proof(), &old.id, Some(extra))
                .await?;
            if observation.agent_revision != a.revision
                || observation.status != new.status
                || observation.work_revision != new.revision
                || observation.fence != 1
                || old
                    .history
                    .last()
                    .is_none_or(|last| last >= &observation.move_sequence)
                || (new.status == "working" && new.run_id.as_ref() != Some(&observation.run_id))
                || (new.status != "working" && new.run_id.is_some())
            {
                return Err(STALE);
            }
            active += u32::from(new.status == "working");
            new.arrival = Some(observation);
        }
        if active != a.active_runs {
            return Err(STALE);
        }
        Ok(())
    }

    // verus-boundary 6af740b927330d7cfc226c961a03e951eb6cce69dcffda32450dde07d8d0ddba Join the current work and last claim to the exact moved agent using Guild sequences, not clocks. Recheck identity and revisions before storing a redacted observation. policy::claim, observed and cost decide what the evidence supports.
    pub(super) async fn verify_work(
        &self,
        g: &Guild<'_>,
        binding: &BindingProof,
        id: &str,
        extra: Option<&[String]>,
    ) -> Result<WorkObservation> {
        if !valid(id, "wrk_") {
            return Err(BAD);
        }
        let live = self.employee(g, self.agent).await?.proof();
        let at = self.moved_at(g, binding, &live).await?;
        let path = format!("{}/work-items/{id}", self.root);
        let item: Work = g.get(&path).await?;
        if item.id != id
            || item.workspace_id != self.ws
            || item.revision <= 0
            || !matches!(item.status.as_str(), "completed" | "working" | "in_review")
        {
            return Err(NOT_READY);
        }
        let mut history = pages::<Step>(g, &format!("{path}/history?limit=200")).await?;
        history.retain(|s| s.change.kind == "moved");
        history.sort_by(|a, b| a.sequence.cmp(&b.sequence));
        if history
            .iter()
            .any(|s| !policy::sequence(s.sequence.as_bytes()))
            || history.windows(2).any(|p| p[0].sequence == p[1].sequence)
        {
            return Err(LOST);
        }
        let last = history.last().ok_or(NOT_READY)?;
        let claim = history
            .iter()
            .rev()
            .find(|e| {
                e.change.cause.as_deref() == Some("claim")
                    && e.change.to.as_deref() == Some("working")
            })
            .ok_or(NOT_READY)?;
        let run_id = claim
            .run_id
            .as_deref()
            .filter(|id| valid(id, "run_"))
            .ok_or(LOST)?;
        let r: Run = g.get(&format!("{}/runs/{run_id}", self.root)).await?;
        if !policy::claim(
            r.holder.kind == "agent" && r.holder.id.as_deref() == Some(self.agent),
            r.runtime_id.as_deref() == Some(&binding.runtime_id),
            r.id == run_id && r.work_item_id == id,
            r.fence,
            item.fence.unwrap_or_default(),
            claim.sequence > at,
            last.change.to.as_deref() == Some(&item.status),
        ) {
            return Err(NOT_READY);
        }
        let working = item.status == "working";
        let submission = history.iter().rev().find(|s| {
            s.run_id.as_deref() == Some(run_id)
                && matches!(
                    (s.change.cause.as_deref(), s.change.to.as_deref()),
                    (Some("submit"), Some("completed"))
                        | (Some("submit_for_review"), Some("in_review"))
                )
        });
        let ordered = submission.is_some_and(|s| {
            s.sequence > claim.sequence
                && (s.sequence == last.sequence
                    || (s.change.to.as_deref() == Some("in_review")
                        && last.change.cause.as_deref() == Some("approve")
                        && last.change.to.as_deref() == Some("completed")))
        });
        if let Some(steps) = extra {
            if steps.first() != Some(&claim.sequence)
                || steps.last() != Some(&last.sequence)
                || steps.get(1) != submission.map(|s| &s.sequence)
                || (steps.len() == 3 && last.change.cause.as_deref() != Some("approve"))
                || !item.resources.is_empty()
                || !item.expected_values.is_empty()
                || item.attempts != 0
            {
                return Err(STALE);
            }
        }
        if !policy::observed(
            working,
            r.state == "active",
            item.run_id.is_some(),
            r.state == "submitted",
            item.result == r.result
                && r.result
                    .as_ref()
                    .is_some_and(|v| v["summary"].as_str().is_some_and(|s| !s.is_empty())),
            ordered,
        ) || working
            && (item.run_id.as_deref() != Some(run_id)
                || last.sequence != claim.sequence
                || submission.is_some())
        {
            return Err(NOT_READY);
        }
        let checked_fields = if working {
            None
        } else {
            Some(check_values(&item)?)
        };
        let progress = r.progress.and_then(|p| p.percent).filter(|n| *n <= 100);
        let spend_micros = r.usage.spend_micros.filter(|n| {
            policy::cost(
                true,
                true,
                matches!(r.spend_source.as_deref(), Some("holder" | "reporter")),
                *n,
            )
        });
        let final_item: Work = g.get(&path).await?;
        if item != final_item || self.employee(g, self.agent).await?.proof() != live {
            return Err(STALE);
        }
        g.verify_workspace(self.org, self.ws).await?;
        Ok(WorkObservation {
            move_sequence: at,
            claim_sequence: claim.sequence.clone(),
            submission_sequence: submission.map(|s| s.sequence.clone()),
            agent_revision: live.revision,
            work_revision: item.revision,
            status: item.status,
            run_id: r.id,
            fence: r.fence,
            progress,
            checked_fields,
            input_tokens: r.usage.input_tokens,
            output_tokens: r.usage.output_tokens,
            spend_source: r
                .spend_source
                .filter(|s| matches!(s.as_str(), "holder" | "reporter" | "unknown")),
            spend_micros,
            observed_at: identity::now() as i64,
        })
    }
}

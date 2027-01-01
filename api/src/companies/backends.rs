//! An Orbit registration records observations about existing Guild resources. It
//! does not create a runtime, open a stream, claim work or forward user prompts.
//! A pending write is reconciled by reads alone, even when the write timed out.
use super::departments::{pages, stable, valid};
use super::*;
use crate::{backend_policy as policy, guild::Guild};
use axum::extract::rejection::JsonRejection;
use mongodb::bson;
use std::collections::{BTreeMap, BTreeSet};

mod work;
use work::{CheckedWork, WorkObservation};

type Target = (String, String, String);
const BAD: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "invalid_backend");
const LOST: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "backend_unconfirmed");
const STALE: ApiError = ApiError(StatusCode::CONFLICT, "backend_conflict");
const NOT_READY: ApiError = ApiError(StatusCode::CONFLICT, "backend_not_ready");
const HELD: ApiError = ApiError(StatusCode::CONFLICT, "backend_pending");
const CAPABILITIES: [&str; 10] = [
    "model",
    "prompt",
    "skills",
    "tools",
    "memory",
    "streaming",
    "cancellation",
    "cost",
    "destination",
    "recovery",
];

#[derive(Serialize, Deserialize, Clone, ToSchema, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum BackendAction {
    Register {
        protocol: String,
        #[serde(rename = "runtimeId")]
        runtime_id: String,
        #[serde(rename = "witnessId")]
        witness_id: String,
        #[serde(rename = "runId")]
        run_id: String,
        #[serde(rename = "profileVersion")]
        profile_version: i64,
        required: Vec<String>,
    },
    VerifyWork {
        movement: String,
        #[serde(rename = "workId")]
        work_id: String,
    },
    Move {
        registration: String,
        #[serde(rename = "sourceRevision")]
        source_revision: i64,
    },
}
#[derive(Serialize, Deserialize, Clone, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackendCommand {
    issuer: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    change: BackendAction,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
struct BindingProof {
    agent_id: String,
    runtime_id: String,
    external_id: String,
    revision: i64,
    access: String,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
struct WorkProof {
    id: String,
    status: String,
    fence: Option<i64>,
    run_id: Option<String>,
    revision: i64,
    history: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    arrival: Option<WorkObservation>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Registration {
    command: BackendCommand,
    source: BindingProof,
    connection_revision: i64,
    source_connection_revision: i64,
    runtime_revision: i64,
    witness_revision: i64,
    scopes: BTreeSet<String>,
    work: Vec<WorkProof>,
    capabilities: BTreeMap<String, String>,
    evidence_work_id: String,
    spend_source: Option<String>,
    spend_micros: Option<i64>,
    state: String,
    blockers: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct MoveReceipt {
    command: BackendCommand,
    before: Registration,
    after: BindingProof,
    work: Vec<WorkProof>,
    observed_at: i64,
}
#[derive(Default, Serialize, Deserialize, ToSchema)]
struct Ledger {
    revision: i64,
    registration: Option<Registration>,
    pending: Option<BackendCommand>,
    moves: Vec<MoveReceipt>,
    registrations: Vec<BackendCommand>,
    #[serde(default)]
    #[schema(required = true)]
    checks: Vec<CheckedWork>,
}
/// Static limitations of the integration shipped in Orbit, never claims about a live deployment.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct ProtocolGap {
    /// Reviewed contract revision, if available. This is not a runtime version.
    contract_revision: Option<&'static str>,
    blocker: &'static str,
    requirements: &'static [&'static str],
}
// verus-boundary 0132c76510d5f9c606a07d3240e3fd61d8926d652fb987ecac190e28fb29a6e7 Publish the same unsupported protocols used during registration. No provider account, session or remote probe is needed for this contract inventory.
fn unavailable() -> BTreeMap<&'static str, ProtocolGap> {
    let guild = "e9af3b3cdb0a13f0f712f9ae825063ab39544f9d";
    BTreeMap::from([
        (
            "nyxBot",
            ProtocolGap {
                contract_revision: Some("e8d1253c3f46266a55b720b2ca1ba1793a129096"),
                blocker: "organizationConsent",
                requirements: &[
                    "organizationExecution",
                    "ownerInvocation",
                    "shareWithdrawal",
                ],
            },
        ),
        (
            "cma",
            ProtocolGap {
                contract_revision: Some("8f5ba69408321dce6be7ab5cd1de87f1f1b2b395"),
                blocker: "workspaceShare",
                requirements: &["responsesCancel", "approvalTimeout", "shareWithdrawal"],
            },
        ),
        (
            "heca",
            ProtocolGap {
                contract_revision: None,
                blocker: "taskBridge",
                requirements: &["tenantTask", "taskRecovery", "lateCompletion"],
            },
        ),
        (
            "self",
            ProtocolGap {
                contract_revision: Some(guild),
                blocker: "irreversible",
                requirements: &[],
            },
        ),
        (
            "managed",
            ProtocolGap {
                contract_revision: None,
                blocker: "protocol",
                requirements: &[],
            },
        ),
    ])
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct BackendView {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    agent_id: String,
    unavailable: BTreeMap<&'static str, ProtocolGap>,
    #[serde(flatten)]
    ledger: Ledger,
}
#[derive(Deserialize)]
struct Agent {
    id: String,
    revision: i64,
    runtime_id: String,
    external_id: String,
    owner: Party,
    access: String,
    state: String,
    enabled: bool,
    removed: Option<Value>,
    active_runs: u32,
    takes_work: Option<bool>,
    may_start: Option<Start>,
    #[serde(default)]
    calls_by_itself: bool,
    #[serde(default)]
    key_ids: Vec<String>,
    #[serde(default)]
    keys: Vec<serde::de::IgnoredAny>,
    #[serde(default)]
    resources: Vec<Value>,
    #[serde(default)]
    supports: Vec<String>,
    skills: Vec<Value>,
}
#[derive(Deserialize)]
struct Start {
    allowed: bool,
    obstacles: Vec<Value>,
}
#[derive(Deserialize)]
struct Party {
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
}
#[derive(Deserialize)]
struct Runtime {
    id: String,
    visibility: String,
    state: String,
    revision: i64,
}
#[derive(Deserialize)]
struct Connection {
    workspace_id: String,
    runtime_id: String,
    revision: i64,
    scopes: BTreeSet<String>,
    delivery_state: String,
}
#[derive(Deserialize)]
struct Run {
    id: String,
    work_item_id: String,
    runtime_id: Option<String>,
    holder: Party,
    state: String,
    result: Option<Value>,
    fence: i64,
    spend_source: Option<String>,
    usage: Usage,
    progress: Option<Progress>,
}
#[derive(Deserialize)]
struct Progress {
    percent: Option<u8>,
}
#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    spend_micros: Option<i64>,
}
#[derive(Deserialize, PartialEq)]
struct Wait {
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Deserialize, PartialEq)]
struct Work {
    id: String,
    workspace_id: String,
    status: String,
    revision: i64,
    run_id: Option<String>,
    paused_run_id: Option<String>,
    waiting_for: Option<Wait>,
    fence: Option<i64>,
    result: Option<Value>,
    #[serde(default)]
    expected_values: Vec<Value>,
    resources: Vec<Value>,
    attempts: u32,
}
#[derive(Deserialize)]
struct Entry {
    sequence: String,
}

struct Context<'a> {
    app: &'a App,
    account: &'a CompanyAccount,
    org: &'a str,
    ws: &'a str,
    agent: &'a str,
    rows: Collection<Document>,
    id: Document,
    root: String,
}
// verus-boundary 0ef75f26b7189ef95603701caa0f223c30399875b4111137034ac66401e2ea39 Match ordered composite keys; workspace-wide moves cannot be inferred from the same agent label in another tenant.
fn key(issuer: &str, org: &str, ws: &str, agent: &str) -> Document {
    doc! {"issuer":issuer,"organizationId":org,"workspaceId":ws,"agentId":agent}
}
// verus-boundary 5fdf9fc0cf53ce21ec0350fee518bba1bbdf352ee7ebbb0ea783c910f0b696ca A single majority read covers the full possible department claim set, leader included. Missing backend journals mean no move has been initiated here.
pub(super) async fn department_clear(
    app: &App,
    issuer: &str,
    org: &str,
    ws: &str,
    agents: &BTreeSet<String>,
) -> Result<()> {
    let ids = agents
        .iter()
        .map(|a| key(issuer, org, ws, a))
        .collect::<Vec<_>>();
    let rows = app.store.durable_collection("employeeBackends");
    if rows
        .find_one(doc! {"_id":{"$in":ids},"pending":{"$ne":null}})
        .projection(doc! {"_id":1})
        .await?
        .is_some()
    {
        return Err(HELD);
    }
    Ok(())
}
// verus-boundary 4fe28a0a4911c2f78f145f8adbbc55d9d3eb2355828c83141613c7906fb3dd9d Apply the same pending-intent fence to individual staff and service preflight.
pub(crate) async fn dispatchable(
    app: &App,
    issuer: &str,
    org: &str,
    ws: &str,
    agent: &str,
) -> Result<()> {
    department_clear(app, issuer, org, ws, &BTreeSet::from([agent.to_owned()])).await
}
impl Agent {
    // verus-boundary af51272268c2824f957cdf64bd610010bd18a226a0ab9a148a72311174263ba9 Snapshot only non-secret binding fields. Never copy labels, model, output or resource contents to a ledger.
    fn proof(&self) -> BindingProof {
        BindingProof {
            agent_id: self.id.clone(),
            runtime_id: self.runtime_id.clone(),
            external_id: self.external_id.clone(),
            revision: self.revision,
            access: self.access.clone(),
        }
    }
    // verus-boundary 25ca299042b0071b2f01c5c69ba18d8b874022b1aa10c6932a0451be7679c1b4 Require verifiable workspace ownership and active unchanged runtime authority. A self-calling agent would lose its return path.
    fn native(&self, id: &str) -> bool {
        self.id == id
            && self.owner.kind == "workspace"
            && !self.calls_by_itself
            && self.revision > 0
            && self.state == "active"
            && self.enabled
            && self.removed.is_none()
            && valid(&self.runtime_id, "rtm_")
            && !self.external_id.trim().is_empty()
            && self.external_id.chars().count() <= 200
            && !self.external_id.chars().any(char::is_control)
    }
}
impl Context<'_> {
    // verus-boundary 3f68136b5c9aa0b97e89142d9fb879d91d209d30957339102378cf972b3b7bb5 A local assignment or an unsettled delivery can precede Guild visibility. Read the exact employee journal without dispatching or settling a key operation.
    async fn credentials_clear(&self, a: &Agent) -> Result<bool> {
        let closed =
            employee_keys::closed(self.app, self.account, self.org, self.ws, self.agent).await?;
        Ok(policy::credentials_clear(
            closed,
            a.key_ids.len(),
            a.keys.len(),
        ))
    }
    // verus-boundary f0c499ec238b065cb1320f20efc31b3220321319808b8362904008bb71bf9bbf Read the exact active workspace and identity using a current browser-only grant.
    async fn personal(&self) -> Result<Guild<'_>> {
        let guild = Guild::personal(self.app, self.account)?;
        guild.verify_workspace(self.org, self.ws).await?;
        staffing::movable(self.app, self.account, self.org, self.ws, self.agent).await?;
        Ok(guild)
    }
    // verus-boundary 870ca8abf7909e5fd4ce811a564b855be37821dd9d3ce87e62acdabd975bf95c Retrieve the one typed employee including Guild's own present-time obstacles.
    async fn employee(&self, g: &Guild<'_>, id: &str) -> Result<Agent> {
        let a: Agent = g
            .get(&format!("{}/agents/{id}?may_start_for=new", self.root))
            .await?;
        if !a.native(id) {
            return Err(NOT_READY);
        }
        Ok(a)
    }
    // verus-boundary 34d5817521ea8cc23cea505c097137a8049de356d14ed31311039bacbd74f91e Select exactly one connection for this tenant. Never infer runtime scopes from a role or an agent's supports array.
    fn connection<'b>(&self, all: &'b [Connection], id: &str) -> Result<&'b Connection> {
        let mut rows = all
            .iter()
            .filter(|c| c.runtime_id == id && c.workspace_id == self.ws);
        let c = rows.next().ok_or(NOT_READY)?;
        if rows.next().is_some() || c.revision < 1 {
            return Err(NOT_READY);
        }
        Ok(c)
    }
    // verus-boundary 8fceb4f5ac9763c42ef6a4a640a7003b7e22cbbf10084e3f222105af8bac03b7 A completed, matching work item with a submitted run proves Guild work only. A model label and an uncorroborated agent name prove no other capability.
    async fn witness(&self, g: &Guild<'_>, runtime: &str, agent: &str, run: &str) -> Result<Run> {
        let r: Run = g.get(&format!("{}/runs/{run}", self.root)).await?;
        if r.id != run
            || r.runtime_id.as_deref() != Some(runtime)
            || r.holder.kind != "agent"
            || r.holder.id.as_deref() != Some(agent)
            || r.state != "submitted"
            || !r
                .result
                .as_ref()
                .and_then(|v| v["summary"].as_str())
                .is_some_and(|v| !v.is_empty())
            || r.fence <= 0
            || !valid(&r.work_item_id, "wrk_")
        {
            return Err(NOT_READY);
        }
        let item: Work = g
            .get(&format!("{}/work-items/{}", self.root, r.work_item_id))
            .await?;
        // Guild 1.0 counts failed, expired or released runs in attempts. A first
        // successful submission has zero attempts and a positive claim fence.
        if item.id != r.work_item_id
            || item.status != "completed"
            || item.revision < 1
            || item.run_id.is_some()
            || item.workspace_id != self.ws
            || item.fence != Some(r.fence)
            || item.result != r.result
        {
            return Err(NOT_READY);
        }
        Ok(r)
    }
    // verus-boundary 50bda60b131df1e663da74a6ba0987c0c85bb69d7f1b5f7e8454e8bb30dfce82 Record the complete involved-item set, fences and ordered history references. An unproven external effect or prior claim on open work prevents a transfer.
    async fn history(&self, g: &Guild<'_>) -> Result<(Vec<WorkProof>, bool)> {
        let items = pages::<Work>(
            g,
            &format!(
                "{}/work-items?involves_id={}&limit=200",
                self.root, self.agent
            ),
        )
        .await?;
        let mut seen = BTreeSet::new();
        let mut work = vec![];
        let mut safe = true;
        for i in items {
            if !valid(&i.id, "wrk_")
                || !seen.insert(i.id.clone())
                || i.workspace_id != self.ws
                || i.revision < 1
            {
                return Err(LOST);
            }
            safe &= policy::safe_work(
                matches!(
                    i.status.as_str(),
                    "completed" | "failed" | "canceled" | "rejected"
                ),
                matches!(i.status.as_str(), "queued" | "backlog") && i.attempts == 0,
                i.fence.is_none(),
                i.run_id.is_none(),
                i.resources.is_empty() && i.expected_values.is_empty(),
            );
            let mut history = pages::<Entry>(
                g,
                &format!("{}/work-items/{}/history?limit=200", self.root, i.id),
            )
            .await?
            .into_iter()
            .map(|e| e.sequence)
            .collect::<Vec<_>>();
            history.sort();
            if history.is_empty()
                || history.windows(2).any(|w| w[0] == w[1])
                || history.iter().any(|v| !policy::sequence(v.as_bytes()))
            {
                return Err(LOST);
            }
            work.push(WorkProof {
                id: i.id,
                status: i.status,
                fence: i.fence,
                run_id: i.run_id,
                revision: i.revision,
                history,
                arrival: None,
            })
        }
        work.sort_by(|a, b| a.id.cmp(&b.id));
        Ok((work, safe))
    }

    // verus-boundary 948a8b7cd58df6fba04cf5a22539f6e57979d2ce120413614e2fba05c699d9e7 The independent probe must live on the requested runtime, hold both scopes now and supply a completed Guild receipt. Unverified features never become permissions.
    async fn inspect(&self, g: &Guild<'_>, input: &BackendCommand) -> Result<Registration> {
        let BackendAction::Register {
            runtime_id,
            witness_id,
            run_id,
            protocol,
            profile_version,
            required,
        } = &input.change
        else {
            return Err(BAD);
        };
        if !valid(runtime_id, "rtm_")
            || !valid(witness_id, "agt_")
            || !valid(run_id, "run_")
            || witness_id == self.agent
            || (protocol != "guildNative" && !unavailable().contains_key(protocol.as_str()))
            || required.iter().any(|x| !CAPABILITIES.contains(&x.as_str()))
            || required.len() > CAPABILITIES.len()
        {
            return Err(BAD);
        }
        if !staffing::published_profile(
            self.app,
            &self.account.issuer,
            self.org,
            self.ws,
            self.agent,
            *profile_version,
        )
        .await?
        {
            return Err(STALE);
        }
        let source = self.employee(g, self.agent).await?;
        if source.runtime_id == *runtime_id {
            return Err(STALE);
        }
        let runtime: Runtime = g.get(&format!("/v1/runtimes/{runtime_id}")).await?;
        let all = pages::<Connection>(g, &format!("{}/runtimes?limit=200", self.root)).await?;
        let from = self.connection(&all, &source.runtime_id)?;
        let c = self.connection(&all, runtime_id)?;
        let witness = self.employee(g, witness_id).await?;
        if !policy::connection(
            runtime.state == "active" && runtime.revision > 0 && c.delivery_state == "healthy",
            runtime.visibility == "public",
            runtime.id == *runtime_id
                && witness.runtime_id == *runtime_id
                && witness.external_id != source.external_id,
            c.scopes.contains("agents_manage"),
            c.scopes.contains("work_perform"),
            c.scopes.is_subset(&from.scopes),
            witness.takes_work.unwrap_or(true)
                && witness
                    .may_start
                    .is_some_and(|m| m.allowed && m.obstacles.is_empty()),
        ) {
            return Err(NOT_READY);
        }
        let run = self.witness(g, runtime_id, witness_id, run_id).await?;
        let (work, safe) = self.history(g).await?;
        let verified_cost = policy::cost(
            protocol == "guildNative",
            run.usage.spend_micros.is_some(),
            matches!(run.spend_source.as_deref(), Some("holder" | "reporter")),
            run.usage.spend_micros.unwrap_or_default(),
        );
        let mut capabilities: BTreeMap<String, String> = CAPABILITIES
            .into_iter()
            .map(|x| (x.to_owned(), "unknown".to_owned()))
            .collect();
        if verified_cost {
            capabilities.insert("cost".into(), "observed".into());
        }
        let mut blockers: Vec<String> = required
            .iter()
            .filter(|id| capabilities[*id] != "observed")
            .cloned()
            .collect();
        if let Some(gap) = unavailable().get(protocol.as_str()) {
            blockers.push(gap.blocker.into());
        }
        if !self.credentials_clear(&source).await? {
            blockers.push("credentials".into())
        }
        if !source.skills.is_empty() {
            blockers.push("skills".into())
        }
        if !source.resources.is_empty() {
            blockers.push("resources".into())
        }
        if !source.supports.is_empty() {
            blockers.push("supports".into())
        }
        if !safe || source.active_runs != 0 {
            blockers.push("externalEffects".into())
        }
        let ready = policy::prepare(
            protocol == "guildNative",
            source.native(self.agent),
            witness_id != self.agent,
            runtime.id == *runtime_id,
            blockers.is_empty(),
            safe,
            source.active_runs,
        );
        Ok(Registration {
            command: input.clone(),
            source: source.proof(),
            connection_revision: c.revision,
            source_connection_revision: from.revision,
            runtime_revision: runtime.revision,
            witness_revision: witness.revision,
            scopes: c.scopes.clone(),
            work,
            capabilities,
            evidence_work_id: run.work_item_id,
            spend_source: run.spend_source.filter(|_| protocol == "guildNative"),
            spend_micros: run.usage.spend_micros.filter(|_| verified_cost),
            state: if ready { "ready" } else { "blocked" }.into(),
            blockers,
        })
    }
    // verus-boundary 86d10a37f5505414be6022a95f03c24b05543fd0c996a47851470d419561194f Reload the journal with majority read concern. Store no request headers, credentials, work bodies or private sessions.
    async fn read(&self) -> Result<Ledger> {
        Ok(self
            .rows
            .clone_with_type::<Ledger>()
            .find_one(doc! {"_id":&self.id})
            .await?
            .unwrap_or_default())
    }
    // verus-boundary 9384639e8f6a99741671da6b4ec70699641633aca7bbac4e9ac5451f5f928ec7 Reserve one tenant and employee revision. Never send on a conflict or uncertain MongoDB acknowledgement.
    async fn commit(&self, v: &mut Ledger) -> Result<()> {
        let old = v.revision;
        v.revision += 1;
        let mut row = bson::serialize_to_document(v).map_err(|_| LOST)?;
        row.insert("_id", &self.id);
        if !crate::chart_policy::fits(bson::serialize_to_vec(&row).map_err(|_| LOST)?.len()) {
            return Err(BAD);
        }
        match self
            .rows
            .replace_one(doc! {"_id":&self.id,"revision":old}, row)
            .upsert(old == 0)
            .await
        {
            Ok(r) if r.modified_count == 1 || r.upserted_id.is_some() => Ok(()),
            Ok(_) => Err(STALE),
            Err(e) if store::duplicate_key(&e) => Err(STALE),
            Err(_) => Err(LOST),
        }
    }
    // verus-boundary ab053aca8052815907d1835fc4b1c306384d3c6364329054f684e92163eabd14 Reconcile only by observation of the same worker, an exact next binding revision and unchanged history through the move. Later claims must be proven separately. Neither an old key nor a lost response authorizes a resend.
    async fn reconcile(&self, g: &Guild<'_>, v: &mut Ledger) -> Result<()> {
        let before = v.registration.as_ref().ok_or(LOST)?;
        let BackendAction::Register {
            runtime_id,
            profile_version,
            ..
        } = &before.command.change
        else {
            return Err(LOST);
        };
        let Ok(all) = pages::<Connection>(g, &format!("{}/runtimes?limit=200", self.root)).await
        else {
            return Ok(());
        };
        let Ok(c) = self.connection(&all, runtime_id) else {
            return Ok(());
        };
        if c.revision != before.connection_revision
            || c.scopes != before.scopes
            || c.delivery_state != "healthy"
        {
            return Ok(());
        }
        let Ok(a) = self.employee(g, self.agent).await else {
            return Ok(());
        };
        let Ok((mut work, safe)) = self.history(g).await else {
            return Ok(());
        };
        let same = if work == before.work {
            safe && a.active_runs == 0
        } else {
            self.arrivals(g, &a, &before.work, &mut work).await.is_ok()
        };
        if !policy::confirmed(
            a.id == before.source.agent_id
                && a.external_id == before.source.external_id
                && a.access == before.source.access,
            same,
            &a.runtime_id == runtime_id
                && a.skills.is_empty()
                && a.resources.is_empty()
                && a.supports.is_empty(),
            before.source.revision,
            a.revision,
        ) {
            return Ok(());
        }
        if !staffing::published_profile(
            self.app,
            &self.account.issuer,
            self.org,
            self.ws,
            self.agent,
            *profile_version,
        )
        .await?
        {
            return Ok(());
        }
        g.verify_workspace(self.org, self.ws).await?;
        // A grant admitted before the move could have committed while Guild was responding.
        // Keep the original intent and receipts intact until both sides are clear.
        if !self.credentials_clear(&a).await? {
            return Ok(());
        }
        let command = v.pending.take().ok_or(LOST)?;
        v.moves.push(MoveReceipt {
            command,
            before: v.registration.take().ok_or(LOST)?,
            after: a.proof(),
            work,
            observed_at: identity::now() as i64,
        });
        self.commit(v).await
    }
    // verus-boundary fb4d050eaf7ada250ff1c206bd32607afa1764ea8714b5f40b7d0d4595583dde Re-probe an explicit registration before reserving a move. On replay an existing pending intent takes only the read-back path, even if the old binding remains visible.
    async fn apply(&self, v: &mut Ledger, input: BackendCommand) -> Result<()> {
        if input.subject != self.account.subject
            || input.issuer != self.account.issuer
            || !canonical_uuid(input.request_id.as_bytes())
        {
            return Err(STALE);
        }
        let g = self.personal().await?;
        if let Some(prev) = v
            .registrations
            .iter()
            .chain(v.moves.iter().map(|m| &m.command))
            .chain(v.checks.iter().map(|c| &c.command))
            .find(|c| c.request_id == input.request_id)
        {
            return if prev == &input { Ok(()) } else { Err(STALE) };
        }
        if v.pending.as_ref() == Some(&input) {
            return self.reconcile(&g, v).await;
        }
        let same_person = v
            .registration
            .as_ref()
            .is_some_and(|r| r.command.subject == input.subject);
        let needs_plan = matches!(input.change, BackendAction::Move { .. });
        if !policy::fresh(
            v.pending.is_some(),
            !needs_plan || v.registration.is_some(),
            !needs_plan || same_person,
            v.revision,
            input.expected_revision,
        ) {
            return Err(STALE);
        }
        match &input.change {
            BackendAction::VerifyWork { movement, work_id } => {
                let moved = v
                    .moves
                    .last()
                    .filter(|m| &m.command.request_id == movement)
                    .ok_or(STALE)?;
                let prior = v
                    .checks
                    .iter()
                    .rev()
                    .find(|check| check.command.change == input.change)
                    .map(|check| &check.observation)
                    .or_else(|| {
                        moved
                            .work
                            .iter()
                            .find(|w| &w.id == work_id)?
                            .arrival
                            .as_ref()
                    });
                let observation = self
                    .verify_work(&g, &moved.after, work_id, None, prior)
                    .await?;
                v.checks.push(CheckedWork {
                    command: input,
                    observation,
                });
                self.commit(v).await
            }
            BackendAction::Register { .. } => {
                let plan = self.inspect(&g, &input).await?;
                g.verify_workspace(self.org, self.ws).await?;
                v.registration = Some(plan);
                v.registrations.push(input);
                self.commit(v).await
            }
            BackendAction::Move {
                registration,
                source_revision,
            } => {
                let r = v.registration.as_ref().ok_or(STALE)?;
                if &r.command.request_id != registration
                    || r.state != "ready"
                    || r.source.revision != *source_revision
                    || self.inspect(&g, &r.command).await? != *r
                {
                    return Err(STALE);
                }
                let BackendAction::Register { runtime_id, .. } = &r.command.change else {
                    return Err(LOST);
                };
                let body = serde_json::to_vec(
                    &json!({"runtime_id":runtime_id,"external_id":r.source.external_id}),
                )
                .map_err(|_| BAD)?;
                let key = stable(&[
                    "move",
                    &input.issuer,
                    self.org,
                    self.ws,
                    self.agent,
                    &input.subject,
                    &input.request_id,
                ])?;
                let path = format!("{}/agents/{}/move", self.root, self.agent);
                let live = self.employee(&g, self.agent).await?;
                if live.proof() != r.source || live.active_runs != 0 {
                    return Err(STALE);
                }
                staffing::movable(self.app, self.account, self.org, self.ws, self.agent).await?;
                g.verify_workspace(self.org, self.ws).await?;
                if !self.credentials_clear(&live).await? {
                    return Err(STALE);
                }
                v.pending = Some(input);
                self.commit(v).await?;
                // Guild does not define If-Match for this POST. Even a 200 alone is not a binding proof.
                let _reply = g.send_json(Method::POST, &path, &key, &body, None).await;
                self.reconcile(&g, v).await
            }
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(read, update),
    components(schemas(
        BackendView,
        CheckedWork,
        WorkObservation,
        ProtocolGap,
        BackendCommand,
        BackendAction,
        BindingProof,
        Registration,
        MoveReceipt,
        Ledger,
        WorkProof
    ))
)]
pub(crate) struct BackendApi;
// verus-boundary d1c002ac1cd1929246cb97c41285e591ec288d473d8a286c240b2c3638f8e9ba Both routes share a bounded request body. No route accepts a provider origin, service credentials or a prompt.
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/backend",
            get(read).put(update),
        )
        .layer(axum::extract::DefaultBodyLimit::max(8192))
}
// verus-boundary 23bfb30558cbcb56d4a022494321f7bb3d79e7569feb4564422f2c15b19ab326 Resolve the immutable employee path from the authenticated administrator. A proxy may read local evidence but cannot trigger a Guild operation.
async fn handle(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    target: Target,
    command: Option<std::result::Result<Json<BackendCommand>, JsonRejection>>,
) -> Result<Json<BackendView>> {
    let (org, ws, agent) = target;
    let (account, _, _) = bound(app, headers, method, &org, CompanyAction::Manage).await?;
    if !guild::employee_ids(&ws, &agent) {
        return Err(MISSING);
    }
    let cx = Context {
        app,
        account: &account,
        org: &org,
        ws: &ws,
        agent: &agent,
        root: format!("/v1/workspaces/{ws}"),
        rows: app.store.durable_collection("employeeBackends"),
        id: key(&account.issuer, &org, &ws, &agent),
    };
    let mut ledger = cx.read().await?;
    if let Some(c) = command {
        cx.apply(&mut ledger, c.map_err(|_| BAD)?.0).await?
    }
    Ok(Json(BackendView {
        issuer: account.issuer,
        subject: account.subject,
        organization_id: org,
        workspace_id: ws,
        agent_id: agent,
        unavailable: unavailable(),
        ledger,
    }))
}
/// Return the local move journal and unresolved protocol requirements without contacting a runtime. A pending intent blocks dispatch until reconciled.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/backend",operation_id="getEmployeeBackend",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
 responses((status=200,body=BackendView),(status=401,description="Sign in"),(status=403,description="Requires manager authority, personal grant for changes"),(status=404,description="Unavailable"),(status=409,description="Changed or not transferable"),(status=422,description="Invalid registration"),(status=503,description="Unconfirmed, recover original request")))]
// verus-boundary 9d01461a3d18b6df709816e11302294cf39a96c04776b3f1db11f6b266751c53 Bind the exact authenticated path and method to the read contract.
async fn read(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
) -> Result<Json<BackendView>> {
    handle(&app, &headers, &Method::GET, target, None).await
}
/// Register a native target, confirm a move or check existing work after a move in person. verifyWork only reads Guild and records progress, authorization pauses, requests for changes, output shape and metering. No approval, resume, business acceptance or billing. A pending move reconciles without resending.
#[utoipa::path(put,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/backend",operation_id="updateEmployeeBackend",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),request_body=BackendCommand,
 responses((status=200,body=BackendView),(status=401,description="Sign in"),(status=403,description="Requires manager authority, personal grant for changes"),(status=404,description="Unavailable"),(status=409,description="Changed or not transferable"),(status=422,description="Invalid registration"),(status=503,description="Unconfirmed, recover original request")))]
// verus-boundary 3b289a6641ac843fa2ecfe99fce1341455daf540b006ae8b03b576de2f91cea1 Bind the exact authenticated path and method to the write contract.
async fn update(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
    payload: std::result::Result<Json<BackendCommand>, JsonRejection>,
) -> Result<Json<BackendView>> {
    handle(&app, &headers, &Method::PUT, target, Some(payload)).await
}

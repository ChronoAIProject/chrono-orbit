//! One durable company launch. Existing bindings, budget receipts and blueprint versions are read-only.
use super::*;
use crate::{
    guild::{Guild, WorkspacePlan},
    launch_policy as policy,
};
use axum::extract::rejection::JsonRejection;
use mongodb::bson;

const CHANGED: ApiError = ApiError(StatusCode::CONFLICT, "launch_conflict");
const INVALID: ApiError = ApiError(StatusCode::BAD_REQUEST, "invalid_launch");
const LOST: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "launch_unconfirmed");

#[derive(Clone, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct LaunchInput {
    issuer: String,
    subject: String,
    request_id: String,
    blueprint_version: i64,
    period: u32,
    budget_revision: i64,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) enum LaunchState {
    Draft,
    Accepted,
    AwaitingAuthorization,
    PendingVerification,
    Ready,
    Cancelled,
}

#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct LaunchStep {
    state: LaunchState,
    at: i64,
    stage: String,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct LaunchResource {
    key: String,
    label: String,
    initial: String,
    transitions: Vec<String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct FrozenPlan {
    namespace: String,
    resources: Vec<LaunchResource>,
    currency: String,
    company_limit: i64,
    available: i64,
}

#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Launch {
    organization_id: String,
    input: LaunchInput,
    plan: FrozenPlan,
    workspace_name: String,
    external_id: String,
    key_prefix: String,
    state: LaunchState,
    revision: i64,
    steps: Vec<LaunchStep>,
    sent: bool,
    #[serde(skip_serializing)]
    #[schema(ignore)]
    guild_body: String,
    workspace_id: Option<String>,
    instances: Vec<LaunchInstance>,
    first_task: Option<LaunchTask>,
}

#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct LaunchTask {
    id: String,
    instance_id: String,
    assigned_to: String,
    state: String,
}
#[derive(Clone, Deserialize, Serialize, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) struct LaunchInstance {
    id: String,
    object: String,
    state: String,
    workspace_id: String,
}

// Read-only projection of the published ledger and the opening and balance receipts.
#[derive(Deserialize)]
struct Blueprints {
    versions: Vec<Version>,
}
#[derive(Deserialize)]
struct Version {
    revision: i64,
    source: String,
    draft: Option<i64>,
    // A generated publication carries requirements that are not in its object graph.
    plan: Option<serde::de::IgnoredAny>,
    namespace: String,
    definition: Definition,
}
#[derive(Deserialize)]
struct Definition {
    objects: Vec<Object>,
}
#[derive(Deserialize)]
struct Object {
    key: String,
    label: String,
    initial: String,
    transitions: Vec<Transition>,
}
#[derive(Deserialize)]
struct Transition {
    key: String,
}
#[derive(Deserialize)]
struct Budget {
    revision: i64,
    receipts: Vec<Receipt>,
}
#[derive(Deserialize)]
struct Receipt {
    revision: i64,
    entry: Entry,
    balance: Balance,
}
#[derive(Deserialize)]
struct Entry {
    period: u32,
    command: Value,
}
#[derive(Deserialize)]
struct Balance {
    available: i64,
}

struct LaunchBook<'a> {
    app: &'a App,
    account: CompanyAccount,
    org: String,
    id: Document,
    company: Company,
    collection: Collection<Document>,
}

impl<'a> LaunchBook<'a> {
    // verus-boundary ecdb90b6ef9c19f847659ed7f836e5e8a1d61a2eab90451f5af1a598fa784129 Opens the launch ledger only after live management authorization and reading the exact existing company binding.
    async fn open(app: &'a App, headers: &HeaderMap, org: String, method: &Method) -> Result<Self> {
        let (account, _, company) =
            bound(app, headers, method, &org, CompanyAction::Manage).await?;
        let id = tenant(&account.issuer, &org);
        Ok(Self {
            app,
            account,
            org,
            id,
            company,
            collection: app.store.durable_collection("companyLaunches"),
        })
    }
    // verus-boundary 5af5134968ec823a95397c5df739af060409cfee79c638dc188d0c12b4e35393 Requires the same authenticated actor and valid immutable operation, version and budget period.
    fn input(
        &self,
        payload: std::result::Result<Json<LaunchInput>, JsonRejection>,
    ) -> Result<LaunchInput> {
        let Json(input) = payload.map_err(|_| INVALID)?;
        if !company_policy::same_account(
            input.issuer == self.account.issuer,
            input.subject == self.account.subject,
        ) {
            return Err(CHANGED);
        }
        if !canonical_uuid(input.request_id.as_bytes())
            || !policy::versions(input.blueprint_version, input.budget_revision, input.period)
        {
            return Err(INVALID);
        }
        Ok(input)
    }
    // verus-boundary 4cc8e5535a76e94a656c3383cd6a8bb37e5671209f52e848deaeb2cb6e6ce809 Reads an exact published revision and monthly budget for this tenant. No draft, estimate, mutable name or client-supplied balance is authoritative.
    async fn freeze(&self, input: &LaunchInput) -> Result<FrozenPlan> {
        let blue = self
            .app
            .store
            .durable_collection("orbitBlueprints")
            .clone_with_type::<Blueprints>()
            .find_one(doc! {"_id":{"issuer":&self.account.issuer,"organization":&self.org}})
            .await?
            .ok_or(CHANGED)?;
        let v = blue
            .versions
            .into_iter()
            .rev()
            .find(|v| v.draft.is_some())
            .ok_or(CHANGED)?;
        // #17's preview is transient and cannot certify that required services or
        // qualifications are available. Never silently discard these requirements.
        if !policy::resources_known(v.plan.is_some()) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "launch_resources_unverified",
            ));
        }
        let budget=self.app.store.durable_collection("companyBudgets").clone_with_type::<Budget>()
            .find_one(doc!{"_id":{"issuer":&self.account.issuer,"organizationId":&self.org,"period":i64::from(input.period)}}).await?.ok_or(CHANGED)?;
        let first = budget.receipts.first().ok_or(CHANGED)?;
        let last = budget.receipts.last().ok_or(CHANGED)?;
        let open = &first.entry.command;
        let currency = open.get("currency").and_then(Value::as_str).ok_or(LOST)?;
        let cap = open
            .pointer("/limits/company")
            .and_then(Value::as_i64)
            .ok_or(LOST)?;
        let available = last.balance.available;
        let exact = budget.revision == input.budget_revision
            && last.revision == budget.revision
            && first.entry.period == input.period
            && open["kind"] == "open";
        if !policy::freeze(
            v.draft.is_some(),
            v.source == "published",
            v.revision == input.blueprint_version,
            v.definition.objects.len(),
            exact,
            available,
            cap,
        ) {
            return Err(CHANGED);
        }
        let resources = v
            .definition
            .objects
            .into_iter()
            .map(|o| LaunchResource {
                key: o.key,
                label: o.label,
                initial: o.initial,
                transitions: o.transitions.into_iter().map(|t| t.key).collect(),
            })
            .collect();
        Ok(FrozenPlan {
            namespace: v.namespace,
            resources,
            currency: currency.into(),
            company_limit: cap,
            available,
        })
    }

    // verus-boundary 5dcb2719b8120324d6d61f4512f8293062ebdd9c0459067b37ebe5c6801d9ef4 Loads the majority committed launch receipt under the bound company's compound key.
    async fn read(&self) -> Result<Option<Launch>> {
        Ok(self
            .collection
            .clone_with_type::<Launch>()
            .find_one(doc! {"_id":&self.id})
            .await?)
    }
    // verus-boundary e8b778a7dfc15259d91591930b30761cf114aa1489d49e1c4e6d9b634e1a70aa Returns the original plan for the identical actor and payload only, including after a lost acknowledgement.
    async fn original(&self, input: &LaunchInput) -> Result<Launch> {
        let plan = self.read().await?.ok_or(MISSING)?;
        if plan.input != *input {
            return Err(CHANGED);
        }
        Ok(plan)
    }
    // verus-boundary 4ba384e04482a680ab7657ca9956944e8bcfb728c4ca35c8a32f9839e64687af Freezes the existing binding's name, authoritative blueprint and budget once. Duplicate inserts reconcile against the winning input.
    async fn draft(&self, input: LaunchInput) -> Result<Launch> {
        if let Some(existing) = self.read().await? {
            return if input == existing.input {
                Ok(existing)
            } else {
                Err(CHANGED)
            };
        }
        let plan = self.freeze(&input).await?;
        let mut receipt = Launch {
            organization_id: self.org.clone(),
            plan,
            workspace_name: self.company.name.chars().take(100).collect(),
            external_id: format!("orbit-{}-{}", self.org, input.request_id),
            key_prefix: format!("ORB{}", input.request_id[..7].to_ascii_uppercase()),
            input,
            state: LaunchState::Draft,
            revision: 0,
            steps: vec![],
            sent: false,
            guild_body: String::new(),
            workspace_id: None,
            instances: vec![],
            first_task: None,
        };
        // Guild's idempotency contract compares the body byte-for-byte.
        receipt.guild_body=serde_json::to_string(&json!({
            "owner":{"type":"organization","id":&self.org},"name":&receipt.workspace_name,
            "external_id":&receipt.external_id,"key_prefix":&receipt.key_prefix,"organization_access":"members"
        })).map_err(|_|LOST)?;
        receipt.record(LaunchState::Draft, "frozen");
        let mut row = bson::serialize_to_document(&receipt).map_err(|_| LOST)?;
        row.insert("_id", &self.id);
        row.insert("guildBody", &receipt.guild_body);
        if self.collection.insert_one(row).await.is_err() {
            return match self.original(&receipt.input).await {
                Err(ApiError(StatusCode::NOT_FOUND, _)) => Err(LOST),
                other => other,
            };
        }
        Ok(receipt)
    }

    // verus-boundary 12cbdfbd3561466fc03104d075b81a1ed779f0e9b4e92c44cd3866a7dc343639 Appends one step and its resulting state in the same journaled compare and swap. A lost response never authorizes sending an external request.
    async fn save(&self, receipt: &mut Launch, state: LaunchState, stage: &str) -> Result<bool> {
        let version = receipt.revision;
        receipt.record(state, stage);
        let mut row = bson::serialize_to_document(receipt).map_err(|_| LOST)?;
        row.insert("_id", &self.id);
        row.insert("guildBody", &receipt.guild_body);
        let write=self.collection.replace_one(doc!{"_id":&self.id,"revision":version,"input.requestId":&receipt.input.request_id},row).await.map_err(|_|LOST)?;
        if write.modified_count == 1 {
            return Ok(true);
        }
        *receipt = self.original(&receipt.input).await?;
        Ok(false)
    }

    // verus-boundary b14f00d81abd58ac4dd6ace396311fa42f8d7fe5d1472bb82fcd8e74cdb393ee Distinguishes missing personal authority from incomplete evidence and never marks a plan ready on a transport error.
    async fn suspend(&self, mut receipt: Launch, error: ApiError) -> Result<Launch> {
        let state = if matches!(error.0, StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED) {
            LaunchState::AwaitingAuthorization
        } else {
            LaunchState::PendingVerification
        };
        if state != receipt.state {
            self.save(&mut receipt, state, "workspaceCheck").await?;
        }
        Ok(receipt)
    }

    // verus-boundary 6bfbc836a5c6a1de06186e5e98a2a5567cb8582ce574354dbb011ef5191b6a32 Only the original administrator explicitly resumes. A prior intent is reconciled by external ID first. A repeat uses stored bytes and the same key within the guaranteed window.
    async fn confirm(&self, input: LaunchInput) -> Result<Launch> {
        use LaunchState::*;
        let mut row = self.original(&input).await?;
        // Confirmation is a person-only operation, even when replayed after completion.
        self.account.guild_grant()?;
        if !policy::mutable(
            row.input.subject == self.account.subject,
            row.state == Ready,
            row.state == Cancelled,
        ) {
            return Ok(row);
        }
        if row.plan != self.freeze(&input).await? {
            return Err(CHANGED);
        }
        if row.state == Draft && !self.save(&mut row, Accepted, "confirmed").await? {
            return Ok(row);
        }
        let guild = match Guild::personal(self.app, &self.account) {
            Ok(client) => client,
            Err(error) => return self.suspend(row, error).await,
        };
        let external = row.external_id.clone();
        let prefix = row.key_prefix.clone();
        let body = row.guild_body.clone();
        let plan = WorkspacePlan {
            org: &self.org,
            external: &external,
            prefix: &prefix,
            body: &body,
        };
        let found = match guild.find_workspace(&plan).await {
            Ok(id) => id,
            Err(error) => return self.suspend(row, error).await,
        };
        let mut attempts = row
            .steps
            .iter()
            .filter(|s| s.stage == "workspaceIntent")
            .map(|s| s.at);
        let first = attempts.next();
        let repeat = first.is_some_and(|time| {
            policy::can_recover(
                time,
                attempts.next_back().unwrap_or(time),
                identity::now() as i64,
            )
        });
        // A partial directory with no match returns an error before reaching this decision.
        let workspace = if policy::can_create(
            false,
            found.is_some(),
            row.sent && !repeat,
            row.workspace_id.is_some(),
        ) {
            row.sent = true;
            if !self
                .save(&mut row, PendingVerification, "workspaceIntent")
                .await?
            {
                return Ok(row);
            }
            match guild.create_workspace(&plan).await {
                Ok(id) => id,
                Err(error) => {
                    // Only a refusal of the POST itself permits immediate reauthorization.
                    if matches!(error.0, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                        row.sent = false;
                    }
                    return self.suspend(row, error).await;
                }
            }
        } else {
            let Some(id) = found else {
                return self.suspend(row, LOST).await;
            };
            if !row.sent || row.workspace_id.as_ref().is_some_and(|known| known != &id) {
                return self.suspend(row, LOST).await;
            }
            id
        };
        if row.workspace_id.is_none() {
            row.workspace_id = Some(workspace.clone());
            if !self.save(&mut row, Accepted, "workspaceVerified").await? {
                return Ok(row);
            }
        }
        let current = self.freeze(&input).await?;
        if self.account.role(&self.org).await? != "admin" {
            return Err(DENIED);
        }
        let instances: Vec<_> = current
            .resources
            .iter()
            .map(|definition| LaunchInstance {
                id: format!("{}/{}", input.request_id, definition.key),
                workspace_id: workspace.clone(),
                object: definition.key.clone(),
                state: definition.initial.clone(),
            })
            .collect();
        let first = instances.first().map(|r| LaunchTask {
            id: format!("{}/onboarding", input.request_id),
            instance_id: r.id.clone(),
            assigned_to: input.subject.clone(),
            state: "open".into(),
        });
        if !policy::ready(
            row.workspace_id.as_ref() == Some(&workspace),
            row.plan == current,
            row.plan.available == current.available,
            row.state == Cancelled,
            row.plan.resources.len(),
            instances.len(),
            first.is_some(),
        ) {
            return self.suspend(row, LOST).await;
        }
        if row.instances.is_empty() {
            row.instances = instances.clone();
            row.first_task = first;
            if !self.save(&mut row, Accepted, "resourcesInstalled").await? {
                return Ok(row);
            }
        }
        let mut installed = self.original(&input).await?;
        if installed.state == Cancelled || installed.state == Ready {
            return Ok(installed);
        }
        if installed.workspace_id.as_ref() != Some(&workspace)
            || installed.instances != instances
            || installed.first_task.as_ref().is_none_or(|t| {
                t.assigned_to != input.subject
                    || t.instance_id != instances[0].id
                    || t.state != "open"
            })
        {
            return Err(LOST);
        }
        self.save(&mut installed, Ready, "verified").await?;
        Ok(installed)
    }
}

impl Launch {
    // verus-boundary 163983b8c08ba4106e2e247d5757ce4e1140d35903efdb59974eb9e7eab929f7 Records the observed stage and UTC time with a monotonic revision, without persisting any credential.
    fn record(&mut self, state: LaunchState, stage: &str) {
        self.revision += 1;
        self.state = state;
        self.steps.push(LaunchStep {
            state,
            stage: stage.into(),
            at: identity::now() as i64,
        })
    }
}

/// Read the durable launch for this bound company. No external request is sent on behalf of the creator.
/// Requires current company administrator access. Proxies need matching personal account:read delegation.
#[utoipa::path(get,path="/api/v1/companies/{organization}/launch",operation_id="getCompanyLaunch",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path)),
    responses((status=200,body=Option<Launch>),(status=400,description="Invalid input"),(status=401,description="Sign in again"),
        (status=403,description="Admin or signed-in person required"),(status=404,description="Unavailable"),
        (status=409,description="Stale version or conflicting launch"),(status=503,description="Read the original receipt")))]
// verus-boundary 1111febd431ad22d231468836b9a89ad8aa6abc633a4f4506629beb16a367229 Read the durable launch for this bound company. No external request is sent on behalf of the creator.
pub(super) async fn get_launch(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
) -> Result<Json<Option<Launch>>> {
    let book = LaunchBook::open(&app, &headers, org, &Method::GET).await?;
    Ok(Json(book.read().await?))
}

/// Freeze a published blueprint and an existing budget by revision. This makes no Guild changes.
/// A generated plan without verified cost, qualifications and permissions returns 409 launch_resources_unverified.
/// Requires current company administrator access. Proxies need matching personal account:read delegation.
#[utoipa::path(put,path="/api/v1/companies/{organization}/launch",operation_id="draftCompanyLaunch",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path)), request_body=LaunchInput,
    responses((status=200,body=Launch),(status=400,description="Invalid input"),(status=401,description="Sign in again"),
        (status=403,description="Admin or signed-in person required"),(status=404,description="Unavailable"),
        (status=409,description="Stale version or conflicting launch"),(status=503,description="Read the original receipt")))]
// verus-boundary a491ca37c38e47fe46de3975e74a29a77481b3d5116c23a3b3b4d73efa2f727b Freeze a published blueprint and an existing budget by revision. This makes no Guild changes.
pub(super) async fn draft(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    payload: std::result::Result<Json<LaunchInput>, JsonRejection>,
) -> Result<Json<Launch>> {
    let book = LaunchBook::open(&app, &headers, org, &Method::PUT).await?;
    book.draft(book.input(payload)?).await.map(Json)
}

/// Confirm or resume a frozen plan as the original person. Delegation cannot prove person presence.
/// Requires current company administrator access. Proxies need matching personal account:read delegation.
#[utoipa::path(put,path="/api/v1/companies/{organization}/launch/confirm",operation_id="confirmCompanyLaunch",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path)), request_body=LaunchInput,
    responses((status=200,body=Launch),(status=400,description="Invalid input"),(status=401,description="Sign in again"),
        (status=403,description="Admin or signed-in person required"),(status=404,description="Unavailable"),
        (status=409,description="Stale version or conflicting launch"),(status=503,description="Read the original receipt")))]
// verus-boundary 8031f37548ca1bd79bc1db0df1c8b9476f32e9663a583957b6b64bf371df61bd Confirm or resume a frozen plan as the original person. Delegation cannot prove person presence.
pub(super) async fn confirm(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    payload: std::result::Result<Json<LaunchInput>, JsonRejection>,
) -> Result<Json<Launch>> {
    let book = LaunchBook::open(&app, &headers, org, &Method::PUT).await?;
    book.confirm(book.input(payload)?).await.map(Json)
}

/// Cancel before opening. Preserve the existing company, users, Guild workspace and any uncertain dispatch.
/// Requires current company administrator access. Proxies need matching personal account:read delegation.
#[utoipa::path(put,path="/api/v1/companies/{organization}/launch/cancel",operation_id="cancelCompanyLaunch",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path)), request_body=LaunchInput,
    responses((status=200,body=Launch),(status=400,description="Invalid input"),(status=401,description="Sign in again"),
        (status=403,description="Admin or signed-in person required"),(status=404,description="Unavailable"),
        (status=409,description="Stale version or conflicting launch"),(status=503,description="Read the original receipt")))]
// verus-boundary 4b2147195d7501d7b1bafdb3c60b16638af6896bca4d333a1fa678800b46cf4f Cancel before opening. Preserve the existing company, users, Guild workspace and any uncertain dispatch.
pub(super) async fn cancel(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    payload: std::result::Result<Json<LaunchInput>, JsonRejection>,
) -> Result<Json<Launch>> {
    let book = LaunchBook::open(&app, &headers, org, &Method::PUT).await?;
    let input = book.input(payload)?;
    let mut row = book.original(&input).await?;
    if row.state == LaunchState::Ready {
        return Err(CHANGED);
    }
    if row.state != LaunchState::Cancelled
        && !book
            .save(&mut row, LaunchState::Cancelled, "cancelled")
            .await?
        && row.state != LaunchState::Cancelled
    {
        return Err(CHANGED);
    }
    Ok(Json(row))
}

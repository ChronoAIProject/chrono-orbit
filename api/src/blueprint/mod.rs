mod decision;
use decision::*;
mod ballot;
mod controls;
#[cfg(test)]
#[path = "../../tests/blueprint_decisions.rs"]
pub(crate) mod decision_tests;
use controls::*;
pub(crate) use controls::{DutyFacts, DutyNeed};
#[cfg(test)]
#[path = "../../tests/blueprint_controls.rs"]
pub(crate) mod controls_tests;
mod governance;
use governance::*;
mod desk;
#[cfg(test)]
#[path = "../../tests/blueprint_governance.rs"]
pub(crate) mod governance_tests;
use desk::*;
#[cfg(test)]
#[path = "../../tests/blueprint_desk.rs"]
mod desk_tests;
mod dispatch;
mod editorial;
mod sales;
use editorial::*;
pub(crate) use sales::Signatories;
use sales::*;
#[cfg(test)]
#[path = "../../tests/blueprint_consulting.rs"]
pub(crate) mod consulting_tests;
#[cfg(test)]
pub(crate) use sales::PROJECT_TEST_TIME as ENGAGEMENT_AT;
mod market;
#[cfg(test)]
#[path = "../../tests/blueprint_sales.rs"]
mod sales_tests;
use market::*;
mod effect;
#[cfg(test)]
#[path = "../../tests/blueprint_market.rs"]
mod market_tests;
use crate::budget::EffectFunding;
use effect::*;
mod accounting;
#[cfg(test)]
#[path = "../../tests/blueprint_effects.rs"]
pub(crate) mod effect_tests;
mod execution;
mod flow;
#[cfg(test)]
#[path = "../../tests/blueprint_flows.rs"]
mod flow_tests;
mod improvement;
use improvement::*;
#[cfg(test)]
#[path = "../../tests/blueprint_improvement.rs"]
pub(crate) mod improvement_tests;
mod model;
mod planning;
mod policy;
pub(crate) use policy::{effect_proof, journal_round};
mod preview;
mod reporting;
use reporting::*;
#[cfg(test)]
#[path = "../../tests/blueprint_reporting.rs"]
pub(crate) mod reporting_tests;
mod settlement;
mod storage;
use settlement::*;
#[cfg(test)]
#[path = "../../tests/blueprint_settlement.rs"]
pub(crate) mod settlement_tests;
pub(crate) use accounting::Deferral;
use accounting::*;
#[cfg(test)]
#[path = "../../tests/blueprint_accounting.rs"]
pub(crate) mod accounting_tests;
mod strategy;
use strategy::*;
pub(crate) use strategy::{capacity_basis, CapacityBasis};
#[cfg(test)]
#[path = "../../tests/blueprint_strategy.rs"]
pub(crate) mod strategy_tests;
mod timers;
mod upgrade;
mod work;
use work::*;
pub(crate) use work::{ObservedDispatch, ReviewedWork};
mod workspace;
use upgrade::*;
#[cfg(test)]
#[path = "../../tests/blueprint_upgrades.rs"]
mod upgrade_tests;

/// Inputs fixed by a company operation before its independent reviewer answers.
pub(crate) struct ApprovalCheck<'a> {
    pub run: &'a str,
    pub subject: &'a str,
    pub key: &'a str,
    pub brief: &'a str,
    pub action: &'a str,
    pub amount: i64,
}
// verus-boundary 8017795b397d684d2cb49452d4b56c3ad28febe8b2097e1683dd8c3d67f64100 Read the tenant's decision journal and require the approving actor to be a current signer on this exact request, including the amount, purpose and immutable evidence digest.
pub(crate) async fn procurement_approval(
    app: &App,
    m: &CompanyMember,
    q: ApprovalCheck<'_>,
) -> crate::Result<i64> {
    let w = ledger(app, m)
        .load()
        .await
        .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "decision_unconfirmed"))?;
    let f = &w.workflows;
    let r = f.runs.iter().find(|r| r.id == q.run).ok_or(crate::DENIED)?;
    let at = crate::identity::now();
    if !crate::procurement_policy::approved(
        q.subject != m.subject,
        r.result == Some(true) && r.permitted(&f.versions, at) && w.send_allowed(r, at),
        r.author == q.subject && r.key == q.key,
        r.input.amount_minor == q.amount as u64
            && r.input.values.len() == 1
            && r.input.values.get("brief").is_some_and(|s| s == q.brief)
            && r.input.facts.is_empty(),
        r.decisions.iter().any(|d| {
            d.binding.action == q.action
                && d.answers
                    .iter()
                    .any(|a| a.subject == m.subject && a.approved)
        }),
        !f.effects.iter().any(|e| e.binding.run == r.id),
    ) {
        return Err(crate::DENIED);
    }
    Ok(w.revision)
}

use crate::{
    companies::{self, CompanyAction, CompanyMember},
    ApiError, App,
};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
pub(crate) use dispatch::{
    pending_dispatches, record_dispatch, Dispatch, DispatchReport, DispatchState,
};
use execution::*;
use flow::*;
use model::*;
use planning::*;
use preview::{Preview, Scenario};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
pub(crate) use storage::guard_revision;
use storage::Ledger;
mod incident;
mod integrity;
mod lifecycle;
mod privacy;
mod private;
mod regulated;
pub(crate) use regulated::service_job;
use regulated::*;
#[cfg(test)]
#[path = "../../tests/blueprint_regulated.rs"]
pub(crate) mod regulated_tests;
use lifecycle::*;
pub(crate) use lifecycle::{admit_new, guard_operating};
pub(crate) use policy::revision_guard;
#[cfg(test)]
#[path = "../../tests/blueprint_lifecycle.rs"]
pub(crate) mod lifecycle_tests;
use incident::*;
#[cfg(test)]
#[path = "../../tests/blueprint_incident.rs"]
pub(crate) mod incident_tests;
mod quality;
use quality::*;
#[cfg(test)]
#[path = "../../tests/blueprint_quality.rs"]
pub(crate) mod quality_tests;
use privacy::*;
#[cfg(test)]
#[path = "../../tests/blueprint_privacy.rs"]
pub(crate) mod privacy_tests;
use integrity::*;
#[cfg(test)]
#[path = "../../tests/blueprint_integrity.rs"]
pub(crate) mod integrity_tests;
pub(crate) use timers::with_clock;
use timers::*;
use utoipa::OpenApi;
pub(crate) use workspace::Receipt;
use workspace::*;

#[derive(Debug)]
enum Failure {
    Auth(ApiError),
    Invalid(Vec<Problem>),
    Conflict(&'static str),
    Missing,
    Unavailable,
    Capacity,
}

type Outcome<T> = Result<T, Failure>;

impl From<mongodb::error::Error> for Failure {
    // verus-boundary 9647911c43ecbb240c93a4b9628d6b3ac8bb29ed81faf87b0de835f9381e9022 mechanical: maps MongoDB errors to the unavailable HTTP result without disclosing driver details.
    fn from(_: mongodb::error::Error) -> Self {
        Self::Unavailable
    }
}

impl IntoResponse for Failure {
    // verus-boundary 8d17a350d6aa0b694809315703c8ace33fc306e9a72b1122bd663ed15e07d3c8 mechanical: serializes typed failures, status codes and JSON pointer diagnostics through Axum.
    fn into_response(self) -> Response {
        match self {
            Self::Auth(error) => error.into_response(),
            Self::Invalid(problems) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "error": "invalid_blueprint", "problems": problems
                })),
            )
                .into_response(),
            Self::Conflict(code) => ApiError(StatusCode::CONFLICT, code).into_response(),
            Self::Missing => crate::MISSING.into_response(),
            Self::Unavailable => {
                ApiError(StatusCode::SERVICE_UNAVAILABLE, "blueprint_unavailable").into_response()
            }
            Self::Capacity => {
                ApiError(StatusCode::PAYLOAD_TOO_LARGE, "blueprint_capacity").into_response()
            }
        }
    }
}

// verus-boundary e92785f16b03ae92a068623ea63b4ed247ef10607b7575d724fd04a50386b5d1 mechanical: mounts the blueprint Axum operations with their request body limit.
pub fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/blueprint/editorial",
            get(editorial_read).post(editorial_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/software",
            post(software_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/software/{order}",
            get(software_read),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/support",
            post(support_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/support/{order}",
            get(customer_read),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/sales",
            post(sales_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint",
            get(read).post(commit),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/governance",
            get(governance_read).post(governance_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/controls",
            get(control_read).post(control_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/privacy",
            get(privacy_read).post(privacy_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/quality",
            get(quality_read).post(quality_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/incident",
            get(incident_read).post(incident_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/lifecycle",
            get(lifecycle_read).post(lifecycle_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/lifecycle/relationship",
            get(relationship),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/consulting",
            get(consulting_read).post(consulting_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/regulated",
            get(regulated_read).post(regulated_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/integrity",
            get(integrity_read).post(integrity_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/improvement",
            get(improvement_read).post(improvement_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/improvement/preview",
            post(improvement_preview),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/reporting",
            get(reporting_read).post(reporting_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/reporting/preview",
            post(reporting_preview),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/reporting/consolidation",
            get(consolidation),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/settlements",
            get(settlement_read).post(settlement_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/accounting",
            get(accounting_read).post(accounting_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/strategy",
            get(strategy_read).post(strategy_write),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/strategy/preview",
            post(strategy_preview),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/desk",
            get(read_desk),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/preview",
            post(preview),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/operations/{key}",
            get(receipt),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/plans/{id}",
            get(plan_work),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/flows/preview",
            post(preview_flow),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/upgrades/preview",
            post(preview_upgrade),
        )
        .layer(DefaultBodyLimit::max(128 * 1024))
}

// verus-boundary 8688e7e648647594dad887d53739e9ff26a050696509e64643df249b8eb2462b mechanical: projects the authenticated company member into the MongoDB read and write scope.
fn ledger<'a>(a: &'a App, member: &'a CompanyMember) -> Ledger<'a> {
    Ledger {
        store: &a.store,
        issuer: &member.issuer,
        organization: &member.organization_id,
        author: &member.subject,
    }
}

// verus-boundary 1d07bc3f80bce0348708c26a625e43cf63886fef80826cfb96db58b28f308fff mechanical: decodes HTTP content type and JSON bytes while retaining nested graph error locations.
fn parse<T: DeserializeOwned>(headers: &HeaderMap, bytes: &Bytes) -> Outcome<T> {
    if !headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
    {
        return Err(Failure::Auth(ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "expected_json",
        )));
    }
    let data: Value =
        serde_json::from_slice(bytes).map_err(|_| Failure::Auth(crate::invalid("invalid_json")))?;
    // Internally tagged command enums buffer their payload. Decode the nested graph
    // separately to retain the precise array index of a bad rule.
    if let Some(graph) = data.pointer("/change/definition") {
        decode::<Definition>(graph, "/change/definition")?;
    }
    if let Some(graph) = data.pointer("/change/action/graph") {
        decode::<FlowGraph>(graph, "/change/action/graph")?;
    }
    if let Some(definition) = data.pointer("/change/action/definition") {
        decode::<Definition>(definition, "/change/action/definition")?;
    }
    decode(&data, "")
}

// verus-boundary c77533d23eae365e1194c30826eae8964590c74e40cb0bc39889b1898fec3c83 mechanical: maps serde_path_to_error segments into escaped JSON pointers.
fn decode<T: DeserializeOwned>(data: &Value, prefix: &str) -> Outcome<T> {
    serde_path_to_error::deserialize(data).map_err(|error| {
        let mut pointer = prefix.to_owned();
        for segment in error.path() {
            let component = match segment {
                serde_path_to_error::Segment::Seq { index } => index.to_string(),
                serde_path_to_error::Segment::Map { key } => key.clone(),
                _ => continue,
            };
            pointer.push('/');
            pointer.push_str(&component.replace('~', "~0").replace('/', "~1"));
        }
        Failure::Invalid(vec![issue(pointer, "invalid_schema")])
    })
}

/// Read a bound company's definitions, instances and views as administrator. Proxy calls require personal account:read delegation.
#[utoipa::path(get, path="/api/v1/companies/{organization}/blueprint", operation_id="getOrbitBlueprint",
    params(("organization"=String, Path, description="NyxID organization UUID")),
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    responses((status=200,description="Versions, published revision, instances and derived views",body=BlueprintSnapshot),
        (status=401,description="Sign in required"),(status=403,description="Administrator required"),(status=404,description="Company unavailable")))]
// verus-boundary a200fd2a292cfbb6aacc9e2c5899803e0e07b17ce66169549aae1e447a7ab1f7 mechanical: requests live company authorization and renders the MongoDB workspace snapshot.
async fn read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
) -> Outcome<Json<BlueprintSnapshot>> {
    let member = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let workspace = ledger(&a, &member).load().await?;
    Ok(Json(workspace.snapshot(&member.subject)))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DeskQuery {
    after: Option<String>,
}

/// Read a fresh view filtered for this member. Management data is never returned to other roles.
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/desk",operation_id="getOrbitDesk",
    params(("organization"=String, Path, description="Bound organization UUID"),("after"=Option<String>, Query, description="Browser only. Wait for one change to this visible snapshot, using its cursor. Requires change streams. Proxies omit this parameter.")),
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    responses((status=200,body=DeskSnapshot),(status=400,description="Invalid cursor or proxy wait"),(status=401,description="Sign in"),(status=403,description="Access ended"),(status=404,description="Not a member"),(status=409,description="Account changed"),(status=503,description="Access or data unconfirmed")))]
// verus-boundary ba150ffcfa14ea0fa73d8d15aa716e31d8d5a06c8388c0718e662777f947cc52 Checks organization membership and serializes the filtered MongoDB view with cache storage disabled.
async fn read_desk(
    State(a): State<App>,
    Path(org): Path<String>,
    axum::extract::Query(q): axum::extract::Query<DeskQuery>,
    h: HeaderMap,
) -> Outcome<Json<DeskSnapshot>> {
    let m = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Read)
        .await
        .map_err(Failure::Auth)?;
    if let Some(after) = q.after {
        if !policy::readable_job(h.contains_key("x-nyxid-identity-token"), true) {
            return Err(Failure::Auth(crate::invalid("immediate_read_required")));
        }
        return desk::changed(&a, &m, &h, &after).await.map(Json);
    }
    let w = ledger(&a, &m).load().await?;
    Ok(Json(w.desk_snapshot(
        m.issuer,
        m.organization_id,
        m.subject,
        m.role,
        crate::identity::now(),
    )))
}

// verus-boundary 4771ffaa4d6ed16b67904b08fdd5a6319ab4b0d83b9a7daf26493d590a41cec7 Extracts the single header and supplies the byte shape to policy::operation_key.
fn request_key(h: &HeaderMap) -> Outcome<&str> {
    let mut keys = h.get_all("idempotency-key").iter();
    keys.next()
        .and_then(|v| v.to_str().ok())
        .filter(|v| {
            policy::operation_key(
                keys.next().is_none(),
                v.len(),
                v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            )
        })
        .ok_or_else(|| Failure::Auth(crate::invalid("invalid_idempotency_key")))
}

/// Commit one revision as administrator. Proxy calls require personal account:read delegation.
#[utoipa::path(post, path="/api/v1/companies/{organization}/blueprint", operation_id="commitOrbitBlueprint",
    params(("organization"=String, Path, description="NyxID organization UUID"),("Idempotency-Key"=String, Header, description="Stable key for the same command and actor")),
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])), request_body=Command,
    responses((status=200,description="Committed revision or original receipt",body=Receipt),
        (status=401,description="Sign in required"),(status=403,description="Administrator required"),(status=404,description="Company or version unavailable"),
        (status=409,description="Revision or key conflict"),(status=422,description="Invalid input with JSON pointers"),(status=503,description="Reconcile by original key")))]
// verus-boundary 81f8f0d7cda22a9dfb2324366ae7bf0b723dcf83105bf4f9da7b63c146c95f43 Reads the idempotency header for policy::operation_key and forwards the typed command after company authorization.
async fn commit(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let member = companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let key = request_key(&h)?;
    let command: Command = parse(&h, &bytes)?;
    ledger(&a, &member).commit(key, command).await.map(Json)
}

/// Recover the original administrator's result. Proxy calls require personal account:read delegation.
#[utoipa::path(get, path="/api/v1/companies/{organization}/blueprint/operations/{key}", operation_id="getOrbitBlueprintReceipt",
    params(("organization"=String, Path, description="NyxID organization UUID"),("key"=String, Path, description="Original Idempotency-Key")),
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    responses((status=200,description="Original actor's committed receipt",body=Receipt),
        (status=401,description="Sign in required"),(status=403,description="Administrator required"),(status=404,description="No observed receipt")))]
// verus-boundary 889658802825214c6b8c80de54f55a51fb208404dc4f6878115086bb6773d556 mechanical: requests a scoped operation lookup after live company authorization and serializes its receipt.
async fn receipt(
    State(a): State<App>,
    Path((org, key)): Path<(String, String)>,
    h: HeaderMap,
) -> Outcome<Json<Receipt>> {
    let member = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let workspace = ledger(&a, &member).load().await?;
    let operation = workspace
        .operation(&member.subject, &key)
        .ok_or(Failure::Missing)?;
    Ok(Json(operation.receipt.clone()))
}

/// Simulate synthetic data as administrator. Proxy calls require personal account:read delegation.
#[utoipa::path(post, path="/api/v1/companies/{organization}/blueprint/preview", operation_id="previewOrbitBlueprint",
    params(("organization"=String, Path, description="NyxID organization UUID")), security(("NyxIDProxy"=[]), ("BrowserSession"=[])),request_body=Scenario,
    responses((status=200,description="Deterministic synthetic trace. No business writes.",body=Preview),
        (status=401,description="Sign in required"),(status=403,description="Administrator required"),(status=422,description="Invalid sample or graph")))]
// verus-boundary 4f1cd8f30e1d51aeabd8bd294650daa77041cea40f06fc5d0b507cbd069cfa55 mechanical: passes authenticated JSON to the isolated simulator and serializes its result.
async fn preview(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Preview>> {
    companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    preview::simulate(parse(&h, &bytes)?).map(Json)
}

#[derive(serde::Deserialize)]
struct PlanQuery {
    wait: Option<bool>,
}

/// Read the requesting administrator's job. wait=true waits once for completion or browser session end.
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/plans/{id}",operation_id="getOrbitPlan",
 params(("organization"=String, Path, description="Bound organization UUID"),("id"=i64,Path,description="requestPlan receipt revision"),("wait"=Option<bool>,Query,description="Wait once up to 90s for completion")),
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=PlanWork),(status=401,description="Personal sign-in required"),(status=403,description="Administrator required"),(status=404,description="No visible request"),(status=503,description="Wait unavailable. Keep the request number.")))]
// verus-boundary 2f5d1e6a93fcd9cfeafeef343fa81ba695644f9a5c63d597950f7152adcbc94f Races the authenticated browser invalidation signal with the scoped wait allowed by policy::readable_job. Rechecks Manage and same_account after the wait before reading the result.
async fn plan_work(
    State(a): State<App>,
    Path((org, id)): Path<(String, i64)>,
    axum::extract::Query(query): axum::extract::Query<PlanQuery>,
    h: HeaderMap,
) -> Outcome<Json<PlanWork>> {
    let member = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let scope = ledger(&a, &member);
    // A proxy assertion is single use. Its caller can fetch the same work without waiting.
    let wait = query.wait == Some(true);
    if !policy::readable_job(h.contains_key("x-nyxid-identity-token"), wait) {
        return Err(Failure::Auth(crate::invalid("immediate_read_required")));
    }
    if wait {
        // Watch the exact session before waiting for a draft. A logout doesn't
        // modify the blueprint, and a proxy assertion cannot be reused here.
        let end = crate::auth::browser_invalidation(&a, &h)
            .await
            .map_err(Failure::Auth)?;
        tokio::select! {
            biased;
            error = end => return Err(Failure::Auth(error)),
            ready = scope.wait_once(id) => ready?,
        }
        let current = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Manage)
            .await
            .map_err(Failure::Auth)?;
        if !crate::company_policy::same_account(
            current.issuer == member.issuer,
            current.subject == member.subject,
        ) {
            return Err(Failure::Conflict("account_changed"));
        }
    }
    scope.load().await?.work(&member.subject, id).map(Json)
}

/// Simulate a graph against pinned company dependencies. Never dispatches or writes a run.
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/flows/preview",operation_id="previewOrbitFlow",
 params(("organization"=String, Path, description="Bound organization UUID")),
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=FlowSample,
 responses((status=200,body=FlowRun),(status=401,description="Sign in required"),(status=403,description="Administrator required"),(status=409,description="Unexpected event"),(status=422,description="Invalid graph")))]
// verus-boundary ec56e4b20487a8e8123177f260aaa664f41717a198b7a819c703ba708d8d699e mechanical: authorizes a company administrator and renders an in-memory simulation using the tenant's pinned dependencies.
async fn preview_flow(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<FlowRun>> {
    let member = companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let input = parse(&h, &bytes)?;
    ledger(&a, &member)
        .load()
        .await?
        .workflows
        .simulate_flow(input)
        .map(Json)
}

/// Compare the template ancestor, local publication and imported target with a complete instance inventory.
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/upgrades/preview",operation_id="previewOrbitUpgrade",
 params(("organization"=String, Path, description="Bound organization UUID")),
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=UpgradePlan,
 responses((status=200,body=UpgradeReport),(status=401,description="Sign in required"),(status=403,description="Administrator required"),(status=409,description="Unknown ancestry"),(status=422,description="Invalid plan")))]
// verus-boundary 56d3af85ad3e83f2495f02ba7ba8359219d576f82ef873809d0385623f6fd5d2 mechanical: authenticates an administrator and serializes a tenant-scoped read-only upgrade report.
async fn preview_upgrade(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<UpgradeReport>> {
    let m = companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let plan = parse(&h, &bytes)?;
    ledger(&a, &m).load().await?.upgrade_report(&plan).map(Json)
}

#[derive(OpenApi)]
#[openapi(paths(read,editorial_read,editorial_write,sales_write,software_read,software_write,support_write,customer_read,regulated_read,regulated_write,consulting_read,consulting_write,relationship,lifecycle_read,lifecycle_write,incident_read,incident_write,quality_read,quality_write,privacy_read,privacy_write,integrity_read,integrity_write,improvement_read,improvement_write,improvement_preview,reporting_read,reporting_write,reporting_preview,consolidation,settlement_read,settlement_write,accounting_read,accounting_write, strategy_read,strategy_write,strategy_preview,control_read,control_write,governance_read,governance_write, read_desk, commit, receipt, preview, plan_work,preview_flow,preview_upgrade), components(schemas(
    TemplateAction,TemplateBook,Origin,Retirement,UpgradePlan,Choice,Disposition,Phase,UpgradeJob,UpgradeReport,Difference,MemberRow,UpgradeProblem,
    PrivacyCommand,PrivacyView,PrivacyAction,DataClass,Location,DataInput,CopyImage,UseLicense,PrivacyEvent,DataAccess,
    QualityCommand,QualityView,QualityAction,QualityTarget,TestPlan,Probe,Measured,Comparison,TrialCharge,QualityRun,Scoring,QualityPin,QualityClass,
    IncidentCommand,IncidentView,IncidentAction,Damage,IncidentLine,IncidentRow,IncidentPlan,ResponseEvent,
    LifecycleCommand,LifecycleView,LifecycleAction,OperatingMode,CompanyDirective,Succession,ExitItem,ExitClass,StateRecord,Inheritance,ExitBlocker,
    ConsultingCommand,ConsultingView,ConsultingStep,ConsultingProject,ConsultingNote,ConsultingTime,ConsultingPlan,ConsultingException,ConsultingMethod,ConsultingTransfer,ConsultingProof,
    RegulatedCommand,RegulatedView,RegulatedAction,RegionalRule,Professional,Accreditation,RegionalEdition,ServiceCase,RegulatedEvent,RegulatedStep,ServiceRecord,ServiceReceipt,RegulatedRequest,
    IntegrityCommand,IntegrityView,IntegrityAction,ConfidentialConcern,ConcernFinding,ControlRisk,RiskRow,RiskDecision,RiskAssessment,AuditResult,AuditSample,RiskNote,ObligationInput,ConcernKind,RiskTreatment,RiskState,
    Cadence,MetricVerdict,Learning,ImprovementAction,RevenueEvent,SampleWindow,MeasureRule,RevenueGoal,Measure,TrialOrder,TrialOutcome,Experiment,Improvement,TrialStatus,ImprovementView,ImprovementCommand,
    Intercompany,ReportCommand,CashScenario,CashFlow,Stress,Closure,MonthlyReport,Financials,AccountTrace,ReportView,GroupReport,
    ChargeCodes,ChargeKind,PayOrder,BankRoute,BankLine,BankKind,Movement,SettlementBook,SettlementView,SettlementAction,SettlementCommand,StatementInput,DueItem,PaymentReview,StatementComparison,
    FiscalJournal,JournalSettings,JournalChart,JournalStamp,ClosedMonth,Voucher,JournalLine,JournalInput,JournalEvent,JournalCommand,JournalAction,TrialLine,Deferral,AccountingView,
    AnnualPlan,TargetGoal,MetricReading,Investment,Allocation,GoalTotal,PlanEdition,PlanEvaluation,PlanSubmission,StrategyView,
    ControlPlan,DutyChoice,DutyRule,DutyGrant,DutyRole,DutyNeed,DutyFacts,BusinessObject,ControlAction,ControlCommand,ControlView,DutyCase,DutyStep,DispositionStage,ControlBook,StopTarget,StopOrder,Emergency,Recovery,Exposure,Obligation,
    Level,Limit,BallotChoice,Holding,Assembly,Procedure,Article,Charter,Governance,Edition,Motion,Elector,ProxyVote,Ballot,Count,Minute,Resolution,ExecutionTask,Proposal,GovernanceAction,GovernanceCommand,GovernanceView,
    DeskRequest,DeskSnapshot,DeskBook,DeskLayout,Panel,Agenda,Assignment,FollowUp,InboxNote,DeskReview,Activity,ActivityStep,
    SoftwareView,SoftwareChange,SoftwareStep,Rollout,BuildPlan,ReleaseBaseline,BuildCheck,ReleaseMark,ReleaseIncident,HealthSample,RolloutPhase,AvailableBuild,ServiceCredit,ReleaseNotice,
    ServiceStatus,ServiceStep,ServicePeriod,ServiceEvent,CycleTerms,AccessState,
    DeliveryBook,DeliveryStep,MilestoneItem,Booking,QualityCheck,CustomerResponse,Handover,
    SourceEntry,Finding,EvidenceCheck,PitchKind,Pitch,EditorialBrief,SourceCounts,
    EditorialCopy,Manuscript,CopyReview,CopyVerdict,SlotRecord,SlotKind,EditorialNote,
    PostKind,PostScope,PostPermit,PostRevocation,SandboxResponse,SandboxPost,PostLookup,
    TimingTest,SlotPair,AudienceSample,WindowRead,SampleTiming,ReaderTouch,TouchInput,TouchKind,TouchAction,EditorialLesson,LessonCourse,WindowDue,PairResult,
    EditorialCommand,EditorialAction,EditorialView,EditorialBook,Channel,Stamp,Guide,Shift,Roster,Manual,
    SupportCommand,SupportAction,SupportCase,SupportView,CustomerThread,CustomerMessage,SupportRound,Remedy,Confirmation,Escalation,Lesson,Conversation,Priority,RootCause,DutyCalendar,SupportChannel,Contact,RefundCheck,
    SalesCommand,SalesAction,SalesBook,RateCard,ProductRate,ChargeMode,QuoteLine,QuoteTerms,QuoteKind,QuoteRecord,LinePrice,OrderRecord,SignatureProof,
    MarketAction,MarketBook,MarketStamp,Customer,Acquisition,ConsentRecord,LeadStage,LeadStep,Separation,Outreach,Purpose,MessageState,Funnel,CreditShare,
    EffectRequest,EffectFunding,EffectPhase,Provider,EffectStep,EffectIntent,Attempt,EffectProof,
    DecisionTable,DecisionRow,Predicate,FactTest,Verdict,Seat,Delegation,DecisionBinding,DecisionAnswer,DecisionStatus,DecisionRecord,DecisionReply,
    FlowSample,SampleEvent,FlowBook,FlowVersion,FlowGraph,FlowNode,FlowAction,FlowInput,Limits,Action,Branch,Trigger,JoinMode,
    Calendar,Schedule,FlowRun,Frame,Vote,Trace,Signal,DispatchReport,DispatchState,
    WorkRequest,WorkBinding,WorkArtifact,WorkSource,
    PlanRequest, PlanMode, Goal, Outline, GeneratedPlan, PlanUsage, PlanJob, PlanWork,
    Command, Change, Definition, BlueprintObject, Field, FieldType, Edge, View, Node, Condition, Transition,
    RecordInput, Link, Version, Instance, Step, Receipt, Scenario, Preview, Problem, BlueprintSnapshot, BlueprintView, BlueprintRow
)), servers((url="/")))]
pub(crate) struct BlueprintApi;

#[cfg(test)]
#[path = "../../tests/blueprint.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "../../tests/blueprint_plans.rs"]
pub(crate) mod plan_tests;

/// Current, explicitly activated industry records from the authenticated tenant.
/// Never copy unrelated fields from other customers' records into the plant journal.
pub(crate) struct FacilityRecord {
    pub object: String,
    pub credential_type: Option<String>,
    pub version: i64,
    pub revision: i64,
    pub approver: String,
    pub values: std::collections::BTreeMap<String, Value>,
}
pub(crate) struct FacilityRecords(Workspace);
// verus-boundary cec4c682a8e10e722ae8a514d76329f3c75d0ea2e6eda0e97aa4cdcfb4c4aef4 One tenant snapshot supplies the device and the operator under the same revision.
pub(crate) async fn facility_records(
    app: &App,
    m: &CompanyMember,
) -> crate::Result<FacilityRecords> {
    ledger(app, m)
        .load()
        .await
        .map(FacilityRecords)
        .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "facility_unconfirmed"))
}
impl FacilityRecords {
    // verus-boundary 910de390486714b2d4187143d8fbadf9e2bc1314a4251b8900bc5a699facc275 Read the authorized year and its revision from the same snapshot as the template and journal.
    pub(crate) fn order_basis(
        &self,
        m: &CompanyMember,
        year: u32,
    ) -> crate::Result<(i64, CapacityBasis)> {
        Ok((
            self.0.revision,
            strategy::basis_for(&self.0, m, year, false)?,
        ))
    }
    // verus-boundary 7e360c91d034810b17e1ddd47a14e7580ae4cc40e41bbb3913bbfae694d76d68 Require a live published instance and its last explicit activation before extracting any safety or qualification fields.
    pub(crate) fn active(&self, id: &str) -> crate::Result<FacilityRecord> {
        let w = &self.0;
        let missing = ApiError(StatusCode::CONFLICT, "facility_inactive");
        let version = w.published().ok_or(missing)?;
        let row = w
            .instances
            .iter()
            .find(|r| r.id == id && r.version == version.revision && r.state == "active")
            .ok_or(missing)?;
        let last = row
            .history
            .last()
            .filter(|s| s.state == "active")
            .ok_or(missing)?;
        let template = version
            .definition
            .objects
            .iter()
            .find(|o| o.key == row.record.object)
            .ok_or(missing)?;
        if !template
            .states
            .iter()
            .any(|s| s.key == "active" && !s.terminal)
        {
            return Err(missing);
        }
        let credential_type = version
            .definition
            .edges
            .iter()
            .find(|e| {
                e.key == "requires_credential" && e.from == row.record.object && e.to != e.from
            })
            .map(|e| e.to.clone());
        Ok(FacilityRecord {
            object: row.record.object.clone(),
            credential_type,
            version: version.revision,
            revision: w.revision,
            approver: last.author.clone(),
            values: row.record.values.clone(),
        })
    }
}

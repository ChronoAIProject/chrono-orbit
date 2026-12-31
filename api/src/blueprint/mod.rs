mod model;
mod policy;
mod preview;
mod storage;
mod workspace;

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
use model::*;
use preview::{Preview, Scenario};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use storage::Ledger;
use utoipa::OpenApi;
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

// verus-boundary 63fc17c2c6cf6364238fc50d381066ade732bb89489cb26a061a48c1141a446f mechanical: mounts the four Axum operations with their request body limit.
pub fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/blueprint",
            get(read).post(commit),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/preview",
            post(preview),
        )
        .route(
            "/api/v1/companies/{organization}/blueprint/operations/{key}",
            get(receipt),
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

// verus-boundary 3fcb3e50da284a492f94f767d5b830a6f77893df0e3cf3e09cd02df8fc465177 mechanical: decodes HTTP content type and JSON bytes while retaining nested graph error locations.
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
// verus-boundary 599ccc6670088681674e15df22749ba96c894352ec0160caa63fd5309078bce3 mechanical: requests live company authorization and renders the MongoDB workspace snapshot.
async fn read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
) -> Outcome<Json<BlueprintSnapshot>> {
    let member = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let workspace = ledger(&a, &member).load().await?;
    Ok(Json(workspace.snapshot()))
}

/// Commit one revision as administrator. Proxy calls require personal account:read delegation.
#[utoipa::path(post, path="/api/v1/companies/{organization}/blueprint", operation_id="commitOrbitBlueprint",
    params(("organization"=String, Path, description="NyxID organization UUID"),("Idempotency-Key"=String, Header, description="Stable key for the same command and actor")),
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])), request_body=Command,
    responses((status=200,description="Committed revision or original receipt",body=Receipt),
        (status=401,description="Sign in required"),(status=403,description="Administrator required"),(status=404,description="Company or version unavailable"),
        (status=409,description="Revision or key conflict"),(status=422,description="Invalid input with JSON pointers"),(status=503,description="Reconcile by original key")))]
// verus-boundary 963385cf28377c08e974617e718284128f8e4d5fbc91ed6389b624d7da48a102 Reads the idempotency header for policy::operation_key and forwards the typed command after company authorization.
async fn commit(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let member = companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let mut keys = h.get_all("idempotency-key").iter();
    let key = keys
        .next()
        .and_then(|v| v.to_str().ok())
        .filter(|v| {
            policy::operation_key(
                keys.next().is_none(),
                v.len(),
                v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            )
        })
        .ok_or_else(|| Failure::Auth(crate::invalid("invalid_idempotency_key")))?;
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

#[derive(OpenApi)]
#[openapi(paths(read, commit, receipt, preview), components(schemas(
    Command, Change, Definition, BlueprintObject, Field, FieldType, Edge, View, Node, Condition, Transition,
    RecordInput, Link, Version, Instance, Step, Receipt, Scenario, Preview, Problem, BlueprintSnapshot, BlueprintView, BlueprintRow
)), servers((url="/")))]
pub(crate) struct BlueprintApi;

#[cfg(test)]
#[path = "../../tests/blueprint.rs"]
pub(crate) mod tests;

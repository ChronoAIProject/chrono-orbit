use super::*;
use auth::CompanyAccount;
use axum::{extract::Path, http::Method};
pub(crate) use company_policy::CompanyAction;
use futures_util::TryStreamExt;
use mongodb::{
    bson::{doc, Document},
    Collection,
};
// NyxID uses the same canonical lowercase UUID syntax for accounts and organizations.
use permissions::decision::service_account_bytes as canonical_uuid;
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};

pub(crate) mod backends;
pub(crate) mod chart;
pub(crate) mod departments;
mod launch;
pub(crate) mod operations;
pub(crate) mod procurement;
pub(crate) mod skills;
pub(crate) mod staffing;
use launch::{
    FrozenPlan, Launch, LaunchInput, LaunchInstance, LaunchResource, LaunchState, LaunchStep,
    LaunchTask,
};
mod dispatch;
mod employee_keys;
pub(crate) use dispatch::{dispatch_history, DispatchTicket};
use dispatch::{
    DispatchAction, DispatchCommand, DispatchDelivery, DispatchParty, DispatchQueue,
    DispatchSubmission, TrialAction, TrialInput, TrialReceipt, TrialTarget,
};
mod employee_profiles;
use employee_keys::{
    GuildSync, KeyAction, KeyChange, KeyCheck, KeyGrant, KeyReceipt, KeyState, KeyUpdate, KeyView,
};
pub(crate) use employee_profiles::{quality_profile, QualityPin};
use employee_profiles::{
    ProfileChange, ProfileEdit, ProfileEntry, ProfileHistory, ProfileLayers, ProfileView,
};

mod openings;
use openings::{Opening, OpeningState};

const UNKNOWN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "binding_unconfirmed");
const INVALID_ORG: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "organization_unavailable");
const CONFLICT: ApiError = ApiError(StatusCode::CONFLICT, "company_already_bound");

#[derive(OpenApi)]
#[openapi(
    paths(
        list,
        detail,
        service,
        bind,
        lookup,
        openings::draft,
        openings::confirm,
        openings::check,
        launch::get_launch,
        dispatch::list,
        dispatch::sync,
        dispatch::delivery,
        dispatch::get_trial,
        dispatch::put_trial,
        launch::draft,
        launch::confirm,
        launch::cancel,
        employee_keys::get_key,
        employee_keys::set_key,
        employee_keys::sync,
        employee_profiles::history,
        employee_profiles::preview,
        employee_profiles::commit,
        employee_keys::check
    ),
    components(schemas(
        ProfileEntry,
        DispatchAction,
        DispatchCommand,
        DispatchTicket,
        DispatchParty,
        DispatchQueue,
        DispatchDelivery,
        DispatchSubmission,
        TrialAction,
        TrialInput,
        TrialTarget,
        TrialReceipt,
        blueprint::Dispatch,
        ProfileEdit,
        ProfileHistory,
        ProfileView,
        ProfileLayers,
        ProfileChange,
        FrozenPlan,
        Launch,
        LaunchInput,
        LaunchInstance,
        LaunchResource,
        LaunchTask,
        LaunchState,
        LaunchStep,
        KeyAction,
        KeyGrant,
        KeyChange,
        KeyUpdate,
        KeyReceipt,
        KeyState,
        KeyCheck,
        GuildSync,
        KeyView,
        CompanyDirectory,
        Organization,
        Company,
        CompanyDetail,
        CompanyService,
        BindCompany,
        Opening,
        OpeningState,
        BindingReceipt
    ))
)]
pub(crate) struct CompanyApi;

// verus-boundary 12397f3227ebb413bc9978cc72b946382f09b32974be03f6196bd80cad0ce8e7 Registers the directory, scoped company and idempotent binding resources on Axum.
pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/companies/{organization}/dispatches", get(dispatch::list).put(dispatch::sync))
        .route("/api/v1/companies/{organization}/dispatches/{key}/delivery", get(dispatch::delivery))
        .route("/api/v1/companies/{organization}/dispatches/{key}/test-channel", get(dispatch::get_trial).put(dispatch::put_trial))
        .route(
            "/api/v1/companies/{organization}/launch",
            get(launch::get_launch).put(launch::draft),
        )
        .route(
            "/api/v1/companies/{organization}/launch/confirm",
            axum::routing::put(launch::confirm),
        )
        .route(
            "/api/v1/companies/{organization}/launch/cancel",
            axum::routing::put(launch::cancel),
        )
        .route("/api/v1/companies", get(list))
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/profile",
            get(employee_profiles::history).put(employee_profiles::commit)
                .layer(axum::extract::DefaultBodyLimit::max(65536)),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/profile/preview",
            post(employee_profiles::preview).layer(axum::extract::DefaultBodyLimit::max(65536)),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/key",
            get(employee_keys::get_key).put(employee_keys::set_key),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/key/guild",
            axum::routing::put(employee_keys::sync),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/key/check",
            post(employee_keys::check),
        )
        .route(
            "/api/v1/company-openings/{request}",
            get(openings::check).put(openings::draft),
        )
        .route(
            "/api/v1/company-openings/{request}/confirmation",
            axum::routing::put(openings::confirm),
        )
        .route("/api/v1/companies/{organization}", get(detail))
        .route(
            "/api/v1/companies/{organization}/services/{service}",
            get(service),
        )
        .route(
            "/api/v1/companies/{organization}/bindings/{request}",
            get(lookup).put(bind),
        )
        .layer(axum::extract::DefaultBodyLimit::max(4096))
        .merge(backends::routes())
        .merge(operations::routes())
        .merge(procurement::routes())
        .merge(skills::routes())
        .merge(chart::routes())
        .merge(departments::routes())
        .merge(staffing::routes())
}

#[derive(Serialize, ToSchema)]
struct CompanyDirectory {
    issuer: String,
    subject: String,
    organizations: Vec<Organization>,
    openings: Vec<Opening>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Organization {
    organization_id: String,
    organization_name: String,
    role: String,
    company: Option<Company>,
}

#[derive(Serialize, ToSchema)]
struct Company {
    name: String,
    revision: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct CompanyDetail {
    issuer: String,
    organization_id: String,
    subject: String,
    role: String,
    company: Company,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct BindCompany {
    /// Issuer from listCompanies, checked against the authenticated account.
    issuer: String,
    /// Current subject from listCompanies, checked again before writing.
    subject: String,
    name: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct BindingReceipt {
    issuer: String,
    organization_id: String,
    request_id: String,
    company: Company,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredBinding {
    #[serde(rename = "_id")]
    tenant: Tenant,
    subject: String,
    request_id: String,
    name: String,
    revision: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tenant {
    issuer: String,
    organization_id: String,
}

impl StoredBinding {
    // verus-boundary 6f0644607077d368ff41ac6d7309e25fb001c5162d06424b6b8b681295f6cf81 Projects only the company's public fields from the MongoDB record.
    fn company(&self) -> Company {
        Company {
            name: self.name.clone(),
            revision: self.revision,
        }
    }

    // verus-boundary cc58165712ec216f151039dd09698359cf1da13eb70bb113d98455306bdc1a18 Converts a confirmed stored binding to its original response without exposing credentials.
    fn receipt(self) -> BindingReceipt {
        BindingReceipt {
            company: self.company(),
            issuer: self.tenant.issuer,
            organization_id: self.tenant.organization_id,
            request_id: self.request_id,
        }
    }
}

// verus-boundary b8a5abc1f23f6f7155e1610c085811d7a51e3188bcc298797f2d550e03122320 Encodes the compound MongoDB primary key in the same field order for every operation.
fn tenant(issuer: &str, organization: &str) -> Document {
    doc! { "issuer": issuer, "organizationId": organization }
}

// verus-boundary a0ca9010b5dbce49a1c1a97c0dec91469573dd60379555c0921c6168797845eb Uses the host's majority read and journaled majority write concerns for company bindings.
fn bindings(app: &App) -> Collection<Document> {
    app.store.durable_collection("companyBindings")
}

// verus-boundary 784be4a745bd600bf4d67e0d15286821188cdaac384737357979f97857d782b5 Reads one authoritative MongoDB document by its complete primary key.
async fn read(app: &App, id: &Document) -> Result<Option<StoredBinding>> {
    Ok(bindings(app)
        .clone_with_type::<StoredBinding>()
        .find_one(doc! { "_id": id })
        .await?)
}

/// List active memberships and their bindings. Proxy calls require a service account:read delegation for the same personal subject.
#[utoipa::path(get, path="/api/v1/companies", operation_id="listCompanies",
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    responses((status=200, body=CompanyDirectory), (status=401, description="Sign in again"),
        (status=403, description="Personal access required"), (status=409, description="Account changed"),
        (status=503, description="Could not establish current memberships or bindings")))]
// verus-boundary 9ac0d08693c32609c42ccd9f9ae12f6e741c97d499b7243a6370d8a645c30ccf Reads live memberships, validates UUIDs and roles, and queries only authorized primary keys with MongoDB $in.
async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<CompanyDirectory>> {
    let account = CompanyAccount::authenticate(&app, &headers, &Method::GET).await?;
    let memberships = account.organizations().await?;
    let mut organizations = Vec::with_capacity(memberships.len());
    let mut keys = Vec::with_capacity(memberships.len());
    for row in memberships {
        let name = row
            .display_name
            .filter(|s| !s.is_empty())
            .unwrap_or(row.slug);
        if !auth_policy::org_row(name.len(), canonical_uuid(row.id.as_bytes()))
            || !auth_policy::known_role(
                row.your_role == "admin",
                row.your_role == "member",
                row.your_role == "viewer",
            )
        {
            return Err(INVALID_ORG);
        }
        keys.push(tenant(&account.issuer, &row.id));
        organizations.push(Organization {
            organization_id: row.id,
            organization_name: name,
            role: row.your_role,
            company: None,
        });
    }
    if !keys.is_empty() {
        let mut records = bindings(&app)
            .clone_with_type::<StoredBinding>()
            .find(doc! { "_id": { "$in": keys } })
            .await?;
        let mut visible = HashMap::new();
        while let Some(record) = records.try_next().await? {
            let company = record.company();
            visible.insert(record.tenant.organization_id, company);
        }
        for org in &mut organizations {
            org.company = visible.remove(&org.organization_id);
        }
    }
    let openings = openings::outstanding(&app, &account, &organizations).await?;
    Ok(Json(CompanyDirectory {
        openings,
        issuer: account.issuer,
        subject: account.subject,
        organizations,
    }))
}

pub(crate) struct CompanyMember {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub role: String,
    company: Company,
}

// verus-boundary a92284d6746df04cd1dc143cdca63313e188ebc761c5bfe4d9af52dd6401474a Validates the path UUID, checks a current membership and applies allowed to the requested action.
async fn membership(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    organization: &str,
    action: CompanyAction,
) -> Result<(CompanyAccount, String)> {
    if !canonical_uuid(organization.as_bytes()) {
        return Err(MISSING);
    }
    let account = CompanyAccount::authenticate(app, headers, method).await?;
    let role = account.role(organization).await?;
    if !company_policy::allowed(action, role == "admin", role == "member", role == "viewer") {
        return Err(DENIED);
    }
    Ok((account, role))
}

// verus-boundary 8278cb687fc81cc929e60535b541e2a4e480ead72ae61c4ed59baaf13be578ce Combines current authorization with the durable binding at this issuer and organization, retaining the live account for scoped service lookups.
async fn bound(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    organization: &str,
    action: CompanyAction,
) -> Result<(CompanyAccount, String, Company)> {
    let (account, role) = membership(app, headers, method, organization, action).await?;
    let record = read(app, &tenant(&account.issuer, organization))
        .await?
        .ok_or(MISSING)?;
    Ok((account, role, record.company()))
}

/// Every child resource must use the returned issuer and organization in its own database filter.
// verus-boundary be9dab1cefa3994d107fdba0c1c7831350103f81414f46bd2181da73ead593ed Returns the member authorized by authorize_retained and discards the request-scoped client.
pub(crate) async fn authorize(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    organization: &str,
    action: CompanyAction,
) -> Result<CompanyMember> {
    Ok(
        authorize_retained(app, headers, method, organization, action)
            .await?
            .0,
    )
}

/// Keep this request's authenticated client for a final membership read.
// verus-boundary 6f2fa9d6ef62e4c2cecee5f35679f2f55c84520c75585e946dbe30c5acfc2f76 Uses bound once for the requested action and returns its authenticated account and matching tenant member.
pub(crate) async fn authorize_retained(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    organization: &str,
    action: CompanyAction,
) -> Result<(CompanyMember, CompanyAccount)> {
    let (account, role, company) = bound(app, headers, method, organization, action).await?;
    let member = CompanyMember {
        issuer: account.issuer.clone(),
        organization_id: organization.to_owned(),
        subject: account.subject.clone(),
        role,
        company,
    };
    Ok((member, account))
}

/// Read one bound company. Proxy calls require matching personal account:read delegation.
#[utoipa::path(get, path="/api/v1/companies/{organization}", operation_id="getCompany",
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    params(("organization"=String, Path, description="NyxID organization UUID")),
    responses((status=200, body=CompanyDetail), (status=401, description="Sign in again"),
        (status=403, description="Personal access required"), (status=404, description="Company unavailable"),
        (status=409, description="Account changed"), (status=503, description="Verification unavailable")))]
// verus-boundary 7e0927ebbf75a9b799479f5884690b74c751fbff7ccf7cf9d62bc2e7d8e1596d Converts the authorized member and company fields to the shared response.
async fn detail(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
) -> Result<Json<CompanyDetail>> {
    let member = authorize(&app, &headers, &Method::GET, &org, CompanyAction::Read).await?;
    Ok(Json(CompanyDetail {
        issuer: member.issuer,
        subject: member.subject,
        organization_id: member.organization_id,
        role: member.role,
        company: member.company,
    }))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct CompanyService {
    issuer: String,
    subject: String,
    organization_id: String,
    service_id: String,
    /// Display only. Never use this value to choose a connection.
    slug: String,
}

/// Check current organization ownership and access by exact service UUID. Requires matching account:read proxy delegation.
/// This receipt does not authorize a later action. Missing, personal and inaccessible connections all return 404.
#[utoipa::path(get, path="/api/v1/companies/{organization}/services/{service}", operation_id="getCompanyService",
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    params(("organization"=String, Path, description="NyxID organization UUID"),
        ("service"=String, Path, description="NyxID user service UUID, never a slug")),
    responses((status=200, body=CompanyService), (status=401, description="Sign in again"),
        (status=403, description="Personal access required"), (status=404, description="Service unavailable"),
        (status=409, description="Account changed"), (status=503, description="Verification unavailable")))]
// verus-boundary 176dc028ca5b6e039a0cf96a4f412d7edf924df761538a3c1761c11e43b91605 Checks a canonical service UUID under the bound organization and returns only the current subject, exact identities and label.
async fn service(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, id)): Path<(String, String)>,
) -> Result<Json<CompanyService>> {
    if !canonical_uuid(id.as_bytes()) {
        return Err(MISSING);
    }
    let (account, role, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Read).await?;
    let slug = account.service(&org, &role, &id).await?;
    Ok(Json(CompanyService {
        issuer: account.issuer,
        subject: account.subject,
        organization_id: org,
        service_id: id,
        slug,
    }))
}

/// Bind an existing organization as its current personal administrator. Proxy calls require matching account:read delegation.
/// Reuse the original request UUID and body after a lost response. No NyxID organization is created by this operation.
#[utoipa::path(put, path="/api/v1/companies/{organization}/bindings/{request}", operation_id="bindCompany",
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    params(("organization"=String, Path, description="NyxID organization UUID"),
           ("request"=String, Path, description="Stable request UUID scoped to this organization and administrator")),
    request_body=BindCompany,
    responses((status=200, body=BindingReceipt), (status=400, description="Invalid company name or request UUID"),
        (status=401, description="Sign in again"), (status=403, description="Administrator required"),
        (status=404, description="Organization unavailable"), (status=409, description="Already bound, changed input or account"),
        (status=503, description="Unconfirmed. Query the original request.")))]
// verus-boundary 2b789851fd1db98ca752dfb72bb3881ac0037546ff5f3ea7d3dd8f72490a37b6 Applies membership, input checks and replay_binding to a journaled single-document insert and readback.
async fn bind(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, request)): Path<(String, String)>,
    Json(input): Json<BindCompany>,
) -> Result<Json<BindingReceipt>> {
    let (account, _) =
        membership(&app, &headers, &Method::PUT, &org, CompanyAction::Manage).await?;
    if !company_policy::same_account(
        input.issuer == account.issuer,
        input.subject == account.subject,
    ) {
        return Err(ApiError(StatusCode::CONFLICT, "account_changed"));
    }
    let name = input.name.trim();
    if !canonical_uuid(request.as_bytes())
        || !company_policy::valid_name(name.len(), input.name.chars().any(char::is_control))
    {
        return Err(invalid("invalid_input"));
    }
    let id = tenant(&account.issuer, &org);
    let document = doc! {
        "_id": &id, "subject": &account.subject, "requestId": &request, "name": name, "revision": 1_i64,
    };
    // A duplicate and a lost write acknowledgement both require a majority read of the same identity.
    let row = match bindings(&app).insert_one(document).await {
        Ok(_) => {
            return Ok(Json(BindingReceipt {
                issuer: account.issuer,
                organization_id: org,
                request_id: request,
                company: Company {
                    name: name.into(),
                    revision: 1,
                },
            }))
        }
        Err(_) => read(&app, &id).await.map_err(|_| UNKNOWN)?.ok_or(UNKNOWN)?,
    };
    if !company_policy::replay_binding(
        row.subject == account.subject,
        row.request_id == request,
        row.name == name,
    ) {
        return Err(CONFLICT);
    }
    Ok(Json(row.receipt()))
}

/// Recover a binding receipt for the original personal administrator. Proxy calls require matching account:read delegation.
#[utoipa::path(get, path="/api/v1/companies/{organization}/bindings/{request}", operation_id="getCompanyBinding",
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    params(("organization"=String, Path), ("request"=String, Path)),
    responses((status=200, body=BindingReceipt), (status=401, description="Sign in again"),
        (status=403, description="Administrator required"), (status=404, description="No visible receipt"),
        (status=409, description="Account changed"), (status=503, description="Verification unavailable")))]
// verus-boundary eee26be2303b2498b51303c9c820851902a1a2a773d61bee2f3ea70fe53af79f Reads only the named tenant and checks own_receipt against the current administrator and operation UUID.
async fn lookup(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, request)): Path<(String, String)>,
) -> Result<Json<BindingReceipt>> {
    let (account, _) =
        membership(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    let row = read(&app, &tenant(&account.issuer, &org))
        .await?
        .ok_or(MISSING)?;
    if !company_policy::own_receipt(row.subject == account.subject, row.request_id == request) {
        return Err(MISSING);
    }
    Ok(Json(row.receipt()))
}

/// Verify references, never infer an officer's identity from a position or reporting line.
// verus-boundary 85249e2b0de42897ff597f54d0d97260e35f05e7c26022b8c8ad0c35c1105946 Authenticates the subject once and projects the effective organization slice and live staff route into duty_chart and duty_staff. The charter names the actor separately.
pub(crate) async fn responsibility_context(
    a: &App,
    h: &HeaderMap,
    method: &Method,
    org: &str,
    need: &crate::blueprint::DutyNeed,
) -> Result<(CompanyMember, crate::blueprint::DutyFacts)> {
    use crate::blueprint::DutyFacts;
    let employee = need.workspace.is_some() || need.position.is_some() || need.agent.is_some();
    let action = if employee {
        CompanyAction::Manage
    } else {
        CompanyAction::Read
    };
    let (account, role, company) = bound(a, h, method, org, action).await?;
    let member = CompanyMember {
        issuer: account.issuer.clone(),
        subject: account.subject.clone(),
        organization_id: org.into(),
        role,
        company,
    };
    let mut facts = DutyFacts {
        chart: None,
        staffing: None,
        present: need.personal(),
    };
    if need.personal() {
        return Ok((member, facts));
    }
    if employee {
        account.guild_grant()?;
    }
    let node = need.node.as_deref().ok_or(DENIED)?;
    let (version, graph) = chart::current(a, &account.issuer, org).await?;
    facts.chart = Some(version);
    facts.present = company_policy::duty_chart(
        version,
        need.version.unwrap_or_default(),
        graph.nodes.iter().any(|n| n.id == node),
        need.edge.as_ref().is_none_or(|id| {
            graph
                .edges
                .iter()
                .any(|e| &e.id == id && e.source == node && e.scope == need.scope)
        }),
    );
    if employee && facts.present {
        let (revision, present) = staffing::duty_presence(a, &account, org, need).await?;
        facts.staffing = Some(revision);
        facts.present = present;
    }
    Ok((member, facts))
}

/// The incoming identity or delegation is consumed once. Each company still needs a live role and binding.
// verus-boundary 4b89e3383d72dc99a156894ab65b7403d42fcf4de28c10710f2ec84d03a76c2d Validates the two canonical UUIDs with company_pair and consumes only one incoming account proof.
pub(crate) async fn authorize_pair(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    first: &str,
    second: &str,
) -> Result<(CompanyMember, CompanyMember)> {
    if !company_policy::company_pair(
        canonical_uuid(first.as_bytes()),
        canonical_uuid(second.as_bytes()),
        first == second,
    ) {
        return Err(MISSING);
    }
    let account = CompanyAccount::authenticate(app, headers, method).await?;
    let first_member = report_member(app, &account, first).await?;
    let second_member = report_member(app, &account, second).await?;
    Ok((first_member, second_member))
}

// verus-boundary b702578fdf822e578c44e35e84b0a9bacceaf50f2a8fe89e8dfecda092aa9cec Binds one live account.role and allowed result to the matching tenant record using the verified issuer.
async fn report_member(app: &App, account: &CompanyAccount, org: &str) -> Result<CompanyMember> {
    let role = account.role(org).await?;
    if !company_policy::allowed(
        CompanyAction::Read,
        role == "admin",
        role == "member",
        role == "viewer",
    ) {
        return Err(MISSING);
    }
    let record = read(app, &tenant(&account.issuer, org))
        .await?
        .ok_or(MISSING)?;
    Ok(CompanyMember {
        issuer: account.issuer.clone(),
        organization_id: org.to_owned(),
        subject: account.subject.clone(),
        role,
        company: record.company(),
    })
}

// verus-boundary d76e118bb68faf79122c82b5c9b41721820134330934f4a6e323d336d6133319 Replaces the exact tenant's observed revision under the caller's transaction. After a definite collision, waits at most once for visibility. Only the caller's fresh majority read can confirm a receipt.
async fn stage_supply(
    store: &store::Store,
    session: &mut mongodb::ClientSession,
    journal: &str,
    id: &Document,
    old: i64,
    row: Document,
) -> Result<bool> {
    let written = store
        .db
        .collection::<Document>(journal)
        .replace_one(doc! {"_id":id,"revision":old}, row)
        .upsert(old == 0)
        .session(session)
        .await;
    match written {
        Ok(w) => {
            #[cfg(test)]
            supply_staged().await;
            Ok(w.modified_count == 1 || w.upserted_id.is_some())
        }
        Err(e) if store::duplicate_key(&e) || e.contains_label("TransientTransactionError") => {
            // A competing insert or replacement may have locked the row without
            // committing yet. Neither a change event nor a timeout is a receipt.
            let rows = store.durable_collection(journal);
            let _ = tokio::time::timeout(std::time::Duration::from_millis(500), async {
                let mut events = rows.watch().pipeline(vec![
                    doc! {"$match":{"documentKey._id":id,"operationType":{"$in":["insert","replace"]}}},
                    doc! {"$project":{"operationType":1}},
                ]).await?;
                let existing = rows.find_one(doc!{"_id":id}).projection(doc!{"revision":1}).await?;
                let current = existing.as_ref().and_then(|row| row.get_i64("revision").ok()).unwrap_or_default();
                if current == old {
                    #[cfg(test)]
                    let _ = SUPPLY_CONTENDED.try_with(|signal| signal.notify_one());
                    events.try_next().await?;
                }
                Ok::<_,mongodb::error::Error>(())
            }).await;
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
tokio::task_local! {
    pub(crate) static SUPPLY_CONTENDED: std::sync::Arc<tokio::sync::Notify>;
    pub(crate) static SUPPLY_STAGED: std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
}

#[cfg(test)]
async fn supply_staged() {
    if let Ok(gate) = SUPPLY_STAGED.try_with(std::sync::Arc::clone) {
        gate.0.notify_one();
        gate.1.notified().await;
    }
}

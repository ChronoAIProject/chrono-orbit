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

const UNKNOWN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "binding_unconfirmed");
const INVALID_ORG: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "organization_unavailable");
const CONFLICT: ApiError = ApiError(StatusCode::CONFLICT, "company_already_bound");

#[derive(OpenApi)]
#[openapi(
    paths(list, detail, bind, lookup),
    components(schemas(
        CompanyDirectory,
        Organization,
        Company,
        CompanyDetail,
        BindCompany,
        BindingReceipt
    ))
)]
pub(crate) struct CompanyApi;

// verus-boundary 454ae674f4c97145081e8c82ea4db05eeecd4bfcc22618bd1597121576ea9008 Registers the directory, scoped company and idempotent binding resources on Axum.
pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/companies", get(list))
        .route("/api/v1/companies/{organization}", get(detail))
        .route(
            "/api/v1/companies/{organization}/bindings/{request}",
            get(lookup).put(bind),
        )
        .layer(axum::extract::DefaultBodyLimit::max(4096))
}

#[derive(Serialize, ToSchema)]
struct CompanyDirectory {
    issuer: String,
    subject: String,
    organizations: Vec<Organization>,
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
// verus-boundary 61b9d58ae03185d8596e67d5c97053050b09953705ca159a0e8e87543d4873b4 Reads live memberships, validates UUIDs and roles, and queries only authorized primary keys with MongoDB $in.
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
    Ok(Json(CompanyDirectory {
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

/// Every child resource must use the returned issuer and organization in its own database filter.
// verus-boundary cc9e9d44f72d9844825969f1913a788573bc6886b69b6eb09934eb3965cdf5fb Authorizes the requested member action and requires a durable binding for the exact tenant.
pub(crate) async fn authorize(
    app: &App,
    headers: &HeaderMap,
    method: &Method,
    organization: &str,
    action: CompanyAction,
) -> Result<CompanyMember> {
    let (account, role) = membership(app, headers, method, organization, action).await?;
    let record = read(app, &tenant(&account.issuer, organization))
        .await?
        .ok_or(MISSING)?;
    Ok(CompanyMember {
        issuer: account.issuer,
        organization_id: organization.to_owned(),
        subject: account.subject,
        role,
        company: record.company(),
    })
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

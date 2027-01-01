//! Compare caller-supplied Ornn records and bytes. This path never unpacks,
//! persists, downloads or executes a package. It cannot issue a service grant.
use super::*;
use crate::skill_policy as policy;
use axum::extract::rejection::JsonRejection;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use ring::digest::{digest, SHA256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

const BAD: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "invalid_skill_check");
const DEPENDENCY: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "skill_dependency");
const MISMATCH: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "skill_integrity");
const STALE: ApiError = ApiError(StatusCode::CONFLICT, "skill_profile_stale");

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SkillCheck {
    issuer: String,
    subject: String,
    request_id: String,
    profile_version: i64,
    /// The resolved Ornn closure, excluding the root, dependencies first.
    items: Vec<ClosureItem>,
    /// One matching package per closure item, followed by the root.
    packages: Vec<OrnnPackage>,
    /// Declarations only. A successful comparison does not verify or issue permissions.
    required_services: Vec<staffing::ServiceRequirement>,
}
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClosureItem {
    #[serde(rename = "ref")]
    reference: String,
    guid: String,
    name: String,
    version: String,
    skill_hash: String,
    depth: usize,
}
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OrnnPackage {
    guid: String,
    name: String,
    version: String,
    skill_hash: String,
    integrity: String,
    is_deprecated: bool,
    /// Direct metadata.depends-on refs, each pinned by name or GUID and version.
    depends_on: Vec<String>,
    /// Standard base64 of the original ZIP bytes. Never a JSON file tree.
    package_base64: String,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct ComparedPin {
    guid: String,
    name: String,
    version: String,
    skill_hash: String,
    integrity: String,
    is_deprecated: bool,
    depends_on: Vec<String>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct SkillComparison {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    agent_id: String,
    request_id: String,
    profile_version: i64,
    packages: Vec<ComparedPin>,
    required_services: Vec<staffing::ServiceRequirement>,
    blockers: Vec<String>,
    activated: bool,
}

impl OrnnPackage {
    // verus-boundary 11bb35dfaf5b66ce408066e0b22095bbeff57f18b9388f68f18582c2ada99e60 Compare two representations of one digest of the supplied bytes. Do not trust client hash calculations, inspect files or return payloads.
    fn compare(self) -> Result<ComparedPin> {
        let bytes = STANDARD
            .decode(&self.package_base64)
            .map_err(|_| MISMATCH)?;
        let computed = digest(&SHA256, &bytes);
        let mut hash = String::with_capacity(64);
        for byte in computed.as_ref() {
            write!(&mut hash, "{byte:02x}").map_err(|_| BAD)?;
        }
        let integrity = format!("sha256-{}", STANDARD.encode(computed.as_ref()));
        if !policy::matches(
            bytes.len(),
            self.skill_hash == hash,
            self.integrity == integrity,
        ) {
            return Err(MISMATCH);
        }
        Ok(ComparedPin {
            guid: self.guid,
            name: self.name,
            version: self.version,
            skill_hash: hash,
            integrity,
            is_deprecated: self.is_deprecated,
            depends_on: self.depends_on,
        })
    }
}
// verus-boundary df642a07548d87d7f423a8e0a9e13b0fd0a3052e8bda5876c62c1ddc4e688f26 Parse canonical name/GUID aliases and direct refs in dependency order. Only earlier pins may be used. Resolve diamonds once and compare the maximum distance from the root to the supplied closure.
fn check_graph(packages: &[OrnnPackage], items: &[ClosureItem]) -> Result<()> {
    if !policy::complete(packages.len(), items.len()) {
        return Err(DEPENDENCY);
    }
    let mut aliases = BTreeMap::new();
    let mut links = Vec::with_capacity(packages.len());
    for (i, p) in packages.iter().enumerate() {
        let (major, minor) = p.version.split_once('.').ok_or(BAD)?;
        let name = p.name.as_bytes();
        if !policy::pin(
            canonical_uuid(p.guid.as_bytes()),
            !name.is_empty()
                && name.len() <= 64
                && name[0] != b'-'
                && name
                    .iter()
                    .all(|b| matches!(b,b'a'..=b'z'|b'0'..=b'9'|b'-')),
            policy::component(major.as_bytes()),
            policy::component(minor.as_bytes()),
            aliases.insert(p.name.as_str(), i).is_none()
                && aliases.insert(p.guid.as_str(), i).is_none(),
            p.depends_on.len(),
        ) {
            return Err(BAD);
        }
        if let Some(row) = items.get(i) {
            if row.reference != format!("{}@{}", p.name, p.version)
                || row.name != p.name
                || row.guid != p.guid
                || row.version != p.version
                || row.skill_hash != p.skill_hash
            {
                return Err(DEPENDENCY);
            }
        }
        let mut deps = BTreeSet::new();
        for dep in &p.depends_on {
            let (id, v) = dep.split_once('@').ok_or(DEPENDENCY)?;
            let &j = aliases.get(id).ok_or(DEPENDENCY)?;
            if !policy::precedes(j, i, v == packages[j].version, deps.insert(j)) {
                return Err(DEPENDENCY);
            }
        }
        links.push(deps);
    }
    let mut distance = vec![0usize; packages.len()];
    for i in (0..packages.len()).rev() {
        if let Some(row) = items.get(i) {
            if !policy::reached(distance[i], row.depth) {
                return Err(DEPENDENCY);
            }
        }
        for &j in &links[i] {
            distance[j] = distance[j].max(distance[i] + 1);
        }
    }
    Ok(())
}
#[derive(OpenApi)]
#[openapi(
    paths(check),
    components(schemas(SkillCheck, ClosureItem, OrnnPackage, ComparedPin, SkillComparison))
)]
pub(crate) struct SkillApi;
// verus-boundary 84b264b4090152c356d5f392121e714c0cdc9ee22aca757e2243e4ab388aaeef Cap total bytes including all encoded packages and dependency metadata before parsing.
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/skills/check",
            post(check),
        )
        .layer(axum::extract::DefaultBodyLimit::max(2 * 1024 * 1024))
}
/// Compare offline Ornn pins and bytes for a published employee profile. Maximum JSON body 2 MiB. Even a match cannot install or run a skill.
#[utoipa::path(post,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/skills/check",operation_id="checkEmployeeSkill",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
 request_body=SkillCheck,responses((status=200,body=SkillComparison),(status=401,description="Sign in"),(status=403,description="Requires company manager"),
 (status=404,description="Unavailable"),(status=409,description="Profile changed"),(status=413,description="Body over 2 MiB"),(status=422,description="Invalid pin, dependency or package digest"),(status=503,description="Unable to confirm")))]
// verus-boundary 398beb3a999bcf9570ce86dd512b141734671ce6adba1d1afc21365d73f9dde6 Require current company authority and that employee's current publication. Only local evidence is returned, with the unresolved external requirements explicit.
async fn check(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, ws, agent)): Path<(String, String, String)>,
    payload: std::result::Result<Json<SkillCheck>, JsonRejection>,
) -> Result<Json<SkillComparison>> {
    let (account, _, _) = bound(&app, &headers, &Method::POST, &org, CompanyAction::Manage).await?;
    if !guild::employee_ids(&ws, &agent) {
        return Err(MISSING);
    }
    let Json(input) = payload.map_err(|e| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError(StatusCode::PAYLOAD_TOO_LARGE, "skill_too_large")
        } else {
            BAD
        }
    })?;
    if input.issuer != account.issuer
        || input.subject != account.subject
        || !canonical_uuid(input.request_id.as_bytes())
        || input.required_services.iter().any(|s| {
            !canonical_uuid(s.service_id.as_bytes()) || !canonical_uuid(s.endpoint_id.as_bytes())
        })
    {
        return Err(BAD);
    }
    check_graph(&input.packages, &input.items)?;
    let packages = input
        .packages
        .into_iter()
        .map(OrnnPackage::compare)
        .collect::<Result<Vec<_>>>()?;
    if !staffing::published_profile(
        &app,
        &account.issuer,
        &org,
        &ws,
        &agent,
        input.profile_version,
    )
    .await?
    {
        return Err(STALE);
    }
    Ok(Json(SkillComparison {
        issuer: account.issuer,
        subject: account.subject,
        organization_id: org,
        workspace_id: ws,
        agent_id: agent,
        request_id: input.request_id,
        profile_version: input.profile_version,
        packages,
        required_services: input.required_services,
        blockers: [
            "catalog",
            "license",
            "withdrawal",
            "compatibility",
            "permission",
            "trial",
        ]
        .map(String::from)
        .to_vec(),
        activated: false,
    }))
}

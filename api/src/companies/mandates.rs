//! A company may grant a single, pinned action. A grant is neither a work
//! identity nor a reviewed decision. It cannot enter the general admin path.
use super::*;
use crate::company_policy as policy;
use axum::extract::{rejection::JsonRejection, Query};
use mongodb::bson;

const BAD: ApiError = ApiError(StatusCode::BAD_REQUEST, "invalid_mandate");
const STALE: ApiError = ApiError(StatusCode::CONFLICT, "mandate_conflict");
const LOST: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "mandate_unconfirmed");

#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct MandateDelegate {
    pub organization_id: String,
    pub workspace_id: String,
    pub agent_id: String,
    pub appointment_id: String,
    pub scope: String,
    /// Personal account that may inspect this appointment's terms. Never an employee credential.
    subject: String,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
enum MandateAction {
    Draft,
    Publish,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MandateGrant {
    delegate: MandateDelegate,
    workspace_id: String,
    workflow: String,
    version: i64,
    step: String,
    action: MandateAction,
    /// Inclusive Unix seconds. The end in MandateLimit is exclusive.
    from: i64,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct MandateLimit {
    role: bool,
    goal: bool,
    acceptance: bool,
    until: i64,
}

impl MandateLimit {
    // verus-boundary e686396ebe105e3190a57cd4cc9bf0ccdbb41207b8c18fb71d528fcfd2ffff10 Convert the three structural field flags and the Unix deadline to the verified policy tuple.
    fn tuple(self) -> (bool, bool, bool, i64) {
        (self.role, self.goal, self.acceptance, self.until)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum MandateChange {
    Grant {
        grant: Box<MandateGrant>,
        limit: MandateLimit,
    },
    Narrow {
        limit: MandateLimit,
    },
    Revoke {},
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MandateCommand {
    issuer: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    change: MandateChange,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
enum MandateChannel {
    Browser,
    Service,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct MandateReceipt {
    mandate_id: String,
    organization_id: String,
    issuer: String,
    subject: String,
    channel: MandateChannel,
    revision: i64,
    request_id: String,
    recorded_at: i64,
    change: MandateChange,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct MandateRecord {
    mandate_id: String,
    revision: i64,
    history: Vec<MandateReceipt>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct MandateSummary {
    mandate_id: String,
    revision: i64,
    grant: MandateGrant,
    limit: MandateLimit,
    revoked: bool,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct MandatePage {
    issuer: String,
    subject: String,
    organization_id: String,
    at: i64,
    items: Vec<MandateSummary>,
    next: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
enum PublicationScope {
    Blocked,
    WithinScope,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct RepresentationView {
    issuer: String,
    subject: String,
    organization_id: String,
    target: String,
    at: i64,
    mandate: MandateSummary,
    /// Difference check only. Never permission to publish.
    #[serde(skip_serializing_if = "Option::is_none")]
    publication_scope: Option<PublicationScope>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    after: Option<String>,
}

#[derive(OpenApi)]
#[openapi(
    paths(list_mandates, read_mandate, change_mandate, representation),
    components(schemas(
        MandateAction,
        MandateChannel,
        MandateDelegate,
        MandateGrant,
        MandateLimit,
        MandateChange,
        MandateCommand,
        MandateRecord,
        MandatePage,
        MandateSummary,
        MandateReceipt,
        RepresentationView,
        PublicationScope
    ))
)]
pub(crate) struct MandateApi;

// verus-boundary 23dcfe36209318c4478ebf49296dbdfe1632a9ff64febb652aaa669d62a0ef6f Mount the same authenticated Axum resources for the web client and the service catalog.
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/mandates",
            get(list_mandates),
        )
        .route(
            "/api/v1/companies/{organization}/mandates/{mandate}",
            get(read_mandate).put(change_mandate),
        )
        .route(
            "/api/v1/companies/{organization}/representations/{target}/{mandate}",
            get(representation),
        )
        .layer(axum::extract::DefaultBodyLimit::max(8192))
}

// verus-boundary da398b0dc86b12dbffc2c3816ca643217928c9060ec4e37ce872eb0d33a52fb0 Build an ordered MongoDB primary key. Both range bounds use the same issuer and target prefix.
fn key(issuer: &str, org: &str, id: &str) -> Document {
    let mut row = tenant(issuer, org);
    row.insert("mandateId", id);
    row
}

// verus-boundary 5caaab51d88bc1084efa5b670ca4b5ebdbf8b1837c9690c0719118870ac8211a Fetch the majority-committed record by its complete primary key without a cache.
async fn load(app: &App, id: &Document) -> Result<Option<MandateRecord>> {
    Ok(app
        .store
        .durable_collection("companyMandates")
        .clone_with_type::<MandateRecord>()
        .find_one(doc! {"_id":id})
        .await?)
}

impl MandateGrant {
    // verus-boundary f84c6d18ec858c974e7091ef214106330bf03350740a2eb43054acfb66c5532f Project the identity, workspace and time facts into mandate_grant. Do not probe a different tenant's staff records when registering a mandate.
    fn valid(&self, actor: &str, limit: MandateLimit, now: i64) -> bool {
        let d = &self.delegate;
        policy::mandate_grant(
            d.subject != actor,
            [&d.organization_id, &d.subject, &d.appointment_id]
                .iter()
                .all(|id| canonical_uuid(id.as_bytes()))
                && guild::employee_ids(&d.workspace_id, &d.agent_id)
                && d.scope.trim() == d.scope
                && policy::valid_name(d.scope.len(), d.scope.chars().any(char::is_control)),
            departments::valid(&self.workspace_id, "wsp_") && self.version > 0,
            limit.role || limit.goal || limit.acceptance,
            self.from,
            limit.until,
            now,
        )
    }

    // verus-boundary 8ce646a9e847aebbac1781f18ebaf0cba86e2da5def454c53d006e00e35d4a10 Resolve the pinned workflow version and step against the local department journal in the target workspace.
    async fn current(
        &self,
        app: &App,
        issuer: &str,
        target: &str,
        limit: MandateLimit,
    ) -> Result<Option<PublicationScope>> {
        let publish = self.action == MandateAction::Publish;
        let Some((role, within)) = blueprint::mandate_scope(
            app,
            issuer,
            target,
            &self.workflow,
            self.version,
            &self.step,
            publish.then_some((limit.role, limit.goal, limit.acceptance)),
        )
        .await?
        else {
            return Ok(None);
        };
        let mapped =
            departments::mandate_mapping(app, issuer, target, &self.workspace_id, &role).await?;
        Ok(mapped.then_some(if within {
            PublicationScope::WithinScope
        } else {
            PublicationScope::Blocked
        }))
    }
}

impl MandateRecord {
    // verus-boundary 1367d80ecc7a4c02472c590c9d42570df74f3d9a8101d755b2cb9ea18bd5cbcf Decode the immutable grant and most recent field bounds. A terminal revocation does not erase earlier receipts.
    fn summary(&self) -> Result<MandateSummary> {
        let Some(MandateChange::Grant { grant, .. }) = self.history.first().map(|e| &e.change)
        else {
            return Err(LOST);
        };
        let last = self.history.last().ok_or(LOST)?;
        let limit = self
            .history
            .iter()
            .rev()
            .find_map(|r| match r.change {
                MandateChange::Grant { limit, .. } | MandateChange::Narrow { limit } => Some(limit),
                MandateChange::Revoke {} => None,
            })
            .ok_or(LOST)?;
        Ok(MandateSummary {
            mandate_id: self.mandate_id.clone(),
            revision: self.revision,
            grant: grant.as_ref().clone(),
            limit,
            revoked: matches!(last.change, MandateChange::Revoke {}),
        })
    }

    // verus-boundary 2009e666b6778f4ece60ba6965e58d235fd01bae44ddbf9273186a13fd8d3d86 Compare a typed command against the actor, key, base and exact action committed in this scoped journal.
    fn replay(&self, cmd: &MandateCommand) -> Result<Option<MandateReceipt>> {
        let Some(r) = self.history.iter().find(|r| r.request_id == cmd.request_id) else {
            return Ok(None);
        };
        if !policy::same_account(r.issuer == cmd.issuer, r.subject == cmd.subject)
            || r.revision.checked_sub(1) != Some(cmd.expected_revision)
            || r.change != cmd.change
        {
            return Err(STALE);
        }
        Ok(Some(r.clone()))
    }

    // verus-boundary 8f7bd7fee6862f809eac18b556371504036470525d6648a2ca144665fde45452 Verify mandate_change and mandate_narrow before opening a write. Revoke remains available when a workflow has moved on or the employee has left.
    async fn edit(&self, app: &App, org: &str, input: &MandateCommand, at: i64) -> Result<()> {
        let previous = if self.history.is_empty() {
            None
        } else {
            Some(self.summary()?)
        };
        if !policy::mandate_change(
            self.revision,
            input.expected_revision,
            previous.as_ref().is_some_and(|p| p.revoked),
            matches!(input.change, MandateChange::Grant { .. }),
            self.mandate_id == input.request_id,
        ) {
            return Err(STALE);
        }
        match &input.change {
            MandateChange::Grant { grant, limit } => {
                if !grant.valid(&input.subject, *limit, at) {
                    return Err(BAD);
                }
                if grant
                    .current(app, &input.issuer, org, *limit)
                    .await?
                    .is_none()
                {
                    return Err(STALE);
                }
            }
            MandateChange::Narrow { limit } => {
                let prior = previous.ok_or(STALE)?;
                if !policy::mandate_narrow(prior.limit.tuple(), limit.tuple(), prior.grant.from, at)
                {
                    return Err(STALE);
                }
            }
            MandateChange::Revoke {} => {}
        }
        Ok(())
    }
}

/// Read the company's outgoing mandates. Pages are ordered by immutable UUID, irrespective of expiry.
#[utoipa::path(get,path="/api/v1/companies/{organization}/mandates",operation_id="listCompanyMandates",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("after"=Option<String>,Query)),
    responses((status=200,body=MandatePage),(status=400,description="Invalid cursor"),(status=401,description="Sign in"),(status=403,description="Administrator required"),(status=404,description="Unavailable"),(status=503,description="Unconfirmed")))]
// verus-boundary ac46eadc84990e6358181561340c705e2c7bbba497b4b418c356a8f8b0450e0a Seek on the compound _id, retaining a bounded page of administrative scope summaries and no other tenants.
async fn list_mandates(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    query: std::result::Result<Query<Cursor>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<MandatePage>> {
    let m = authorize(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    let after = query.map_err(|_| BAD)?.0.after;
    if after
        .as_ref()
        .is_some_and(|s| !canonical_uuid(s.as_bytes()))
    {
        return Err(BAD);
    }
    let mut rows = app
        .store
        .durable_collection("companyMandates")
        .clone_with_type::<MandateRecord>()
        .find(
            doc! {"_id":{"$gt":key(&m.issuer,&org,after.as_deref().unwrap_or("")),
            "$lt":key(&m.issuer,&org,"~")}},
        )
        .sort(doc! {"_id":1})
        // Only the first grant and final bounds (possibly followed by a
        // revocation) are needed. Leave the full history for the detail view.
        .projection(
            doc! {"_id":0,"mandateId":1,"revision":1,"history":{"$cond":[
                {"$lte":["$revision",3]}, "$history",
                {"$concatArrays":[{"$slice":["$history",1]},{"$slice":["$history",-2]}]}
            ]}},
        )
        .limit(21)
        .await?;
    let mut items = Vec::new();
    while let Some(record) = rows.try_next().await? {
        items.push(record.summary()?);
    }
    let next = crate::pagination::retain_page(&mut items, 20).map(|i| items[i].mandate_id.clone());
    Ok(Json(MandatePage {
        issuer: m.issuer,
        subject: m.subject,
        organization_id: org,
        at: identity::now() as i64,
        items,
        next,
    }))
}

/// Recover a target company's original administrative receipts, including changes made before revocation.
#[utoipa::path(get,path="/api/v1/companies/{organization}/mandates/{mandate}",operation_id="getCompanyMandate",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("mandate"=String,Path)),
    responses((status=200,body=MandateRecord),(status=401,description="Sign in"),(status=403,description="Administrator required"),(status=404,description="Unavailable"),(status=503,description="Unconfirmed")))]
// verus-boundary 55d2c7181c14f3c70a711f2b49b6778c0f584bc216818a8ca768d86ccc632a2f Read the target's original receipts only after re-authenticating the current administrator.
async fn read_mandate(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, id)): Path<(String, String)>,
) -> Result<Json<MandateRecord>> {
    let m = authorize(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    if !canonical_uuid(id.as_bytes()) {
        return Err(MISSING);
    }
    Ok(Json(
        load(&app, &key(&m.issuer, &org, &id))
            .await?
            .ok_or(MISSING)?,
    ))
}

/// Grant once using the mandate UUID as the first requestId. Narrow or revoke with a new UUID and the current revision. No command performs a business action.
#[utoipa::path(put,path="/api/v1/companies/{organization}/mandates/{mandate}",operation_id="updateCompanyMandate",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("mandate"=String,Path)),request_body=MandateCommand,
    responses((status=200,body=MandateReceipt),(status=400,description="Invalid mandate"),(status=401,description="Sign in"),(status=403,description="Administrator required"),(status=404,description="Unavailable"),(status=409,description="Revision or account changed"),(status=413,description="Mandate capacity"),(status=503,description="Read the original mandate before retrying")))]
// verus-boundary 94bfaf22e94201758c4bc6ba6d91d0d2818fc74b99802742610fe27f9b34576c Check live membership again after resolving the workflow. One majority CAS stores scope changes and receipts together. Recover a lost response by key without sending again.
async fn change_mandate(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, id)): Path<(String, String)>,
    payload: std::result::Result<Json<MandateCommand>, JsonRejection>,
) -> Result<Json<MandateReceipt>> {
    let (account, _, _) = bound(&app, &headers, &Method::PUT, &org, CompanyAction::Manage).await?;
    let Json(input) = payload.map_err(|_| BAD)?;
    if !policy::same_account(
        account.issuer == input.issuer,
        account.subject == input.subject,
    ) {
        return Err(ApiError(StatusCode::CONFLICT, "account_changed"));
    }
    if !canonical_uuid(id.as_bytes()) || !canonical_uuid(input.request_id.as_bytes()) {
        return Err(BAD);
    }
    let pk = key(&account.issuer, &org, &id);
    let mut record = load(&app, &pk).await?.unwrap_or_else(|| MandateRecord {
        mandate_id: id.clone(),
        revision: 0,
        history: vec![],
    });
    if let Some(r) = record.replay(&input)? {
        return Ok(Json(r));
    }
    record
        .edit(&app, &org, &input, identity::now() as i64)
        .await?;
    if account.role(&org).await? != "admin" {
        return Err(DENIED);
    }
    let at = identity::now() as i64;
    let prior = record.revision;
    let receipt = MandateReceipt {
        channel: if account.via_browser() {
            MandateChannel::Browser
        } else {
            MandateChannel::Service
        },
        issuer: account.issuer,
        subject: account.subject,
        organization_id: org,
        mandate_id: id,
        request_id: input.request_id.clone(),
        revision: prior + 1,
        recorded_at: at,
        change: input.change.clone(),
    };
    record.revision = receipt.revision;
    record.history.push(receipt.clone());
    let summary = record.summary()?;
    if !summary.revoked && at >= summary.limit.until {
        return Err(STALE);
    }
    let mut row = bson::serialize_to_document(&record).map_err(|_| LOST)?;
    row.insert("_id", &pk);
    if !summary.revoked
        && !crate::chart_policy::fits(bson::serialize_to_vec(&row).map_err(|_| LOST)?.len())
    {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "mandate_capacity"));
    }
    let write = app
        .store
        .durable_collection("companyMandates")
        .replace_one(doc! {"_id":&pk,"revision":prior}, row)
        .upsert(prior == 0)
        .await;
    let conflict = match write {
        Ok(r) if r.modified_count == 1 || r.upserted_id.is_some() => return Ok(Json(receipt)),
        Ok(_) => true,
        Err(e) => store::duplicate_key(&e),
    };
    let failure = if conflict { STALE } else { LOST };
    Ok(Json(
        load(&app, &pk)
            .await?
            .ok_or(failure)?
            .replay(&input)?
            .ok_or(failure)?,
    ))
}

/// Read only the terms addressed to this company and personal subject. This never authorizes a change or discloses workflow contents.
#[utoipa::path(get,path="/api/v1/companies/{organization}/representations/{target}/{mandate}",operation_id="getCompanyRepresentation",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("target"=String,Path),("mandate"=String,Path)),
    responses((status=200,body=RepresentationView),(status=401,description="Sign in"),(status=403,description="Membership required"),(status=404,description="No current representation"),(status=409,description="Mapping changed"),(status=503,description="Unconfirmed")))]
// verus-boundary 75a361f3f708fd6b34512ed03e411df47036c0e763ddd86991e90d2b85aab306 Authenticate against the delegate's company, check the appointment, reload the target revision and return only the current grant. Never borrow the target administrator's session.
async fn representation(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, target, id)): Path<(String, String, String)>,
) -> Result<Json<RepresentationView>> {
    let (account, role, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Read).await?;
    if !canonical_uuid(target.as_bytes()) || !canonical_uuid(id.as_bytes()) || role == "viewer" {
        return Err(MISSING);
    }
    let pk = key(&account.issuer, &target, &id);
    let mandate = load(&app, &pk).await?.ok_or(MISSING)?.summary()?;
    let d = &mandate.grant.delegate;
    let principal = d.organization_id == org && d.subject == account.subject;
    if !principal || mandate.revoked {
        return Err(MISSING);
    }
    let live = account.role(&org).await?;
    let appointed = staffing::mandate_presence(&app, &account, d).await?;
    let current = mandate
        .grant
        .current(&app, &account.issuer, &target, mandate.limit)
        .await?;
    let latest = load(&app, &pk).await?.ok_or(MISSING)?;
    let at = identity::now() as i64;
    if !policy::mandate_visible(
        mandate.revoked,
        (mandate.grant.from, mandate.limit.until),
        at,
        principal,
        live == role,
        appointed,
        current.is_some() && latest.revision == mandate.revision,
    ) {
        return Err(MISSING);
    }
    Ok(Json(RepresentationView {
        issuer: account.issuer,
        subject: account.subject,
        organization_id: org,
        target,
        at,
        publication_scope: current.filter(|_| mandate.grant.action == MandateAction::Publish),
        mandate,
    }))
}

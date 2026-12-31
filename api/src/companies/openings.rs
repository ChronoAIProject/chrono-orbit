use super::*;

const UNCONFIRMED: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "opening_unconfirmed");
const OTHER_PENDING: ApiError = ApiError(StatusCode::CONFLICT, "creation_pending");

#[derive(Deserialize, Serialize, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) enum OpeningState {
    Draft,
    Pending,
    Created,
}

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Opening {
    issuer: String,
    subject: String,
    request_id: String,
    name: String,
    state: OpeningState,
    organization_id: Option<String>,
}

#[derive(Deserialize)]
struct Created {
    id: String,
    your_role: String,
}

// verus-boundary 04ac6a9a6944821e262b69b0f348beb5791cb146eaf862ceaad2849f936da398 Filters the personal operation journal by verified issuer and subject, projecting created operations only for visible, unbound admin memberships.
pub(super) async fn outstanding(
    app: &App,
    account: &CompanyAccount,
    organizations: &[Organization],
) -> Result<Vec<Opening>> {
    let visible: HashMap<_, _> = organizations
        .iter()
        .map(|row| (row.organization_id.as_str(), row))
        .collect();
    let mut rows = app
        .store
        .openings()
        .await?
        .clone_with_type::<Opening>()
        .find(doc! {"issuer":&account.issuer, "subject":&account.subject})
        .await?;
    let mut result = Vec::new();
    while let Some(row) = rows.try_next().await? {
        let org = row
            .organization_id
            .as_deref()
            .and_then(|id| visible.get(id));
        if company_policy::outstanding_opening(
            row.state == OpeningState::Created,
            org.is_some_and(|o| o.role == "admin"),
            org.is_some_and(|o| o.company.is_some()),
        ) {
            result.push(row);
        }
    }
    Ok(result)
}

// verus-boundary a55337eefa973b3acc7888c8d1abe0adae45f7e3c0eadcd607f5b7f4abea9bad Encodes the validated request key under the authenticated personal issuer and subject.
fn key(account: &CompanyAccount, request: &str) -> Result<Document> {
    if !canonical_uuid(request.as_bytes()) {
        return Err(invalid("invalid_request"));
    }
    Ok(doc! {"issuer":&account.issuer, "subject":&account.subject, "requestId":request})
}

// verus-boundary b7cda5e010afb6e01c70320419f88c2b5661ecfb4811ac66ad240074d896b75f Checks the account and the public NyxID display_name limit before constructing an immutable draft value.
fn validate<'a>(account: &CompanyAccount, input: &'a BindCompany) -> Result<&'a str> {
    if !company_policy::same_account(
        input.issuer == account.issuer,
        input.subject == account.subject,
    ) {
        return Err(ApiError(StatusCode::CONFLICT, "account_changed"));
    }
    let name = input.name.trim();
    if !company_policy::opening_name(
        name.len(),
        input.name.chars().any(char::is_control),
        name.chars().count(),
    ) {
        return Err(invalid("invalid_input"));
    }
    Ok(name)
}

// verus-boundary 1e0816ca3d4ebf16dea5bf1e29d7222875141cbad574500501a613bc780d4e09 Reads the original request from the majority journal, rechecking a stored UUID against live membership before returning the receipt.
async fn receipt(
    app: &App,
    account: &CompanyAccount,
    id: &Document,
    name: Option<&str>,
) -> Result<Json<Opening>> {
    let row = app
        .store
        .openings()
        .await?
        .clone_with_type::<Opening>()
        .find_one(id.clone())
        .await?
        .ok_or(MISSING)?;
    if let Some(org) = &row.organization_id {
        if account.role(org).await? != "admin" {
            return Err(MISSING);
        }
    }
    if name.is_some_and(|s| s != row.name) {
        return Err(ApiError(StatusCode::CONFLICT, "opening_changed"));
    }
    Ok(Json(row))
}

/// Save a personal draft. Matching account:read proxy delegation is sufficient. No NyxID write.
#[utoipa::path(put, path="/api/v1/company-openings/{request}", operation_id="draftCompanyOpening",
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    params(("request"=String, Path, description="Personal request UUID preserved for the lifetime of this operation")),
    request_body=BindCompany,
    responses((status=200, body=Opening), (status=400, description="Invalid request UUID or name"),
        (status=401, description="Sign in again"), (status=403, description="Personal account required"),
        (status=404, description="Receipt unavailable"), (status=409, description="Changed account or input"),
        (status=503, description="Check the original request")))]
// verus-boundary 6759dbf8225ab81a757c381645464ab38e5b34975ddcb5ec7a69996c7b660350 Inserts a draft under a unique personal key and reads back the original payload on duplicate.
pub(super) async fn draft(
    State(app): State<App>,
    headers: HeaderMap,
    Path(request): Path<String>,
    Json(input): Json<BindCompany>,
) -> Result<Json<Opening>> {
    let account = CompanyAccount::authenticate(&app, &headers, &Method::PUT).await?;
    let id = key(&account, &request)?;
    let name = validate(&account, &input)?;
    let mut row = id.clone();
    row.extend(doc! {"name":name, "state":"draft"});
    if let Err(error) = app.store.openings().await?.insert_one(row).await {
        if !store::duplicate_key(&error) {
            return Err(UNCONFIRMED);
        }
    }
    receipt(&app, &account, &id, Some(name)).await
}

/// Look up this person's original opening. Pending means that no unambiguous creation receipt exists.
/// There is no name-based recovery or automatic retry. Proxy calls need matching account:read delegation.
#[utoipa::path(get, path="/api/v1/company-openings/{request}", operation_id="getCompanyOpening",
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    params(("request"=String, Path)),
    responses((status=200, body=Opening), (status=400, description="Invalid request UUID"),
        (status=401, description="Sign in again"), (status=403, description="Personal account required"),
        (status=404, description="Receipt unavailable"), (status=409, description="Account changed"),
        (status=503, description="Verification unavailable")))]
// verus-boundary 9848891b5685e49c4c170eb238ea76e446cf7aa239d4419d6016ffb1b589753e Delegates read-only recovery to receipt with the authenticated original personal request key.
pub(super) async fn check(
    State(app): State<App>,
    headers: HeaderMap,
    Path(request): Path<String>,
) -> Result<Json<Opening>> {
    let account = CompanyAccount::authenticate(&app, &headers, &Method::GET).await?;
    receipt(&app, &account, &key(&account, &request)?, None).await
}

/// Confirm the original draft. Only a verified human grant may create a NyxID organization.
/// Proxy account:read delegation leaves the draft unchanged. A created UUID is ready for bindCompany.
/// Pending operations block new creations for this person. Never resend an unconfirmed creation.
#[utoipa::path(put, path="/api/v1/company-openings/{request}/confirmation", operation_id="confirmCompanyOpening",
    security(("NyxIDProxy"=[]), ("BrowserSession"=[])),
    params(("request"=String, Path)), request_body=BindCompany,
    responses((status=200, body=Opening), (status=400, description="Invalid request UUID or name"),
        (status=401, description="Sign in again"), (status=403, description="Personal creation refused, draft retained"),
        (status=404, description="No visible draft"), (status=409, description="Account changed, changed draft or another creation pending"),
        (status=503, description="Query original request")))]
// verus-boundary aec55cd2da4e211b0df2ee816e376133b2e2081c12184cd0a9147080d2a4bc20 Acquires a majority draft-to-pending transition, applies create_once and sends a single human request before recording the authoritative reply.
pub(super) async fn confirm(
    State(app): State<App>,
    headers: HeaderMap,
    Path(request): Path<String>,
    Json(input): Json<BindCompany>,
) -> Result<Json<Opening>> {
    let account = CompanyAccount::authenticate(&app, &headers, &Method::PUT).await?;
    let id = key(&account, &request)?;
    let name = validate(&account, &input)?;
    let original = receipt(&app, &account, &id, Some(name)).await?;
    let post = account.organization_request(&app, name)?;
    let personal = post.is_some();
    let Some(post) = post else {
        return Ok(original);
    };
    let draft = original.state == OpeningState::Draft;
    if !draft {
        return Ok(original);
    }
    let journal = app.store.openings().await?;
    let mut filter = id.clone();
    filter.extend(doc! {"state":"draft", "name":name});
    let claim = journal
        .update_one(filter, doc! {"$set":{"state":"pending"}})
        .await
        .map_err(|error| {
            if store::duplicate_key(&error) {
                OTHER_PENDING
            } else {
                UNCONFIRMED
            }
        })?;
    if !company_policy::create_once(personal, draft, claim.modified_count) {
        return receipt(&app, &account, &id, Some(name)).await;
    }

    // NyxID assigns a UUID inside POST. Even a failure after its transaction can lose the reply.
    // Keep the claim on timeout, crash, malformed success, or any ambiguous HTTP failure.
    use nyxid_client::Transport as _;
    if let Ok(reply) = identity::Transport(app.http.clone())
        .send(post, 1024 * 1024)
        .await
    {
        let status = reply.status().as_u16();
        let mut pending = id.clone();
        pending.insert("state", "pending");
        if company_policy::creation_denied(status) {
            journal
                .update_one(pending, doc! {"$set":{"state":"draft"}})
                .await?;
            return Err(if status == 401 {
                ApiError(StatusCode::UNAUTHORIZED, "organization_sign_in_required")
            } else {
                DENIED
            });
        }
        if let Ok(org) = serde_json::from_slice::<Created>(reply.body()) {
            if company_policy::created_organization(
                status,
                canonical_uuid(org.id.as_bytes()),
                org.your_role == "admin",
            ) {
                journal
                    .update_one(
                        pending,
                        doc! {"$set":{"state":"created","organizationId":org.id}},
                    )
                    .await?;
            }
        }
    }
    receipt(&app, &account, &id, Some(name)).await
}

//! Prompt content is data. Never interpret it as a grant, a service target or executable code.
use super::*;
use crate::profile_policy as policy;
use mongodb::bson;
use ring::digest::{digest, SHA256};

const BAD: ApiError = ApiError(StatusCode::BAD_REQUEST, "profile_input");
const CONFLICTING: ApiError = ApiError(StatusCode::CONFLICT, "profile_conflict");
const UNCERTAIN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "profile_unconfirmed");
type Target = (String, String, String);

#[derive(Serialize, Deserialize, Clone, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ProfileLayers {
    mission: String,
    values: String,
    boundaries: String,
    language: String,
    output: String,
    position: String,
    task: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum ProfileChange {
    Publish {
        profile: ProfileLayers,
        #[serde(default)]
        #[schema(required = true)]
        topic: String,
        limit: usize,
    },
    Restore {
        version: i64,
    },
    Snapshot {
        backend: String,
        model: String,
        #[serde(default)]
        #[schema(required = true)]
        topic: String,
        limit: usize,
    },
}

#[derive(Serialize, Deserialize, Clone, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ProfileEdit {
    issuer: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    change: ProfileChange,
}

#[derive(Serialize, Deserialize, Clone, ToSchema)]
pub(super) struct ProfileEntry {
    revision: i64,
    version: i64,
    edit: ProfileEdit,
    rendered: ProfileLayers,
    digest: String,
}

#[derive(Serialize, Deserialize, Default, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct ProfileHistory {
    revision: i64,
    receipts: Vec<ProfileEntry>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct ProfileView {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    agent_id: String,
    #[serde(flatten)]
    history: ProfileHistory,
}

// verus-boundary 1bc7b2a06b33c677cb987e2a4063efe3ba8705ed76aa210ac1799c199156f3a1 Converts text to UTF-8 length, detects control characters, reserved markers and unexpanded placeholders for field.
fn validate_text(value: &str, code: &'static str, template: bool) -> Result<()> {
    let lower = value.to_ascii_lowercase();
    let reserved = [
        "api_key",
        "apikey",
        "api-key",
        "{{secret",
        "password",
        "private_key",
        "private key",
        "bearer ",
        "access_token",
        "refresh_token",
        "authorization:",
        "sk-",
        "nyx_",
        "密钥",
        "口令",
    ]
    .iter()
    .any(|k| lower.contains(k));
    let rest = if template {
        value.replace("{{topic}}", "")
    } else {
        value.to_string()
    };
    if policy::field(
        value.len(),
        !value.trim().is_empty() && !value.chars().any(char::is_control),
        reserved,
        rest.contains(['{', '}']),
    ) {
        Ok(())
    } else {
        Err(invalid(code))
    }
}

impl ProfileLayers {
    // verus-boundary a11b02fe4ba0535e74b91624f6fa64bcca003018f397a5d885e20b7aa0aacd65 Encodes each named source separately. Only the task layer may substitute the approved topic variable.
    fn render(&self, topic: &str, limit: usize) -> Result<Self> {
        for (value, code) in [
            (self.mission.as_str(), "profile_mission"),
            (&self.values, "profile_values"),
            (&self.boundaries, "profile_boundaries"),
            (&self.language, "profile_language"),
            (&self.output, "profile_output"),
            (&self.position, "profile_position"),
            (topic, "profile_topic"),
        ] {
            validate_text(value, code, false)?;
        }
        validate_text(&self.task, "profile_task", true)?;
        let mut result = self.clone();
        result.task = self.task.replace("{{topic}}", topic);
        let bytes = serde_json::to_vec(&result).map_err(|_| BAD)?;
        if !policy::fits(bytes.len(), limit) {
            return Err(invalid("profile_limit"));
        }
        Ok(result)
    }
}

impl ProfileHistory {
    // verus-boundary e9b79f6940ad9915c42107c9cbd1a5989ad7274392b35ead6dd7296358c7b73c Resolve a previously published version from this exact employee's own journal. Runs never become publications.
    fn lookup(&self, version: i64) -> Result<&ProfileEntry> {
        let item = self
            .receipts
            .iter()
            .find(|r| r.revision == version)
            .ok_or(CONFLICTING)?;
        if !policy::published(
            version,
            self.revision,
            matches!(item.edit.change, ProfileChange::Publish { .. }),
        ) {
            return Err(CONFLICTING);
        }
        Ok(item)
    }
    // verus-boundary 330cb57df5d81d1bd4c9675e55f094b2bbb1ba8484cad4997fc3aae00754b632 Decode typed edits, enforce advance and published, and fingerprint the exact serialized layered input.
    fn prepare(&self, edit: ProfileEdit) -> Result<ProfileEntry> {
        let revision = policy::advance(self.revision, edit.expected_revision).ok_or(CONFLICTING)?;
        let (version, rendered) = match &edit.change {
            ProfileChange::Publish {
                profile,
                topic,
                limit,
            } => (revision, profile.render(topic, *limit)?),
            ProfileChange::Restore { version } => {
                (*version, self.lookup(*version)?.rendered.clone())
            }
            ProfileChange::Snapshot {
                backend,
                model,
                topic,
                limit,
            } => {
                validate_text(backend, "profile_backend", false)?;
                validate_text(model, "profile_model", false)?;
                let version = self.receipts.last().ok_or(CONFLICTING)?.version;
                let ProfileChange::Publish { profile, .. } = &self.lookup(version)?.edit.change
                else {
                    return Err(CONFLICTING);
                };
                (version, profile.render(topic, *limit)?)
            }
        };
        let bytes = serde_json::to_vec(&rendered).map_err(|_| BAD)?;
        let digest = digest(&SHA256, &bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(ProfileEntry {
            revision,
            version,
            edit,
            rendered,
            digest,
        })
    }
    // verus-boundary db2972dc3a5cac0598120421bdde9564d65431d17599536b5b91c00698745841 Look up the immutable receipt and compare the typed edit, including expected revision.
    fn replay(&self, edit: &ProfileEdit) -> Result<Option<ProfileEntry>> {
        let Some(row) = self
            .receipts
            .iter()
            .find(|r| r.edit.request_id == edit.request_id)
        else {
            return Ok(None);
        };
        if policy::replay(
            row.edit.issuer == edit.issuer,
            row.edit.subject == edit.subject,
            row.edit.request_id == edit.request_id,
            row.edit == *edit,
        ) {
            Ok(Some(row.clone()))
        } else {
            Err(CONFLICTING)
        }
    }
}

struct Journal {
    account: CompanyAccount,
    id: Document,
    rows: Collection<Document>,
}

impl Journal {
    // verus-boundary 649437bd50bbf53991ee276fccdfbd8fa07bbc945ca5186124b895ab972c1d19 Resolve a bound organization under current management authority before any scoped data access.
    async fn open(
        app: &App,
        headers: &HeaderMap,
        method: &Method,
        target: &Target,
    ) -> Result<Self> {
        let (org, ws, agent) = target;
        if !guild::employee_ids(ws, agent) {
            return Err(MISSING);
        }
        let (account, _, _) = bound(app, headers, method, org, CompanyAction::Manage).await?;
        let id =
            doc! {"issuer":&account.issuer,"organizationId":org,"workspaceId":ws,"agentId":agent};
        Ok(Self {
            account,
            id,
            rows: app.store.durable_collection("employeeProfiles"),
        })
    }
    // verus-boundary 0fa8cc60f7716438d805bac0bf4f25730cebba9df7a7d0fc642d0a246e0a10ba Compare the submitted account context to the live personal identity, and validate the canonical operation UUID.
    fn check(&self, edit: &ProfileEdit) -> Result<()> {
        if !company_policy::same_account(
            self.account.issuer == edit.issuer,
            self.account.subject == edit.subject,
        ) {
            return Err(ApiError(StatusCode::CONFLICT, "account_changed"));
        }
        if !canonical_uuid(edit.request_id.as_bytes()) {
            return Err(BAD);
        }
        Ok(())
    }
    // verus-boundary 270aa47c898a4225ae96940e57271d2462bbcb3dfa3490d00aca69c0bb423d80 Majority read from MongoDB. A missing journal identifies a new employee profile.
    async fn read(&self) -> Result<ProfileHistory> {
        read_history(&self.rows, &self.id).await
    }
    // verus-boundary 13ab1b80cb6c3e57aa3b3bdbc5d8fe19eb941f4059acac55b2e9fb396459ad98 Persist the version and receipt in one conditional majority write. Resolve uncertain writes by exact key only.
    async fn append(
        &self,
        mut current: ProfileHistory,
        row: ProfileEntry,
        employed: bool,
    ) -> Result<ProfileEntry> {
        let previous = current.revision;
        current.revision = row.revision;
        current.receipts.push(row.clone());
        let mut doc = bson::serialize_to_document(&current).map_err(|_| BAD)?;
        doc.insert("_id", &self.id);
        let len = bson::serialize_to_vec(&doc).map_err(|_| BAD)?.len();
        if !policy::commit(employed, len) {
            return Err(if employed {
                invalid("profile_limit")
            } else {
                DENIED
            });
        }
        let written = self
            .rows
            .replace_one(doc! {"_id":&self.id,"revision":previous}, doc)
            .upsert(previous == 0)
            .await;
        let conflict = match written {
            Ok(r) if r.matched_count == 1 || r.upserted_id.is_some() => return Ok(row),
            Ok(_) => true,
            Err(e) => store::duplicate_key(&e),
        };
        self.read()
            .await?
            .replay(&row.edit)?
            .ok_or(if conflict { CONFLICTING } else { UNCERTAIN })
    }
}

/// Read the immutable profile history for the selected employee. Requires live company management rights.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/profile",operation_id="getEmployeeProfile",
security(("NyxIDProxy"=[]),("BrowserSession"=[])),
params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),

responses((status=200,body=ProfileView),(status=400,description="Invalid field or input limit"),(status=401,description="Sign in"),
(status=403,description="Administrator or personal Guild authority required"),(status=404,description="Unknown target"),
(status=409,description="Changed account, version or input"),(status=503,description="Unconfirmed. Read the journal.")))]
// verus-boundary c5232cd3bf085f2a1052c6868a6219314b91d7eadb69779ffc1f60fff0da8f23 Read the immutable profile history for the selected employee. Requires live company management rights.
pub(super) async fn history(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
) -> Result<Json<ProfileView>> {
    let journal = Journal::open(&app, &headers, &Method::GET, &target).await?;
    let history = journal.read().await?;
    Ok(Json(ProfileView {
        issuer: journal.account.issuer,
        subject: journal.account.subject,
        organization_id: target.0,
        workspace_id: target.1,
        agent_id: target.2,
        history,
    }))
}

/// Preview isolated prompt layers and validate the selected revision without writing or running a task.
#[utoipa::path(post,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/profile/preview",operation_id="previewEmployeeProfile",
security(("NyxIDProxy"=[]),("BrowserSession"=[])),
params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
request_body=ProfileEdit,
responses((status=200,body=ProfileLayers),(status=400,description="Invalid field or input limit"),(status=401,description="Sign in"),
(status=403,description="Administrator or personal Guild authority required"),(status=404,description="Unknown target"),
(status=409,description="Changed account, version or input"),(status=503,description="Unconfirmed. Read the journal.")))]
// verus-boundary ab2e72a1205b545470658c995c269ef538fdb7a391804352641b1faf9d6919b1 Preview isolated prompt layers and validate the selected revision without writing or running a task.
pub(super) async fn preview(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
    input: std::result::Result<Json<ProfileEdit>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ProfileLayers>> {
    let journal = Journal::open(&app, &headers, &Method::POST, &target).await?;
    let Json(edit) = input.map_err(|_| BAD)?;
    journal.check(&edit)?;
    Ok(Json(journal.read().await?.prepare(edit)?.rendered))
}

/// Pin a profile, restore a previous publication or snapshot a run. Only live Guild authority can change history. No execution is dispatched.
#[utoipa::path(put,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/profile",operation_id="updateEmployeeProfile",
security(("NyxIDProxy"=[]),("BrowserSession"=[])),
params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
request_body=ProfileEdit,
responses((status=200,body=ProfileEntry),(status=400,description="Invalid field or input limit"),(status=401,description="Sign in"),
(status=403,description="Administrator or personal Guild authority required"),(status=404,description="Unknown target"),
(status=409,description="Changed account, version or input"),(status=503,description="Unconfirmed. Read the journal.")))]
// verus-boundary 0ef5314a79cc2f98e502c8b9b5c016651465e0bbb6ed5ed122368d01954e8162 Pin a profile, restore a previous publication or snapshot a run. Only live Guild authority can change history. No execution is dispatched.
pub(super) async fn commit(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
    input: std::result::Result<Json<ProfileEdit>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ProfileEntry>> {
    let journal = Journal::open(&app, &headers, &Method::PUT, &target).await?;
    let Json(edit) = input.map_err(|_| BAD)?;
    journal.check(&edit)?;
    let book = journal.read().await?;
    if let Some(saved) = book.replay(&edit)? {
        return Ok(Json(saved));
    }
    let row = book.prepare(edit)?;
    let (org, ws, agent) = &target;
    let employed = guild::Guild::personal(&app, &journal.account)?
        .verify_agent(org, ws, agent)
        .await?
        .employed;
    let checked = Journal::open(&app, &headers, &Method::PUT, &target).await?;
    checked.check(&row.edit)?;
    checked.append(book, row, employed).await.map(Json)
}

// verus-boundary 0449663d6bf3758df90f666d3301942683ea33d71871b6b8f78b63f1da7053cb Shared majority lookup of the exact tenant and employee key for history and authorized offline sampling.
async fn read_history(rows: &Collection<Document>, id: &Document) -> Result<ProfileHistory> {
    Ok(rows
        .clone_with_type::<ProfileHistory>()
        .find_one(doc! {"_id":id})
        .await?
        .unwrap_or_default())
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct QualityPin {
    pub revision: i64,
    pub active: i64,
    pub baseline_digest: String,
    pub candidate_digest: String,
    pub key_revision: i64,
    pub backend_revision: i64,
    pub restored: bool,
}

// verus-boundary 4b13c8aec1d04d34d019393298f8c936004e0241058514addf85a8a43c03876e Reads only local generation and pending state, never a key, external credential or backend body.
async fn generation(rows: &Collection<Document>, id: &Document) -> Result<i64> {
    let Some(doc) = rows
        .find_one(doc! {"_id":id})
        .projection(doc! {"revision":1,"pending":{"$ne":[{"$ifNull":["$pending",null]},null]}})
        .await?
    else {
        return Ok(0);
    };
    if !matches!(doc.get_bool("pending"), Ok(false)) {
        return Err(CONFLICTING);
    }
    doc.get_i64("revision").map_err(|_| UNCERTAIN)
}

// verus-boundary 322ef1c314d260250d9d247bd8f7563541c24b54ff348b2286e7b30afb4b8285 Authorized version pins from the existing lookup, using the live #25 management action only on initial selection and restore. Reviewers may compare only an already frozen target in their restricted ledger.
pub(crate) async fn quality_profile(
    app: &App,
    member: &CompanyMember,
    workspace: &str,
    agent: &str,
    baseline: i64,
    candidate: i64,
    selecting: bool,
) -> Result<QualityPin> {
    if selecting
        && !company_policy::allowed(
            CompanyAction::Manage,
            member.role == "admin",
            member.role == "member",
            member.role == "viewer",
        )
    {
        return Err(DENIED);
    }
    if !guild::employee_ids(workspace, agent) {
        return Err(MISSING);
    }
    let id = doc! {"issuer":&member.issuer,"organizationId":&member.organization_id,"workspaceId":workspace,"agentId":agent};
    let history = read_history(&app.store.durable_collection("employeeProfiles"), &id).await?;
    let left = history.lookup(baseline)?;
    let right = history.lookup(candidate)?;
    let current = history.receipts.last().ok_or(CONFLICTING)?;
    if left.rendered.position != right.rendered.position {
        return Err(CONFLICTING);
    }
    let key_revision = generation(app.store.employee_keys().await?, &id).await?;
    let backend_revision =
        generation(&app.store.durable_collection("employeeBackends"), &id).await?;
    Ok(QualityPin {
        revision: history.revision,
        active: current.version,
        baseline_digest: left.digest.clone(),
        candidate_digest: right.digest.clone(),
        key_revision,
        backend_revision,
        restored: matches!(current.edit.change,ProfileChange::Restore{version} if version==baseline)
            && current.digest == left.digest,
    })
}

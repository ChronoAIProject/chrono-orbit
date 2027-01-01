//! Product facts never live in employee profiles or the public staffing journal.
//! A package pins references; it cannot restore superseded content or confer access.
use super::*;
use crate::memory_policy as rule;
use ring::digest::{digest, SHA256};

const INVALID: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "invalid_memory");
const STALE: ApiError = ApiError(StatusCode::CONFLICT, "memory_conflict");
const NO_ACCESS: ApiError = ApiError(StatusCode::FORBIDDEN, "memory_denied");
const UNKNOWN_MEMORY: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "memory_unconfirmed");
type Target = (String, String, String);

#[derive(Serialize, Deserialize, Clone, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct MemoryAccess {
    appointment: String,
    profile_version: i64,
    project: Option<String>,
    /// Reserved. No current authority proves customer rights.
    customer: Option<String>,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) enum MemoryScope {
    Personal,
    Position,
    Project,
    Company,
}
#[derive(Serialize, Deserialize, Clone, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MemoryEntry {
    text: String,
    source: String,
    progress: String,
    until: i64,
    transfer: bool,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum MemoryChange {
    Grant {
        until: i64,
        evidence: String,
    },
    Revoke,
    Record {
        scope: MemoryScope,
        entry: MemoryEntry,
    },
    Correct {
        id: String,
        version: i64,
        entry: MemoryEntry,
    },
    Withdraw {
        id: String,
        version: i64,
    },
    Export,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct MemoryEdit {
    issuer: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    access: MemoryAccess,
    change: MemoryChange,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MemoryQuery {
    issuer: String,
    subject: String,
    access: MemoryAccess,
    term: String,
    package: Option<String>,
}
#[derive(Serialize, Deserialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct MemoryReceipt {
    request_id: String,
    revision: i64,
    subject: String,
    at: i64,
    profile_version: i64,
    fact: Option<String>,
    operation: String,
}
#[derive(Serialize, Deserialize, Clone, ToSchema)]
pub(super) struct MemoryFact {
    id: String,
    version: i64,
    scope: MemoryScope,
    entry: MemoryEntry,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct MemoryView {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    agent_id: String,
    access: MemoryAccess,
    revision: i64,
    valid_until: i64,
    facts: Vec<MemoryFact>,
    audit: Vec<MemoryReceipt>,
    excluded: usize,
    private_session: String,
}
#[derive(Serialize, Deserialize)]
struct Event {
    receipt: MemoryReceipt,
    agent: String,
    access: MemoryAccess,
    fingerprint: String,
}
#[derive(Serialize, Deserialize)]
struct Record {
    id: String,
    author: String,
    position: String,
    project: Option<String>,
    scope: MemoryScope,
    version: i64,
    entry: Option<MemoryEntry>,
}
#[derive(Serialize, Deserialize)]
struct Grant {
    agent: String,
    access: MemoryAccess,
    until: i64,
    evidence: String,
}
#[derive(Serialize, Deserialize)]
struct Package {
    id: String,
    agent: String,
    access: MemoryAccess,
    refs: Vec<(String, i64)>,
}
#[derive(Default, Serialize, Deserialize)]
struct Journal {
    revision: i64,
    events: Vec<Event>,
    items: Vec<Record>,
    grants: Vec<Grant>,
    packages: Vec<Package>,
}
struct Reader<'a> {
    staff: Staff<'a>,
    agent: &'a str,
    access: &'a MemoryAccess,
    position: String,
    book: StaffBook,
}

#[derive(Deserialize)]
struct ProfilePointer {
    revision: i64,
    receipts: Vec<ProfileVersion>,
}
#[derive(Deserialize)]
struct ProfileVersion {
    revision: i64,
    version: i64,
    edit: ProfileEditKind,
}
#[derive(Deserialize)]
struct ProfileEditKind {
    change: ProfileChangeKind,
}
#[derive(Deserialize)]
struct ProfileChangeKind {
    kind: String,
}

// verus-boundary 92012bcc8d51f7b1afbd1f6df2ee75d9542062b9e63153903de1f680d9769658 Read only the published version pointer, never profile or rendered prompt content.
pub(in crate::companies) async fn published_profile(
    app: &App,
    issuer: &str,
    org: &str,
    ws: &str,
    agent: &str,
    version: i64,
) -> Result<bool> {
    let id = doc! {"issuer":issuer,"organizationId":org,"workspaceId":ws,"agentId":agent};
    let c = app
        .store
        .durable_collection("employeeProfiles")
        .clone_with_type::<ProfilePointer>();
    let Some(profile)=c.find_one(doc!{"_id":id}).projection(doc!{"revision":1,"receipts.revision":1,"receipts.version":1,"receipts.edit.change.kind":1}).await? else{return Ok(false)};
    Ok(version > 0
        && version <= profile.revision
        && profile
            .receipts
            .last()
            .is_some_and(|v| v.revision == profile.revision && v.version == version)
        && profile.receipts.iter().any(|v| {
            v.revision == version && v.version == version && v.edit.change.kind == "publish"
        }))
}
impl Reader<'_> {
    // verus-boundary db9145808cdef5ccec192541d0ec1d30f6dd86fbe8748bc6cd1b92532163d246 Match this appointment's current publication before allowing a read or write.
    async fn published(&self) -> Result<bool> {
        published_profile(
            self.staff.app,
            &self.staff.account.issuer,
            self.staff.org,
            self.staff.workspace,
            self.agent,
            self.access.profile_version,
        )
        .await
    }
    // verus-boundary c9ee51de8867e8bf0677980dec43249e4b087ea027ff3734e85b81f63c1dd7bd Personal Guild operations are never attempted with a delegated grant. Only withdrawal and revocation can narrow local permissions without reading a fact.
    async fn authorize(&self, journal: &Journal, restrict: bool, grant: bool) -> Result<()> {
        let book = &self.book;
        let a = book
            .appointments
            .iter()
            .find(|v| v.id == self.access.appointment && v.agent_id == self.agent)
            .ok_or(NO_ACCESS)?;
        let p = book.position(&a.position)?;
        let now = identity::now() as i64;
        if !self.published().await? {
            return Err(STALE);
        }
        if !rule::context(
            self.access.customer.is_none(),
            self.staff.eligible(book, p, a, now),
            true,
            !book.duty.frozen(self.agent),
            self.access.project.is_some() && !grant,
            journal.authorized(self, now),
        ) {
            return Err(NO_ACCESS);
        }
        if !restrict {
            let live = self
                .staff
                .route(Selection {
                    position: self.position.clone(),
                    scope: p.job.scope.clone(),
                })
                .await?;
            if live.revision != book.revision || !live.agents.iter().any(|v| v == self.agent) {
                return Err(NO_ACCESS);
            }
        }
        Ok(())
    }
    // verus-boundary b7779efde83e8ea415cf7fdd704b20ba84338d8136cb9a716f741164fe03edf9 Recheck time, authority, profile pointers and roster revision after network calls. Missing or changed evidence invalidates this read or write.
    async fn confirm(&self, journal: &Journal, change_grant: bool) -> Result<i64> {
        if self.staff.account.role(self.staff.org).await? != "admin" {
            return Err(NO_ACCESS);
        }
        if self.staff.load().await?.revision != self.book.revision {
            return Err(STALE);
        }
        if !self.published().await? {
            return Err(STALE);
        }
        let now = identity::now() as i64;
        let a = self
            .book
            .appointments
            .iter()
            .find(|a| a.id == self.access.appointment)
            .ok_or(NO_ACCESS)?;
        if !self
            .staff
            .eligible(&self.book, self.book.position(&self.position)?, a, now)
            || (!change_grant && self.access.project.is_some() && !journal.authorized(self, now))
        {
            return Err(NO_ACCESS);
        }
        Ok(now)
    }
    // verus-boundary d19612d8e7ac1449a6e6cad6fd16c5791f1807700ab6262ca0b9ec1dcf006365 Use the issuer and organization from verified authorization. A project label alone never establishes a grant.
    fn store(&self) -> (Collection<Document>, Document) {
        let mut id = tenant(&self.staff.account.issuer, self.staff.org);
        id.insert("workspaceId", self.staff.workspace);
        (self.staff.app.store.durable_collection("companyMemory"), id)
    }
    // verus-boundary 02aaff96fa4aab75888faa65f224ca859c4a34934fe171adcf50752b14767f37 Read only this workspace journal using the host's durable collection semantics.
    async fn load(&self) -> Result<Journal> {
        let (c, id) = self.store();
        Ok(c.clone_with_type::<Journal>()
            .find_one(doc! {"_id":id})
            .await?
            .unwrap_or_default())
    }
    // verus-boundary 786c99d3a1e7f8888691a277c788fe0f64fc456df0001e43e03d3b0d4ba1cadd A package for another appointment needs a signed-off knowledge entry that names this package and its source worker.
    fn permits(&self, p: &Package) -> bool {
        let partition = p.access.project == self.access.project && p.access.customer.is_none();
        let same = p.agent == self.agent && p.access.appointment == self.access.appointment;
        if rule::handover(partition, same, false, false, false) {
            return true;
        }
        self.book.duty.accepted_knowledge(
            &p.agent,
            &p.access.appointment,
            &p.id,
            &self.staff.account.subject,
        ) && partition
    }
}
impl<'a> Reader<'a> {
    // verus-boundary 5b2a59fa0c2ff11ef761ff52cc0cee730c558eaba776288f4aff85132c128f47 Resolve the requested term under the caller's current organization account; a syntactically correct employee ID is never a grant.
    async fn open(
        app: &'a App,
        account: &'a CompanyAccount,
        target: &'a Target,
        access: &'a MemoryAccess,
    ) -> Result<Self> {
        let (org, ws, agent) = target;
        if access.customer.is_some() {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "memory_customer_unverified",
            ));
        }
        if !guild::employee_ids(ws, agent)
            || !canonical_uuid(access.appointment.as_bytes())
            || access
                .project
                .as_ref()
                .is_some_and(|v| !canonical_uuid(v.as_bytes()))
        {
            return Err(INVALID);
        }
        let staff = Staff {
            app,
            account,
            org,
            workspace: ws,
        };
        let book = staff.load().await?;
        let position = book
            .appointments
            .iter()
            .find(|a| a.id == access.appointment && &a.agent_id == agent)
            .ok_or(NO_ACCESS)?
            .position
            .clone();
        Ok(Self {
            staff,
            agent,
            access,
            book,
            position,
        })
    }
}
impl Record {
    // verus-boundary c0ce77b4a80a1b94055654fd2f29214782fa5b0c05504ed77d2251efc742ea73 Filter the target audience and active version before considering terms. Projects are separate partitions even for company or personal records.
    fn visible(&self, r: &Reader<'_>) -> bool {
        rule::audience(
            self.project == r.access.project,
            self.scope as u8,
            self.author == r.agent,
            self.position == r.position,
            r.access.project.is_some(),
        )
    }
    // verus-boundary 8246baaf11937e43324875e266ec87af6d5b3aa640b5e922b22c6e8a37ed1dc5 Read the current text only for an authorized, unexpired row. Packages cannot rehydrate a replaced version.
    fn fact(&self, r: &Reader<'_>, at: i64, package: Option<i64>) -> Option<MemoryFact> {
        if !self.visible(r) {
            return None;
        }
        let entry = self.entry.as_ref()?;
        if !rule::active(
            true,
            at,
            entry.until,
            package.is_none_or(|n| n == self.version),
            package.is_some(),
            self.scope == MemoryScope::Personal,
            entry.transfer,
        ) {
            return None;
        }
        Some(MemoryFact {
            id: self.id.clone(),
            scope: self.scope,
            version: self.version,
            entry: entry.clone(),
        })
    }
}
// verus-boundary 4d0cc8567e82d077b4cc58d18902ce6cfd55526fd09d8497d8cfb4b476589e82 Compare the original typed input without retaining superseded text in an audit or replay response.
fn fingerprint(input: &MemoryEdit) -> Result<String> {
    let bytes = serde_json::to_vec(input).map_err(|_| INVALID)?;
    Ok(digest(&SHA256, &bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
impl Journal {
    // verus-boundary ea19bdbe0851cc09e6c936f6e8a6f66870e198e13a80549910c711c1d0f22cca Match exact employee, appointment, published profile and internal project. Every grant expires and can be independently removed.
    fn authorized(&self, r: &Reader<'_>, at: i64) -> bool {
        self.grants
            .iter()
            .any(|g| g.agent == r.agent && &g.access == r.access && g.until > at)
    }
    // verus-boundary 202cea54ed0120aecf991039f98955472b8e0a0cfa63b3cfed8c297b1eae9606 Read live material only. Audit rows carry references rather than historical body text, with no counts or search snippets from unrelated rows.
    fn view(&self, r: &Reader<'_>, q: &MemoryQuery, at: i64) -> Result<MemoryView> {
        let mut facts = Vec::new();
        let mut allowed = BTreeSet::new();
        let mut excluded = 0;
        if let Some(id) = &q.package {
            let p = self
                .packages
                .iter()
                .find(|p| &p.id == id)
                .filter(|p| r.permits(p))
                .ok_or(NO_ACCESS)?;
            for (id, v) in &p.refs {
                if let Some(fact) = self
                    .items
                    .iter()
                    .find(|item| &item.id == id)
                    .and_then(|item| item.fact(r, at, Some(*v)))
                {
                    allowed.insert(id.clone());
                    facts.push(fact);
                } else {
                    excluded += 1
                }
            }
        } else {
            let term = q.term.trim().to_lowercase();
            for item in self.items.iter().filter(|item| item.visible(r)) {
                if term.is_empty() {
                    allowed.insert(item.id.clone());
                }
                if let Some(fact) = item.fact(r, at, None) {
                    if term.is_empty() || fact.entry.text.to_lowercase().contains(&term) {
                        allowed.insert(item.id.clone());
                        facts.push(fact);
                    }
                }
            }
        }
        let audit = self
            .events
            .iter()
            .filter(|e| {
                e.receipt
                    .fact
                    .as_ref()
                    .is_some_and(|id| allowed.contains(id))
                    || (q.package.is_none()
                        && q.term.is_empty()
                        && e.receipt.operation == "export"
                        && e.receipt.subject == r.staff.account.subject
                        && e.agent == r.agent
                        && e.access == q.access)
            })
            .map(|e| e.receipt.clone())
            .collect();
        let a = r
            .book
            .appointments
            .iter()
            .find(|a| a.id == r.access.appointment)
            .ok_or(NO_ACCESS)?;
        let mut valid_until = a.valid_until.min(a.until.unwrap_or(i64::MAX));
        if r.access.project.is_some() {
            let g = self
                .grants
                .iter()
                .find(|g| g.agent == r.agent && &g.access == r.access)
                .ok_or(NO_ACCESS)?;
            valid_until = valid_until.min(g.until);
        }
        for f in &facts {
            valid_until = valid_until.min(f.entry.until)
        }
        if valid_until <= identity::now() as i64 {
            return Err(NO_ACCESS);
        }
        Ok(MemoryView {
            valid_until,
            issuer: r.staff.account.issuer.clone(),
            subject: r.staff.account.subject.clone(),
            organization_id: r.staff.org.into(),
            workspace_id: r.staff.workspace.into(),
            agent_id: r.agent.into(),
            access: q.access.clone(),
            revision: self.revision,
            facts,
            audit,
            excluded,
            private_session: "unavailable".into(),
        })
    }
    // verus-boundary b7db9566e49fc35f49a849a5b744fd3cbc78b68bf9e0db428408718d456e955b A request UUID identifies the exact typed input and employee. Replay discloses only the original non-content receipt after authorization.
    fn replay(
        &self,
        r: &Reader<'_>,
        input: &MemoryEdit,
        hash: &str,
    ) -> Result<Option<MemoryReceipt>> {
        let Some(event) = self
            .events
            .iter()
            .find(|e| e.receipt.request_id == input.request_id)
        else {
            return Ok(None);
        };
        if event.agent != r.agent || event.fingerprint != hash {
            return Err(STALE);
        }
        Ok(Some(event.receipt.clone()))
    }
    // verus-boundary 1440385d92ddff260bf4ecc0a71978bc3ade0371f4f126aaada244e0df202bc0 Apply one scoped decision. Replacements cannot broaden the audience or un-void a withdrawn row. An export stores permitted version references only.
    fn apply(&mut self, r: &Reader<'_>, input: &MemoryEdit, at: i64) -> Result<MemoryReceipt> {
        let id = &input.request_id;
        let revision = self.revision + 1;
        let validate = |entry: &MemoryEntry, scope: MemoryScope| -> Result<()> {
            if !rule::entry(
                at,
                entry.until,
                text(&entry.text) && text(&entry.source) && text(&entry.progress),
                entry.transfer,
                scope == MemoryScope::Personal,
            ) {
                return Err(INVALID);
            }
            Ok(())
        };
        let (verb, fact) = match &input.change {
            MemoryChange::Grant { .. } | MemoryChange::Revoke => {
                if input.access.project.is_none() {
                    return Err(INVALID);
                }
                let before = self.grants.len();
                self.grants
                    .retain(|g| g.agent != r.agent || g.access != input.access);
                if let MemoryChange::Grant { evidence, until } = &input.change {
                    if !rule::entry(at, *until, text(evidence), false, false) {
                        return Err(INVALID);
                    }
                    self.grants.push(Grant {
                        agent: r.agent.into(),
                        access: input.access.clone(),
                        until: *until,
                        evidence: evidence.clone(),
                    });
                    ("grant", None)
                } else {
                    if before == self.grants.len() {
                        return Err(STALE);
                    }
                    ("revoke", None)
                }
            }
            MemoryChange::Record { scope, entry } => {
                if *scope == MemoryScope::Project && input.access.project.is_none() {
                    return Err(NO_ACCESS);
                }
                validate(entry, *scope)?;
                self.items.push(Record {
                    id: id.clone(),
                    author: r.agent.into(),
                    position: r.position.clone(),
                    project: input.access.project.clone(),
                    scope: *scope,
                    version: revision,
                    entry: Some(entry.clone()),
                });
                ("record", Some(id.clone()))
            }
            MemoryChange::Correct { id, version, .. } | MemoryChange::Withdraw { id, version } => {
                let row = self
                    .items
                    .iter_mut()
                    .find(|f| f.id == *id && f.visible(r))
                    .ok_or(NO_ACCESS)?;
                if row.version != *version || row.entry.is_none() {
                    return Err(STALE);
                }
                row.version = revision;
                if let MemoryChange::Correct { entry, .. } = &input.change {
                    validate(entry, row.scope)?;
                    if row.entry.as_ref().is_none_or(|e| e.until <= at) {
                        return Err(STALE);
                    }
                    row.entry = Some(entry.clone());
                    ("correct", Some(id.clone()))
                } else {
                    row.entry = None;
                    ("withdraw", Some(id.clone()))
                }
            }
            MemoryChange::Export => {
                let refs = self
                    .items
                    .iter()
                    .filter_map(|f| f.fact(r, at, Some(f.version)))
                    .map(|f| (f.id, f.version))
                    .collect();
                self.packages.push(Package {
                    id: id.clone(),
                    agent: r.agent.into(),
                    access: input.access.clone(),
                    refs,
                });
                ("export", None)
            }
        };
        self.revision = revision;
        let receipt = MemoryReceipt {
            request_id: id.clone(),
            revision,
            subject: input.subject.clone(),
            at,
            profile_version: input.access.profile_version,
            fact,
            operation: verb.into(),
        };
        self.events.push(Event {
            agent: r.agent.into(),
            access: input.access.clone(),
            fingerprint: fingerprint(input)?,
            receipt: receipt.clone(),
        });
        Ok(receipt)
    }
}
impl Reader<'_> {
    // verus-boundary ee4bdb65597447e0ffb21dc1d99a3a7381d8595d70d49dab7aa52eb2e9f1415f Compare and replace one tenant revision with the original receipt. An uncertain result is recoverable only by that same employee and request.
    async fn write(&self, input: &MemoryEdit) -> Result<MemoryReceipt> {
        if input.issuer != self.staff.account.issuer
            || input.subject != self.staff.account.subject
            || !canonical_uuid(input.request_id.as_bytes())
        {
            return Err(STALE);
        }
        let mut journal = self.load().await?;
        let grant = matches!(
            input.change,
            MemoryChange::Grant { .. } | MemoryChange::Revoke
        );
        let restrict = matches!(
            input.change,
            MemoryChange::Withdraw { .. } | MemoryChange::Revoke
        );
        self.authorize(&journal, restrict, grant).await?;
        let hash = fingerprint(input)?;
        let at = self.confirm(&journal, grant).await?;
        if let Some(row) = journal.replay(self, input, &hash)? {
            return Ok(row);
        }
        let old = journal.revision;
        if input.expected_revision != old {
            return Err(STALE);
        }
        let receipt = journal.apply(self, input, at)?;
        let (collection, id) = self.store();
        let mut data = bson::serialize_to_document(&journal).map_err(|_| UNKNOWN_MEMORY)?;
        data.insert("_id", &id);
        if !crate::chart_policy::fits(
            bson::serialize_to_vec(&data)
                .map_err(|_| UNKNOWN_MEMORY)?
                .len(),
        ) {
            return Err(INVALID);
        }
        let collision = match collection
            .replace_one(doc! {"_id":&id,"revision":old}, data)
            .upsert(old == 0)
            .await
        {
            Ok(v) if v.modified_count == 1 || v.upserted_id.is_some() => return Ok(receipt),
            Ok(_) => true,
            Err(e) => store::duplicate_key(&e),
        };
        self.load()
            .await?
            .replay(self, input, &hash)?
            .ok_or(if collision { STALE } else { UNKNOWN_MEMORY })
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct MemoryHead {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    agent_id: String,
    revision: i64,
}
// verus-boundary f18298d13297e9cc8217ae92b83bcfed59e79e6ebeb3c6546d860307cfa1267d Only project the version for conflict detection without loading another copy of all records.
async fn current_revision(c: &Collection<Document>, id: Document) -> Result<i64> {
    let row = c
        .find_one(doc! {"_id":id})
        .projection(doc! {"revision":1})
        .await?;
    Ok(row
        .map(|v| v.get_i64("revision").map_err(|_| UNKNOWN_MEMORY))
        .transpose()?
        .unwrap_or_default())
}
/// Return only the current workspace revision for a known employee. No search or content.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/memory",operation_id="getEmployeeMemoryRevision",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
 responses((status=200,body=MemoryHead),(status=401,description="Sign in"),(status=403,description="Unconfirmed access or no personal grant"),(status=404,description="Unavailable"),(status=409,description="Stale revision, profile or staff"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed, retain original request")))]
// verus-boundary 2324310a5363781016e09d0839725b3967c233ca2f2fe477459c66535e5d4aea Return only the current workspace revision for a known employee. No search or content.
pub(super) async fn head(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, workspace, agent)): Path<Target>,
) -> Result<Json<MemoryHead>> {
    let (account, _, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    if !guild::employee_ids(&workspace, &agent) {
        return Err(INVALID);
    }
    let staff = Staff {
        app: &app,
        account: &account,
        org: &org,
        workspace: &workspace,
    };
    if !staff
        .load()
        .await?
        .appointments
        .iter()
        .any(|a| a.agent_id == agent)
    {
        return Err(ApiError(StatusCode::NOT_FOUND, "employee_unavailable"));
    }
    let mut id = tenant(&account.issuer, &org);
    id.insert("workspaceId", &workspace);
    let revision = current_revision(&app.store.durable_collection("companyMemory"), id).await?;
    Ok(Json(MemoryHead {
        issuer: account.issuer,
        subject: account.subject,
        organization_id: org,
        workspace_id: workspace,
        agent_id: agent,
        revision,
    }))
}

/// Submit one internal memory decision. Only revoke and withdraw may use delegated authorization. Export returns a package reference as requestId.
#[utoipa::path(put,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/memory",operation_id="updateEmployeeMemory",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),request_body=MemoryEdit,
 responses((status=200,body=MemoryReceipt),(status=401,description="Sign in"),(status=403,description="Unconfirmed access or no personal grant"),(status=404,description="Unavailable"),(status=409,description="Stale revision, profile or staff"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed, retain original request")))]
// verus-boundary a63b31b33776e6d78b40af96d2e3a45a8714c3608e3f06f166b506e59a536c51 Submit one internal memory decision. Only revoke and withdraw may use delegated authorization. Export returns a package reference as requestId.
pub(super) async fn update(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
    payload: std::result::Result<Json<MemoryEdit>, JsonRejection>,
) -> Result<Json<MemoryReceipt>> {
    let (account, _, _) = bound(
        &app,
        &headers,
        &Method::PUT,
        &target.0,
        CompanyAction::Manage,
    )
    .await?;
    let input = payload.map_err(|_| INVALID)?.0;
    let r = Reader::open(&app, &account, &target, &input.access).await?;
    r.write(&input).await.map(Json)
}

/// Filter before matching or reloading a package. Requires personal Guild eligibility. Customer contexts are unavailable.
#[utoipa::path(post,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/memory/context",operation_id="getEmployeeMemoryContext",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),request_body=MemoryQuery,
 responses((status=200,body=MemoryView),(status=401,description="Sign in"),(status=403,description="Unconfirmed access or no personal grant"),(status=404,description="Unavailable"),(status=409,description="Stale revision, profile or staff"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed, retain original request")))]
// verus-boundary 361bfb53f8a2ffaad9bfc30e7f5b23dd5eed6e9eae8b7fdeba4075c871c42c10 Filter before matching or reloading a package. Requires personal Guild eligibility. Customer contexts are unavailable.
pub(super) async fn context(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
    payload: std::result::Result<Json<MemoryQuery>, JsonRejection>,
) -> Result<([(&'static str, &'static str); 1], Json<MemoryView>)> {
    let (account, _, _) = bound(
        &app,
        &headers,
        &Method::POST,
        &target.0,
        CompanyAction::Manage,
    )
    .await?;
    let q = payload.map_err(|_| INVALID)?.0;
    if account.subject != q.subject || account.issuer != q.issuer {
        return Err(NO_ACCESS);
    }
    if q.term.len() > 512
        || q.package
            .as_ref()
            .is_some_and(|v| !q.term.is_empty() || !canonical_uuid(v.as_bytes()))
    {
        return Err(INVALID);
    }
    let r = Reader::open(&app, &account, &target, &q.access).await?;
    let journal = r.load().await?;
    r.authorize(&journal, false, false).await?;
    let at = r.confirm(&journal, false).await?;
    let (c, id) = r.store();
    if current_revision(&c, id).await? != journal.revision {
        return Err(STALE);
    }
    Ok((
        [("cache-control", "no-store")],
        Json(journal.view(&r, &q, at)?),
    ))
}

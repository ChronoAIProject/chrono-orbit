//! Personal admins record key references here. NyxID remains the authority for the key and
//! Guild remains the authority for employment, ownership and first authentication.
use super::*;
use crate::{guild::Guild, key_policy as policy};
use mongodb::bson::{self, DateTime};
use staffing::KeyUse;
use std::collections::HashSet;

const INVALID: ApiError = ApiError(StatusCode::BAD_REQUEST, "invalid_employee_key");
const CONFLICTING: ApiError = ApiError(StatusCode::CONFLICT, "employee_key_conflict");
const UNCERTAIN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "employee_key_unconfirmed");
const RESTRICTED: ApiError = ApiError(StatusCode::FORBIDDEN, "employee_key_ineligible");

#[derive(Clone, Deserialize, Serialize, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct KeyAction {
    service_id: String,
    endpoint_ids: Vec<String>,
}
#[derive(Clone, Deserialize, Serialize, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct KeyGrant {
    /// Public immutable NyxID key UUID. Raw credentials are never accepted.
    key_id: String,
    access: Vec<KeyAction>,
    /// UTC Unix seconds. Must not exceed NyxID expiry.
    valid_until: i64,
    /// Per-action cap in the company budget's minor units. Does not reserve funds.
    max_cost_minor: i64,
}

#[derive(Clone, Deserialize, Serialize, ToSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum KeyChange {
    Assign { grant: KeyGrant },
    Revoke,
}

#[derive(Clone, Deserialize, Serialize, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct KeyUpdate {
    issuer: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    change: KeyChange,
}

#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct KeyReceipt {
    revision: i64,
    key_id: String,
    update: KeyUpdate,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) enum KeyState {
    Unassigned,
    Revoked,
    Ineligible,
    RequiresPerson,
    NeedsLink,
    Unconfirmed,
    Unused,
    Refused,
    Verified,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct KeyView {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    agent_id: String,
    revision: i64,
    receipt: Option<KeyReceipt>,
    state: KeyState,
    /// True only if a successful Guild read found no remaining reference at the revocation revision.
    removal_confirmed: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct GuildSync {
    issuer: String,
    subject: String,
    revision: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct KeyCheck {
    issuer: String,
    subject: String,
    revision: i64,
    service_id: String,
    endpoint_id: String,
    cost_minor: i64,
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Delivery {
    revision: i64,
    key_id: String,
    remove: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Book {
    revision: i64,
    journal: Vec<KeyReceipt>,
    #[serde(default)]
    dispatched: Vec<Delivery>,
    #[serde(default)]
    rejected: Vec<Delivery>,
    pending: Option<Delivery>,
}
type Target = (String, String, String);

struct Employee<'a> {
    account: &'a CompanyAccount,
    target: Target,
    id: Document,
    collection: Collection<Document>,
}

impl<'actor> Employee<'actor> {
    // verus-boundary 82d2939d40bbc35b9e4fbeb48caa519f1b240ff6ad829ddd341b28bbacd61508 Check every requested service and endpoint against open appointments. Removal remains available even when an employee is frozen.
    async fn check_provision(
        &self,
        app: &App,
        change: &KeyChange,
        purpose: KeyUse,
    ) -> Result<Option<i64>> {
        let KeyChange::Assign { grant } = change else {
            return Ok(None);
        };
        let endpoints: Vec<_> = grant
            .access
            .iter()
            .flat_map(|s| {
                s.endpoint_ids
                    .iter()
                    .map(|e| (s.service_id.as_str(), e.as_str()))
            })
            .collect();
        staffing::service_access(app, self.account, &self.target, &endpoints, purpose).await
    }

    // verus-boundary 876e23be169e8f94b52479fadd2e627bc07e8a6f5226672e6889fdbd21f7fa7f Requires a bound company and current administrator for this exact Guild workspace and agent, before reading any local key reference.
    async fn open(app: &App, account: &'actor CompanyAccount, target: Target) -> Result<Self> {
        let (org, workspace, agent) = &target;
        if !guild::employee_ids(workspace, agent) {
            return Err(MISSING);
        }
        let id = doc! {"issuer":&account.issuer,"organizationId":org,"workspaceId":workspace,"agentId":agent};
        Ok(Self {
            account,
            target,
            id,
            collection: app.store.employee_keys().await?.clone(),
        })
    }
    // verus-boundary a0375b2debd2a2d016ba78e39e58680cd3d612fba65f3b138f04ab0329b29630 Compares both expected identity components with the current authenticated principal.
    fn expect(&self, issuer: &str, subject: &str) -> Result<()> {
        if !company_policy::same_account(
            issuer == self.account.issuer,
            subject == self.account.subject,
        ) {
            return Err(ApiError(StatusCode::CONFLICT, "account_changed"));
        }
        Ok(())
    }
    // verus-boundary e666ea7ce8a9a5c8e07bfa152873e023b31ec139fb95980df55172f2270f6ddb Reads the majority employee journal by the entire immutable target identity.
    async fn read(&self) -> Result<Book> {
        Ok(self
            .collection
            .clone_with_type::<Book>()
            .find_one(doc! {"_id":&self.id})
            .await?
            .unwrap_or_default())
    }
    // verus-boundary f8dd65f7bebcb9ca90cdb6d7d293c82983f307d9aa27d6617978b065acf6e635 Reads typed authority responses, checks scoped_key, limits, allowlist and operation against the stored exact IDs and returns rotation lineage only.
    async fn verify_scope(&self, grant: &KeyGrant) -> Result<Option<String>> {
        let account = self.account;
        let key = account.key_metadata(&grant.key_id).await?;
        let nyxid_api::CredentialSourceResponse::Org {
            org_id,
            role,
            allowed,
            ..
        } = key.credential_source
        else {
            return Err(RESTRICTED);
        };
        if !policy::scoped_key(
            key.id == grant.key_id,
            key.is_active,
            key.purpose == "general",
            org_id == self.target.0,
            role == "admin" && allowed,
            key.scopes.split_ascii_whitespace().any(|s| s == "proxy"),
            (key.allow_all_services, key.allow_auto_connected_services),
        ) {
            return Err(RESTRICTED);
        }
        let until = match key.expires_at {
            None => u64::MAX,
            Some(raw) => u64::try_from(
                DateTime::parse_rfc3339_str(raw)
                    .map_err(|_| UNCERTAIN)?
                    .timestamp_millis()
                    / 1000,
            )
            .map_err(|_| RESTRICTED)?,
        };
        if !policy::limits(
            identity::now(),
            grant.valid_until.try_into().map_err(|_| INVALID)?,
            until,
            grant.max_cost_minor,
        ) {
            return Err(RESTRICTED);
        }
        let selected: HashSet<_> = grant.access.iter().map(|row| &row.service_id).collect();
        if !policy::allowlist(
            grant.access.len(),
            selected.len(),
            key.allowed_service_ids.len(),
            selected == key.allowed_service_ids.iter().collect(),
        ) {
            return Err(RESTRICTED);
        }
        let operations = account.key_operations(&grant.key_id).await?;
        if !policy::allowlist(
            grant.access.len(),
            selected.len(),
            operations.len(),
            selected == operations.iter().map(|row| &row.service_id).collect(),
        ) {
            return Err(RESTRICTED);
        }
        for row in &grant.access {
            account
                .service(&self.target.0, "admin", &row.service_id)
                .await?;
            let mut matches = operations
                .iter()
                .filter(|op| op.service_id == row.service_id);
            let service = matches.next().ok_or(RESTRICTED)?;
            let unique = matches.next().is_none();
            if !service.rules.is_empty()
                || !policy::allowlist(
                    row.endpoint_ids.len(),
                    row.endpoint_ids.iter().collect::<HashSet<_>>().len(),
                    service.endpoint_ids.len(),
                    row.endpoint_ids.iter().collect::<HashSet<_>>()
                        == service.endpoint_ids.iter().collect(),
                )
            {
                return Err(RESTRICTED);
            }
            for endpoint in &row.endpoint_ids {
                let published = service
                    .operations
                    .iter()
                    .filter(|op| &op.endpoint_id == endpoint)
                    .count()
                    == 1;
                if !policy::operation(
                    unique,
                    published,
                    service.all_operations,
                    service.endpoint_ids.contains(endpoint),
                    service.inputs.contains_key(endpoint),
                ) {
                    return Err(RESTRICTED);
                }
            }
        }
        Ok(key.rotation_predecessor_id)
    }

    // verus-boundary 19f2c823cd759ba47606ddee4057c8775762d0866e3963d466ae1b1df8313911 Serialize a managed assignment or attach intent against its authorizing staffing revision. Unmanaged references and removals keep their original single-document CAS. Never send on an uncertain commit.
    async fn write_key(
        &self,
        app: &App,
        revision: Option<i64>,
        filter: Document,
        update: Document,
        upsert: bool,
    ) -> Result<mongodb::results::UpdateResult> {
        use mongodb::options::{Acknowledgment, WriteConcern};
        let failure = |e: mongodb::error::Error| {
            if store::duplicate_key(&e) || e.contains_label("TransientTransactionError") {
                CONFLICTING
            } else {
                UNCERTAIN
            }
        };
        let write = || {
            self.collection
                .update_one(filter.clone(), update.clone())
                .upsert(upsert)
        };
        let Some(revision) = revision else {
            return write().await.map_err(failure);
        };
        #[cfg(test)]
        if let Ok(gate) = crate::duty_policy::AFTER_KEY_DUTY.try_with(Arc::clone) {
            gate.0.notify_one();
            gate.1.notified().await;
        }
        let db = &app.store.db;
        if !crate::budget::transactional(db).await? {
            // Standalone MongoDB can narrow, but cannot close, the cross-document gap.
            staffing::guard_service(app, &self.account.issuer, &self.target, revision, None)
                .await?;
            return write().await.map_err(failure);
        }
        let mut session = db.client().start_session().await?;
        let concern = WriteConcern::builder()
            .w(Acknowledgment::Majority)
            .journal(true)
            .build();
        session.start_transaction().write_concern(concern).await?;
        let result = async {
            staffing::guard_service(
                app,
                &self.account.issuer,
                &self.target,
                revision,
                Some(&mut session),
            )
            .await?;
            db.collection::<Document>(self.collection.name())
                .update_one(filter, update)
                .upsert(upsert)
                .session(&mut session)
                .await
                .map_err(failure)
        }
        .await;
        match result {
            Ok(w) if w.modified_count == 1 || w.upserted_id.is_some() => {
                session.commit_transaction().await.map_err(|_| UNCERTAIN)?;
                #[cfg(test)]
                if crate::duty_policy::LOSE_KEY_COMMIT_REPLY
                    .try_with(|_| ())
                    .is_ok()
                {
                    return Err(UNCERTAIN);
                }
                Ok(w)
            }
            other => {
                let _ = session.abort_transaction().await;
                other
            }
        }
    }

    // verus-boundary a767e4aec4d4134d40ee5c9fa0a09d29ce7f18fd46cc96beaa617702b51f61b5 Replay only an identical receipt after company authorization. Check provisioning before remote reads and bind the final appointment check to the write.
    async fn save(&self, app: &App, input: KeyUpdate) -> Result<KeyReceipt> {
        self.expect(&input.issuer, &input.subject)?;
        if !canonical_uuid(input.request_id.as_bytes()) {
            return Err(INVALID);
        }
        let book = self.read().await?;
        if let Some(previous) = book
            .journal
            .iter()
            .find(|r| r.update.request_id == input.request_id)
        {
            return replay(previous, &input);
        }
        self.check_provision(app, &input.change, KeyUse::Provision)
            .await?;
        let last = book.journal.last();
        let active = last.filter(|r| matches!(r.update.change, KeyChange::Assign { .. }));
        if !policy::change(
            input.expected_revision,
            book.revision,
            matches!(input.change, KeyChange::Revoke),
            active.is_some(),
        ) {
            return Err(CONFLICTING);
        }
        let key_id = match &input.change {
            KeyChange::Assign { grant } => {
                if !canonical_uuid(grant.key_id.as_bytes())
                    || grant.access.is_empty()
                    || grant.access.iter().any(|row| {
                        !canonical_uuid(row.service_id.as_bytes())
                            || row.endpoint_ids.is_empty()
                            || row
                                .endpoint_ids
                                .iter()
                                .any(|ep| !canonical_uuid(ep.as_bytes()))
                            || row.endpoint_ids.iter().collect::<HashSet<_>>().len()
                                != row.endpoint_ids.len()
                    })
                {
                    return Err(INVALID);
                }
                let predecessor = self.verify_scope(grant).await?;
                if !policy::lineage(
                    active.is_some(),
                    active.is_some_and(|r| Some(&r.key_id) == predecessor.as_ref()),
                    active.is_some_and(|r| r.key_id == grant.key_id),
                ) {
                    return Err(CONFLICTING);
                }
                if book.journal.iter().any(|r| {
                    r.key_id == grant.key_id && matches!(r.update.change, KeyChange::Revoke)
                }) {
                    return Err(CONFLICTING);
                }
                grant.key_id.clone()
            }
            KeyChange::Revoke => active.ok_or(CONFLICTING)?.key_id.clone(),
        };
        let receipt = KeyReceipt {
            revision: book.revision + 1,
            key_id,
            update: input,
        };
        let entry = bson::serialize_to_document(&receipt).map_err(|_| INVALID)?;
        let revision = self
            .check_provision(app, &receipt.update.change, KeyUse::Record)
            .await?;
        let response = self
            .write_key(
                app,
                revision,
                doc! {"_id":&self.id,"revision":book.revision},
                doc! {
                    "$push":{"journal":entry},"$inc":{"revision":1_i64}
                },
                book.revision == 0,
            )
            .await;
        match response {
            Ok(result) if result.modified_count == 1 || result.upserted_id.is_some() => Ok(receipt),
            other => {
                let saved = self.read().await?;
                if let Some(row) = saved
                    .journal
                    .iter()
                    .find(|r| r.update.request_id == receipt.update.request_id)
                {
                    return replay(row, &receipt.update);
                }
                Err(other.err().unwrap_or(CONFLICTING))
            }
        }
    }

    // verus-boundary 94cbac5325f16f05ec0b3d1e6a3d23123dab6f0f28cf45832e0ddb94a66373e3 Settles only the exact outstanding operation after observing its effect or a definitive rejection. Other versions cannot clear it by accident.
    async fn settle(&self, delivery: &Delivery, rejected: bool) -> Result<()> {
        let value = bson::serialize_to_document(delivery).map_err(|_| UNCERTAIN)?;
        let mut update = doc! {"$unset":{"pending":""}};
        if rejected {
            update.insert("$addToSet", doc! {"rejected":&value});
        }
        self.collection
            .update_one(doc! {"_id":&self.id,"pending":value}, update)
            .await?;
        Ok(())
    }

    // verus-boundary 3e3ea9b66cd3f8683550d9e7709f523bb6190b5cc516ac66e0d982539999a53f Uses a majority claim to serialize operations across revisions, rechecks authority, sends once, and resolves even a lost write reply by reading that exact reference.
    async fn deliver<'a>(
        &self,
        app: &App,
        guild: &'a Guild<'a>,
        employee: guild::VerifiedAgent<'a>,
        book: &Book,
        delivery: Delivery,
    ) -> Result<guild::VerifiedAgent<'a>> {
        let (org, workspace, agent) = &self.target;
        if book.rejected.contains(&delivery) {
            return Err(RESTRICTED);
        }
        if book.dispatched.contains(&delivery) {
            return Err(UNCERTAIN);
        }
        if self.account.role(org).await? != "admin" {
            return Err(DENIED);
        }
        let value = bson::serialize_to_document(&delivery).map_err(|_| UNCERTAIN)?;
        let revision = if delivery.remove {
            None
        } else {
            // Preflight can read a key via staffing. Provisioning only reads the
            // appointments and never follows that route back into key delivery.
            Box::pin(self.check_provision(
                app,
                &book.journal.last().ok_or(CONFLICTING)?.update.change,
                KeyUse::Provision,
            ))
            .await?
        };
        let claimed = self
            .write_key(
                app,
                revision,
                doc! {"_id":&self.id,"revision":delivery.revision,
                "pending":{"$exists":false},"dispatched":{"$ne":&value}},
                doc! {"$set":{"pending":&value},"$push":{"dispatched":&value}},
                false,
            )
            .await?;
        if !policy::dispatch(
            book.revision == delivery.revision,
            book.dispatched.contains(&delivery),
            claimed.modified_count,
        ) {
            return Err(UNCERTAIN);
        }
        let reply = if delivery.remove {
            employee.remove_agent_key(&delivery.key_id).await
        } else {
            employee.put_agent_key(&delivery.key_id).await
        };
        if let Err(error) = reply {
            if error.0.is_client_error() {
                self.settle(&delivery, true).await?;
                return Err(error);
            }
        }
        let observed = guild.verify_agent(org, workspace, agent).await?;
        if !policy::delivered(delivery.remove, observed.includes(&delivery.key_id)) {
            return Err(UNCERTAIN);
        }
        self.settle(&delivery, false).await?;
        Ok(observed)
    }

    // verus-boundary 514fba1229951cfedda0882edfdbdcb6df968ff573d58a47dfed453ea034a6a3 Reconciles any earlier delivery before a new one. Requires current organization ownership and employment to attach. Removes only previously registered keys before rotation.
    async fn observe(&self, app: &App, book: &Book, sync: bool) -> Result<(KeyState, bool)> {
        let Some(row) = book.journal.last() else {
            return Ok((KeyState::Unassigned, false));
        };
        let revoking = matches!(row.update.change, KeyChange::Revoke);
        let unknown = || {
            if revoking {
                (KeyState::Revoked, false)
            } else {
                (KeyState::Unconfirmed, false)
            }
        };
        if let KeyChange::Assign { grant } = &row.update.change {
            match self.verify_scope(grant).await {
                Ok(_) => (),
                Err(ApiError(StatusCode::NOT_FOUND | StatusCode::FORBIDDEN, _)) => {
                    return Ok((KeyState::Ineligible, false))
                }
                Err(e) => return Err(e),
            }
        }
        let guild = match Guild::personal(app, self.account) {
            Ok(client) => client,
            Err(_) if !sync && revoking => return Ok(unknown()),
            Err(ApiError(StatusCode::FORBIDDEN, _)) if !sync => {
                return Ok((KeyState::RequiresPerson, false))
            }
            Err(_) if !sync => return Ok(unknown()),
            Err(e) => return Err(e),
        };
        let (org, workspace, agent) = &self.target;
        let mut employee = match guild.verify_agent(org, workspace, agent).await {
            Ok(agent) => agent,
            // Admins must still be able to see the current local revision and revoke it.
            Err(ApiError(StatusCode::FORBIDDEN | StatusCode::NOT_FOUND, _))
                if !sync && revoking =>
            {
                return Ok(unknown())
            }
            Err(ApiError(StatusCode::FORBIDDEN, _)) if !sync => {
                return Ok((KeyState::RequiresPerson, false))
            }
            Err(ApiError(StatusCode::NOT_FOUND, _)) if !sync => {
                return Ok((KeyState::Ineligible, false))
            }
            Err(e) => return Err(e),
        };
        if let Some(pending) = &book.pending {
            if !policy::delivered(pending.remove, employee.includes(&pending.key_id)) {
                return Ok(unknown());
            }
            self.settle(pending, false).await?;
        }
        for old in &book.journal {
            if (!revoking && old.key_id == row.key_id) || !employee.includes(&old.key_id) {
                continue;
            }
            if !sync {
                return Ok(if revoking {
                    unknown()
                } else {
                    (KeyState::NeedsLink, false)
                });
            }
            let remove = Delivery {
                revision: book.revision,
                key_id: old.key_id.clone(),
                remove: true,
            };
            employee = self.deliver(app, &guild, employee, book, remove).await?;
        }
        if revoking {
            let saved = self.read().await?;
            let referenced = book.journal.iter().any(|r| employee.includes(&r.key_id));
            return Ok((
                KeyState::Revoked,
                policy::removal_confirmed(saved.pending.is_some(), referenced),
            ));
        }
        if !employee.employed {
            return Ok((KeyState::Ineligible, false));
        }
        let attach = Delivery {
            revision: book.revision,
            key_id: row.key_id.clone(),
            remove: false,
        };
        if sync && !employee.includes(&row.key_id) {
            employee = self
                .deliver(app, &guild, employee, book, attach.clone())
                .await?;
        }
        let state = if !employee.employed {
            KeyState::Ineligible
        } else if employee.refused(&row.key_id) || book.rejected.contains(&attach) {
            KeyState::Refused
        } else if employee.verified(&row.key_id) {
            KeyState::Verified
        } else if employee.includes(&row.key_id) {
            KeyState::Unused
        } else if book.dispatched.contains(&attach) {
            KeyState::Unconfirmed
        } else {
            KeyState::NeedsLink
        };
        Ok((state, false))
    }

    // verus-boundary c2ba27eecb0f69ddf9448285d2b6343a2596c36ea906210981b297a1d4cdea5b Rechecks the majority revision after remote reads, preventing a concurrent revocation or rotation from returning an old approval.
    async fn view(&self, app: &App, book: Book, sync: bool) -> Result<KeyView> {
        let (mut state, removal_confirmed) = match self.observe(app, &book, sync).await {
            Ok(observation) => observation,
            Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, _)) if !book.journal.is_empty() => {
                if book
                    .journal
                    .last()
                    .is_some_and(|r| matches!(r.update.change, KeyChange::Revoke))
                {
                    (KeyState::Revoked, false)
                } else {
                    (KeyState::Unconfirmed, false)
                }
            }
            Err(e) => return Err(e),
        };
        // Guild and NyxID reads may span a membership change. Do not issue stale evidence.
        if !book.journal.is_empty() && self.account.role(&self.target.0).await? != "admin" {
            return Err(DENIED);
        }
        if self.read().await?.revision != book.revision {
            return Err(CONFLICTING);
        }
        if let Some(KeyChange::Assign { grant }) = book.journal.last().map(|r| &r.update.change) {
            if !policy::limits(
                identity::now(),
                grant.valid_until.try_into().map_err(|_| INVALID)?,
                u64::MAX,
                grant.max_cost_minor,
            ) {
                state = KeyState::Ineligible;
            }
        }
        let (organization_id, workspace_id, agent_id) = self.target.clone();
        Ok(KeyView {
            issuer: self.account.issuer.clone(),
            subject: self.account.subject.clone(),
            organization_id,
            workspace_id,
            agent_id,
            revision: book.revision,
            receipt: book.journal.last().cloned(),
            state,
            removal_confirmed,
        })
    }
}

// verus-boundary f22b23252fc7554747bb9a56f12e80d3385cb4614277cb9365e672ed9d435443 Replays an original revision only for the same subject, issuer, target, expected revision and exact change.
fn replay(row: &KeyReceipt, input: &KeyUpdate) -> Result<KeyReceipt> {
    if &row.update == input {
        Ok(row.clone())
    } else {
        Err(CONFLICTING)
    }
}

/// Read the current employee key reference and live verification state. Only verified is eligible.
/// Company administrator required. Proxies need matching personal account:read delegation, which cannot establish Guild person presence.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/key", operation_id="getEmployeeKey",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
    responses((status=200,body=KeyView),(status=400,description="Invalid references"),(status=401,description="Sign in again"),
        (status=403,description="Authority or access insufficient"),(status=404,description="Unavailable target"),
        (status=409,description="Stale revision or conflicting reference"),(status=503,description="Unconfirmed. Read the original reference.")))]
// verus-boundary 980181fd761607474afc5b6242953171c1a0332a6546443979b54d2a021d7cc8 Read the current employee key reference and live verification state. Only verified is eligible.
pub(super) async fn get_key(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
) -> Result<Json<KeyView>> {
    let (account, _, _) = bound(
        &app,
        &headers,
        &Method::GET,
        &target.0,
        CompanyAction::Manage,
    )
    .await?;
    let employee = Employee::open(&app, &account, target).await?;
    let book = employee.read().await?;
    employee.view(&app, book, false).await.map(Json)
}

/// Register an existing organization-owned reference or revoke the current one locally. No new key material is issued. Repeat only the same request UUID and payload to recover its receipt.
/// Company administrator required. Proxies need matching personal account:read delegation, which cannot establish Guild person presence.
#[utoipa::path(put,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/key", operation_id="updateEmployeeKey",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
    request_body=KeyUpdate,
    responses((status=200,body=KeyReceipt),(status=400,description="Invalid references"),(status=401,description="Sign in again"),
        (status=403,description="Authority or access insufficient"),(status=404,description="Unavailable target"),
        (status=409,description="Stale revision or conflicting reference"),(status=503,description="Unconfirmed. Read the original reference.")))]
// verus-boundary 2f5dce8202b825f359b6aa2998494b577cd982e1b6ed6b5ba16e6464597d1592 Register an existing organization-owned reference or revoke the current one locally. No new key material is issued. Repeat only the same request UUID and payload to recover its receipt.
pub(super) async fn set_key(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
    input: std::result::Result<Json<KeyUpdate>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<KeyReceipt>> {
    let Json(input) = input.map_err(|_| INVALID)?;
    let (account, _, _) = bound(
        &app,
        &headers,
        &Method::PUT,
        &target.0,
        CompanyAction::Manage,
    )
    .await?;
    let employee = Employee::open(&app, &account, target).await?;
    employee.save(&app, input).await.map(Json)
}

/// Ask Guild to attach or remove only the key ID at the given revision. A person must be present. A repeated call reads the original outcome.
/// Company administrator required. Proxies need matching personal account:read delegation, which cannot establish Guild person presence.
#[utoipa::path(put,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/key/guild", operation_id="syncEmployeeKey",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
    request_body=GuildSync,
    responses((status=200,body=KeyView),(status=400,description="Invalid references"),(status=401,description="Sign in again"),
        (status=403,description="Authority or access insufficient"),(status=404,description="Unavailable target"),
        (status=409,description="Stale revision or conflicting reference"),(status=503,description="Unconfirmed. Read the original reference.")))]
// verus-boundary 2d6d84f69de93f66a56deb37d53759cce5f17f7139364bce287438ad688a784d Ask Guild to attach or remove only the key ID at the given revision. A person must be present. A repeated call reads the original outcome.
pub(super) async fn sync(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
    input: std::result::Result<Json<GuildSync>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<KeyView>> {
    let Json(input) = input.map_err(|_| INVALID)?;
    let (account, _, _) = bound(
        &app,
        &headers,
        &Method::PUT,
        &target.0,
        CompanyAction::Manage,
    )
    .await?;
    let employee = Employee::open(&app, &account, target).await?;
    employee.expect(&input.issuer, &input.subject)?;
    let book = employee.read().await?;
    if input.revision != book.revision || book.journal.is_empty() {
        return Err(CONFLICTING);
    }
    employee
        .check_provision(
            &app,
            &book.journal.last().ok_or(CONFLICTING)?.update.change,
            KeyUse::Provision,
        )
        .await?;
    employee.view(&app, book, true).await.map(Json)
}

/// Recheck one exact endpoint, service, cost and revision. This is a read-only eligibility check, not a transferable grant, a budget reservation or an external dispatch.
/// A linked ID without its own Guild works record returns 403 employee_key_identity_unverified.
/// A proxy cannot supply the personal Guild session and returns 403 guild_person_required when that check is needed.
/// Company administrator required. Proxies need matching personal account:read delegation, which cannot establish Guild person presence.
#[utoipa::path(post,path="/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/key/check", operation_id="checkEmployeeKey",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path),("workspace"=String,Path),("agent"=String,Path)),
    request_body=KeyCheck,
    responses((status=200,body=KeyView),(status=400,description="Invalid references"),(status=401,description="Sign in again"),
        (status=403,description="Authority or access insufficient"),(status=404,description="Unavailable target"),
        (status=409,description="Stale revision or conflicting reference"),(status=503,description="Unconfirmed. Read the original reference.")))]
// verus-boundary 6a0972a46b1fe9cf73a19b5cd3ee149555b66b13fd7e2ccace96b43c14187be0 Recheck one exact endpoint, service, cost and revision. This is a read-only eligibility check, not a transferable grant, a budget reservation or an external dispatch.
pub(super) async fn check(
    State(app): State<App>,
    headers: HeaderMap,
    Path(target): Path<Target>,
    input: std::result::Result<Json<KeyCheck>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<KeyView>> {
    let Json(input) = input.map_err(|_| INVALID)?;
    let (account, _, _) = bound(
        &app,
        &headers,
        &Method::POST,
        &target.0,
        CompanyAction::Manage,
    )
    .await?;
    let employee = Employee::open(&app, &account, target).await?;
    employee.expect(&input.issuer, &input.subject)?;
    let book = employee.read().await?;
    let endpoint = [(input.service_id.as_str(), input.endpoint_id.as_str())];
    staffing::service_access(
        &app,
        &account,
        &employee.target,
        &endpoint,
        KeyUse::Preflight,
    )
    .await?;
    if input.revision != book.revision {
        return Err(CONFLICTING);
    }
    let view = employee.view(&app, book, false).await?;
    if matches!(view.state, KeyState::Unconfirmed) {
        return Err(UNCERTAIN);
    }
    let row = view.receipt.as_ref().ok_or(RESTRICTED)?;
    let KeyChange::Assign { grant } = &row.update.change else {
        return Err(RESTRICTED);
    };
    let selected = grant.access.iter().any(|row| {
        row.service_id == input.service_id && row.endpoint_ids.contains(&input.endpoint_id)
    });
    if !policy::permit(
        input.revision == view.revision,
        matches!(view.state, KeyState::Revoked),
        identity::now() < grant.valid_until as u64,
        matches!(view.state, KeyState::Verified),
        selected,
        input.cost_minor,
        grant.max_cost_minor,
    ) {
        // Only report what this request proved. An unused key can also mean NyxID
        // denied the call before Guild learned which key tried to sign in.
        return Err(match view.state {
            KeyState::Unused => ApiError(StatusCode::FORBIDDEN, "employee_key_identity_unverified"),
            KeyState::RequiresPerson => ApiError(StatusCode::FORBIDDEN, "guild_person_required"),
            _ => RESTRICTED,
        });
    }
    staffing::service_access(
        &app,
        &account,
        &employee.target,
        &endpoint,
        KeyUse::Preflight,
    )
    .await?;
    Ok(Json(view))
}

// verus-boundary 7e3388b481e9a70bf7a8c2092a3562c54a154fea294c7faf5e0f7363f929c68e Read the same reference, live NyxID operation scopes and Guild first identity as the employee check. Never attach a key during staffing.
pub(super) async fn covers(
    app: &App,
    account: &CompanyAccount,
    org: &str,
    workspace: &str,
    agent: &str,
    requirements: &[staffing::ServiceRequirement],
) -> Result<bool> {
    if requirements.is_empty() {
        return Ok(true);
    }
    let e = Employee::open(app, account, (org.into(), workspace.into(), agent.into())).await?;
    let v = e.view(app, e.read().await?, false).await?;
    if matches!(v.state, KeyState::Unconfirmed) {
        return Err(UNCERTAIN);
    }
    let Some(KeyChange::Assign { grant }) = v.receipt.as_ref().map(|r| &r.update.change) else {
        return Ok(false);
    };
    Ok(matches!(v.state, KeyState::Verified)
        && requirements.iter().all(|needed| {
            grant.access.iter().any(|a| {
                a.service_id == needed.service_id && a.endpoint_ids.contains(&needed.endpoint_id)
            })
        }))
}

// verus-boundary df73d8145a4c393acf1b2c6459972f8ca7bc5cbca8e8c8ed2712a9cb1c2baf83 Report only whether the local employee grant is revoked and no delivery remains pending. This is not a provider-side revocation receipt.
pub(super) async fn closed(
    app: &App,
    account: &CompanyAccount,
    org: &str,
    workspace: &str,
    agent: &str,
) -> Result<bool> {
    let e = Employee::open(app, account, (org.into(), workspace.into(), agent.into())).await?;
    let book = e.read().await?;
    Ok(book.pending.is_none()
        && book
            .journal
            .last()
            .is_none_or(|r| matches!(r.update.change, KeyChange::Revoke)))
}

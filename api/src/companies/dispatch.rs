//! Orbit owns the step. Only the bound Guild workspace can supply work state.
use super::*;
use crate::{
    blueprint::{self, Dispatch, DispatchReport, DispatchState, Receipt},
    dispatch_policy as policy,
    guild::Guild,
    identity::now,
};
use axum::extract::rejection::JsonRejection;
use mongodb::bson;
use ring::digest::{digest, SHA256};

const CHANGED: ApiError = ApiError(StatusCode::CONFLICT, "dispatch_changed");
const UNKNOWN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "dispatch_unconfirmed");

#[derive(Deserialize, Serialize, ToSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) enum DispatchAction {
    Create,
    Start,
    Reconcile,
}

#[derive(Deserialize, Serialize, ToSchema, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct DispatchCommand {
    issuer: String,
    subject: String,
    key: String,
    workspace_id: String,
    chart_version: i64,
    action: DispatchAction,
}

#[derive(Deserialize, Serialize, Clone, ToSchema)]
pub(crate) struct DispatchParty {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
}

#[derive(Deserialize, Serialize, Clone, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DispatchTicket {
    pub key: String,
    pub workspace_id: String,
    #[serde(default)]
    pub run: String,
    #[serde(default)]
    pub step: String,
    #[serde(default)]
    pub attempt: u32,
    /// Unix seconds when this Guild snapshot was read. Absent for an unobserved or older receipt.
    pub observed_at: Option<u64>,
    pub assignee: Option<DispatchParty>,
    #[serde(default)]
    pub blocked_by: Vec<String>,
    pub waiting_for: Option<String>,
    pub due_at: Option<String>,
    chart_version: i64,
    pub department_id: String,
    department_revision: i64,
    leader_id: String,
    routing: String,
    pub ticket: Option<String>,
    pub revision: i64,
    pub status: String,
    movements: Vec<String>,
    runs: Vec<String>,
    approval: Option<String>,
    result_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    work_review_digest: Option<String>,
    receipt: Option<Receipt>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Intent {
    subject: String,
    first: i64,
    body: String,
    tag: String,
    job: Dispatch,
    view: DispatchTicket,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct DispatchQueue {
    issuer: String,
    subject: String,
    organization_id: String,
    pending: Vec<Dispatch>,
    tickets: Vec<DispatchTicket>,
}

// verus-boundary 157018aab42b177aba23ce8b4db5428acb76a54e9a7742b6a0a94ff425cdc036 Checks the official typed Guild identifier before constructing any URL.
fn work_id(value: &str) -> bool {
    value
        .strip_prefix("wrk_")
        .is_some_and(|s| crate::key_policy::guild_id(s.as_bytes()))
}

// verus-boundary 2da306aee3a2e6d7054c3f3e3d1fe108ac303c3969bff05d61a3b14f6acb60a0 Fingerprints the exact serialized input or accepted submission for later comparison.
fn fingerprint(value: &[u8]) -> String {
    digest(&SHA256, value)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Intent {
    // verus-boundary 1ae563e4df991b623f113feb306fd8baa1da36a4bfbd4238984bd2b75053c308 Resolve selected local nodes only in the verified live department. A partial, unknown or conflicting pair cannot fall back to the group.
    fn assignment(job: &Dispatch, target: &departments::DispatchTarget) -> Result<(Value, Value)> {
        match (&job.assignee_node, &job.reviewer_node) {
            (None, None) => Ok((
                json!({"type":"department","id":target.department_id}),
                json!({"type":"leader"}),
            )),
            (Some(a), Some(r)) => {
                let worker = target.agents.get(a).ok_or(CHANGED)?;
                let reviewer = target.agents.get(r).ok_or(CHANGED)?;
                if worker == reviewer {
                    return Err(CHANGED);
                }
                Ok((
                    json!({"type":"agent","id":worker}),
                    json!({"type":"reviewer","reviewer":{"type":"agent","id":reviewer}}),
                ))
            }
            _ => Err(CHANGED),
        }
    }

    // verus-boundary 16059f5fe5bc01285442a6530de771612eb5a5beffd28bc29579a8d99a630964 Builds a backlog item from the immutable step and a live department mapping. Only Guild can accept, assign and review the work.
    fn new(
        org: &str,
        job: Dispatch,
        input: &DispatchCommand,
        target: departments::DispatchTarget,
    ) -> Result<Self> {
        if job.parent.as_deref().is_some_and(|p| !work_id(p))
            || job.blockers.iter().any(|p| !work_id(p))
        {
            return Err(invalid("dispatch_relationship"));
        }
        let tag =
            fingerprint(&serde_json::to_vec(&(&input.issuer, org, &job.key)).map_err(|_| UNKNOWN)?);
        let (assignee, review) = Self::assignment(&job, &target)?;
        let mut body = json!({
            "title":format!("{} · {}",job.step,job.run),
            "goal": job.goal, "acceptance_criteria":[job.acceptance],
            "department_id":target.department_id,
            "assignee":assignee,
            "blocked_by":job.blockers, "review":review, "start":false,
            "input":{"fields":job.values,"step":job.step,"version":job.version,"attempt":job.attempt},
            "extensions":{"orbit.chronoai.dev/dispatch":tag}
        });
        if let Some(p) = &job.parent {
            body["parent_id"] = json!(p);
        }
        let view = DispatchTicket {
            key: job.key.clone(),
            run: job.run.clone(),
            step: job.step.clone(),
            attempt: job.attempt,
            observed_at: None,
            assignee: None,
            blocked_by: vec![],
            waiting_for: None,
            due_at: None,
            workspace_id: input.workspace_id.clone(),
            chart_version: input.chart_version,
            department_id: target.department_id,
            department_revision: target.revision,
            leader_id: target.leader_id,
            routing: target.routing,
            ticket: None,
            revision: 0,
            status: "unconfirmed".into(),
            movements: vec![],
            runs: vec![],
            result_digest: None,
            approval: None,
            work_review_digest: None,
            receipt: None,
        };
        Ok(Self {
            subject: input.subject.clone(),
            first: now() as i64,
            body: body.to_string(),
            tag,
            job,
            view,
        })
    }

    // verus-boundary f66e7e139923ac2a9f679f09966519877fe92f6311abd5ccca4ccfb7e61c5ad5 Match the immutable input, workspace and original mapping before passing evidence to linked.
    fn check(&self, item: &Value) -> Result<()> {
        let original: Value = serde_json::from_str(&self.body).map_err(|_| UNKNOWN)?;
        let v = &self.view;
        let id = item["id"].as_str().ok_or(UNKNOWN)?;
        if !policy::linked(
            work_id(id) && v.ticket.as_deref().is_none_or(|known| known == id),
            item["workspace_id"] == v.workspace_id,
            item["department_id"] == v.department_id,
            item["extensions"]["orbit.chronoai.dev/dispatch"] == self.tag
                && ["input", "goal", "acceptance_criteria"]
                    .iter()
                    .all(|k| item[*k] == original[*k]),
            item["review"] == original["review"]
                && ((item["status"] != "backlog" && self.job.assignee_node.is_none())
                    || item["assignee"] == original["assignee"]),
            item["parent_id"] == original["parent_id"],
            (
                item["revision"].as_i64().unwrap_or_default(),
                v.revision.max(1),
            ),
        ) {
            return Err(CHANGED);
        }
        Ok(())
    }
}

// verus-boundary c5c55e6b5699032a4289a1df6902f328019db7dda473d7a121b417273b99fe87 Traverses the Guild cursor chain once. A malformed, repeating or oversized chain cannot prove a result.
async fn pages(guild: &Guild<'_>, base: &str) -> Result<Vec<Value>> {
    let mut seen = std::collections::HashSet::new();
    let mut path = base.to_string();
    let mut rows = Vec::new();
    for _ in 0..32 {
        let page: Value = guild.get(&path).await?;
        rows.extend(page["items"].as_array().ok_or(UNKNOWN)?.iter().cloned());
        if page["next_cursor"].is_null() {
            return Ok(rows);
        }
        let cursor = page["next_cursor"]
            .as_str()
            .filter(|c| !c.is_empty())
            .ok_or(UNKNOWN)?;
        if !seen.insert(cursor.to_owned()) {
            return Err(UNKNOWN);
        }
        let encoded = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("cursor", cursor)
            .finish();
        path = format!(
            "{base}{}{}",
            if base.contains('?') { "&" } else { "?" },
            encoded
        );
    }
    Err(UNKNOWN)
}

// verus-boundary ec7d688415bec52ab1851ab89307db7be7a97d24a61d8f2df8e4b9d4824c3c5d Maps the paged Guild run list to claimed_run in fence order, including expired and handed-off runs. The work item's fence identifies the latest claim.
fn order_runs(item: &Value, runs: &mut [Value]) -> Result<()> {
    let latest = if item["fence"].is_null() {
        0
    } else {
        item["fence"].as_u64().filter(|n| *n > 0).ok_or(UNKNOWN)?
    };
    let working = item["status"] == "working";
    let has_active_id = !item["run_id"].is_null();
    if runs.len() as u64 != latest || (working && runs.is_empty()) || working != has_active_id {
        return Err(UNKNOWN);
    }
    runs.sort_by_key(|r| r["fence"].as_u64());
    let mut seen = std::collections::HashSet::new();
    for (i, run) in runs.iter().enumerate() {
        let id = run["id"].as_str().ok_or(UNKNOWN)?;
        if !policy::claimed_run(
            i as u64 + 1,
            latest,
            run["fence"].as_u64().ok_or(UNKNOWN)?,
            !id.is_empty() && seen.insert(id),
            run["work_item_id"] == item["id"],
            run["state"].as_str().ok_or(UNKNOWN)? == "active",
            working,
        ) || (working && i + 1 == runs.len() && item["run_id"] != id)
        {
            return Err(UNKNOWN);
        }
    }
    Ok(())
}

// verus-boundary 896a25ebe298cd6bf2e55bb27859e08fadb61857cdf84ee3caab281fd00c577b Apply completed to the latest claim in fence order. The flow and the delivery reader require the same complete independent review chain.
fn approved(
    item: &Value,
    runs: &[Value],
    asks: &[Value],
) -> Result<(String, String, Vec<DispatchSubmission>)> {
    let run = runs.last().ok_or(UNKNOWN)?;
    let versions = submissions(item, runs, asks)?;
    let last = versions.last().ok_or(UNKNOWN)?;
    let review = &item["review"];
    let assigned = match review["type"].as_str() {
        Some("leader") => true,
        Some("reviewer") => {
            review["reviewer"]["type"] == "agent"
                && item["assignee"]["type"] == "agent"
                && runs.iter().all(|r| r["holder"] == item["assignee"])
                && asks
                    .iter()
                    .filter(|a| a["body"]["kind"] == "review")
                    .all(|a| a["answered_by"] == review["reviewer"])
        }
        _ => false,
    };
    if !policy::completed(
        run["state"] == "submitted" && run["id"] == last.run,
        run["result"] == item["result"],
        last.verdict == "approve",
        last.reviewer != last.holder,
        !last.summary.trim().is_empty(),
        item["status"] == "completed" && assigned,
    ) {
        return Err(UNKNOWN);
    }
    Ok((
        last.review.clone(),
        fingerprint(&serde_json::to_vec(&item["result"]).map_err(|_| UNKNOWN)?),
        versions,
    ))
}

// verus-boundary 5cef35aa7aec23de7dae0af705d4e08117e12d05c2490768b7729fab001add5d Map Guild history_entry parts, claim IDs and review_path transitions to the original ticket. Re-read the terminal revision before recording the outcome.
async fn observe(
    guild: &Guild<'_>,
    row: &mut Intent,
    root: &str,
) -> Result<Option<blueprint::ObservedDispatch>> {
    let ticket = row.view.ticket.clone().ok_or(UNKNOWN)?;
    let path = format!("{root}/work-items/{ticket}");
    let item: Value = guild.get(&path).await?;
    let observed_at = now();
    row.check(&item)?;
    let mut history = pages(guild, &format!("{path}/history")).await?;
    history.sort_by(|a, b| a["sequence"].as_str().cmp(&b["sequence"].as_str()));
    let mut runs = pages(guild, &format!("{path}/runs")).await?;
    order_runs(&item, &mut runs)?;
    let view = &mut row.view;
    view.revision = item["revision"].as_i64().ok_or(UNKNOWN)?;
    view.status = item["status"].as_str().ok_or(UNKNOWN)?.into();
    view.assignee = serde_json::from_value(item["assignee"].clone()).map_err(|_| UNKNOWN)?;
    view.blocked_by = serde_json::from_value(item["blocked_by"].clone()).map_err(|_| UNKNOWN)?;
    view.waiting_for = item["waiting_for"]["type"].as_str().map(String::from);
    view.due_at = item["due_at"].as_str().map(String::from);
    view.observed_at = Some(observed_at);
    // A sequence is shared by the workspace. Gaps between numbers can belong
    // to other tickets, but each move must begin at our last confirmed state.
    let mut previous = 0;
    let mut fields = std::collections::HashSet::new();
    let mut claims = runs.iter();
    let mut latest = None;
    view.movements.clear();
    for (index, event) in history.iter().enumerate() {
        let sequence = event["sequence"].as_str().ok_or(UNKNOWN)?;
        if sequence.len() != 19 || !sequence.bytes().all(|n| n.is_ascii_digit()) {
            return Err(UNKNOWN);
        }
        let sequence = sequence.parse::<u64>().map_err(|_| UNKNOWN)?;
        let change = &event["change"];
        let prior_edit = !fields.is_empty();
        if sequence != previous {
            fields.clear();
        }
        let fresh_field =
            change["type"] == "edited" && fields.insert(change["field"].as_str().ok_or(UNKNOWN)?);
        if !policy::history_entry(previous, sequence, prior_edit, fresh_field) {
            return Err(UNKNOWN);
        }
        previous = sequence;
        match (index, change["type"].as_str()) {
            (0, Some("created")) => view.movements.push("backlog".into()),
            (0, _) => return Err(UNKNOWN),
            (_, Some("edited")) => (),
            (_, Some("moved"))
                if change["from"].as_str() == view.movements.last().map(String::as_str) =>
            {
                let to = change["to"].as_str().ok_or(UNKNOWN)?;
                let cause = change["cause"].as_str().ok_or(UNKNOWN)?;
                if to == "working" {
                    let run = claims.next().ok_or(UNKNOWN)?;
                    if cause != "claim" || event["run_id"] != run["id"] {
                        return Err(UNKNOWN);
                    }
                    latest = Some(run);
                }
                if !policy::review_path(
                    to == "in_review",
                    cause == "submit_for_review",
                    latest.is_some_and(|run| {
                        event["run_id"] == run["id"] && run["state"] == "submitted"
                    }),
                    to == "completed",
                    change["from"] == "in_review",
                    cause == "approve",
                ) {
                    return Err(UNKNOWN);
                }
                view.movements.push(to.to_owned());
            }
            _ => return Err(UNKNOWN),
        }
    }
    if view.movements.last() != Some(&view.status) || claims.next().is_some() {
        return Err(UNKNOWN);
    }
    view.runs = runs
        .iter()
        .map(|r| r["id"].as_str().map(str::to_owned).ok_or(UNKNOWN))
        .collect::<Result<_>>()?;
    let mut reviewed = None;
    let state = match view.status.as_str() {
        "rejected" => DispatchState::Rejected,
        "failed" => DispatchState::Failed,
        "canceled" => DispatchState::Canceled,
        "completed" => {
            let asks = pages(
                guild,
                &format!("{root}/asks?state=answered&work_item_id={ticket}"),
            )
            .await?;
            let (approval, hash, submissions) = approved(&item, &runs, &asks)?;
            if row.job.values.contains_key("_work") {
                let last = submissions.last().ok_or(UNKNOWN)?;
                let review_digest = work_review_digest(&submissions)?;
                view.work_review_digest = Some(review_digest.clone());
                reviewed = Some(blueprint::ReviewedWork {
                    job: row.job.clone(),
                    result: item["result"].clone(),
                    review_digest,
                    holder: last.holder.clone(),
                    reviewer: last.reviewer.clone(),
                    run: last.run.clone(),
                    fence: last.fence,
                    approval: approval.clone(),
                });
            }
            view.approval = Some(approval);
            view.result_digest = Some(hash);
            DispatchState::Completed
        }
        "backlog" | "queued" | "working" | "waiting" | "in_review" => return Ok(None),
        _ => return Err(UNKNOWN),
    };
    let final_item: Value = guild.get(&path).await?;
    row.check(&final_item)?;
    if final_item["revision"] != item["revision"]
        || final_item["status"] != item["status"]
        || final_item["fence"] != item["fence"]
        || final_item["result"] != item["result"]
    {
        return Err(CHANGED);
    }
    let view = &row.view;
    let report = DispatchReport {
        key: view.key.clone(),
        ticket,
        state,
        evidence: format!(
            "guild:{}:{}:{}",
            view.workspace_id,
            view.revision,
            view.result_digest.as_deref().unwrap_or(&view.status)
        ),
    };
    Ok(Some(blueprint::ObservedDispatch { report, reviewed }))
}

// verus-boundary 984300a2b2834504349c3ea09a66e4a566edad89147abc716b8b88bc6aed0fad Use the authorized issuer and organization in every journal key. Keep the original bytes in the same MongoDB document.
fn pk(member: &CompanyMember, key: &str) -> Document {
    let mut id = tenant(&member.issuer, &member.organization_id);
    id.insert("key", key);
    id
}

// verus-boundary 60c3c29f75995d440f2cefaac8f284a40023c7e010a80e51b4738f8db554596c A unique scoped primary key fixes the request before the first network send. Racing issuers must use the persisted winner.
async fn reserve(store: &Collection<Document>, id: &Document, intent: Intent) -> Result<Intent> {
    let mut doc = bson::serialize_to_document(&intent).map_err(|_| UNKNOWN)?;
    doc.insert("_id", id);
    match store.insert_one(doc).await {
        Ok(_) => Ok(intent),
        Err(e) if store::duplicate_key(&e) => store
            .clone_with_type::<Intent>()
            .find_one(doc! {"_id":id})
            .await?
            .ok_or(UNKNOWN),
        Err(_) => Err(UNKNOWN),
    }
}

// verus-boundary 6f74577a29408640bab40927a441f72ed956ae0984e16947e2bff7af4b4c6005 Record monotone Guild snapshots. A stale browser cannot overwrite another replica's confirmed flow transition.
async fn save(store: &Collection<Document>, id: &Document, row: &Intent) -> Result<DispatchTicket> {
    let view = bson::serialize_to_document(&row.view).map_err(|_| UNKNOWN)?;
    let filter = doc! {"_id":id,"view.revision":{"$lte":row.view.revision},"view.receipt":null,"tag":&row.tag};
    if store
        .update_one(filter, doc! {"$set":{"view":view}})
        .await?
        .matched_count
        == 1
    {
        return Ok(row.view.clone());
    }
    let winner = store
        .clone_with_type::<Intent>()
        .find_one(doc! {"_id":id})
        .await?
        .ok_or(UNKNOWN)?;
    if winner.view.ticket != row.view.ticket {
        return Err(CHANGED);
    }
    Ok(winner.view)
}

/// List pending steps and the most recent server-verified receipts. This does not call Guild.
#[utoipa::path(get,path="/api/v1/companies/{organization}/dispatches",operation_id="getCompanyDispatches",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String, Path)),
    responses((status=200,body=DispatchQueue),(status=401,description="Sign in"),(status=403,description="Administrator required"),(status=404,description="Unavailable"),(status=503,description="Unconfirmed")))]
// verus-boundary 644676e6518c2b15472b20c346b996f377e7528c0c8da77c6fc3e59f4bea7c5e Read only a currently administered tenant. Do not expose internal request bytes or accept public status declarations.
pub(super) async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
) -> Result<Json<DispatchQueue>> {
    let member = authorize(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    let pending = blueprint::pending_dispatches(&app, &member).await?;
    let tickets = super::dispatch_history(&app, &member).await?;
    Ok(Json(DispatchQueue {
        issuer: member.issuer,
        subject: member.subject,
        organization_id: org,
        pending,
        tickets,
    }))
}

// verus-boundary 803cb73295376cc43ae98e8c6a6ef97b340d3bea01518cb77105bf4cbab82d37 Projects the stored Guild observations and immutable step identifiers after policy checks. Do not infer the observation time from the initial request.
pub(crate) async fn dispatch_history(
    app: &App,
    member: &CompanyMember,
) -> Result<Vec<DispatchTicket>> {
    if !company_policy::allowed(CompanyAction::Manage, member.role == "admin", false, false) {
        return Err(DENIED);
    }
    let mut cursor = app
        .store
        .dispatches()
        .await?
        .clone_with_type::<Intent>()
        .find(doc! {"_id.issuer":&member.issuer,"_id.organizationId":&member.organization_id})
        .sort(doc! {"_id.key":1})
        .await?;
    let mut tickets = Vec::new();
    while let Some(mut row) = cursor.try_next().await? {
        row.view.run = row.job.run;
        row.view.step = row.job.step;
        row.view.attempt = row.job.attempt;
        tickets.push(row.view);
    }
    Ok(tickets)
}

// verus-boundary b2970d1c5a5981a6e8cd4355887b87f6131f02bd5e07b9416997a18015b0e380 Recheck the clock, active workflow and live department for work creation and queueing. Recovery reads need no new work permission.
async fn target(
    app: &App,
    member: &CompanyMember,
    account: &CompanyAccount,
    cmd: &DispatchCommand,
    job: &Dispatch,
) -> Result<departments::DispatchTarget> {
    let t = departments::dispatch_target(
        app,
        account,
        &member.organization_id,
        &cmd.workspace_id,
        &job.role,
        cmd.chart_version,
    )
    .await?;
    // An officer can stop work while the remote membership check is in flight.
    let admin = account.role(&member.organization_id).await? == "admin";
    let pending = blueprint::pending_dispatches(app, member).await?;
    if !policy::may_send(
        member.subject == job.subject,
        admin,
        pending.contains(job),
        now(),
        job.deadline,
        cmd.chart_version,
        t.revision,
    ) {
        return Err(CHANGED);
    }
    Ok(t)
}

/// Create a backlog item, start that exact item, or reconcile it from Guild. Only the current person may act.
#[utoipa::path(put,path="/api/v1/companies/{organization}/dispatches",operation_id="syncCompanyDispatch",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String, Path)),request_body=DispatchCommand,
    responses((status=200,body=DispatchTicket),(status=400,description="Invalid request"),(status=401,description="Sign in"),(status=403,description="Personal administrator required"),(status=404,description="Unavailable"),(status=409,description="The step or assignment changed"),(status=503,description="Unconfirmed. Read the original ticket.")))]
// verus-boundary 86e1cbc159e0fbd40fa1ef41be2ccd6bf2c3977866d2908200f016b82d712f49 Authenticate once. Resolve the live target after the last Guild read before sending. Use immutable creation bytes, bounded replay and Guild terminal evidence.
pub(super) async fn sync(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    input: std::result::Result<Json<DispatchCommand>, JsonRejection>,
) -> Result<Json<DispatchTicket>> {
    let (account, role, company) =
        bound(&app, &headers, &Method::PUT, &org, CompanyAction::Manage).await?;
    let Json(cmd) = input.map_err(|_| invalid("invalid_dispatch"))?;
    if !company_policy::same_account(account.issuer == cmd.issuer, account.subject == cmd.subject) {
        return Err(ApiError(StatusCode::CONFLICT, "account_changed"));
    }
    account.guild_grant()?;
    let member = CompanyMember {
        issuer: account.issuer.clone(),
        organization_id: org.clone(),
        subject: account.subject.clone(),
        role,
        company,
    };
    let id = pk(&member, &cmd.key);
    let store = app.store.dispatches().await?.clone();
    let saved = store
        .clone_with_type::<Intent>()
        .find_one(doc! {"_id":&id})
        .await?;
    let mut row = match saved {
        Some(old) => old,
        None if matches!(cmd.action, DispatchAction::Create) => {
            blueprint::admit_new(&app, &member.issuer, &org, None).await?;
            let job = blueprint::pending_dispatches(&app, &member)
                .await?
                .into_iter()
                .find(|d| d.key == cmd.key)
                .ok_or(MISSING)?;
            let resolved = target(&app, &member, &account, &cmd, &job).await?;
            reserve(&store, &id, Intent::new(&org, job, &cmd, resolved)?).await?
        }
        None => return Err(MISSING),
    };
    if row.subject != cmd.subject
        || row.view.chart_version != cmd.chart_version
        || row.view.workspace_id != cmd.workspace_id
    {
        return Err(CHANGED);
    }
    row.view.run.clone_from(&row.job.run);
    row.view.step.clone_from(&row.job.step);
    row.view.attempt = row.job.attempt;
    if row.view.receipt.is_some() {
        return Ok(Json(row.view));
    }
    let guild = Guild::personal(&app, &account)?;
    guild.verify_workspace(&org, &cmd.workspace_id).await?;
    let root = format!("/v1/workspaces/{}", cmd.workspace_id);
    let items = format!("{root}/work-items");
    // Read the backlog first. Membership, staffing or the workflow can change
    // while Guild is responding. Resolve the live target after that wait.
    let starting = if cmd.action == DispatchAction::Start {
        let path = format!("{items}/{}", row.view.ticket.as_deref().ok_or(UNKNOWN)?);
        let item: Value = guild.get(&path).await?;
        row.check(&item)?;
        Some((path, item))
    } else {
        None
    };
    let assignment = if row.view.ticket.is_none() || starting.is_some() {
        let resolved = target(&app, &member, &account, &cmd, &row.job).await?;
        let original: Value = serde_json::from_str(&row.body).map_err(|_| UNKNOWN)?;
        let (assignee, review) = Intent::assignment(&row.job, &resolved)?;
        if assignee != original["assignee"]
            || review != original["review"]
            || resolved.department_id != row.view.department_id
            || resolved.revision != row.view.department_revision
            || resolved.leader_id != row.view.leader_id
            || resolved.routing != row.view.routing
        {
            return Err(CHANGED);
        }
        Some(resolved)
    } else {
        None
    };
    if row.view.ticket.is_none() {
        if cmd.action != DispatchAction::Create || !policy::may_replay(row.first, now() as i64) {
            return Err(UNKNOWN);
        }
        blueprint::admit_new(&app, &member.issuer, &org, None).await?;
        assignment
            .as_ref()
            .ok_or(CHANGED)?
            .confirm_send(
                &app,
                &member,
                &cmd.workspace_id,
                &row.job.role,
                cmd.chart_version,
            )
            .await?;
        let response = guild
            .send_json(Method::POST, &items, &row.tag, row.body.as_bytes(), None)
            .await?;
        let original: Value = serde_json::from_slice(&response).map_err(|_| UNKNOWN)?;
        row.check(&original)?;
        if original["status"] != "backlog" {
            return Err(CHANGED);
        }
        row.view.ticket = Some(original["id"].as_str().ok_or(UNKNOWN)?.to_string());
        row.view.revision = original["revision"].as_i64().ok_or(UNKNOWN)?;
        row.view = save(&store, &id, &row).await?;
    }
    if let Some((path, item)) = starting {
        if item["status"] == "backlog" {
            let rev = item["revision"].as_i64().ok_or(UNKNOWN)?;
            let assigned = item["assignee"]
                == Intent::assignment(&row.job, assignment.as_ref().ok_or(CHANGED)?)?.0;
            if !policy::may_start(
                item["status"] == "backlog",
                assigned,
                row.view.revision == rev && item["blocked_by"] == json!(row.job.blockers),
                rev,
            ) || !policy::may_replay(row.first, now() as i64)
            {
                return Err(CHANGED);
            }
            blueprint::admit_new(&app, &member.issuer, &org, None).await?;
            assignment
                .as_ref()
                .ok_or(CHANGED)?
                .confirm_send(
                    &app,
                    &member,
                    &cmd.workspace_id,
                    &row.job.role,
                    cmd.chart_version,
                )
                .await?;
            guild
                .send_json(
                    Method::POST,
                    &format!("{path}/start"),
                    &format!("start-{}", row.tag),
                    &[],
                    Some(rev),
                )
                .await?;
        }
    }
    let report = observe(&guild, &mut row, &root).await?;
    if account.role(&org).await? != "admin" {
        return Err(DENIED);
    }
    if let Some(report) = report {
        row.view.receipt = Some(blueprint::record_dispatch(&app, &member, report).await?);
    }
    save(&store, &id, &row).await.map(Json)
}

/// One server-read submission, never supplied by the browser or taken from a cached summary.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct DispatchSubmission {
    run: String,
    fence: u64,
    holder: String,
    summary: String,
    review: String,
    reviewer: String,
    verdict: String,
    feedback: Option<String>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    spend_source: String,
    spend_micros: Option<u64>,
}

// verus-boundary 6f03aa02288f15f9e940c028d733cd9aaa275b28781fd0abd51dc4a4004f0eae mechanical: fingerprint the ordered immutable submission and approval fields. Metering can arrive later and does not identify a review.
fn work_review_digest(submissions: &[DispatchSubmission]) -> Result<String> {
    let chain = submissions
        .iter()
        .map(|s| {
            (
                &s.run,
                s.fence,
                &s.holder,
                &s.summary,
                &s.review,
                &s.reviewer,
                &s.verdict,
                &s.feedback,
            )
        })
        .collect::<Vec<_>>();
    Ok(fingerprint(
        &serde_json::to_vec(&chain).map_err(|_| UNKNOWN)?,
    ))
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct DispatchDelivery {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    key: String,
    ticket: String,
    result_digest: String,
    approval: String,
    submissions: Vec<DispatchSubmission>,
    /// Guild counts some agent reviews as starts in addition to the work runs.
    runs_of_unknown_cost: Option<u64>,
}

// verus-boundary a039b2705d4b0906cd86ef6ad651fb3dc29b2c88886f63b48b83d5cd7df17e78 Match each submitted run to one answered Guild review. Check review_round and reviewed_version and retain separate usage with reported_micros.
fn submissions(item: &Value, runs: &[Value], asks: &[Value]) -> Result<Vec<DispatchSubmission>> {
    let ticket = item["id"].as_str().ok_or(UNKNOWN)?;
    let revisions = item["revisions_requested"].as_u64().ok_or(UNKNOWN)?;
    let submitted: Vec<_> = runs.iter().filter(|v| v["state"] == "submitted").collect();
    let mut answers = std::collections::HashMap::new();
    for a in asks.iter().filter(|a| a["body"]["kind"] == "review") {
        let id = a["body"]["run_id"].as_str().ok_or(UNKNOWN)?;
        if a["work_item_id"] != ticket
            || a["state"] != "answered"
            || a["answer"]["kind"] != "review"
            || answers.insert(id, a).is_some()
        {
            return Err(UNKNOWN);
        }
    }
    if answers.len() != submitted.len() {
        return Err(UNKNOWN);
    }
    let holders = runs
        .iter()
        .map(|r| {
            r["holder"]["id"]
                .as_str()
                .filter(|h| !h.is_empty())
                .ok_or(UNKNOWN)
        })
        .collect::<Result<std::collections::HashSet<_>>>()?;
    let mut out = Vec::with_capacity(submitted.len());
    let mut previous = 0;
    let mut seen = std::collections::HashSet::new();
    for (i, r) in submitted.iter().enumerate() {
        let id = r["id"].as_str().ok_or(UNKNOWN)?;
        let fence = r["fence"].as_u64().ok_or(UNKNOWN)?;
        let holder = r["holder"]["id"].as_str().ok_or(UNKNOWN)?;
        let a = answers.get(id).ok_or(UNKNOWN)?;
        let review = a["id"].as_str().ok_or(UNKNOWN)?;
        let reviewer = a["answered_by"]["id"].as_str().ok_or(UNKNOWN)?;
        let verdict = a["answer"]["verdict"].as_str().ok_or(UNKNOWN)?;
        let feedback = a["answer"]["feedback"].as_str().map(str::to_owned);
        let last = i + 1 == submitted.len();
        if !policy::reviewed_version(
            previous,
            fence,
            seen.insert(review)
                && a["answered_at"].is_string()
                && !review.is_empty()
                && policy::review_round(
                    i as u64,
                    a["body"]["round"].as_u64().ok_or(UNKNOWN)?,
                    revisions,
                    last,
                ),
            !reviewer.is_empty() && !holders.contains(reviewer),
            last,
            verdict == "approve",
            verdict == "request_changes"
                && feedback.as_deref().is_some_and(|v| !v.trim().is_empty()),
        ) {
            return Err(UNKNOWN);
        }
        previous = fence;
        let usage = &r["usage"];
        let source = r["spend_source"].as_str().unwrap_or("unknown");
        out.push(DispatchSubmission {
            run: id.into(),
            fence,
            holder: holder.into(),
            summary: r["result"]["summary"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or(UNKNOWN)?
                .into(),
            review: review.into(),
            reviewer: reviewer.into(),
            verdict: verdict.into(),
            feedback,
            input_tokens: usage["input_tokens"].as_u64(),
            output_tokens: usage["output_tokens"].as_u64(),
            spend_source: source.into(),
            spend_micros: policy::reported_micros(
                matches!(source, "reporter" | "holder"),
                usage["spend_micros"].as_u64(),
            ),
        });
    }
    Ok(out)
}

/// Read the original submissions and review of a completed ticket with the current personal Guild grant.
/// This read never dispatches work, posts usage, bills a customer or changes the workflow.
#[utoipa::path(get,path="/api/v1/companies/{organization}/dispatches/{key}/delivery",operation_id="getCompanyDispatchDelivery",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String, Path),("key"=String, Path)),
    responses((status=200,body=DispatchDelivery),(status=401,description="Sign in"),(status=403,description="Personal administrator required"),(status=404,description="Unavailable"),(status=409,description="No matching completed receipt"),(status=503,description="Missing work or review evidence")))]
// verus-boundary 5e89ad96b025baf85d3e467fab8737666e9a8f0252822a7790ce18b91bcd5a17 Resolves the exact issuer and organization ledger, fetches the current item, runs and approvals with a personal grant, then applies delivery_match and rechecks access before returning any text.
pub(super) async fn delivery(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, key)): Path<(String, String)>,
) -> Result<Json<DispatchDelivery>> {
    let (account, role, company) =
        bound(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    let guild = Guild::personal(&app, &account)?;
    let member = CompanyMember {
        issuer: account.issuer.clone(),
        subject: account.subject.clone(),
        organization_id: org.clone(),
        role,
        company,
    };
    let row = app
        .store
        .dispatches()
        .await?
        .clone_with_type::<Intent>()
        .find_one(doc! {"_id":pk(&member,&key)})
        .await?
        .ok_or(MISSING)?;
    verified_delivery(&guild, &member, &row, key).await
}

// verus-boundary 5c248b608353434d16a2621b2f039f486494b8e7c5e8ecfee07493e49bb6139d Reconciles the current Guild work item, approvals, personal authorization and all run IDs before exposing a reviewed result to a reader.
async fn verified_delivery(
    guild: &Guild<'_>,
    member: &CompanyMember,
    row: &Intent,
    key: String,
) -> Result<Json<DispatchDelivery>> {
    let org = &member.organization_id;
    let v = &row.view;
    let ticket = v.ticket.as_deref().ok_or(CHANGED)?;
    if v.status != "completed" || v.receipt.is_none() || !work_id(ticket) || key != v.key {
        return Err(CHANGED);
    }
    guild.verify_workspace(org, &v.workspace_id).await?;
    let root = format!("/v1/workspaces/{}", v.workspace_id);
    let path = format!("{root}/work-items/{ticket}");
    let item: Value = guild.get(&path).await?;
    row.check(&item)?;
    let mut runs = pages(guild, &format!("{path}/runs")).await?;
    order_runs(&item, &mut runs)?;
    let asks = pages(
        guild,
        &format!("{root}/asks?state=answered&work_item_id={ticket}"),
    )
    .await?;
    let (approval, hash, submissions) = approved(&item, &runs, &asks)?;
    if row.job.values.contains_key("_work")
        && v.work_review_digest.as_ref() != Some(&work_review_digest(&submissions)?)
    {
        return Err(CHANGED);
    }
    let mut ids = runs
        .iter()
        .map(|r| r["id"].as_str().ok_or(UNKNOWN))
        .collect::<Result<Vec<_>>>()?;
    ids.sort_unstable();
    let mut expected = v.runs.iter().map(String::as_str).collect::<Vec<_>>();
    expected.sort_unstable();
    let final_item: Value = guild.get(&path).await?;
    row.check(&final_item)?;
    if !policy::delivery_match(
        v.receipt.as_ref().and_then(|r| r.instance.as_ref()) == Some(&row.job.run),
        v.result_digest.as_ref() == Some(&hash),
        v.approval.as_ref() == Some(&approval),
        expected == ids && ids.windows(2).all(|pair| pair[0] != pair[1]),
        item["revision"] == v.revision
            && final_item["revision"] == v.revision
            && final_item["id"] == ticket
            && final_item["fence"] == item["fence"]
            && final_item["result"] == item["result"]
            && final_item["status"] == "completed",
    ) {
        return Err(CHANGED);
    }
    guild.verify_workspace(org, &v.workspace_id).await?;
    Ok(Json(DispatchDelivery {
        issuer: member.issuer.clone(),
        subject: member.subject.clone(),
        organization_id: org.clone(),
        workspace_id: v.workspace_id.clone(),
        key,
        ticket: ticket.into(),
        result_digest: hash,
        approval,
        submissions,
        runs_of_unknown_cost: item["usage"]["runs_of_unknown_cost"].as_u64(),
    }))
}

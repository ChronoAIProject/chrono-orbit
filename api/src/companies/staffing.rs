//! Staffing decisions are made against a single workspace journal. Position approval
//! grants no credentials. Guild identity and current readiness are checked separately.
use super::*;
mod duty;
mod memory;
use crate::{guild::Guild, staffing_policy as policy};
use axum::extract::{rejection::JsonRejection, Query};
pub(super) use duty::{guard_service, service_access, KeyUse};
pub(super) use memory::published_profile;
use mongodb::bson;
use std::collections::BTreeSet;

const BAD: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "invalid_staffing");
const CHANGED: ApiError = ApiError(StatusCode::CONFLICT, "staffing_conflict");
const WAIT: ApiError = ApiError(StatusCode::CONFLICT, "staffing_not_ready");
const LOST: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "staffing_unconfirmed");

#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct ServiceRequirement {
    pub service_id: String,
    pub endpoint_id: String,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SkillRequirement {
    name: String,
    version: String,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Sample {
    prompt: String,
    expected: String,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct JobDescription {
    id: String,
    node: String,
    version: i64,
    title: String,
    need: String,
    seats: u32,
    /// Per-seat planning ceiling only. This does not reserve funds.
    budget_minor: i64,
    scope: String,
    qualification: String,
    excludes: Vec<String>,
    skills: Vec<SkillRequirement>,
    services: Vec<ServiceRequirement>,
    // Keep prior sample documents intact when another appointment changes.
    // Only the current sample contract can be approved or used for a new trial.
    #[schema(value_type = Vec<Sample>)]
    samples: Vec<Document>,
    pass: u32,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(
    deny_unknown_fields,
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum StaffingAction {
    Duty {
        order: duty::DutyOrder,
    },
    Approve {
        position: JobDescription,
    },
    Resize {
        position: String,
        seats: u32,
    },
    Trial {
        position: String,
        #[serde(rename = "agentId")]
        agent_id: String,
        evidence: String,
        #[serde(rename = "validUntil")]
        valid_until: i64,
        answers: Vec<String>,
    },
    Hire {
        trial: String,
        share: u32,
        #[serde(rename = "costMinor")]
        cost_minor: i64,
    },
    Onboard {
        appointment: String,
    },
    Retire {
        position: String,
    },
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct StaffingCommand {
    issuer: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    change: StaffingAction,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct StaffingReceipt {
    request_id: String,
    revision: i64,
    at: i64,
    score: Option<u32>,
    guild_revision: Option<i64>,
}
#[derive(Serialize, Deserialize, ToSchema)]
struct StaffingRecord {
    // A recorded input can outlive its command. Preserve it verbatim, never execute it.
    #[schema(value_type = Object)]
    input: Document,
    receipt: StaffingReceipt,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Position {
    job: JobDescription,
    department_id: String,
    department_revision: i64,
    retired: bool,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Assessment {
    id: String,
    position: String,
    agent_id: String,
    evidence: String,
    valid_until: i64,
    score: u32,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Appointment {
    id: String,
    position: String,
    agent_id: String,
    trial: String,
    share: u32,
    cost_minor: i64,
    from: i64,
    until: Option<i64>,
    valid_until: i64,
    onboarded_at: Option<i64>,
}
#[derive(Serialize, Deserialize, Default, ToSchema)]
#[serde(rename_all = "camelCase")]
struct StaffBook {
    // The CAS replaces the whole journal. Retain the old section only on disk.
    #[serde(
        default,
        rename = "performance",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(ignore)]
    archive: Option<Document>,
    #[serde(default)]
    duty: duty::DutyBook,
    revision: i64,
    positions: Vec<Position>,
    trials: Vec<Assessment>,
    appointments: Vec<Appointment>,
    history: Vec<StaffingRecord>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct StaffingView {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    #[serde(flatten)]
    book: StaffBook,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    position: String,
    scope: String,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct StaffRoute {
    handler: Option<String>,
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    position: String,
    scope: String,
    revision: i64,
    department_id: String,
    agents: Vec<String>,
    state: String,
}

// verus-boundary a481a03020d36643d2adab2abdb883b33b461a35c47b8b62edbd720b1923216b Use the company label contract for bounded UTF-8 identifiers and evidence references.
fn text(value: &str) -> bool {
    value.trim() == value
        && company_policy::valid_name(value.len(), value.chars().any(char::is_control))
}
// verus-boundary d4fe7cdba49591d1948ca1720ec20260a52d9dde71c773b725e5bb2842758a3d Decode stored synthetic checks using the same bounded text contract for both sides. Reject unrecognized formats instead of deriving an expected answer.
fn samples(job: &JobDescription) -> Result<Vec<Sample>> {
    job.samples
        .iter()
        .map(|raw| {
            let sample: Sample = bson::deserialize_from_document(raw.clone()).map_err(|_| BAD)?;
            if !text(&sample.prompt) || !text(&sample.expected) {
                return Err(BAD);
            }
            Ok(sample)
        })
        .collect()
}
// verus-boundary b689160acd158e9c9cb39c73dc406caf42ab8f44e110e772a6f446838e9c88a4 Validate each typed job field and reject duplicate skill or operation references before approval.
fn validate(job: &JobDescription) -> Result<()> {
    let named = [
        &job.id,
        &job.title,
        &job.node,
        &job.need,
        &job.qualification,
        &job.scope,
    ]
    .into_iter()
    .all(|s| text(s));
    let mut skills = BTreeSet::new();
    let mut services = BTreeSet::new();
    let mut exclusions = BTreeSet::new();
    if !policy::position(
        job.pass as usize,
        job.samples.len(),
        job.budget_minor,
        named,
        job.skills
            .iter()
            .all(|s| text(&s.name) && text(&s.version) && skills.insert(&s.name))
            && job.services.iter().all(|s| {
                canonical_uuid(s.service_id.as_bytes())
                    && canonical_uuid(s.endpoint_id.as_bytes())
                    && services.insert((&s.service_id, &s.endpoint_id))
            }),
        job.excludes
            .iter()
            .all(|s| text(s) && s != &job.id && exclusions.insert(s)),
    ) {
        return Err(BAD);
    }
    samples(job)?;
    Ok(())
}

impl StaffBook {
    // verus-boundary b4aa73ecd8b5d2d0f612fbb52a948f4f98e22dde1ded2dafa3130b96f3ed1a99 Resolve an immutable approved position ID. Retired IDs cannot be reused.
    fn position(&self, id: &str) -> Result<&Position> {
        self.positions
            .iter()
            .find(|p| p.job.id == id)
            .ok_or(CHANGED)
    }
    // verus-boundary d47a35fd59ad688c2224a90d94be1196e4d3f5d4e4e090783c6add21376bebdb Recover the original actor-bound receipt, never a fresh decision based on stale inputs.
    fn replay(&self, input: &StaffingCommand) -> Result<Option<StaffingReceipt>> {
        for r in &self.history {
            let id = r.input.get_str("requestId").map_err(|_| LOST)?;
            if id != r.receipt.request_id {
                return Err(LOST);
            }
            if id == input.request_id {
                if r.input != bson::serialize_to_document(input).map_err(|_| LOST)? {
                    return Err(CHANGED);
                }
                return Ok(Some(r.receipt.clone()));
            }
        }
        Ok(None)
    }
    // verus-boundary 4507cd6430a3e10d1dcf2e267089e53aee3f15cc55f0e05661970c73d3226860 Scan current appointments once. A person counts against each seat and only their own load. Exclusions are symmetric.
    fn vacancy(&self, p: &Position, t: &Assessment, share: u32, cost: i64, at: i64) -> Result<()> {
        let mut occupied = 0;
        let mut conflict = false;
        let mut load = 0u32;
        let mut used = false;
        for a in &self.appointments {
            used |= a.trial == t.id;
            if a.until.is_some() {
                continue;
            }
            occupied += usize::from(a.position == p.job.id);
            if a.agent_id == t.agent_id {
                let other = self.position(&a.position)?;
                conflict |= policy::collision(
                    a.position == p.job.id,
                    p.job.excludes.contains(&a.position),
                    other.job.excludes.contains(&p.job.id),
                );
                load = load.checked_add(a.share).ok_or(LOST)?;
            }
        }
        if self.duty.frozen(&t.agent_id)
            || t.valid_until <= at
            || !policy::hire(
                occupied,
                p.job.seats as usize,
                p.retired,
                conflict,
                used,
                t.score,
                p.job.pass,
            )
            || !policy::capacity(load, share, cost, p.job.budget_minor)
        {
            return Err(CHANGED);
        }
        Ok(())
    }
}
struct Staff<'a> {
    app: &'a App,
    account: &'a CompanyAccount,
    org: &'a str,
    workspace: &'a str,
}
// verus-boundary df2c735a4a969428907373106e812f72b9e283166cedf322ed692de3e36a735a Read and write one majority document for all positions competing for this workspace's capacity.
fn store_for(
    app: &App,
    issuer: &str,
    org: &str,
    ws: &str,
) -> Result<(Collection<Document>, Document)> {
    if !ws
        .strip_prefix("wsp_")
        .is_some_and(|s| crate::key_policy::guild_id(s.as_bytes()))
    {
        return Err(MISSING);
    }
    let mut id = tenant(issuer, org);
    id.insert("workspaceId", ws);
    Ok((app.store.durable_collection("companyStaffing"), id))
}
// verus-boundary 75e48ab5296b64e1ef40e9e71fc2897ac11293a21ce1dc6af1e473318b82a78b A department-level claim is too broad once a position is managed here, even after its last appointment ends.
pub(super) async fn unrestricted_department(
    app: &App,
    issuer: &str,
    org: &str,
    workspace: &str,
    node: &str,
    members: &BTreeSet<String>,
) -> Result<()> {
    let (c, id) = store_for(app, issuer, org, workspace)?;
    let ids: Vec<_> = members.iter().collect();
    if c.find_one(doc! {"_id":id,"$or":[{"positions.job.node":node},{"duty.suspended":{"$in":&ids}},{"duty.departed":{"$in":&ids}}]})
        .projection(doc! {"_id":1})
        .await?
        .is_some()
    {
        return Err(WAIT);
    }
    Ok(())
}
// verus-boundary 399d9eaa2e4940dbfcd9c0b1eb4f2bdff955ddcc02c5b225ff50e6022907d742 An off-duty transfer cannot bypass an exit or suspension by changing runtimes.
pub(super) async fn movable(
    app: &App,
    account: &CompanyAccount,
    org: &str,
    workspace: &str,
    agent: &str,
) -> Result<()> {
    if (Staff {
        app,
        account,
        org,
        workspace,
    })
    .load()
    .await?
    .duty
    .frozen(agent)
    {
        return Err(WAIT);
    }
    Ok(())
}
impl Staff<'_> {
    // verus-boundary a201c24c0f9e7fa64218465d80743968de14d3f47c5f33baf4c4b9c05b943e85 Apply duty, qualification and appointment gates to a single time sample before and after remote work.
    fn eligible(&self, book: &StaffBook, p: &Position, a: &Appointment, at: i64) -> bool {
        book.duty.available(&book.appointments, a, at)
            && policy::route(
                a.from,
                a.until.unwrap_or(i64::MAX),
                a.valid_until,
                at,
                a.onboarded_at.is_some(),
                p.retired,
                a.position == p.job.id,
            )
    }
    // verus-boundary b55471ed71d02b8fb58213a4ef8c30aa0d9ae14450a8672851c2bd35999ffd80 Load the authoritative roster with no cross-company search or fallback.
    async fn load(&self) -> Result<StaffBook> {
        let (c, id) = store_for(self.app, &self.account.issuer, self.org, self.workspace)?;
        Ok(c.clone_with_type::<StaffBook>()
            .find_one(doc! {"_id":id})
            .await?
            .unwrap_or_default())
    }
    // verus-boundary e9d1567dda4182ccfe38e2fb2820cc82702b14fefe25a0ad29e2b57162756e2e Reuse the live department decision and narrow it to the original department. The leader cannot claim work it must review.
    async fn roster(&self, p: &Position) -> Result<BTreeSet<String>> {
        let (target, members) = departments::staffing_roster(
            self.app,
            self.account,
            self.org,
            self.workspace,
            &p.job.node,
            p.job.version,
        )
        .await?;
        if target.department_id != p.department_id {
            return Err(CHANGED);
        }
        Ok(members)
    }
    // verus-boundary 830b969b339e0e57c13f4a92e5e6d3faaee58622236da081f14b99524a18b68d Cross-check the exact workspace-owned agent and pinned skills. Live service access comes only from the verified key reference.
    async fn worker(
        &self,
        p: &Position,
        members: &BTreeSet<String>,
        id: &str,
        checklist: bool,
    ) -> Result<Option<i64>> {
        backends::dispatchable(self.app, &self.account.issuer, self.org, self.workspace, id)
            .await?;
        if !members.contains(id) {
            return Ok(None);
        }
        let guild = Guild::personal(self.app, self.account)?;
        let employee = guild.verify_agent(self.org, self.workspace, id).await?;
        let skills = !checklist
            || p.job
                .skills
                .iter()
                .all(|s| employee.has_skill(&s.name, &s.version));
        let services = !checklist
            || employee_keys::covers(
                self.app,
                self.account,
                self.org,
                self.workspace,
                id,
                &p.job.services,
            )
            .await?;
        if !policy::checklist(
            !p.retired,
            members.contains(id),
            employee.employed,
            skills,
            services,
        ) {
            return Ok(None);
        }
        Ok(Some(employee.revision()?))
    }
    // verus-boundary 5becc59cc51f3abe89f5054593332f7fadd62aa3a4ffb84d06db3dd2aa3b6cbc Apply the exact same identity, qualification, budget, scope and vacancy checks to direct hires, promotions and successors. Onboarding remains a separate decision.
    async fn hire(
        &self,
        book: &mut StaffBook,
        trial: &str,
        share: u32,
        cost_minor: i64,
        receipt: &mut StaffingReceipt,
    ) -> Result<()> {
        let at = receipt.at;
        let id = &receipt.request_id;
        let t = book.trials.iter().find(|t| t.id == trial).ok_or(CHANGED)?;
        let p = book.position(&t.position)?;
        book.vacancy(p, t, share, cost_minor, at)?;
        let roster = self.roster(p).await?;
        receipt.guild_revision = Some(
            self.worker(p, &roster, &t.agent_id, false)
                .await?
                .ok_or(WAIT)?,
        );
        if t.valid_until <= identity::now() as i64 {
            return Err(CHANGED);
        }
        book.appointments.push(Appointment {
            id: id.clone(),
            position: t.position.clone(),
            trial: t.id.clone(),
            agent_id: t.agent_id.clone(),
            share,
            cost_minor,
            from: at,
            until: None,
            valid_until: t.valid_until,
            onboarded_at: None,
        });

        Ok(())
    }
    // verus-boundary 7d101011112cf1676a6ff0bb1c3e0b29b003aadf14416c8491636dcc761d0190 Interpret one admin command. Compare only the approved synthetic checks via correct, without invoking an employee or issuing credentials.
    async fn change(
        &self,
        book: &mut StaffBook,
        input: &StaffingCommand,
    ) -> Result<StaffingReceipt> {
        let at = identity::now() as i64;
        let id = &input.request_id;
        let mut receipt = StaffingReceipt {
            request_id: id.clone(),
            revision: book.revision + 1,
            at,
            score: None,
            guild_revision: None,
        };
        match &input.change {
            StaffingAction::Duty { order } => book.duty_change(order, self.account, id, at)?,
            StaffingAction::Approve { position: job } => {
                validate(job)?;
                if book.positions.iter().any(|p| p.job.id == job.id) {
                    return Err(CHANGED);
                }
                let (target, _) = departments::staffing_roster(
                    self.app,
                    self.account,
                    self.org,
                    self.workspace,
                    &job.node,
                    job.version,
                )
                .await?;
                receipt.guild_revision = Some(target.revision);
                book.positions.push(Position {
                    job: job.clone(),
                    department_id: target.department_id,
                    department_revision: target.revision,
                    retired: false,
                });
            }
            StaffingAction::Resize { position, seats } => {
                let count = book
                    .appointments
                    .iter()
                    .filter(|a| &a.position == position && a.until.is_none())
                    .count();
                let p = book
                    .positions
                    .iter_mut()
                    .find(|p| &p.job.id == position)
                    .ok_or(CHANGED)?;
                if p.retired || count > *seats as usize {
                    return Err(CHANGED);
                }
                p.job.seats = *seats;
            }
            StaffingAction::Trial {
                position,
                agent_id,
                evidence,
                valid_until,
                answers,
            } => {
                let p = book.position(position)?;
                if p.retired {
                    return Err(CHANGED);
                }
                if !policy::assessment(
                    at,
                    *valid_until,
                    answers.len(),
                    p.job.samples.len(),
                    text(evidence) && answers.iter().all(|a| text(a)),
                    guild::employee_ids(self.workspace, agent_id),
                ) {
                    return Err(BAD);
                }
                let score = samples(&p.job)?
                    .iter()
                    .zip(answers)
                    .filter(|(q, a)| policy::correct(&q.expected, a))
                    .count() as u32;
                receipt.score = Some(score);
                book.trials.push(Assessment {
                    id: id.clone(),
                    position: position.clone(),
                    agent_id: agent_id.clone(),
                    evidence: evidence.clone(),
                    valid_until: *valid_until,
                    score,
                });
            }
            StaffingAction::Hire {
                trial,
                share,
                cost_minor,
            } => {
                self.hire(book, trial, *share, *cost_minor, &mut receipt)
                    .await?;
            }
            StaffingAction::Onboard { appointment } => {
                let a = book
                    .appointments
                    .iter()
                    .find(|a| &a.id == appointment)
                    .ok_or(CHANGED)?;
                if book.duty.frozen(&a.agent_id)
                    || a.until.is_some()
                    || a.onboarded_at.is_some()
                    || a.valid_until <= at
                {
                    return Err(CHANGED);
                }
                let p = book.position(&a.position)?;
                let roster = self.roster(p).await?;
                receipt.guild_revision = Some(
                    self.worker(p, &roster, &a.agent_id, true)
                        .await?
                        .ok_or(WAIT)?,
                );
                let now = identity::now() as i64;
                if now >= a.valid_until {
                    return Err(CHANGED);
                }
                book.appointments
                    .iter_mut()
                    .find(|a| &a.id == appointment)
                    .ok_or(CHANGED)?
                    .onboarded_at = Some(now);
            }
            StaffingAction::Retire { position } => {
                let p = book
                    .positions
                    .iter_mut()
                    .find(|p| &p.job.id == position)
                    .ok_or(CHANGED)?;
                if p.retired {
                    return Err(CHANGED);
                }
                p.retired = true;
                for a in &mut book.appointments {
                    if &a.position == position && a.until.is_none() {
                        a.until = Some(at)
                    }
                }
            }
        }
        Ok(receipt)
    }
    // verus-boundary f10875a266d1ac74b5bb1361b9e0ce7e821f7e5eb1101f206630374a66190362 Commit a new revision with its exact input and receipt. Uncertain and competing writes are resolved from the same tenant document.
    async fn commit(&self, input: StaffingCommand) -> Result<StaffingReceipt> {
        let mut book = self.load().await?;
        if let Some(r) = book.replay(&input)? {
            return Ok(r);
        }
        let old = book.revision;
        if !crate::chart_policy::current(input.expected_revision, old) {
            return Err(CHANGED);
        }
        let receipt = self.change(&mut book, &input).await?;
        if self.account.role(self.org).await? != "admin" {
            return Err(DENIED);
        }
        book.revision = receipt.revision;
        book.history.push(StaffingRecord {
            input: bson::serialize_to_document(&input).map_err(|_| LOST)?,
            receipt: receipt.clone(),
        });
        let (c, id) = store_for(self.app, &self.account.issuer, self.org, self.workspace)?;
        let mut row = bson::serialize_to_document(&book).map_err(|_| LOST)?;
        row.insert("_id", &id);
        if !crate::chart_policy::fits(bson::serialize_to_vec(&row).map_err(|_| LOST)?.len()) {
            return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "staffing_capacity"));
        }
        let conflict = match c
            .replace_one(doc! {"_id":id,"revision":old}, row)
            .upsert(old == 0)
            .await
        {
            Ok(r) if r.modified_count == 1 || r.upserted_id.is_some() => return Ok(receipt),
            Ok(_) => true,
            Err(e) => store::duplicate_key(&e),
        };
        self.load()
            .await?
            .replay(&input)?
            .ok_or(if conflict { CHANGED } else { LOST })
    }
    // verus-boundary f0cb0c5068bd9f3d55087912f4c8b22a31787c6f1b646463b7d93284a0f2d530 Check the scope, appointment interval, skill and service checklist for the current roster. Do not cache an authorization.
    async fn route(&self, q: Selection) -> Result<StaffRoute> {
        Ok(self.resolve(q).await?.0)
    }

    // verus-boundary f796e1a05adabe44c8257ef77ae7a4c9a27c4b0ceb330ea37c48d03a56a7cf42 Checks the effective department, scoped position, authority and on-duty roster from a single journal revision, preserving its node and chart version for responsibility decisions.
    async fn resolve(&self, q: Selection) -> Result<(StaffRoute, String, i64)> {
        let book = self.load().await?;
        let p = book.position(&q.position)?;
        if q.scope != p.job.scope {
            return Err(DENIED);
        }
        let mut agents = Vec::new();
        let roster = self.roster(p).await?;
        for a in book
            .appointments
            .iter()
            .filter(|a| a.position == q.position)
        {
            if self.eligible(&book, p, a, identity::now() as i64)
                && self.worker(p, &roster, &a.agent_id, true).await?.is_some()
            {
                agents.push(a)
            }
        }
        if self.account.role(self.org).await? != "admin" {
            return Err(DENIED);
        }
        if self.load().await?.revision != book.revision {
            return Err(CHANGED);
        }
        let at = identity::now() as i64;
        let agents: Vec<String> = agents
            .into_iter()
            .filter(|a| self.eligible(&book, p, a, at))
            .map(|a| a.agent_id.clone())
            .collect();
        Ok((
            StaffRoute {
                handler: agents.is_empty().then(|| "organizationAdmin".to_owned()),
                issuer: self.account.issuer.clone(),
                subject: self.account.subject.clone(),
                organization_id: self.org.into(),
                workspace_id: self.workspace.into(),
                position: q.position,
                scope: q.scope,
                revision: book.revision,
                department_id: p.department_id.clone(),
                state: if agents.is_empty() {
                    "waiting"
                } else {
                    "ready"
                }
                .into(),
                agents,
            },
            p.job.node.clone(),
            p.job.version,
        ))
    }
}

// verus-boundary c0440c505752bceef4827b9b238b78299ef79496128705ad6e967086bf361b22 Requires the precise working employee in a verified route, never the fallback human handler. The position and chart references come from the same read used by resolve.
pub(super) async fn duty_presence(
    app: &App,
    account: &CompanyAccount,
    org: &str,
    need: &crate::blueprint::DutyNeed,
) -> Result<(i64, bool)> {
    let workspace = need.workspace.as_deref().ok_or(DENIED)?;
    let agent = need.agent.as_ref().ok_or(DENIED)?;
    if !guild::employee_ids(workspace, agent) {
        return Err(DENIED);
    }
    let staff = Staff {
        app,
        account,
        org,
        workspace,
    };
    let (route, node, version) = staff
        .resolve(Selection {
            position: need.position.clone().ok_or(DENIED)?,
            scope: need.scope.clone(),
        })
        .await?;
    let present = company_policy::duty_staff(
        need.node.as_ref() == Some(&node),
        need.version == Some(version),
        route.agents.contains(agent),
        route.revision,
    );
    Ok((route.revision, present))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        read,
        update,
        route,
        duty::audit,
        memory::head,
        memory::update,
        memory::context
    ),
    components(schemas(
        memory::MemoryAccess,
        memory::MemoryScope,
        memory::MemoryEntry,
        memory::MemoryChange,
        memory::MemoryEdit,
        memory::MemoryQuery,
        memory::MemoryReceipt,
        memory::MemoryFact,
        memory::MemoryHead,
        memory::MemoryView,
        duty::DutyOrder,
        duty::HandoverAudit,
        duty::GuildSchedule,
        duty::DutyBook,
        duty::DutySlot,
        duty::Handover,
        duty::HandoverItem,
        duty::InventoryRef,
        JobDescription,
        ServiceRequirement,
        SkillRequirement,
        Sample,
        StaffingAction,
        StaffingCommand,
        StaffingReceipt,
        StaffingRecord,
        Position,
        Assessment,
        Appointment,
        StaffBook,
        StaffingView,
        StaffRoute
    ))
)]
pub(crate) struct StaffingApi;
// verus-boundary 1a723a23c27fd08052b3bad22f2e1f1ec9ede261568a193c41e1bbc52cecfb03 Bound each staffing command and mount snapshot and route queries separately.
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/memory",
            get(memory::head).put(memory::update),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/agents/{agent}/memory/context",
            post(memory::context),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/staffing/handover",
            get(duty::audit),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/staffing",
            get(read).put(update),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/staffing/route",
            get(route),
        )
        .layer(axum::extract::DefaultBodyLimit::max(32768))
}

/// Read approved positions, synthetic assessments, appointments and the decision history.
/// Requires current company administration. Live Guild operations also require a personal grant.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/staffing",operation_id="getCompanyStaffing",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path)),
 responses((status=200,body=StaffingView),(status=401,description="Sign in"),(status=403,description="Administrator, scope or personal grant required"),(status=404,description="Unavailable"),(status=409,description="Changed or not ready"),(status=422,description="Invalid staffing command"),(status=503,description="Recover original input")))]
// verus-boundary 0227e1d3ac3b57f150e980daef05954e4eec527bd9f519532479a43696ec5696 Read approved positions, synthetic assessments, appointments and the decision history. Bind once for this exact path and method.
async fn read(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, workspace)): Path<(String, String)>,
) -> Result<Json<StaffingView>> {
    let (account, _, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    let staff = Staff {
        app: &app,
        account: &account,
        org: &org,
        workspace: &workspace,
    };
    let mut book = staff.load().await?;
    book.archive = None;
    Ok(Json(StaffingView {
        issuer: account.issuer,
        subject: account.subject,
        organization_id: org,
        workspace_id: workspace,
        book,
    }))
}

/// Record staffing, shifts and handovers. Supply a prompt and expected text per synthetic
/// check when approving a position. A trial compares answers in the same order, exactly.
/// stopOffers requires the current personal administrator,
/// a full exit case and the live guildRevision from the handover audit. Repeat the original
/// command to reconcile a lost response. Disabling offers does not terminate running work.
/// Requires current company administration. Live Guild operations also require a personal grant.
#[utoipa::path(put,path="/api/v1/companies/{organization}/workspaces/{workspace}/staffing",operation_id="updateCompanyStaffing",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path)),request_body=StaffingCommand,
 responses((status=200,body=StaffingReceipt),(status=401,description="Sign in"),(status=403,description="Administrator, scope or personal grant required"),(status=404,description="Unavailable"),(status=409,description="Changed or not ready"),(status=422,description="Invalid staffing command"),(status=503,description="Recover original input")))]
// verus-boundary a361813c9ef9d2924d7306609fef219d1158abfe524759ffe7144d85cc5b899d Approve or resize a position, score a synthetic trial, hire, verify onboarding or retire. Bind once for this exact path and method.
async fn update(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, workspace)): Path<(String, String)>,
    payload: std::result::Result<Json<StaffingCommand>, JsonRejection>,
) -> Result<Json<StaffingReceipt>> {
    let (account, _, _) = bound(&app, &headers, &Method::PUT, &org, CompanyAction::Manage).await?;
    let staff = Staff {
        app: &app,
        account: &account,
        org: &org,
        workspace: &workspace,
    };
    staff.execute(payload.map_err(|_| BAD)?.0).await.map(Json)
}

/// Check the current workers eligible for one exact position and scope.
/// Requires current company administration. Live Guild operations also require a personal grant.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/staffing/route",operation_id="getCompanyStaffRoute",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("workspace"=String,Path),("position"=String,Query),("scope"=String,Query)),
 responses((status=200,body=StaffRoute),(status=401,description="Sign in"),(status=403,description="Administrator, scope or personal grant required"),(status=404,description="Unavailable"),(status=409,description="Changed or not ready"),(status=422,description="Invalid staffing command"),(status=503,description="Recover original input")))]
// verus-boundary 86b97ff21b47ad0fd96e3d0ba263ddad812703061f8a765153f77beda28150df Check the current workers eligible for one exact position and scope. Bind once for this exact path and method.
async fn route(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, workspace)): Path<(String, String)>,
    Query(selection): Query<Selection>,
) -> Result<Json<StaffRoute>> {
    let (account, _, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    let staff = Staff {
        app: &app,
        account: &account,
        org: &org,
        workspace: &workspace,
    };
    staff.route(selection).await.map(Json)
}

// verus-boundary 8c878c0c7f89fa0a4b4223c7372a717444d66dcde240095dcf186e61f239f135 Resolve a named appointment from the authenticated company's own journal and current organization chart for the read-only mandate view. Do not substitute a colleague or a fallback handler.
pub(super) async fn mandate_presence(
    app: &App,
    account: &CompanyAccount,
    delegate: &mandates::MandateDelegate,
) -> Result<bool> {
    let staff = Staff {
        app,
        account,
        org: &delegate.organization_id,
        workspace: &delegate.workspace_id,
    };
    let book = staff.load().await?;
    let Some(a) = book
        .appointments
        .iter()
        .find(|a| a.id == delegate.appointment_id)
    else {
        return Ok(false);
    };
    let p = book.position(&a.position)?;
    let (version, graph) = chart::current(app, &account.issuer, staff.org).await?;
    let current = staff.load().await?.revision;
    Ok(company_policy::mandate_appointment(
        a.agent_id == delegate.agent_id,
        p.job.scope == delegate.scope,
        staff.eligible(&book, p, a, identity::now() as i64),
        p.job.version == version && graph.nodes.iter().any(|n| n.id == p.job.node),
        book.revision == current,
    ))
}

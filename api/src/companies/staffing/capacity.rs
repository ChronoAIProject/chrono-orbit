//! Rolling sales and operations plans. An allocation is a planning limit, never a
//! stock movement, purchase, reservation, payroll entry or permission to dispatch.
use super::*;
use crate::{
    blueprint::{capacity_basis, CapacityBasis},
    capacity_policy as cap,
};
use chrono::{Datelike, NaiveDate};
use std::collections::BTreeMap;

const INVALID: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "invalid_capacity");
const STALE: ApiError = ApiError(StatusCode::CONFLICT, "capacity_changed");
const UNKNOWN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "capacity_unconfirmed");
const FROZEN: ApiError = ApiError(StatusCode::CONFLICT, "capacity_frozen");

#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CapacityCommand {
    organization_id: String,
    issuer: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    plan_version: i64,
    edition: i64,
    publish: bool,
    staffing_revision: Option<i64>,
    schedule: CapacitySchedule,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CapacitySchedule {
    resource: String,
    unit: String,
    source: String,
    reason: String,
    /// Inclusive UTC planning dates. Orders fall due at the close of a bucket.
    start: String,
    freeze_until: String,
    stock: u32,
    service: Option<WorkPool>,
    periods: Vec<SupplyPeriod>,
    orders: Vec<FirmOrder>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WorkPool {
    workspace_id: String,
    skill: String,
    version: String,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SupplyPeriod {
    through: String,
    forecast: u32,
    wip: u32,
    material: u32,
    late: u32,
    equipment: u32,
    outage: u32,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FirmOrder {
    id: String,
    due: String,
    quantity: u32,
    converted: u32,
    priority: u32,
    /// Per unit per calendar day, in the annual plan currency's minor unit.
    late_minor: u32,
    /// Per unit to outsource for the original due date. No automatic spending.
    outside_minor: Option<u32>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct CapacityBalance {
    through: String,
    forecast: u32,
    firm: u32,
    converted: u32,
    backlog: u64,
    demand: u64,
    opening: u64,
    wip: u32,
    capacity: u64,
    promised: u64,
    forecast_cover: u64,
    gap: u64,
    closing: u64,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
struct AllocationLine {
    through: String,
    quantity: u64,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Commitment {
    id: String,
    due: String,
    quantity: u32,
    on_time: u64,
    remaining: u64,
    allocations: Vec<AllocationLine>,
    complete_by: Option<String>,
    late_minor: u64,
    outside_minor: Option<u64>,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct CapacityReceipt {
    input: CapacityCommand,
    revision: i64,
    basis: CapacityBasis,
    at: u64,
    staffing_revision: Option<i64>,
    balances: Vec<CapacityBalance>,
    commitments: Vec<Commitment>,
    affected: Vec<String>,
    frozen: bool,
}
#[derive(Default, Serialize, Deserialize, ToSchema)]
struct Schedules {
    revision: i64,
    history: Vec<CapacityReceipt>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct CapacityView {
    issuer: String,
    organization_id: String,
    subject: String,
    basis: CapacityBasis,
    #[serde(flatten)]
    book: Schedules,
}

// verus-boundary ecbdfcf435bda842f0aa1bec892269e1ad1f6bb5b81d6c97eb96c1c10709b7b7 Reject invalid calendar days, noncanonical representations and cross-year bucket bounds before comparing date strings.
fn day(label: &str, year: u32) -> Result<NaiveDate> {
    let d = label.parse::<NaiveDate>().map_err(|_| INVALID)?;
    if d.year() as u32 != year || d.to_string() != label {
        return Err(INVALID);
    }
    Ok(d)
}
impl CapacitySchedule {
    // verus-boundary 9614ed0d9db2d21257c649c87030e726a1d2d0829e50bd997973b664670fca39 Bound amounts to keep aggregate quantity and currency products exact for both BSON and JavaScript. A period can claim only its own conversions.
    fn validate(&self, year: u32) -> Result<()> {
        if ![&self.resource, &self.unit, &self.source, &self.reason]
            .iter()
            .all(|s| text(s))
            || !(1..=52).contains(&self.periods.len())
            || self.orders.len() > 128
            || self.stock > 1_000_000
        {
            return Err(INVALID);
        }
        let start = day(&self.start, year)?;
        let freeze = day(&self.freeze_until, year)?;
        let mut prev = start.pred_opt().ok_or(INVALID)?;
        if let Some(pool) = &self.service {
            if !text(&pool.skill) || !text(&pool.version) || self.unit != "min" || self.stock != 0 {
                return Err(INVALID);
            }
        }
        for p in &self.periods {
            let d = day(&p.through, year)?;
            if d <= prev
                || p.late > p.material
                || p.outage > p.equipment
                || [p.forecast, p.wip, p.material, p.equipment]
                    .iter()
                    .any(|n| *n > 1_000_000)
                || (self.service.is_some() && (p.wip | p.material | p.equipment) != 0)
            {
                return Err(INVALID);
            }
            prev = d;
        }
        if freeze > prev {
            return Err(INVALID);
        }
        let mut ids = BTreeSet::new();
        for o in &self.orders {
            if !text(&o.id)
                || !ids.insert(&o.id)
                || !(1..=1_000_000).contains(&o.quantity)
                || o.converted > o.quantity
                || o.late_minor > 1_000_000
                || o.outside_minor.is_some_and(|n| n > 1_000_000)
                || !self.periods.iter().any(|p| p.through == o.due)
            {
                return Err(INVALID);
            }
        }
        for p in &self.periods {
            if self
                .orders
                .iter()
                .filter(|o| o.due == p.through)
                .map(|o| o.converted)
                .sum::<u32>()
                > p.forecast
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    // verus-boundary c7cb37ad3121d7a7952f8a7cbb4f3f4b6b732790f0e1d535becf23cd4292d0aa Compare all allocations through the prior frozen date including those for overdue orders and deny any loss or substitution. The horizon cannot retreat.
    fn intact(
        &self,
        old: &CapacityReceipt,
        rows: &[CapacityBalance],
        commitments: &[Commitment],
    ) -> bool {
        let before = &old.input.schedule;
        let limit = &before.freeze_until;
        let fixed = |s: &CapacitySchedule| {
            s.orders
                .iter()
                .filter(|o| &o.due <= limit)
                .map(|o| (o.id.clone(), o.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        let orders = |cs: &[Commitment]| {
            cs.iter()
                .filter(|c| &c.due <= limit)
                .map(|c| {
                    (
                        c.id.clone(),
                        c.allocations
                            .iter()
                            .filter(|a| &a.through <= limit)
                            .cloned()
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        self.start == before.start
            && self.freeze_until >= *limit
            && fixed(self) == fixed(before)
            && self
                .periods
                .iter()
                .take_while(|p| &p.through <= limit)
                .eq(before.periods.iter().take_while(|p| &p.through <= limit))
            && rows
                .iter()
                .take_while(|b| &b.through <= limit)
                .eq(old.balances.iter().take_while(|b| &b.through <= limit))
            && orders(commitments) == orders(&old.commitments)
    }
}

// verus-boundary c3cba39f7e5c3733c32a9a925541c303bfd151e742d54e054dd6552df743a6be Intersect explicit shifts with appointment, qualification and leave boundaries. Each employee can contribute at most one full share in any segment.
fn minutes(
    staff: &Staff<'_>,
    book: &StaffBook,
    people: &[(&Appointment, &Position)],
    start: i64,
    end: i64,
) -> u64 {
    let mut cuts = BTreeSet::from([start, end]);
    for slot in book.duty.slots.iter().filter(|s| !s.cancelled) {
        cuts.extend([slot.from.clamp(start, end), slot.until.clamp(start, end)]);
    }
    for (a, _) in people {
        cuts.extend(
            [
                a.from,
                a.until.unwrap_or(end),
                a.valid_until,
                a.onboarded_at.unwrap_or(end),
            ]
            .map(|t| t.clamp(start, end)),
        );
    }
    let mut total = 0;
    let times: Vec<_> = cuts.into_iter().collect();
    for w in times.windows(2) {
        let mut by_person = BTreeMap::new();
        for (a, p) in people {
            if a.onboarded_at.is_some_and(|t| t <= w[0])
                && staff.eligible(book, p, a, w[0])
                && book.duty.slots.iter().any(|s| {
                    !s.cancelled
                        && !s.leave
                        && s.appointment == a.id
                        && s.from <= w[0]
                        && s.until > w[0]
                })
            {
                let share = by_person.entry(&a.agent_id).or_insert(0);
                *share = cap::staffed(*share, a.share);
            }
        }
        total += (w[1] - w[0]) as u64 * by_person.values().map(|v| u64::from(*v)).sum::<u64>();
    }
    total / 6000
}
impl Staff<'_> {
    // verus-boundary 0a1083da42144a10f8684a4c5e0767169e7eea3a3a107d42a911c2e64113fec7 Resolve only current, qualified workspace employees under the caller's own Guild grant. Reject changes of the authoritative appointment journal mid-calculation.
    async fn availability(
        &self,
        s: &CapacitySchedule,
        pool: &WorkPool,
        year: u32,
    ) -> Result<(i64, Vec<u64>)> {
        Guild::personal(self.app, self.account)?;
        let book = self.load().await?;
        let mut people = Vec::new();
        for p in book.positions.iter().filter(|p| {
            !p.retired
                && p.job
                    .skills
                    .iter()
                    .any(|sk| sk.name == pool.skill && sk.version == pool.version)
        }) {
            let roster = self.roster(p).await?;
            for a in book.appointments.iter().filter(|a| {
                a.position == p.job.id
                    && a.until.is_none()
                    && a.onboarded_at.is_some()
                    && !book.duty.frozen(&a.agent_id)
            }) {
                if self.worker(p, &roster, &a.agent_id, true).await?.is_some() {
                    people.push((a, p))
                }
            }
        }
        let mut times = Vec::new();
        let mut from = day(&s.start, year)?
            .and_time(chrono::NaiveTime::MIN)
            .and_utc()
            .timestamp();
        for p in &s.periods {
            let end = day(&p.through, year)?
                .succ_opt()
                .ok_or(INVALID)?
                .and_time(chrono::NaiveTime::MIN)
                .and_utc()
                .timestamp();
            times.push(minutes(self, &book, &people, from, end));
            from = end;
        }
        if self.load().await?.revision != book.revision {
            return Err(STALE);
        }
        Ok((book.revision, times))
    }
}
impl CapacityCommand {
    // verus-boundary 2f0dad99c0f45f38b0a65a827ec4ba8d23436392807f72a05b0b1e90ec6048a5 Allocate firm orders by due date then priority and stable ID. Carry only physical stock and unfilled orders, never hours or speculative forecasts. Compute per-order late fees to the horizon.
    fn project(
        self,
        basis: CapacityBasis,
        prior: Option<&CapacityReceipt>,
        staffing_revision: Option<i64>,
        labor: Vec<u64>,
    ) -> Result<CapacityReceipt> {
        let s = &self.schedule;
        let mut balances = Vec::new();
        let mut sorted: Vec<_> = s.orders.iter().collect();
        sorted.sort_by_key(|o| (&o.due, o.priority, &o.id));
        let mut commitments: Vec<_> = sorted
            .iter()
            .map(|o| Commitment {
                id: o.id.clone(),
                due: o.due.clone(),
                quantity: o.quantity,
                on_time: 0,
                remaining: o.quantity.into(),
                allocations: Vec::new(),
                complete_by: None,
                late_minor: 0,
                outside_minor: None,
            })
            .collect();
        let mut opening = u64::from(s.stock);
        for (i, p) in s.periods.iter().enumerate() {
            let capacity = if s.service.is_some() {
                *labor.get(i).ok_or(UNKNOWN)?
            } else {
                cap::output(p.material, p.late, p.equipment, p.outage)
            };
            let mut available = opening + u64::from(p.wip) + capacity;
            let backlog = commitments
                .iter()
                .filter(|c| c.due < p.through)
                .map(|c| c.remaining)
                .sum::<u64>();
            let (firm, converted) = sorted
                .iter()
                .filter(|o| o.due == p.through)
                .fold((0, 0), |(f, x), o| (f + o.quantity, x + o.converted));
            let demand = cap::net(p.forecast, firm, converted) + backlog;
            let mut promised = 0;
            for (c, o) in commitments
                .iter_mut()
                .zip(&sorted)
                .filter(|(c, _)| c.due <= p.through && c.remaining > 0)
            {
                let qty = cap::allocate(available, c.remaining);
                if c.due == p.through {
                    c.on_time = qty;
                    c.outside_minor = o.outside_minor.map(|n| u64::from(n) * (c.remaining - qty));
                }
                if qty > 0 {
                    c.allocations.push(AllocationLine {
                        through: p.through.clone(),
                        quantity: qty,
                    });
                    c.remaining -= qty;
                    promised += qty;
                    available -= qty;
                    if c.remaining == 0 {
                        c.complete_by = Some(p.through.clone())
                    }
                }
                if let Some(next) = s.periods.get(i + 1) {
                    let days =
                        (day(&next.through, basis.year)? - day(&p.through, basis.year)?).num_days();
                    c.late_minor += c.remaining * days as u64 * u64::from(o.late_minor);
                }
            }
            let forecast_cover = cap::allocate(available, u64::from(p.forecast - converted));
            let closing = if s.service.is_some() {
                0
            } else {
                available - forecast_cover
            };
            balances.push(CapacityBalance {
                through: p.through.clone(),
                forecast: p.forecast,
                firm,
                converted,
                backlog,
                demand,
                opening,
                wip: p.wip,
                capacity,
                promised,
                forecast_cover,
                gap: demand - promised - forecast_cover,
                closing,
            });
            opening = closing;
        }
        let mut affected = BTreeSet::new();
        let mut frozen = false;
        if let Some(old) = prior {
            let before = &old.input.schedule;
            if before.resource != s.resource
                || before.unit != s.unit
                || before.service != s.service
                || basis.currency != old.basis.currency
            {
                return Err(STALE);
            }
            frozen = !s.intact(old, &balances, &commitments);
            for c in old.commitments.iter().chain(&commitments) {
                if !old.commitments.contains(c) || !commitments.contains(c) {
                    affected.insert(c.id.clone());
                }
            }
        }
        if self.publish && frozen {
            return Err(FROZEN);
        }
        Ok(CapacityReceipt {
            revision: self.expected_revision + i64::from(self.publish),
            input: self,
            basis,
            at: identity::now(),
            staffing_revision,
            balances,
            commitments,
            affected: affected.into_iter().collect(),
            frozen,
        })
    }
}

struct Planning {
    account: CompanyAccount,
    member: CompanyMember,
    rows: Collection<Document>,
    key: Document,
}
impl Planning {
    // verus-boundary fc04237d84b4a6d7c8fd17a0ef2ce35b8ec629ff8146a801f020d334e27b659c Consume the proxy assertion once. Keep the company-bound account for the live staffing check and derive the MongoDB key solely from authenticated facts and the year.
    async fn open(
        app: &App,
        h: &HeaderMap,
        method: &Method,
        org: String,
        year: u32,
    ) -> Result<Self> {
        let (account, role, company) = bound(app, h, method, &org, CompanyAction::Manage).await?;
        let mut key = tenant(&account.issuer, &org);
        key.insert("year", i64::from(year));
        let member = CompanyMember {
            issuer: account.issuer.clone(),
            subject: account.subject.clone(),
            organization_id: org,
            role,
            company,
        };
        Ok(Self {
            account,
            member,
            rows: app.store.durable_collection("companyCapacity"),
            key,
        })
    }
    // verus-boundary de1af4a3ede228d9f9b833fcc9a448c972aa70f3d4d08f4c0a6b270b16854dce Decode only the exact year and tenant. An absent row means no published schedule.
    async fn load(&self) -> Result<Schedules> {
        Ok(self
            .rows
            .clone_with_type::<Schedules>()
            .find_one(doc! {"_id":&self.key})
            .await?
            .unwrap_or_default())
    }
    // verus-boundary 5340b6824568880f97d3f8f71c98d49309090fb200d09546b3b2160869ef17b5 Publish one immutable command and result under the expected journal revision, recovering an uncertain acknowledgment by the same key only.
    async fn commit(&self, mut book: Schedules, r: CapacityReceipt) -> Result<CapacityReceipt> {
        let old = book.revision;
        book.revision = r.revision;
        book.history.push(r.clone());
        let mut row = bson::serialize_to_document(&book).map_err(|_| UNKNOWN)?;
        row.insert("_id", &self.key);
        if !crate::chart_policy::fits(bson::serialize_to_vec(&row).map_err(|_| UNKNOWN)?.len()) {
            return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "capacity_limit"));
        }
        let conflict = match self
            .rows
            .replace_one(doc! {"_id":&self.key,"revision":old}, row)
            .upsert(old == 0)
            .await
        {
            Ok(result) if result.modified_count == 1 || result.upserted_id.is_some() => {
                return Ok(r)
            }
            Ok(_) => true,
            Err(e) => store::duplicate_key(&e),
        };
        self.load()
            .await?
            .replay(&r.input)?
            .ok_or(if conflict { STALE } else { UNKNOWN })
    }
}
impl Schedules {
    // verus-boundary 0077ed2b7350630673c96e07e589568d1f0910285480cd313d13beaf5002b2db Bind retries to every original input including the authoritative subject. Never rerun a published command to recover its receipt.
    fn replay(&self, cmd: &CapacityCommand) -> Result<Option<CapacityReceipt>> {
        match self
            .history
            .iter()
            .find(|r| r.input.request_id == cmd.request_id)
        {
            Some(r) if r.input == *cmd => Ok(Some(r.clone())),
            Some(_) => Err(STALE),
            None => Ok(None),
        }
    }
}
#[derive(OpenApi)]
#[openapi(
    paths(read, schedule),
    components(schemas(
        CapacityBasis,
        CapacityView,
        Schedules,
        CapacityReceipt,
        CapacityCommand,
        CapacitySchedule,
        WorkPool,
        SupplyPeriod,
        FirmOrder,
        Commitment,
        AllocationLine,
        CapacityBalance
    ))
)]
pub(crate) struct CapacityApi;
// verus-boundary c959e769fe5ea76a214f44896639a867d0813426ee3dd423f9a8ef0ce341c6fa Mount the same read and command paths for the browser and delegated discovery surfaces.
pub(super) fn routes() -> Router<App> {
    Router::new().route(
        "/api/v1/companies/{organization}/capacity/{year}",
        get(read).post(schedule),
    )
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/capacity/{year}",operation_id="getCompanyCapacity",
 params(("organization"=String,Path),("year"=u32,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=CapacityView),(status=401,description="Sign in"),(status=403,description="Annual mandate required"),(status=404,description="Company unavailable"),(status=409,description="Annual plan required"),(status=503,description="Unconfirmed")))]
// verus-boundary 1ede45a2c99d48709d08a01f33b56dd272b896aafdc12a6e4bd1fb6313ecf141 Return the original historical receipts separately from the current authorized annual basis.
async fn read(
    State(app): State<App>,
    Path((org, year)): Path<(String, u32)>,
    h: HeaderMap,
) -> Result<Json<CapacityView>> {
    let p = Planning::open(&app, &h, &Method::GET, org, year).await?;
    let basis = capacity_basis(&app, &p.member, year, false).await?;
    let book = p.load().await?;
    Ok(Json(CapacityView {
        issuer: p.member.issuer,
        subject: p.member.subject,
        organization_id: p.member.organization_id,
        basis,
        book,
    }))
}
/// Preview or publish a finite plan. Service calculations require the caller's live personal Guild grant.
#[utoipa::path(post,path="/api/v1/companies/{organization}/capacity/{year}",operation_id="scheduleCompanyCapacity",
 params(("organization"=String,Path),("year"=u32,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=CapacityCommand,
 responses((status=200,body=CapacityReceipt),(status=401,description="Sign in"),(status=403,description="Missing mandate or personal grant"),(status=404,description="Unavailable"),(status=409,description="Stale or frozen"),(status=413,description="Journal full"),(status=422,description="Invalid quantities or dates"),(status=503,description="Check original request")))]
// verus-boundary b0dff7e3fe4a726cfdf5250f585b5fcd54ff3b733c61b46a8953fbf08b9c606e Authenticate before interpretation, verify the current annual grant, and recheck live company and plan authority after external reads. A preview never commits.
async fn schedule(
    State(app): State<App>,
    Path((org, year)): Path<(String, u32)>,
    h: HeaderMap,
    input: std::result::Result<Json<CapacityCommand>, JsonRejection>,
) -> Result<Json<CapacityReceipt>> {
    let p = Planning::open(&app, &h, &Method::POST, org, year).await?;
    let Json(cmd) = input.map_err(|_| INVALID)?;
    if cmd.organization_id != p.member.organization_id
        || cmd.issuer != p.member.issuer
        || cmd.subject != p.member.subject
    {
        return Err(DENIED);
    }
    if !canonical_uuid(cmd.request_id.as_bytes()) {
        return Err(INVALID);
    }
    let basis = capacity_basis(&app, &p.member, year, cmd.publish).await?;
    let book = p.load().await?;
    if let Some(r) = book.replay(&cmd)? {
        return Ok(Json(r));
    }
    if !cap::publish(
        basis.plan_version == cmd.plan_version,
        basis.edition == cmd.edition,
        book.revision,
        cmd.expected_revision,
    ) {
        return Err(STALE);
    }
    cmd.schedule.validate(year)?;
    let (rev, labor) = if let Some(pool) = &cmd.schedule.service {
        let staff = Staff {
            app: &app,
            account: &p.account,
            org: &p.member.organization_id,
            workspace: &pool.workspace_id,
        };
        let (r, v) = staff.availability(&cmd.schedule, pool, year).await?;
        (Some(r), v)
    } else {
        (None, vec![])
    };
    if cmd.publish && cmd.staffing_revision != rev {
        return Err(STALE);
    }
    let r = cmd.project(basis, book.history.last(), rev, labor)?;
    if !r.input.publish {
        return Ok(Json(r));
    }
    if p.account.role(&p.member.organization_id).await? != "admin" {
        return Err(DENIED);
    }
    if r.basis != capacity_basis(&app, &p.member, year, true).await? {
        return Err(STALE);
    }
    Ok(Json(p.commit(book, r).await?))
}

#[derive(Serialize, Deserialize, ToSchema, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OrderPlan {
    pub revision: i64,
    pub year: u32,
    pub resource: String,
    pub currency: String,
    pub requested: u32,
    pub allocated: u32,
    pub production_limit: u32,
    pub on_time: u64,
    pub complete_by: Option<String>,
    pub due: String,
    pub delay_minor: u64,
}
// verus-boundary bd32fe31902ba7d16656544def36862cdd3d9a9159fc5d9955f0bf459e0ee356 Read only a current, published, non-service commitment backed by this principal's annual authority. Never infer a physical receipt from capacity.
pub(crate) async fn order_plan(
    app: &App,
    m: &CompanyMember,
    basis: CapacityBasis,
    order: &str,
) -> Result<OrderPlan> {
    let year = basis.year;
    let mut id = tenant(&m.issuer, &m.organization_id);
    id.insert("year", i64::from(year));
    let book = app
        .store
        .durable_collection("companyCapacity")
        .clone_with_type::<Schedules>()
        .find_one(doc! {"_id":id})
        .await?
        .ok_or(STALE)?;
    let last = book
        .history
        .last()
        .filter(|v| {
            v.revision == book.revision
                && v.basis == basis
                && v.input.publish
                && !v.frozen
                && v.input.schedule.service.is_none()
        })
        .ok_or(STALE)?;
    let item = last
        .commitments
        .iter()
        .find(|v| v.id == order)
        .ok_or(STALE)?;
    // Existing stock and work in progress cover promises first, in the
    // published priority order. Only the remaining units require new issues.
    let mut existing = u64::from(last.input.schedule.stock);
    let mut limit = 0;
    for period in &last.balances {
        existing += u64::from(period.wip);
        for row in &last.commitments {
            if let Some(allocation) = row.allocations.iter().find(|a| a.through == period.through) {
                let covered = cap::allocate(existing, allocation.quantity);
                existing -= covered;
                if row.id == order {
                    limit += allocation.quantity - covered;
                }
            }
        }
        existing = existing.saturating_sub(period.forecast_cover);
    }
    Ok(OrderPlan {
        revision: book.revision,
        production_limit: u32::try_from(limit).map_err(|_| STALE)?,
        year,
        resource: last.input.schedule.resource.clone(),
        currency: basis.currency,
        requested: item.quantity,
        allocated: item
            .quantity
            .checked_sub(u32::try_from(item.remaining).map_err(|_| STALE)?)
            .ok_or(STALE)?,
        on_time: item.on_time,
        complete_by: item.complete_by.clone(),
        due: item.due.clone(),
        delay_minor: item.late_minor,
    })
}

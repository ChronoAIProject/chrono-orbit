//! One majority revision orders production, certified releases, inventory and facility stops.
use super::*;
use crate::operations_policy as rule;
use mongodb::bson;
use std::collections::BTreeSet;
mod fulfillment;
pub(super) use fulfillment::check_return;
use fulfillment::*;
mod assets;
mod production;
use assets::*;
mod stock;
use production::*;
use stock::*;

const BAD: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "invalid_operation");
const CONFLICT: ApiError = ApiError(StatusCode::CONFLICT, "operation_conflict");
const LOST: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "operation_unconfirmed");
const STOPPED: ApiError = ApiError(StatusCode::CONFLICT, "production_stopped");

#[derive(Clone, Serialize, Deserialize, PartialEq, ToSchema)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum PlantAction {
    StartLot {
        batch: String,
        instance: String,
        schedule: i64,
        purchase: String,
        lot: String,
        quantity: u32,
        record: String,
    },
    Exchange {
        waybill: String,
        serial: String,
        replacement: String,
        record: String,
    },
    OutsideProof {
        batch: String,
        supplier: String,
        record: String,
    },
    Offer {
        asset: String,
        owner: String,
        location: String,
        record: String,
    },
    AcceptAsset {
        asset: String,
        location: String,
        owner: String,
        record: String,
    },
    Book {
        asset: String,
        batch: String,
        start: u64,
        end: u64,
        credential: String,
        record: String,
    },
    Hazard {
        asset: String,
        reason: String,
        record: String,
    },
    Maintain {
        asset: String,
        cost_minor: i64,
        record: String,
    },
    CheckAsset {
        asset: String,
        credential: String,
        passed: bool,
        record: String,
    },
    Restart {
        asset: String,
        record: String,
    },
    Handover {
        asset: String,
        owner: String,
        location: String,
        record: String,
    },
    Retire {
        asset: String,
        residual_minor: i64,
        destination: String,
        erasure: String,
        recovery: String,
        record: String,
    },
    Intake {
        batch: String,
        warehouse: String,
        serials: Vec<String>,
        until: u64,
        record: String,
    },
    Transfer {
        serial: String,
        destination: String,
        record: String,
    },
    Arrive {
        serial: String,
        destination: String,
        record: String,
    },
    Count {
        warehouse: String,
        observed: u32,
        record: String,
    },
    Reserve {
        serial: String,
        order: String,
        customer: String,
    },
    Unreserve {
        serial: String,
        order: String,
    },
    Ship {
        serial: String,
        order: String,
        waybill: String,
    },
    Trace {
        waybill: String,
        serial: String,
        order: String,
        record: String,
    },
    Sign {
        waybill: String,
        record: String,
    },
    Refuse {
        waybill: String,
        record: String,
    },
    Return {
        waybill: String,
        warehouse: String,
        record: String,
    },
    Dispose {
        serial: String,
        record: String,
    },
    Recall {
        batch: String,
        reason: String,
        record: String,
    },
    Route {
        product: String,
        material: String,
        steps: Vec<String>,
        critical: Vec<String>,
    },
    Substitute {
        route: i64,
        material: String,
        until: u64,
        record: String,
    },
    Begin {
        batch: String,
        route: i64,
        material: String,
        lot: String,
        quantity: u32,
        line: String,
        record: String,
    },
    Perform {
        batch: String,
        step: String,
        work: Option<String>,
        record: String,
    },
    Witness {
        batch: String,
        step: String,
        record: String,
    },
    Inspect {
        batch: String,
        accepted: u32,
        rework: u32,
        scrap: u32,
        record: String,
    },
    Stop {
        line: String,
        reason: String,
        owner: String,
        record: String,
    },
    Repair {
        case: String,
        record: String,
    },
    Retest {
        case: String,
        passed: bool,
        record: String,
    },
    Resume {
        case: String,
        record: String,
    },
}
#[derive(Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PlantCommand {
    issuer: String,
    organization_id: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    change: PlantAction,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct PlantReceipt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    facility: Option<FacilityBasis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(ignore)]
    allocation: Option<IssuedLot>,
    input: PlantCommand,
    revision: i64,
    at: u64,
}
#[derive(Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OperationsBook {
    #[serde(default)]
    facilities: Facilities,
    #[serde(default)]
    stock: Stock,
    revision: i64,
    production: Production,
    history: Vec<PlantReceipt>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct OperationsView {
    notices: Vec<ResourceNotice>,
    balances: Vec<WarehouseBalance>,
    issuer: String,
    subject: String,
    organization_id: String,
    #[serde(flatten)]
    book: OperationsBook,
}
struct Actor<'a> {
    app: &'a App,
    m: &'a CompanyMember,
    account: &'a CompanyAccount,
}
// verus-boundary 6efd730507b7ba475381597c17876d3d37071c7762506b40206d6fdb5408b902 Apply one bounded canonical label format to all identifiers and reference-only receipts.
fn named(v: &str) -> bool {
    crate::budget_policy::reference(v.len(), v.trim() == v && !v.chars().any(char::is_control))
}
impl PlantAction {
    // verus-boundary 1cd8c9d82fc4b2c6a6baf489738948ec734269ab8925782475294300686ce567 Each physical receipt is allocated once, including across production and safety decisions.
    fn evidence(&self) -> Option<&str> {
        use PlantAction::*;
        match self {
            Reserve { .. } | Unreserve { .. } | Ship { .. } => None,
            Route { .. } => None,
            StartLot { record, .. }
            | Exchange { record, .. }
            | OutsideProof { record, .. }
            | Offer { record, .. }
            | AcceptAsset { record, .. }
            | Book { record, .. }
            | Hazard { record, .. }
            | Maintain { record, .. }
            | CheckAsset { record, .. }
            | Restart { record, .. }
            | Handover { record, .. }
            | Retire { record, .. } => Some(record),
            Intake { record, .. }
            | Transfer { record, .. }
            | Arrive { record, .. }
            | Count { record, .. }
            | Trace { record, .. }
            | Sign { record, .. }
            | Refuse { record, .. }
            | Return { record, .. }
            | Dispose { record, .. }
            | Recall { record, .. } => Some(record),
            Substitute { record, .. }
            | Begin { record, .. }
            | Perform { record, .. }
            | Witness { record, .. }
            | Inspect { record, .. }
            | Stop { record, .. }
            | Repair { record, .. }
            | Retest { record, .. }
            | Resume { record, .. } => Some(record),
        }
    }
}
impl OperationsBook {
    // verus-boundary f66b2829582ceff2073c6a1cce9fcd4947b5153e37325d0e5b89a523def4e1be Resolve immutable commands by their original key and identity. Cross-actor retries cannot inherit another user's receipt.
    fn replay(&self, c: &PlantCommand) -> Result<Option<PlantReceipt>> {
        match self
            .history
            .iter()
            .find(|r| r.input.request_id == c.request_id)
        {
            Some(r) if r.input == *c => Ok(Some(r.clone())),
            Some(_) => Err(CONFLICT),
            None => Ok(None),
        }
    }
    // verus-boundary 5d75dbb920c461b9c76bb88e8d48401edd50c78a8735bb9b2a1fa965d813f31a All live decisions and referenced evidence belong to one scoped revision. A rejected operation discards the entire candidate value.
    async fn apply(&mut self, a: &Actor<'_>, c: PlantCommand) -> Result<PlantReceipt> {
        if !crate::chart_policy::current(c.expected_revision, self.revision) {
            return Err(CONFLICT);
        }
        if let Some(id) = c.change.evidence() {
            if !named(id) {
                return Err(BAD);
            }
            if self
                .history
                .iter()
                .any(|r| r.input.change.evidence() == Some(id))
            {
                return Err(CONFLICT);
            }
        }
        let at = identity::now();
        let mut basis = None;
        let mut allocation = None;
        self.order_check(a, &c)?;
        match &c.change {
            PlantAction::StartLot { .. } => {
                let (lot, issue) = self.issue(a, &c).await?;
                basis = self
                    .facilities
                    .admit(&self.production, a, &issue, at)
                    .await?;
                self.production.change(a, &issue, at).await?;
                allocation = Some(lot);
            }
            PlantAction::OutsideProof { .. } => (),
            PlantAction::Exchange { .. } => self.exchange(a, &c, at)?,
            PlantAction::Intake { .. }
            | PlantAction::Transfer { .. }
            | PlantAction::Arrive { .. }
            | PlantAction::Count { .. }
            | PlantAction::Reserve { .. }
            | PlantAction::Unreserve { .. }
            | PlantAction::Ship { .. }
            | PlantAction::Trace { .. }
            | PlantAction::Sign { .. }
            | PlantAction::Refuse { .. }
            | PlantAction::Return { .. }
            | PlantAction::Dispose { .. }
            | PlantAction::Recall { .. } => self.stock.apply(&self.production, a, &c, at)?,
            PlantAction::Offer { .. }
            | PlantAction::AcceptAsset { .. }
            | PlantAction::Book { .. }
            | PlantAction::Hazard { .. }
            | PlantAction::Maintain { .. }
            | PlantAction::CheckAsset { .. }
            | PlantAction::Restart { .. }
            | PlantAction::Handover { .. }
            | PlantAction::Retire { .. } => basis = self.facilities.change(a, &c, at).await?,
            _ => {
                basis = self.facilities.admit(&self.production, a, &c, at).await?;
                self.production.change(a, &c, at).await?;
            }
        }
        self.revision += 1;
        let r = PlantReceipt {
            facility: basis,
            allocation,
            input: c,
            revision: self.revision,
            at,
        };
        self.history.push(r.clone());
        Ok(r)
    }
}
// verus-boundary 6b44426e32bdcca14e5d472cfbd0f0f0effe57efb5248161d6a590be4aea2019 Load exactly one bound company's operations with majority read concern.
async fn load(rows: &Collection<Document>, id: &Document) -> Result<OperationsBook> {
    Ok(rows
        .clone_with_type::<OperationsBook>()
        .find_one(doc! {"_id":id})
        .projection(doc! {"_id":0})
        .await?
        .unwrap_or_default())
}
// verus-boundary f61765494888a3eefee4ec3cc27c1aa36fcdf7f409a37ef820a7e71aad54e6ba Stage the tenant revision and exact receipt together. Check guard_operating for new work on transactional stores and resolve an ambiguous commit from the original journal only.
async fn save(
    a: &Actor<'_>,
    b: &OperationsBook,
    r: PlantReceipt,
    new_work: bool,
) -> Result<PlantReceipt> {
    let rows = a.app.store.durable_collection("companyOperations");
    let id = tenant(&a.m.issuer, &a.m.organization_id);
    let mut row = bson::serialize_to_document(b).map_err(|_| LOST)?;
    row.insert("_id", &id);
    if !crate::chart_policy::fits(bson::serialize_to_vec(&row).map_err(|_| LOST)?.len()) {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "operations_capacity",
        ));
    }
    if a.account.role(&a.m.organization_id).await? != "admin" {
        return Err(DENIED);
    }
    #[cfg(test)]
    if let Ok(gate) = BEFORE_OPERATIONS.try_with(std::sync::Arc::clone) {
        gate.0.notify_one();
        gate.1.notified().await;
    }
    let old = r.input.expected_revision;
    let blueprint = r
        .allocation
        .as_ref()
        .map(|v| v.blueprint)
        .or_else(|| r.facility.as_ref().map(|v| v.revision));
    let db = &a.app.store.db;
    if blueprint.is_some() || (new_work && crate::budget::transactional(db).await?) {
        use mongodb::options::{Acknowledgment, WriteConcern};
        let mut session = db.client().start_session().await?;
        let concern = WriteConcern::builder()
            .w(Acknowledgment::Majority)
            .journal(true)
            .build();
        session.start_transaction().write_concern(concern).await?;
        let staged = async {
            if let Some(revision) = blueprint {
                if r.facility.as_ref().is_some_and(|v| v.revision != revision) {
                    return Err(CONFLICT);
                }
                crate::blueprint::guard_revision(a.app, a.m, &mut session, revision).await?;
                if let Some(v) = &r.allocation {
                    v.guard(a, &mut session).await?;
                }
            }
            if !stage_supply(
                &a.app.store,
                &mut session,
                "companyOperations",
                &id,
                old,
                row,
            )
            .await?
            {
                return Err(CONFLICT);
            }
            if new_work {
                crate::blueprint::guard_operating(a.app, a.m, &mut session).await?;
            }
            if r.facility
                .as_ref()
                .is_some_and(|v| identity::now() >= v.until)
            {
                return Err(STOPPED);
            }
            Ok(())
        }
        .await;
        if let Err(error) = staged {
            let _ = session.abort_transaction().await;
            if error.1 == CONFLICT.1 {
                if a.account.role(&a.m.organization_id).await? != "admin" {
                    return Err(DENIED);
                }
                return load(&rows, &id).await?.replay(&r.input)?.ok_or(error);
            }
            return Err(error);
        }
        if session.commit_transaction().await.is_ok() {
            return Ok(r);
        }
        return load(&rows, &id).await?.replay(&r.input)?.ok_or(LOST);
    }
    let conflict = match rows
        .replace_one(doc! {"_id":&id,"revision":old}, row)
        .upsert(old == 0)
        .await
    {
        Ok(w) if w.modified_count == 1 || w.upserted_id.is_some() => return Ok(r),
        Ok(_) => true,
        Err(e) => store::duplicate_key(&e),
    };
    load(&rows, &id)
        .await?
        .replay(&r.input)?
        .ok_or(if conflict { CONFLICT } else { LOST })
}
#[derive(OpenApi)]
#[openapi(
    paths(read, update, fulfillment::report),
    components(schemas(
        OperationsView,
        OperationsBook,
        PlantAction,
        PlantCommand,
        PlantReceipt,
        Production,
        ProcessRoute,
        Substitution,
        Batch,
        StepEvidence,
        LotInspection,
        LineStop,
        Stock,
        StockUnit,
        UnitState,
        Waybill,
        RecallNotice,
        StockCount,
        WarehouseBalance,
        Facilities,
        AssetCard,
        CustodyOffer,
        AssetRule,
        Booking,
        Isolation,
        Incident,
        Disposal,
        FacilityBasis,
        ResourceNotice,
        RawLot,
        OrderTerms,
        OrderPlan,
        LotBalance,
        Fulfillment,
        crate::blueprint::Deferral,
        VerifiedWork
    ))
)]
pub(crate) struct OperationsApi;
// verus-boundary 59cb9d9b0dbdbe11abab67467d1c4bfc340f7f0c93a10a8b9bd40c218c538596 Limit one command and expose a single company operations endpoint for both identities.
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/operations",
            get(read).post(update),
        )
        .route(
            "/api/v1/companies/{organization}/operations/fulfillment/{instance}",
            get(fulfillment::report),
        )
        .layer(axum::extract::DefaultBodyLimit::max(32768))
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/operations",operation_id="getCompanyOperations",
 params(("organization"=String,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=OperationsView),(status=401,description="Sign in"),(status=403,description="Management required"),(status=404,description="Missing"),(status=503,description="Unconfirmed")))]
// verus-boundary b5ebc979799b47be14245d61e204f2e8f6450f8a3ba4884a55decaa8f8b96bc6 Authenticate company administration before resolving any references.
async fn read(
    State(app): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
) -> Result<Json<OperationsView>> {
    let m = authorize(&app, &h, &Method::GET, &org, CompanyAction::Manage).await?;
    let mut book = load(
        &app.store.durable_collection("companyOperations"),
        &tenant(&m.issuer, &org),
    )
    .await?;
    // Annual plans and template prices require independent grants on the order endpoint.
    for receipt in &mut book.history {
        receipt.allocation = None;
    }
    Ok(Json(OperationsView {
        notices: book.facilities.notices(&app, &m, identity::now()).await?,
        balances: book.stock.balances(identity::now()),
        issuer: m.issuer,
        organization_id: org,
        subject: m.subject,
        book,
    }))
}
#[utoipa::path(post,path="/api/v1/companies/{organization}/operations",operation_id="updateCompanyOperations",
 params(("organization"=String,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=PlantCommand,
 responses((status=200,body=PlantReceipt),(status=401,description="Sign in"),(status=403,description="Missing role or personal grant"),(status=404,description="Missing"),(status=409,description="Stale, frozen or missing evidence"),(status=413,description="Journal full"),(status=422,description="Invalid data"),(status=503,description="Check original request")))]
// verus-boundary 6a3ed82affb889d8d6560a8a96b685b2a61011b00585e62543d998082679a9e4 Retain the original account for Guild calls and consume a delegated assertion once only.
async fn update(
    State(app): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    input: std::result::Result<Json<PlantCommand>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<PlantReceipt>> {
    let (account, role, company) =
        bound(&app, &h, &Method::POST, &org, CompanyAction::Manage).await?;
    let Json(c) = input.map_err(|_| BAD)?;
    if c.issuer != account.issuer || c.subject != account.subject || c.organization_id != org {
        return Err(DENIED);
    }
    if !canonical_uuid(c.request_id.as_bytes()) {
        return Err(BAD);
    }
    let m = CompanyMember {
        issuer: c.issuer.clone(),
        subject: c.subject.clone(),
        organization_id: org,
        role,
        company,
    };
    let mut b = load(
        &app.store.durable_collection("companyOperations"),
        &tenant(&m.issuer, &m.organization_id),
    )
    .await?;
    let a = Actor {
        app: &app,
        m: &m,
        account: &account,
    };
    let mut receipt = if let Some(r) = b.replay(&c)? {
        r
    } else {
        let new_work = matches!(
            &c.change,
            PlantAction::Begin { .. }
                | PlantAction::StartLot { .. }
                | PlantAction::Exchange { .. }
                | PlantAction::Reserve { .. }
                | PlantAction::Transfer { .. }
                | PlantAction::Ship { .. }
                | PlantAction::Book { .. }
                | PlantAction::Restart { .. }
                | PlantAction::Resume { .. }
        );
        if new_work {
            crate::blueprint::admit_new(&app, &m.issuer, &m.organization_id, None).await?;
        }
        let r = b.apply(&a, c).await?;
        save(&a, &b, r, new_work).await?
    };
    receipt.allocation = None;
    Ok(Json(receipt))
}

#[cfg(test)]
tokio::task_local! {
    pub(crate) static BEFORE_OPERATIONS: std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
}

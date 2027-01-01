//! The procurement journal records commitments, never a bank transfer or a stock movement.
use super::*;
use crate::{
    blueprint,
    budget::{self, BudgetReceipt, BudgetScope},
    procurement_policy as rule,
};
use mongodb::{
    bson,
    options::{Acknowledgment, WriteConcern},
};
use std::collections::BTreeSet;

const INVALID: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "invalid_purchase");
const STALE: ApiError = ApiError(StatusCode::CONFLICT, "purchase_conflict");
const UNKNOWN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "purchase_unconfirmed");

#[derive(Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SupplierVersion {
    id: String,
    qualification: String,
    until: u64,
    related: bool,
    /// Opaque reference to the payee record. Never send bank credentials.
    payee: String,
}
#[derive(Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PurchaseBid {
    supplier: String,
    version: i64,
    reference: String,
    unit_minor: u32,
    freight_minor: u32,
    until: u64,
}
#[derive(Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Requisition {
    id: String,
    item: String,
    quantity: u32,
    period: u32,
    currency: String,
    department: String,
    project: String,
    quotes: Vec<PurchaseBid>,
    exception: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(
    deny_unknown_fields,
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum PurchaseAction {
    Supplier {
        profile: SupplierVersion,
    },
    Request {
        need: Requisition,
    },
    Approve {
        order: String,
        run: String,
    },
    Receive {
        order: String,
        reference: String,
        quantity: u32,
        accepted: u32,
    },
    Return {
        order: String,
        reference: String,
        quantity: u32,
    },
    Invoice {
        order: String,
        reference: String,
        quantity: u32,
        unit_minor: u32,
    },
    Cancel {
        order: String,
        reason: String,
    },
    SubmitMatch {
        order: String,
    },
    ApproveMatch {
        order: String,
        run: String,
    },
}
#[derive(Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PurchaseCommand {
    issuer: String,
    organization_id: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    change: PurchaseAction,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct VendorRecord {
    revision: i64,
    profile: SupplierVersion,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct PurchaseMandate {
    subject: String,
    action: String,
    key: String,
    brief: String,
    amount_minor: i64,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct PurchaseOrder {
    need: Requisition,
    buyer: String,
    approval: PurchaseMandate,
    signer: Option<String>,
    run: Option<String>,
    delivered: u32,
    qualified: u32,
    returned: u32,
    cancelled: bool,
    invoiced: u32,
    disputed: u32,
    matched: u32,
    payable_minor: i64,
    hold: Option<String>,
    held_minor: i64,
    match_request: Option<PurchaseMandate>,
    match_run: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct PurchaseReceipt {
    input: PurchaseCommand,
    at: u64,
    revision: i64,
    blueprint_revision: Option<i64>,
    budget: Vec<BudgetReceipt>,
    matched: u32,
    payable_minor: i64,
    held_minor: i64,
}
#[derive(Default, Serialize, Deserialize, ToSchema)]
struct PurchaseBook {
    revision: i64,
    suppliers: Vec<VendorRecord>,
    orders: Vec<PurchaseOrder>,
    history: Vec<PurchaseReceipt>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct ProcurementView {
    issuer: String,
    subject: String,
    organization_id: String,
    #[serde(flatten)]
    book: PurchaseBook,
}
// verus-boundary d330de125ebb55fe64726a76b2e5303958b698898be325dfc8ebc46c3f7351f9 Bound typed references before serialization to the immutable ledger.
fn named(s: &str) -> bool {
    s == s.trim() && crate::budget_policy::reference(s.len(), !s.chars().any(char::is_control))
}
impl PurchaseBid {
    // verus-boundary 571247aeefae339c31982af174850036fd4e8fd4711f34bb6c9069015febfa4a Add freight per unit to the quoted price, before comparison in one currency.
    fn landed(&self) -> i64 {
        i64::from(self.unit_minor) + i64::from(self.freight_minor)
    }
}
impl PurchaseMandate {
    // verus-boundary dcd7e0baeec9296e2e78fd02e9d5c421af248342832b98bc45a71aaadf491d70 Commit the exact application or match facts into the brief field interpreted by the existing flow decision table.
    fn new(
        cmd: &PurchaseCommand,
        action: &str,
        amount_minor: i64,
        content: impl Serialize,
    ) -> Result<Self> {
        use ring::digest::{digest, SHA256};
        let bytes = serde_json::to_vec(&(
            &cmd.issuer,
            &cmd.organization_id,
            &cmd.request_id,
            action,
            content,
        ))
        .map_err(|_| INVALID)?;
        let brief = digest(&SHA256, &bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(Self {
            subject: cmd.subject.clone(),
            action: action.into(),
            amount_minor,
            key: cmd.request_id.clone(),
            brief,
        })
    }
    // verus-boundary f045587a7b606b6066e4f53c902f4bb9fcb3ce3f871396e69f72d1144a08c71f Match the approving administrator to the decision on this request, in this company.
    async fn check(&self, app: &App, m: &CompanyMember, run: &str) -> Result<i64> {
        blueprint::procurement_approval(
            app,
            m,
            blueprint::ApprovalCheck {
                run,
                subject: &self.subject,
                key: &self.key,
                brief: &self.brief,
                action: &self.action,
                amount: self.amount_minor,
            },
        )
        .await
    }
}
impl Requisition {
    // verus-boundary 454e527407b71b9f4dd5ae679ac155dd1a85c61889640bd3a581f4d8969e7509 Recheck all quotes against current supplier versions. Award the lowest delivered unit price, breaking ties by immutable supplier ID. Flag either kind of exception for its own review action.
    fn qualify(&mut self, suppliers: &[VendorRecord], now: u64) -> Result<&'static str> {
        if ![&self.id, &self.item, &self.department, &self.project]
            .iter()
            .all(|s| named(s))
            || !crate::budget_policy::period(self.period)
            || self.currency.len() != 3
            || !self.currency.bytes().all(|b| b.is_ascii_uppercase())
            || !(1..=1_000_000).contains(&self.quantity)
            || self.quotes.len() > 16
        {
            return Err(INVALID);
        }
        let mut seen = BTreeSet::new();
        for q in &self.quotes {
            let profile = suppliers
                .iter()
                .rev()
                .find(|s| s.profile.id == q.supplier)
                .ok_or(STALE)?;
            if !seen.insert(&q.supplier)
                || !named(&q.reference)
                || q.unit_minor == 0
                || q.landed() > 1_000_000
            {
                return Err(INVALID);
            }
            if profile.revision != q.version
                || now >= profile.profile.until
                || now >= q.until
                || q.until > 253402300799
            {
                return Err(STALE);
            }
        }
        self.quotes
            .sort_by(|a, b| (a.landed(), &a.supplier).cmp(&(b.landed(), &b.supplier)));
        let winner = self.quotes.first().ok_or(INVALID)?;
        let profile = suppliers
            .iter()
            .find(|v| v.revision == winner.version)
            .ok_or(STALE)?;
        let related = profile.profile.related;
        let disclosed = self.exception.as_deref().is_some_and(named);
        if !rule::sourcing(
            profile.profile.until > now,
            winner.unit_minor > 0,
            self.quotes.iter().all(|q| winner.landed() <= q.landed()),
            self.quotes.len(),
            disclosed,
            related,
            disclosed,
        ) {
            return Err(DENIED);
        }
        Ok(match (self.quotes.len() == 1, related) {
            (true, true) => "related_single_purchase",
            (true, false) => "single_purchase",
            (false, true) => "related_purchase",
            _ => "purchase",
        })
    }
}
impl PurchaseOrder {
    // verus-boundary c704d673a29547550eee7f6f8046fcd089e5459d28f08fbd6212773cfb50ca83 Invalidate pending and approved payment bases whenever the invoice, qualified quantity, return, cancellation or payee changes.
    fn invalidate(&mut self) {
        self.match_request = None;
        self.match_run = None;
    }
    // verus-boundary ad8d2df1a66f80925b1b9aafdedebde9e58c37e674c9b221e10ec32c1bd0a2a9 Compute the outstanding hold from accepted and open quantities, then derive the payable subset from price-matched invoices only.
    fn recalculate(&mut self) -> Result<i64> {
        let price = self.need.quotes.first().ok_or(STALE)?.landed();
        self.matched = rule::payable(
            self.need.quantity,
            self.qualified,
            self.returned,
            self.invoiced,
        );
        self.payable_minor = i64::from(self.matched) * price;
        Ok(i64::from(rule::outstanding(
            self.need.quantity,
            self.delivered,
            self.qualified,
            self.returned,
            self.cancelled,
        )) * price)
    }
    // verus-boundary 9a98f66433f5f1966e5e481a10f5a766b6bc482a5859ba4e8a05de74a58cc601 Apply one non-cash order event. Reject duplicate receipts, physical over-delivery and self-receipt, preserving excess invoices as discrepancies.
    fn event(&mut self, c: &PurchaseCommand, vendor: &VendorRecord) -> Result<()> {
        use PurchaseAction::*;
        if self.run.is_none() {
            return Err(STALE);
        }
        if !matches!(c.change, ApproveMatch { .. }) {
            self.invalidate()
        }
        match &c.change {
            Receive {
                quantity, accepted, ..
            } => {
                if self.buyer == c.subject {
                    return Err(DENIED);
                }
                if !rule::receive(
                    self.buyer != c.subject,
                    self.cancelled,
                    *quantity,
                    self.delivered,
                    self.need.quantity,
                    *accepted,
                ) {
                    return Err(STALE);
                }
                self.delivered += quantity;
                self.qualified += accepted;
            }
            Return { quantity, .. } => {
                if self.buyer == c.subject {
                    return Err(DENIED);
                }
                if *quantity == 0 || *quantity > self.qualified - self.returned {
                    return Err(STALE);
                }
                self.returned += quantity;
            }
            Invoice {
                quantity,
                unit_minor,
                ..
            } => {
                if *quantity == 0 || *quantity > 1_000_000 || *unit_minor == 0 {
                    return Err(INVALID);
                }
                let count = if i64::from(*unit_minor) == self.need.quotes[0].landed() {
                    &mut self.invoiced
                } else {
                    &mut self.disputed
                };
                *count = count.checked_add(*quantity).ok_or(INVALID)?;
            }
            Cancel { reason, .. } => {
                if self.cancelled || !named(reason) || self.delivered == self.need.quantity {
                    return Err(STALE);
                }
                self.cancelled = true;
            }
            SubmitMatch { .. } => {
                if self.payable_minor <= 0 {
                    return Err(STALE);
                }
                self.match_request = Some(PurchaseMandate::new(
                    c,
                    "purchase_match",
                    self.payable_minor,
                    (&self, vendor),
                )?);
            }
            ApproveMatch { run, .. } => {
                if self.match_request.is_none()
                    || self.match_run.is_some()
                    || c.subject == self.buyer
                {
                    return Err(DENIED);
                }
                self.match_run = Some(run.clone());
            }
            _ => return Err(INVALID),
        }
        Ok(())
    }
}
impl PurchaseBook {
    // verus-boundary c2c855a94121e92036ca960068f4d3a79795a030c30f90bd564c62286846603c An exact, same-principal retry recovers its historical result without applying changes to today's balances.
    fn replay(&self, input: &PurchaseCommand) -> Result<Option<PurchaseReceipt>> {
        match self
            .history
            .iter()
            .find(|r| r.input.request_id == input.request_id)
        {
            Some(r) if r.input == *input => Ok(Some(r.clone())),
            Some(_) => Err(STALE),
            None => Ok(None),
        }
    }
    // verus-boundary 794c8efca503cea73155b51b742a673043f6d23912ae240573c55c0c549a5f53 Require a new tenant document reference for each receipt or return and a unique invoice per supplier. A flow run cannot be consumed by a second decision.
    fn unique(&self, change: &PurchaseAction) -> Result<()> {
        use PurchaseAction::*;
        for r in &self.history {
            let duplicate = match (change, &r.input.change) {
                (
                    Approve { run, .. } | ApproveMatch { run, .. },
                    Approve { run: old, .. } | ApproveMatch { run: old, .. },
                ) => run == old,
                (
                    Invoice {
                        reference, order, ..
                    },
                    Invoice {
                        reference: old,
                        order: other,
                        ..
                    },
                ) => {
                    let supplier = |id: &str| {
                        self.orders
                            .iter()
                            .find(|o| o.need.id == id)
                            .and_then(|o| o.need.quotes.first())
                            .map(|q| &q.supplier)
                    };
                    reference == old && supplier(order) == supplier(other)
                }
                (
                    Receive { reference, .. } | Return { reference, .. },
                    Receive { reference: old, .. } | Return { reference: old, .. },
                ) => reference == old,
                _ => false,
            };
            if duplicate {
                return Err(STALE);
            }
        }
        Ok(())
    }
    // verus-boundary 3743354a7bcceb53b78ac6ec6a0a89e14c08d806ea71c737c9e7a3b4a3ad1164 Resolve supplier, order and mandate exclusively from the current tenant book. Compute the budget delta for the transaction without performing external effects.
    async fn apply(
        &mut self,
        app: &App,
        m: &CompanyMember,
        input: PurchaseCommand,
    ) -> Result<PurchaseReceipt> {
        use PurchaseAction::*;
        if !crate::chart_policy::current(input.expected_revision, self.revision) {
            return Err(STALE);
        }
        self.unique(&input.change)?;
        let at = identity::now();
        let mut receipt = PurchaseReceipt {
            input,
            at,
            revision: self.revision + 1,
            blueprint_revision: None,
            budget: vec![],
            matched: 0,
            payable_minor: 0,
            held_minor: 0,
        };
        let c = &receipt.input;
        match &c.change {
            Supplier { profile } => {
                if ![&profile.id, &profile.qualification, &profile.payee]
                    .iter()
                    .all(|s| named(s))
                    || profile.until > 253402300799
                {
                    return Err(INVALID);
                }
                self.suppliers.push(VendorRecord {
                    revision: receipt.revision,
                    profile: profile.clone(),
                });
                for o in &mut self.orders {
                    if o.need.quotes[0].supplier == profile.id {
                        o.invalidate()
                    }
                }
            }
            Request { need } => {
                if self.orders.iter().any(|o| o.need.id == need.id) {
                    return Err(STALE);
                }
                let mut need = need.clone();
                let action = need.qualify(&self.suppliers, at)?;
                let amount = need.quotes[0].landed() * i64::from(need.quantity);
                let approval = PurchaseMandate::new(c, action, amount, &need)?;
                self.orders.push(PurchaseOrder {
                    need,
                    buyer: c.subject.clone(),
                    approval,
                    signer: None,
                    run: None,
                    delivered: 0,
                    qualified: 0,
                    returned: 0,
                    cancelled: false,
                    invoiced: 0,
                    disputed: 0,
                    matched: 0,
                    payable_minor: 0,
                    held_minor: 0,
                    hold: None,
                    match_request: None,
                    match_run: None,
                });
            }
            Approve { order, .. }
            | Receive { order, .. }
            | Return { order, .. }
            | Invoice { order, .. }
            | Cancel { order, .. }
            | SubmitMatch { order }
            | ApproveMatch { order, .. } => {
                let o = self
                    .orders
                    .iter_mut()
                    .find(|o| o.need.id == *order)
                    .ok_or(STALE)?;
                let vendor = self
                    .suppliers
                    .iter()
                    .rev()
                    .find(|v| v.profile.id == o.need.quotes[0].supplier)
                    .ok_or(STALE)?;
                match &c.change {
                    Approve { run, .. } => {
                        if o.run.is_some()
                            || o.need.qualify(&self.suppliers, at)? != o.approval.action
                        {
                            return Err(STALE);
                        }
                        receipt.blueprint_revision = Some(o.approval.check(app, m, run).await?);
                        o.run = Some(run.clone());
                        o.signer = Some(c.subject.clone());
                    }
                    action => {
                        match action {
                            ApproveMatch { run, .. } => {
                                receipt.blueprint_revision = Some(
                                    o.match_request
                                        .as_ref()
                                        .ok_or(STALE)?
                                        .check(app, m, run)
                                        .await?,
                                );
                            }
                            Invoice { reference, .. }
                            | Receive { reference, .. }
                            | Return { reference, .. }
                                if !named(reference) =>
                            {
                                return Err(INVALID)
                            }
                            _ => (),
                        }
                        o.event(c, vendor)?;
                    }
                }
                receipt.held_minor = o.recalculate()?;
                receipt.payable_minor = o.payable_minor;
                receipt.matched = o.matched;
            }
        }
        Ok(receipt)
    }
    // verus-boundary 2bfaad1f6e7436aa6650de7c2a540b14e7f17bac414ca9d15d34d67bdf6297e3 Protect the approved financial exposure. Every budget change and its source command commit or abort together. The actor and original period are fixed by the buyer's application.
    async fn fund(
        &mut self,
        app: &App,
        m: &CompanyMember,
        r: &mut PurchaseReceipt,
        session: &mut mongodb::ClientSession,
    ) -> Result<()> {
        use PurchaseAction::*;
        let id = match &r.input.change {
            Approve { order, .. }
            | Receive { order, .. }
            | Return { order, .. }
            | Cancel { order, .. } => order,
            _ => return Ok(()),
        };
        let o = self
            .orders
            .iter_mut()
            .find(|o| &o.need.id == id)
            .ok_or(STALE)?;
        if o.held_minor == r.held_minor {
            return Ok(());
        }
        // Decreasing a hold creates a replacement entry but cannot commit new spending.
        if r.held_minor > o.held_minor {
            blueprint::guard_operating(app, m, session).await?;
        }
        let key = &r.input.request_id;
        let scope = BudgetScope {
            department: o.need.department.clone(),
            project: o.need.project.clone(),
            employee: o.buyer.clone(),
            root: format!("po:{}", o.approval.key),
        };
        let funding = budget::PurchaseFunding {
            period: o.need.period,
            currency: &o.need.currency,
            scope,
            previous: o.hold.as_deref(),
            key,
            amount: r.held_minor,
        };
        r.budget = budget::purchase_in_session(app, m, funding, session).await?;
        o.held_minor = r.held_minor;
        o.hold = (o.held_minor > 0).then(|| format!("purchase:{key}"));
        Ok(())
    }
}
// verus-boundary 7e9c3f168d75e5025d580f3a1cb4239fbd840fe045b9049e4b21cc06b34ee4d8 Load by immutable tenant dimensions. Only an absent book means there is no history.
async fn load(app: &App, m: &CompanyMember) -> Result<PurchaseBook> {
    Ok(app
        .store
        .durable_collection("companyPurchases")
        .clone_with_type::<PurchaseBook>()
        .find_one(doc! {"_id":tenant(&m.issuer,&m.organization_id)})
        .await?
        .unwrap_or_default())
}
// verus-boundary 0c8dd073ca11da16fc0f58b084c8ae4c37221617e1156c1e90871217216b60a4 Guard the decision and admission in the funding transaction. Recheck the exact supplier and bid validity for applications and orders after the last authorization call.
async fn commit(
    app: &App,
    m: &CompanyMember,
    account: &CompanyAccount,
    mut b: PurchaseBook,
    mut r: PurchaseReceipt,
    unbudgeted_work: bool,
) -> Result<PurchaseReceipt> {
    let db = &app.store.db;
    let mut session = db.client().start_session().await?;
    let concern = WriteConcern::builder()
        .w(Acknowledgment::Majority)
        .journal(true)
        .build();
    session.start_transaction().write_concern(concern).await?;
    if let Some(version) = r.blueprint_revision {
        blueprint::guard_revision(app, m, &mut session, version).await?
    }
    if let PurchaseAction::Return { order, .. } = &r.input.change {
        let o = b.orders.iter().find(|v| v.need.id == *order).ok_or(STALE)?;
        operations::check_return(
            app,
            m,
            &mut session,
            order,
            o.qualified.checked_sub(o.returned).ok_or(STALE)?,
        )
        .await?;
    }
    b.fund(app, m, &mut r, &mut session).await?;
    let id = tenant(&m.issuer, &m.organization_id);
    let old = b.revision;
    b.revision = r.revision;
    b.history.push(r.clone());
    let mut row = bson::serialize_to_document(&b).map_err(|_| UNKNOWN)?;
    row.insert("_id", &id);
    if !crate::chart_policy::fits(bson::serialize_to_vec(&row).map_err(|_| UNKNOWN)?.len()) {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "purchase_capacity"));
    }
    if !stage_supply(&app.store, &mut session, "companyPurchases", &id, old, row).await? {
        let _ = session.abort_transaction().await;
        return Err(STALE);
    }
    // Approval raises the hold and is already guarded by fund. Applications
    // and invoice matches commit no new budget entry to guard their admission.
    if unbudgeted_work {
        if let Err(error) = blueprint::guard_operating(app, m, &mut session).await {
            let _ = session.abort_transaction().await;
            return Err(error);
        }
    }
    if account.role(&m.organization_id).await? != "admin" {
        return Err(DENIED);
    }
    if let Some(version) = r.blueprint_revision {
        let (order, run) = match &r.input.change {
            PurchaseAction::Approve { order, run }
            | PurchaseAction::ApproveMatch { order, run } => (order, run),
            _ => return Err(STALE),
        };
        let o = b
            .orders
            .iter_mut()
            .find(|o| o.need.id == *order)
            .ok_or(STALE)?;
        let q = if matches!(r.input.change, PurchaseAction::Approve { .. }) {
            &o.approval
        } else {
            o.match_request.as_ref().ok_or(STALE)?
        };
        if q.check(app, m, run).await? != version {
            return Err(STALE);
        }
    }
    // No intervening remote call between the final expiry check and commit.
    let sourcing = match &r.input.change {
        PurchaseAction::Request { need } => Some(&need.id),
        PurchaseAction::Approve { order, .. } => Some(order),
        _ => None,
    };
    if let Some(order) = sourcing {
        let o = b
            .orders
            .iter_mut()
            .find(|o| o.need.id == *order)
            .ok_or(STALE)?;
        if !matches!(o.need.qualify(&b.suppliers, identity::now()), Ok(action) if action == o.approval.action)
        {
            let _ = session.abort_transaction().await;
            return Err(STALE);
        }
    }
    session.commit_transaction().await?;
    Ok(r)
}
#[derive(OpenApi)]
#[openapi(
    paths(read, update),
    components(schemas(
        ProcurementView,
        PurchaseBook,
        PurchaseOrder,
        Requisition,
        PurchaseBid,
        SupplierVersion,
        VendorRecord,
        PurchaseReceipt,
        PurchaseCommand,
        PurchaseAction,
        PurchaseMandate
    ))
)]
pub(crate) struct ProcurementApi;
// verus-boundary 9241763c5acc5cb298b6f49ea4f42fecaadef27bdb006828cc5698b7854253ee Mount a single scoped journal on the two discovery surfaces.
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/procurement",
            get(read).post(update),
        )
        .layer(axum::extract::DefaultBodyLimit::max(32768))
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/procurement",operation_id="getCompanyProcurement",
 params(("organization"=String,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=ProcurementView),(status=401,description="Sign in"),(status=403,description="Administrator required"),(status=404,description="Unavailable"),(status=503,description="Unconfirmed")))]
// verus-boundary 24d38f16a826273a564e965b38d88a14856d1281378ce267f4c7494e07bf542c Check live management access before reading the scoped purchase history.
async fn read(
    State(app): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
) -> Result<Json<ProcurementView>> {
    let m = authorize(&app, &h, &Method::GET, &org, CompanyAction::Manage).await?;
    let book = load(&app, &m).await?;
    Ok(Json(ProcurementView {
        issuer: m.issuer,
        organization_id: org,
        subject: m.subject,
        book,
    }))
}
/// Purchase and match approvals consume a live signed #37 decision. This command never executes a payment.
#[utoipa::path(post,path="/api/v1/companies/{organization}/procurement",operation_id="updateCompanyProcurement",
 params(("organization"=String,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),request_body=PurchaseCommand,
 responses((status=200,body=PurchaseReceipt),(status=401,description="Sign in"),(status=403,description="Not authorized"),(status=404,description="Unavailable"),(status=409,description="Conflict or insufficient funds"),(status=413,description="Journal full"),(status=422,description="Invalid evidence"),(status=503,description="Read original key")))]
// verus-boundary 6932ff57db1e911215f418ce281e443646672a2b48beb0d8116a7af809bddb01 Consume one verified identity, check current access, then recover unknown or conflicting writes only from the original company and exact command.
async fn update(
    State(app): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    input: std::result::Result<Json<PurchaseCommand>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<PurchaseReceipt>> {
    let (account, role, company) =
        bound(&app, &h, &Method::POST, &org, CompanyAction::Manage).await?;
    let Json(cmd) = input.map_err(|_| INVALID)?;
    if cmd.issuer != account.issuer || cmd.subject != account.subject || cmd.organization_id != org
    {
        return Err(DENIED);
    }
    if !canonical_uuid(cmd.request_id.as_bytes()) {
        return Err(INVALID);
    }
    let m = CompanyMember {
        issuer: account.issuer.clone(),
        subject: account.subject.clone(),
        organization_id: org,
        role,
        company,
    };
    let mut b = load(&app, &m).await?;
    if let Some(r) = b.replay(&cmd)? {
        return Ok(Json(r));
    }
    let unbudgeted_work = matches!(
        &cmd.change,
        PurchaseAction::Request { .. }
            | PurchaseAction::ApproveMatch { .. }
            | PurchaseAction::SubmitMatch { .. }
    );
    if unbudgeted_work || matches!(&cmd.change, PurchaseAction::Approve { .. }) {
        blueprint::admit_new(&app, &m.issuer, &m.organization_id, None).await?;
    }
    let r = b.apply(&app, &m, cmd.clone()).await?;
    #[cfg(test)]
    if let Ok(gate) = BEFORE_PURCHASE.try_with(std::sync::Arc::clone) {
        gate.0.notify_one();
        gate.1.notified().await;
    }
    match commit(&app, &m, &account, b, r, unbudgeted_work).await {
        Ok(r) => Ok(Json(r)),
        Err(e) if !e.0.is_server_error() && e.0 != StatusCode::CONFLICT => Err(e),
        Err(e) => {
            if account.role(&m.organization_id).await? != "admin" {
                return Err(DENIED);
            }
            let current = load(&app, &m).await?;
            if let Some(r) = current.replay(&cmd)? {
                return Ok(Json(r));
            }
            if current.revision != cmd.expected_revision {
                return Err(STALE);
            }
            Err(e)
        }
    }
}

pub(super) struct Material {
    pub revision: i64,
    pub item: String,
    pub supplier: String,
    pub currency: String,
    pub period: u32,
    pub rate: u32,
    pub net: u32,
    pub returned: u32,
    pub lots: std::collections::BTreeMap<String, u32>,
    pub matched: u32,
    pub payable: i64,
    pub held: i64,
}
// verus-boundary 59099e175afa786504ca78dfc3a6bfb1ead6076b33cd1316e28553284734677a Bind the issued order's winning delivered price and independent receipts to one tenant purchase. A return without lot attribution cannot be silently assigned to a different physical lot.
pub(super) async fn material(app: &App, m: &CompanyMember, id: &str) -> Result<Material> {
    let book = load(app, m).await?;
    let p = book
        .orders
        .iter()
        .find(|p| {
            p.need.id == id && p.run.is_some() && p.signer.as_ref().is_some_and(|s| *s != p.buyer)
        })
        .ok_or(STALE)?;
    let q = p.need.quotes.first().ok_or(STALE)?;
    let lots = book
        .history
        .iter()
        .filter_map(|r| match &r.input.change {
            PurchaseAction::Receive {
                order,
                reference,
                accepted,
                ..
            } if order == id && r.input.subject != p.buyer => Some((reference.clone(), *accepted)),
            _ => None,
        })
        .collect();
    Ok(Material {
        revision: book.revision,
        item: p.need.item.clone(),
        supplier: q.supplier.clone(),
        currency: p.need.currency.clone(),
        period: p.need.period,
        rate: u32::try_from(q.landed()).map_err(|_| STALE)?,
        returned: p.returned,
        net: p.qualified.checked_sub(p.returned).ok_or(STALE)?,
        lots,
        matched: p.matched,
        payable: p.payable_minor,
        held: p.held_minor,
    })
}
#[cfg(test)]
tokio::task_local! {
    pub(crate) static BEFORE_PURCHASE: std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
}

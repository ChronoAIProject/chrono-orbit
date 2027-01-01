//! Serial-level exercise of a template order. No signature, physical work,
//! external carrier or incoming cash is inferred from matching IDs.
use super::super::staffing::capacity::order_plan;
pub(super) use super::super::staffing::capacity::OrderPlan;
use super::*;
use crate::blueprint::{self, FacilityRecord};
use mongodb::ClientSession;

#[derive(Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct OrderTerms {
    instance: String,
    version: i64,
    order: String,
    customer: String,
    product: String,
    material: String,
    year: u32,
    line: String,
    route: i64,
    outsourced: bool,
    supplier: String,
    currency: String,
    unit_minor: u32,
    total_minor: i64,
    processing_minor: u32,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct IssuedLot {
    pub(super) blueprint: i64,
    purchases: i64,
    purchase: String,
    lot: String,
    batch: String,
    quantity: u32,
    rate: u32,
    plan: OrderPlan,
    terms: OrderTerms,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct LotBalance {
    batch: String,
    lot: String,
    quantity: u32,
    accepted: u32,
    rework: u32,
    scrap: u32,
    uninspected: u32,
    stocked: u32,
    delivered: u32,
    returned: u32,
    recalled: bool,
    isolated: u32,
    outstanding_recall: u32,
    schedule: i64,
    purchase_revision: i64,
    waybills: Vec<String>,
    replacements: std::collections::BTreeMap<String, String>,
    awaiting_outside_proof: bool,
    cost_minor: i64,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawLot {
    lot: String,
    accepted: u32,
    issued: u32,
    remaining: Option<u32>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct Fulfillment {
    raw_lots: Vec<RawLot>,
    supplier_returned: u32,
    issuer: String,
    subject: String,
    organization_id: String,
    revision: i64,
    blueprint_revision: i64,
    purchase_revision: i64,
    recognized_delta_minor: Option<i64>,
    terms: OrderTerms,
    plan: OrderPlan,
    purchase: String,
    matched: u32,
    held_minor: i64,
    payable_minor: i64,
    raw_received: u32,
    raw_remaining: u32,
    lots: Vec<LotBalance>,
    issued: u32,
    delivered: u32,
    open: u32,
    cost_minor: i64,
    delivery_value_minor: i64,
    margin_minor: i64,
    posting: Option<blueprint::Deferral>,
    exercise: bool,
    external_confirmed: bool,
}
// verus-boundary f62b0f4b17fd6f65b6e21030b75d0c8a00d35248529b515885bfd6bd65d563a2 Read a declared exercise from the active, published order template. Unknown channels cannot become production instructions.
fn terms(r: &FacilityRecord, id: &str) -> Result<OrderTerms> {
    let field = |k: &str| {
        r.values
            .get(k)
            .and_then(|v| v.as_str())
            .filter(|s| named(s))
            .ok_or(BAD)
    };
    if r.object != "fulfillment" || field("evidence")? != "exercise" {
        return Err(STOPPED);
    }
    let outsourced = match field("mode")? {
        "make" => false,
        "outside" => true,
        _ => return Err(BAD),
    };
    let money = r.values.get("unit_price").ok_or(BAD)?;
    let unit_minor = money["minor"]
        .as_str()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| *n > 0 && *n <= 1_000_000)
        .ok_or(BAD)?;
    let total = r.values.get("order_total").ok_or(BAD)?;
    if total["currency"] != money["currency"] {
        return Err(CONFLICT);
    }
    let total_minor = total["minor"]
        .as_str()
        .and_then(|s| s.parse::<i64>().ok())
        .ok_or(BAD)?;
    let processing_minor = field("processing_minor")?
        .parse::<u32>()
        .ok()
        .filter(|n| *n <= 1_000_000)
        .ok_or(BAD)?;
    Ok(OrderTerms {
        instance: id.into(),
        version: r.version,
        order: field("order")?.into(),
        customer: field("customer")?.into(),
        product: field("product")?.into(),
        material: field("material")?.into(),
        line: field("line")?.into(),
        route: field("route")?.parse().map_err(|_| BAD)?,
        year: field("year")?.parse().map_err(|_| BAD)?,
        supplier: field("supplier")?.into(),
        outsourced,
        currency: money["currency"].as_str().ok_or(BAD)?.into(),
        unit_minor,
        total_minor,
        processing_minor,
    })
}
impl IssuedLot {
    // verus-boundary 84838db05a4bd3c2332df62bbf12219e44d3ad265f6e1d083f2bfe3753bb3201 Fence both source documents at their observed revision in the same transaction as material consumption, restoring the temporary counter immediately.
    pub(super) async fn guard(&self, a: &Actor<'_>, session: &mut ClientSession) -> Result<()> {
        let tenant = tenant(&a.m.issuer, &a.m.organization_id);
        let mut year = tenant.clone();
        year.insert("year", i64::from(self.terms.year));
        for (name, id, rev) in [
            ("companyCapacity", year, self.plan.revision),
            ("companyPurchases", tenant, self.purchases),
        ] {
            let rows = a.app.store.db.collection::<Document>(name);
            for (expected, delta) in [(rev, 1i64), (rev.checked_add(1).ok_or(CONFLICT)?, -1)] {
                let w = rows
                    .update_one(
                        doc! {"_id":&id,"revision":expected},
                        doc! {"$inc":{"revision":delta}},
                    )
                    .session(&mut *session)
                    .await?;
                if w.matched_count != 1 || w.modified_count != 1 {
                    return Err(CONFLICT);
                }
            }
        }
        Ok(())
    }
}
// verus-boundary f2c5e0ebae69d0872061a05ea9a1dc3f469e05abab1ca35d8e1c8117105c948c A simultaneous supplier return writes the guarded purchase revision and must leave all issued material covered. The unassigned return has no lot authority.
pub(in crate::companies) async fn check_return(
    app: &App,
    m: &CompanyMember,
    s: &mut ClientSession,
    purchase: &str,
    net: u32,
) -> Result<()> {
    let b = app
        .store
        .db
        .collection::<OperationsBook>("companyOperations")
        .find_one(doc! {"_id":tenant(&m.issuer,&m.organization_id)})
        .projection(doc! {"_id":0})
        .session(s)
        .await?
        .unwrap_or_default();
    if b.issued()
        .filter(|x| x.purchase == purchase)
        .map(|x| u64::from(x.quantity))
        .sum::<u64>()
        > u64::from(net)
    {
        return Err(CONFLICT);
    }
    Ok(())
}
impl OperationsBook {
    // verus-boundary b6694a87dc01ed5c5451e78bc97117d21238536837a86e70778cc3856161b088 Only successful guarded issues carry material allocations. Standalone batches are not evidence of procurement or fulfillment.
    fn issued(&self) -> impl Iterator<Item = &IssuedLot> {
        self.history.iter().filter_map(|r| r.allocation.as_ref())
    }
    // verus-boundary 201d7295ac8ac889cddfd0e583c47b75f93de6842d6012da823559d3a25af914 Require the same issued purchase, supplier, year, product, order, customer, route and schedule; conserve lot allowance, net receipt and promised quantity.
    pub(super) async fn issue(
        &self,
        a: &Actor<'_>,
        c: &PlantCommand,
    ) -> Result<(IssuedLot, PlantCommand)> {
        let PlantAction::StartLot {
            instance,
            batch,
            purchase,
            schedule,
            lot,
            quantity,
            record,
        } = &c.change
        else {
            return Err(BAD);
        };
        let records = blueprint::facility_records(a.app, a.m).await?;
        let r = records.active(instance)?;
        let t = terms(&r, instance)?;
        let (_, basis) = records.order_basis(a.m, t.year)?;
        let p = order_plan(a.app, a.m, basis, &t.order).await?;
        let q = procurement::material(a.app, a.m, purchase).await?;
        let route = self.production.route(t.route)?;
        if route.product != t.product
            || rule::extended(p.requested, t.unit_minor) != Some(t.total_minor)
            || p.resource != t.product
            || p.revision != *schedule
            || p.currency != t.currency
            || q.returned != 0
            || q.currency != t.currency
            || q.period / 100 != t.year
            || q.item != t.material
            || q.supplier != t.supplier
        {
            return Err(CONFLICT);
        }
        // A previous ordinary batch or standalone order cannot become evidence retrospectively.
        if self
            .history
            .iter()
            .any(|r| matches!(&r.input.change,PlantAction::Begin{lot:id,..} if id==lot))
            || (!self.issued().any(|x| x.terms.order == t.order)
                && self.history.iter().any(
                    |r| matches!(&r.input.change,PlantAction::Reserve{order,..} if order==&t.order),
                ))
        {
            return Err(CONFLICT);
        }
        let mut allocated = 0u32;
        let mut taken = 0u32;
        for x in self.issued() {
            if x.terms.order == t.order || x.terms.instance == t.instance || x.purchase == *purchase
            {
                if x.terms != t || x.purchase != *purchase || x.plan.requested != p.requested {
                    return Err(CONFLICT);
                }
                allocated = allocated.checked_add(x.quantity).ok_or(CONFLICT)?;
                if x.lot == *lot {
                    taken = taken.checked_add(x.quantity).ok_or(CONFLICT)?
                }
            }
        }
        if !rule::issue(
            *quantity,
            taken,
            *q.lots.get(lot).ok_or(CONFLICT)?,
            allocated,
            q.net,
            p.production_limit,
        ) {
            return Err(CONFLICT);
        }
        let mut issue = c.clone();
        issue.change = PlantAction::Begin {
            batch: batch.clone(),
            route: t.route,
            material: t.material.clone(),
            line: t.line.clone(),
            lot: lot.clone(),
            quantity: *quantity,
            record: record.clone(),
        };
        Ok((
            IssuedLot {
                blueprint: r.revision,
                purchases: q.revision,
                purchase: purchase.clone(),
                lot: lot.clone(),
                batch: batch.clone(),
                quantity: *quantity,
                rate: q.rate,
                plan: p,
                terms: t,
            },
            issue,
        ))
    }
    // verus-boundary 0fe69db92905ea78afce73f1545bf35511d7e187fd943291785d6a306abc0133 One independent acceptance for the selected supplier is mandatory before inspection of an outsourced exercise.
    fn outside(&self, batch: &str) -> bool {
        self.history
            .iter()
            .any(|r| matches!(&r.input.change,PlantAction::OutsideProof{batch:id,..} if id==batch))
    }
    // verus-boundary c1283bd7cda09c525531032b41b5694a457c4cbecccf589192e5f9f6d4227483 Consume one returned waybill and pick a distinct serial for its original buyer under the same order. Both changes commit as a single operation.
    pub(super) fn exchange(&mut self, a: &Actor<'_>, c: &PlantCommand, at: u64) -> Result<()> {
        let PlantAction::Exchange {
            waybill,
            serial,
            replacement,
            ..
        } = &c.change
        else {
            return Err(BAD);
        };
        let w = self
            .stock
            .waybills
            .iter()
            .find(|w| &w.waybill == waybill && w.returned.is_some())
            .ok_or(CONFLICT)?;
        if !self.issued().any(|x| x.batch == w.batch)
            || self.history.iter().any(
                |r| matches!(&r.input.change,PlantAction::Exchange{waybill:id,..} if id==waybill),
            )
        {
            return Err(CONFLICT);
        }
        let order = w.order.clone();
        let mut pick = c.clone();
        pick.change = PlantAction::Reserve {
            serial: serial.clone(),
            order: order.clone(),
            customer: w.customer.clone(),
        };
        self.order_check(a, &pick)?;
        self.stock.apply(&self.production, a, &pick, at)?;
        pick.change = PlantAction::Ship {
            serial: serial.clone(),
            order,
            waybill: replacement.clone(),
        };
        self.stock.apply(&self.production, a, &pick, at)
    }
    // verus-boundary f558a8e1f719ddeae90be8e49461b9bfd757b093d11414822f27a449fe97c5be Bind each reservation to its order and customer and prevent standalone inventory from being substituted for an issued lot.
    pub(super) fn order_check(&self, a: &Actor<'_>, c: &PlantCommand) -> Result<()> {
        use PlantAction::*;
        match &c.change {
            Begin { lot, .. } if self.issued().any(|x| x.lot == *lot) => return Err(CONFLICT),
            Reserve {
                serial,
                order,
                customer,
            } => {
                let unit = self
                    .stock
                    .units
                    .iter()
                    .find(|v| v.serial == *serial)
                    .ok_or(CONFLICT)?;
                if self.issued().any(|x| {
                    x.batch == unit.batch
                        && (x.terms.order != *order || x.terms.customer != *customer)
                }) {
                    return Err(CONFLICT);
                }
                if self.issued().any(|x| x.terms.order == *order)
                    && !self
                        .issued()
                        .any(|x| x.batch == unit.batch && x.terms.order == *order)
                {
                    return Err(CONFLICT);
                }
            }
            OutsideProof {
                batch, supplier, ..
            } => {
                a.account.guild_grant()?;
                let x = self.issued().find(|x| x.batch == *batch).ok_or(CONFLICT)?;
                let b = self
                    .production
                    .batches
                    .iter()
                    .find(|b| b.batch == *batch)
                    .ok_or(CONFLICT)?;
                if !x.terms.outsourced
                    || x.terms.supplier != *supplier
                    || b.steps.len() != self.production.route(b.route)?.steps.len()
                    || b.steps.iter().any(|s| s.operator == c.subject)
                    || self.outside(batch)
                {
                    return Err(CONFLICT);
                }
            }
            Inspect { batch, .. }
                if self
                    .issued()
                    .any(|x| x.batch == *batch && x.terms.outsourced)
                    && !self.outside(batch) =>
            {
                return Err(CONFLICT)
            }
            _ => (),
        }
        Ok(())
    }
    // verus-boundary fe96cd2627240bbc4026d1401faf14e8ffb8dacd016e27ff30593e38824e6ef4 Count one current serial disposition per issued batch. A recalled delivery is exposed, never an accepted sale. Issued, in-process and isolated costs remain visible.
    fn lot_balance(&self, x: &IssuedLot) -> Result<LotBalance> {
        let b = self
            .production
            .batches
            .iter()
            .find(|b| b.batch == x.batch)
            .ok_or(CONFLICT)?;
        let (accepted, rework, scrap, uninspected) =
            b.inspection.as_ref().map_or((0, 0, 0, b.quantity), |v| {
                (v.accepted, v.rework, v.scrap, 0)
            });
        let recalled = self.stock.recalls.iter().any(|r| r.batch == x.batch);
        let stocked = self
            .stock
            .units
            .iter()
            .filter(|s| s.batch == x.batch)
            .count() as u32;
        let mut delivered = 0;
        let mut returned = 0;
        let mut waybills = vec![];
        for w in self.stock.waybills.iter().filter(|w| w.batch == x.batch) {
            if w.order != x.terms.order || w.customer != x.terms.customer {
                return Err(CONFLICT);
            }
            waybills.push(w.waybill.clone());
            if w.returned.is_some() {
                returned += 1
            } else if !recalled && w.signed.is_some() {
                delivered += 1
            }
        }
        if !rule::reconcile_lot(
            x.quantity,
            b.quantity,
            accepted,
            rework + scrap + uninspected,
            stocked,
            delivered,
            returned,
        ) {
            return Err(CONFLICT);
        }
        let cost_minor = rule::extended(x.quantity, x.rate).ok_or(CONFLICT)?
            + rule::extended(x.quantity, x.terms.processing_minor).ok_or(CONFLICT)?;
        Ok(LotBalance {
            batch: x.batch.clone(),
            lot: x.lot.clone(),
            quantity: x.quantity,
            accepted,
            rework,
            scrap,
            uninspected,
            stocked,
            delivered,
            returned,
            recalled,
            schedule: x.plan.revision,
            purchase_revision: x.purchases,
            isolated: if recalled { accepted } else { returned },
            outstanding_recall: if recalled {
                waybills.len() as u32 - returned
            } else {
                0
            },
            replacements: self
                .history
                .iter()
                .filter_map(|r| match &r.input.change {
                    PlantAction::Exchange {
                        waybill,
                        serial,
                        replacement,
                        ..
                    } if waybills.contains(replacement) => Some((serial.clone(), waybill.clone())),
                    _ => None,
                })
                .collect(),
            waybills,
            awaiting_outside_proof: x.terms.outsourced && !self.outside(&x.batch),
            cost_minor,
        })
    }
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/operations/fulfillment/{instance}",operation_id="getOrderFulfillment",
 params(("organization"=String,Path),("instance"=String,Path)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=Fulfillment),(status=401,description="Sign in"),(status=403,description="Missing mandate"),(status=404,description="Missing order"),(status=409,description="Changed source"),(status=503,description="Unconfirmed")))]
// verus-boundary 42ef08c25390c8903b2bdc9bb2e23efba4fd97a013a6908a7d6cb4dee192efa3 Build a read-only, revision-labelled report. Cash and posted receivables are visible only under a separate journal grant; a delivery value is never payment.
pub(super) async fn report(
    State(app): State<App>,
    Path((org, instance)): Path<(String, String)>,
    h: HeaderMap,
) -> Result<Json<Fulfillment>> {
    let m = authorize(&app, &h, &Method::GET, &org, CompanyAction::Manage).await?;
    let b = load(
        &app.store.durable_collection("companyOperations"),
        &tenant(&m.issuer, &org),
    )
    .await?;
    let first = b
        .issued()
        .find(|x| x.terms.instance == instance)
        .ok_or(MISSING)?;
    let t = &first.terms;
    let records = blueprint::facility_records(&app, &m).await?;
    let (blueprint_revision, basis) = records.order_basis(&m, t.year)?;
    let plan = order_plan(&app, &m, basis, &t.order).await?;
    if plan.resource != t.product
        || plan.currency != t.currency
        || plan.requested != first.plan.requested
    {
        return Err(CONFLICT);
    }
    let q = procurement::material(&app, &m, &first.purchase).await?;
    let lots = b
        .issued()
        .filter(|x| x.terms.instance == instance)
        .map(|x| b.lot_balance(x))
        .collect::<Result<Vec<_>>>()?;
    let delivered = lots.iter().map(|v| v.delivered).sum::<u32>();
    let issued = lots.iter().map(|v| v.quantity).sum::<u32>();
    let raw_remaining = q.net.checked_sub(issued).ok_or(CONFLICT)?;
    let mut by_lot = std::collections::BTreeMap::new();
    for batch in &lots {
        *by_lot.entry(batch.lot.as_str()).or_insert(0u32) += batch.quantity;
    }
    let mut raw_lots = Vec::new();
    for (lot, accepted) in q.lots {
        let issued = by_lot.remove(lot.as_str()).unwrap_or_default();
        let balance = accepted.checked_sub(issued).ok_or(CONFLICT)?;
        raw_lots.push(RawLot {
            lot,
            accepted,
            issued,
            remaining: (q.returned == 0).then_some(balance),
        });
    }
    if !by_lot.is_empty() || raw_lots.iter().map(|x| x.accepted).sum::<u32>() != q.net + q.returned
    {
        return Err(CONFLICT);
    }
    let open = plan.requested.checked_sub(delivered).ok_or(CONFLICT)?;
    let cost_minor = lots.iter().map(|v| v.cost_minor).sum::<i64>();
    let delivery_value_minor = rule::extended(delivered, t.unit_minor).ok_or(CONFLICT)?;
    let posting = records.order_posting(&m, t.year, &instance)?;
    let recognized_delta_minor = posting
        .as_ref()
        .map(|d| {
            if d.currency != t.currency || d.net != t.total_minor as u64 {
                return Err(CONFLICT);
            }
            Ok(delivery_value_minor - i64::try_from(d.recognized).map_err(|_| CONFLICT)?)
        })
        .transpose()?;
    // All three earlier reads must still describe the same revisions when the purchase was read.
    let tenant = tenant(&m.issuer, &org);
    let mut year = tenant.clone();
    year.insert("year", i64::from(t.year));
    let workspace = doc! {"issuer":&m.issuer,"organization":&org};
    for (name, id, revision) in [
        ("companyOperations", tenant, b.revision),
        ("orbitBlueprints", workspace, blueprint_revision),
        ("companyCapacity", year, plan.revision),
    ] {
        if app
            .store
            .durable_collection(name)
            .find_one(doc! {"_id":id,"revision":revision})
            .projection(doc! {"_id":1})
            .await?
            .is_none()
        {
            return Err(CONFLICT);
        }
    }
    Ok(Json(Fulfillment {
        issuer: m.issuer,
        subject: m.subject,
        organization_id: org,
        revision: b.revision,
        blueprint_revision,
        purchase_revision: q.revision,
        recognized_delta_minor,
        terms: t.clone(),
        plan,
        purchase: first.purchase.clone(),
        matched: q.matched,
        held_minor: q.held,
        payable_minor: q.payable,
        raw_lots,
        supplier_returned: q.returned,
        raw_received: q.net,
        raw_remaining,
        lots,
        issued,
        delivered,
        open,
        cost_minor,
        delivery_value_minor,
        margin_minor: delivery_value_minor - cost_minor,
        posting,
        exercise: true,
        external_confirmed: false,
    }))
}

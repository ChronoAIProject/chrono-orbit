//! One serial has one state. An open waybill freezes the picked unit until
//! the original carrier reference is independently checked. No outbound send.
use super::*;
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Stock {
    pub(super) units: Vec<StockUnit>,
    pub(super) waybills: Vec<Waybill>,
    pub(super) recalls: Vec<RecallNotice>,
    counts: Vec<StockCount>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct StockUnit {
    pub(super) batch: String,
    pub(super) serial: String,
    until: u64,
    warehouse: String,
    state: UnitState,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(super) enum UnitState {
    Available,
    Reserved { order: String, customer: String },
    Moving { destination: String },
    Picked { waybill: String },
    Transit { waybill: String },
    Delivered,
    Quarantined,
    Scrapped,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Waybill {
    pub(super) waybill: String,
    pub(super) batch: String,
    serial: String,
    warehouse: String,
    pub(super) order: String,
    pub(super) customer: String,
    owner: String,
    carrier: Option<String>,
    pub(super) signed: Option<String>,
    refused: Option<String>,
    pub(super) returned: Option<String>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RecallNotice {
    pub(super) batch: String,
    reason: String,
    record: String,
    customers: BTreeSet<String>,
    #[serde(default)]
    affected_orders: BTreeSet<String>,
    owner: String,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct StockCount {
    warehouse: String,
    book: u32,
    observed: u32,
    record: String,
    owner: String,
}
#[derive(Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct WarehouseBalance {
    warehouse: String,
    book: u32,
    available: u32,
    reserved: u32,
    quarantined: u32,
    in_transit: u32,
    delivered: u32,
    scrapped: u32,
}
impl Stock {
    // verus-boundary e64dc3a2cc15c9bd98450f09d9647441ed06ef9334aa34fd161a761ea7eb1d9c Expiry and recall exclude even a reserved unit from new pick or transfer.
    fn live(&self, u: &StockUnit, at: u64) -> bool {
        rule::saleable(
            true,
            self.recalls.iter().any(|r| r.batch == u.batch),
            at,
            u.until,
        )
    }
    // verus-boundary 5fd597125c06904e96f15a2b5352576fd2f78937169fbff0aa865fd544aaf995 Derive all quantities from serial states at read time. Transfers count only once in source transit until arrival. BSON capacity bounds serial counts below u32.
    pub(super) fn balances(&self, at: u64) -> Vec<WarehouseBalance> {
        use UnitState::*;
        let mut rows = BTreeMap::<String, WarehouseBalance>::new();
        for u in &self.units {
            let r = rows
                .entry(u.warehouse.clone())
                .or_insert_with(|| WarehouseBalance {
                    warehouse: u.warehouse.clone(),
                    ..Default::default()
                });
            match u.state {
                Moving { .. } | Transit { .. } => r.in_transit += 1,
                Delivered => r.delivered += 1,
                Scrapped => r.scrapped += 1,
                Available if self.live(u, at) => r.available += 1,
                Reserved { .. } if self.live(u, at) => r.reserved += 1,
                Picked { .. } => r.reserved += 1,
                _ => r.quarantined += 1,
            }
            r.book = r.available + r.reserved + r.quarantined;
        }
        rows.into_values().collect()
    }
    // verus-boundary b280170cd4ab38c48e2534cbb43173ced626063b36bf4c288b04bf81680f54f4 All ever-issued serials consume the batch allowance even after delivery, return or destruction.
    fn receive(&mut self, p: &Production, c: &PlantCommand, at: u64) -> Result<()> {
        let PlantAction::Intake {
            batch,
            serials,
            warehouse,
            until,
            ..
        } = &c.change
        else {
            return Err(BAD);
        };
        let good = p
            .batches
            .iter()
            .find(|b| b.batch == *batch)
            .and_then(|b| b.inspection.as_ref())
            .ok_or(CONFLICT)?
            .accepted;
        if !named(warehouse)
            || *until <= at
            || *until > 253402300799
            || serials.iter().any(|s| !named(s))
        {
            return Err(BAD);
        }
        let ids = serials.iter().collect::<BTreeSet<_>>();
        if ids.len() != serials.len()
            || self.units.iter().any(|u| ids.contains(&u.serial))
            || self.recalls.iter().any(|r| r.batch == *batch)
            || !rule::intake(
                good,
                self.units.iter().filter(|u| u.batch == *batch).count(),
                ids.len(),
            )
        {
            return Err(CONFLICT);
        }
        self.units.extend(serials.iter().map(|serial| StockUnit {
            warehouse: warehouse.clone(),
            serial: serial.clone(),
            batch: batch.clone(),
            until: *until,
            state: UnitState::Available,
        }));
        Ok(())
    }
    // verus-boundary 54f4b349f91ef6875a611075588fae19a5663dff868fcec8a357db9626467c33 The original order and waybill must identify the same unit and owner. No duplicate waybill or second pick of a frozen unit.
    fn pick(&mut self, c: &PlantCommand, at: u64) -> Result<()> {
        let PlantAction::Ship {
            serial,
            order,
            waybill,
        } = &c.change
        else {
            return Err(BAD);
        };
        if !named(waybill) || self.waybills.iter().any(|w| w.waybill == *waybill) {
            return Err(CONFLICT);
        }
        let i = self
            .units
            .iter()
            .position(|u| u.serial == *serial && self.live(u, at))
            .ok_or(CONFLICT)?;
        let u = &mut self.units[i];
        let UnitState::Reserved {
            order: id,
            customer,
        } = &u.state
        else {
            return Err(CONFLICT);
        };
        if order != id {
            return Err(CONFLICT);
        }
        self.waybills.push(Waybill {
            waybill: waybill.clone(),
            batch: u.batch.clone(),
            serial: serial.clone(),
            warehouse: u.warehouse.clone(),
            order: id.clone(),
            customer: customer.clone(),
            owner: c.subject.clone(),
            carrier: None,
            signed: None,
            refused: None,
            returned: None,
        });
        u.state = UnitState::Picked {
            waybill: waybill.clone(),
        };
        Ok(())
    }
    // verus-boundary 635bae3add31bdd491b7fa48a5b96f42440204be744423ba7b61152568b43c65 An independent person's check records the original receipt only. #38 binds the original key, object and phase. It never treats a synthetic order as a real carrier.
    fn reconcile(&mut self, c: &PlantCommand, waybill: &str, record: &str) -> Result<()> {
        let w = self
            .waybills
            .iter_mut()
            .find(|w| w.waybill == waybill)
            .ok_or(CONFLICT)?;
        let u = self
            .units
            .iter_mut()
            .find(|u| u.serial == w.serial)
            .ok_or(CONFLICT)?;
        let pending = matches!(&u.state,UnitState::Transit{waybill:id} if id==waybill)
            && rule::can_sign(
                w.carrier.is_some(),
                w.signed.is_some(),
                w.refused.is_some(),
                w.returned.is_some(),
            );
        match &c.change {
            PlantAction::Trace { serial, order, .. }
                if crate::blueprint::effect_proof(
                    c.subject != w.owner,
                    matches!(&u.state,UnitState::Picked{waybill:id} if id==waybill),
                    *serial == w.serial && *order == w.order,
                    w.carrier.is_none(),
                    named(record),
                ) =>
            {
                w.carrier = Some(record.to_owned());
                u.state = UnitState::Transit {
                    waybill: waybill.to_owned(),
                };
            }
            PlantAction::Sign { .. }
                if pending && !self.recalls.iter().any(|r| r.batch == w.batch) =>
            {
                w.signed = Some(record.to_owned());
                u.state = UnitState::Delivered;
            }
            PlantAction::Refuse { .. } if pending => w.refused = Some(record.to_owned()),
            PlantAction::Return { warehouse, .. }
                if named(warehouse)
                    && w.returned.is_none()
                    && (w.signed.is_some() || w.refused.is_some()) =>
            {
                w.returned = Some(record.to_owned());
                u.warehouse = warehouse.clone();
                u.state = UnitState::Quarantined;
            }
            _ => return Err(CONFLICT),
        }
        Ok(())
    }
    // verus-boundary b66b3ea8dcc4e46cab651b7880cb6583fb3d9f5d3918d13556399c25ee303b8a Apply only explicit serial transitions. Recalled orders and returned units cannot re-enter saleable stock.
    fn adjust(&mut self, c: &PlantCommand, serial: &str, at: u64) -> Result<()> {
        use UnitState::*;
        let i = self
            .units
            .iter()
            .position(|u| u.serial == serial)
            .ok_or(CONFLICT)?;
        let live = self.live(&self.units[i], at);
        let u = &mut self.units[i];
        u.state = match (&c.change, &u.state) {
            (PlantAction::Transfer { destination, .. }, Available)
                if live && named(destination) && *destination != u.warehouse =>
            {
                Moving {
                    destination: destination.clone(),
                }
            }
            (PlantAction::Arrive { destination, .. }, Moving { destination: id })
                if destination == id =>
            {
                u.warehouse = destination.clone();
                if live {
                    Available
                } else {
                    Quarantined
                }
            }
            (
                PlantAction::Reserve {
                    order, customer, ..
                },
                Available,
            ) if live && named(order) && named(customer) => {
                if self
                    .waybills
                    .iter()
                    .any(|w| w.order == *order && w.customer != *customer)
                {
                    return Err(CONFLICT);
                }
                Reserved {
                    order: order.clone(),
                    customer: customer.clone(),
                }
            }
            (PlantAction::Unreserve { order, .. }, Reserved { order: id, .. }) if order == id => {
                if live {
                    Available
                } else {
                    Quarantined
                }
            }
            (PlantAction::Dispose { .. }, Quarantined) => Scrapped,
            (PlantAction::Dispose { .. }, Available) if !live => Scrapped,
            _ => return Err(CONFLICT),
        };
        Ok(())
    }
    // verus-boundary 9b855ca3c051abe8acecaab425295b8c3809d0f233777d29e3b656611f83a8d6 Attach all affected customers to the original batch and keep counts distinct from stock adjustments.
    pub(super) fn apply(
        &mut self,
        p: &Production,
        a: &Actor<'_>,
        c: &PlantCommand,
        at: u64,
    ) -> Result<()> {
        use PlantAction::*;
        match &c.change {
            Intake { .. } => self.receive(p, c, at)?,
            Ship { .. } => self.pick(c, at)?,
            Trace {
                waybill, record, ..
            }
            | Refuse { waybill, record }
            | Sign { waybill, record }
            | Return {
                waybill, record, ..
            } => {
                a.account.guild_grant()?;
                self.reconcile(c, waybill, record)?
            }
            Count {
                warehouse,
                observed,
                record,
            } => {
                if !named(warehouse) {
                    return Err(BAD);
                }
                let book = self
                    .balances(at)
                    .into_iter()
                    .find(|r| r.warehouse == *warehouse)
                    .map_or(0, |r| r.book);
                self.counts.push(StockCount {
                    warehouse: warehouse.clone(),
                    observed: *observed,
                    book,
                    record: record.clone(),
                    owner: c.subject.clone(),
                });
            }
            Recall {
                batch,
                reason,
                record,
            } => {
                if !named(reason)
                    || !p
                        .batches
                        .iter()
                        .any(|b| b.batch == *batch && b.inspection.is_some())
                    || self.recalls.iter().any(|r| r.batch == *batch)
                {
                    return Err(CONFLICT);
                }
                let mut customers: BTreeSet<_> = self
                    .waybills
                    .iter()
                    .filter(|w| w.batch == *batch)
                    .map(|w| w.customer.clone())
                    .collect();
                let mut affected_orders: BTreeSet<_> = self
                    .waybills
                    .iter()
                    .filter(|w| w.batch == *batch)
                    .map(|w| w.order.clone())
                    .collect();
                for u in self.units.iter().filter(|u| u.batch == *batch) {
                    if let UnitState::Reserved { order, customer } = &u.state {
                        affected_orders.insert(order.clone());
                        customers.insert(customer.clone());
                    }
                }
                self.recalls.push(RecallNotice {
                    affected_orders,
                    batch: batch.clone(),
                    reason: reason.clone(),
                    customers,
                    record: record.clone(),
                    owner: c.subject.clone(),
                })
            }
            Reserve {
                serial,
                order,
                customer,
            } => {
                if self.units.iter().any(|u|matches!(&u.state,UnitState::Reserved{order:id,customer:who} if id==order&&who!=customer)){return Err(CONFLICT)}
                self.adjust(c, serial, at)?
            }
            Unreserve { serial, .. }
            | Transfer { serial, .. }
            | Arrive { serial, .. }
            | Dispose { serial, .. } => self.adjust(c, serial, at)?,
            _ => return Err(BAD),
        }
        Ok(())
    }
}

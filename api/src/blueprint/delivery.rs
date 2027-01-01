//! Milestones are part of the signed offer. Only the buyer can authorize a line for settlement.
use super::*;

const BLOCKED: Failure = Failure::Conflict("delivery_blocked");
const SLOT: Failure = Failure::Conflict("resource_busy");

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MilestoneItem {
    milestone: String,
    item: String,
    standard: String,
    prerequisite: Option<String>,
    due: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeliveryBook {
    bookings: Vec<Booking>,
    handovers: Vec<Handover>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Booking {
    revision: i64,
    order: i64,
    item: String,
    owner: String,
    at: u64,
    resource: String,
    calendar: String,
    start: u64,
    end: u64,
    run: Option<String>,
    inspection: Option<QualityCheck>,
    response: Option<CustomerResponse>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QualityCheck {
    inspector: String,
    at: u64,
    evidence: String,
    ticket: String,
    digest: String,
    accept: String,
    reject: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CustomerResponse {
    accepted: bool,
    actor: String,
    at: u64,
    proof: SignatureProof,
    minor: u64,
    eligible_total: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Handover {
    order: i64,
    at: u64,
    actor: String,
    service_owner: String,
    documentation: String,
    eligible_total: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum DeliveryStep {
    Reserve {
        item: String,
        resource: String,
        calendar: String,
        start: u64,
        end: u64,
    },
    Start {
        item: String,
        workflow: i64,
    },
    Inspect {
        item: String,
        evidence: String,
    },
    Respond {
        item: String,
        accepted: bool,
        signature: String,
    },
    Handover {
        #[serde(rename = "serviceOwner")]
        service_owner: String,
        documentation: String,
    },
}
impl QuoteTerms {
    // verus-boundary a0a07c02dc006154a112ba3c15988ae5651fb9649b8ee16a07dca3bd35c422bc Bind exactly one deliverable per charged line in input order. Referencing only earlier identifiers enforces an acyclic dependency.
    pub(super) fn check_milestones(&self) -> Outcome<()> {
        if self.deliverables.is_empty() {
            return Ok(());
        }
        if self.lines.len() != self.deliverables.len() {
            return Err(BLOCKED);
        }
        let mut seen = BTreeSet::new();
        for x in &self.deliverables {
            if !identifier(&x.milestone)
                || !identifier(&x.item)
                || !label(&x.standard)
                || x.due <= self.expires
                || x.due > self.delivery
                || x.prerequisite.as_ref().is_some_and(|p| !seen.contains(p))
                || !seen.insert(x.item.clone())
            {
                return Err(BLOCKED);
            }
        }
        Ok(())
    }
}
impl DeliveryBook {
    // verus-boundary 77fd46a8f3a8fcd46337009a3b116a6c9093e479b444785fbb702a836984aec2 The dispatch reader checks the reserved half-open interval again; unrelated workflows have no booking.
    pub(in crate::blueprint) fn in_slot(&self, run: &str, at: u64) -> bool {
        self.bookings
            .iter()
            .find(|b| b.run.as_deref() == Some(run))
            .is_none_or(|b| policy::milestone_ready(true, true, false, false, at, b.start, b.end))
    }
    // verus-boundary 0f57f6855950f9d157d68683d06d5f2304784d768dcb3d1c994099e2f119a53e Sum only signed acceptance for this order and check the total against the signed price using accepted_minor.
    fn eligible(&self, order: i64, total: u64) -> Outcome<(usize, u64)> {
        let mut seen = BTreeSet::new();
        let mut sum = 0;
        for b in self.bookings.iter().filter(|b| b.order == order) {
            if let Some(r) = b.response.as_ref().filter(|r| r.accepted) {
                sum = policy::accepted_minor(total, sum, r.minor, !seen.insert(&b.item))
                    .ok_or(BLOCKED)?;
            }
        }
        Ok((seen.len(), sum))
    }
    // verus-boundary 69c7e647127235387ae6dedaaceffe61d4fd3d91d4b7f3d21db0f44438f40260 Locate the last attempt for an exact signed order and item. Older rejections remain immutable.
    fn index(&self, order: i64, item: &str) -> Outcome<usize> {
        self.bookings
            .iter()
            .rposition(|b| b.order == order && b.item == item)
            .ok_or(BLOCKED)
    }
    // verus-boundary 42862f15814509286f5e4147cfd6af8c48d66c5b949875ca5b43d677165b396e Require every explicitly named predecessor to have a buyer acceptance, even when a Guild ticket already completed.
    fn ready(&self, order: i64, x: &MilestoneItem) -> bool {
        x.prerequisite.as_ref().is_none_or(|p| {
            self.bookings.iter().any(|b| {
                b.order == order && b.item == *p && b.response.as_ref().is_some_and(|r| r.accepted)
            })
        })
    }
}
impl QuoteRecord {
    // verus-boundary c3b2cdf65b29a4398406ea9f62ef5a85f3f364034b3bffd15c91bc9977b0b9f4 The item identifier selects one immutable term and the amount at that exact line position.
    fn line(&self, item: &str) -> Outcome<(&MilestoneItem, u64)> {
        let (n, unit) = self
            .terms
            .deliverables
            .iter()
            .enumerate()
            .find(|(_, x)| x.item == item)
            .ok_or(BLOCKED)?;
        Ok((unit, self.amounts.get(n).ok_or(BLOCKED)?.total))
    }
}
impl Workspace {
    // verus-boundary b2035ede433912716cf7a051c3bbd45f0358a44b0c4a7328b58a32141db00502 Route a delivery under a current signed order. Validate the ledger, calendar, prerequisite and actor before starting work. Customer receipts use the deployment's buyer mandate only.
    pub(super) fn deliver(
        &mut self,
        db: &Ledger<'_>,
        trust: &Signatories,
        order: i64,
        step: DeliveryStep,
        r: &mut Receipt,
        at: u64,
    ) -> Outcome<()> {
        let (signed, q) = self.sales.current_order(order).ok_or(BLOCKED)?;
        let book = &mut self.delivery;
        if q.terms.deliverables.is_empty() || book.handovers.iter().any(|h| h.order == order) {
            return Err(BLOCKED);
        }
        let live = self.sales.active_order(order, at).is_some();
        let actor = db.author;
        r.version = order;
        match step {
            DeliveryStep::Reserve {
                item,
                resource,
                calendar,
                start,
                end,
            } => {
                let (x, _) = q.line(&item)?;
                if !live
                    || !identifier(&resource)
                    || !label(&calendar)
                    || start >= end
                    || end <= at
                    || end > x.due
                    || start < signed.at
                {
                    return Err(BLOCKED);
                }
                if book.bookings.iter().any(|b| {
                    b.resource == resource && policy::slot_overlap(start, end, b.start, b.end)
                }) {
                    return Err(SLOT);
                }
                if let Ok(index) = book.index(order, &item) {
                    let prior = &book.bookings[index];
                    let rejected = prior.response.as_ref().is_some_and(|p| !p.accepted);
                    let failed = prior.run.as_ref().is_some_and(|id| {
                        self.workflows.runs.iter().any(|run| {
                            run.id == *id
                                && run.result == Some(false)
                                && run
                                    .reports
                                    .last()
                                    .is_some_and(|p| p.state != DispatchState::Completed)
                        })
                    });
                    if !(rejected || failed || (prior.end <= at && prior.run.is_none())) {
                        return Err(BLOCKED);
                    }
                }
                book.bookings.push(Booking {
                    revision: r.revision,
                    order,
                    item,
                    owner: actor.into(),
                    at,
                    resource,
                    calendar,
                    start,
                    end,
                    run: None,
                    inspection: None,
                    response: None,
                });
            }
            DeliveryStep::Start { item, workflow } => {
                let (x, price) = q.line(&item)?;
                let i = book.index(order, &item)?;
                let ready = book.ready(order, x);
                let b = &mut book.bookings[i];
                if b.owner != actor
                    || !policy::milestone_ready(
                        live,
                        ready,
                        b.run.is_some(),
                        b.response.is_some(),
                        at,
                        b.start,
                        b.end,
                    )
                {
                    return Err(BLOCKED);
                }
                self.workflows.change(
                    actor,
                    FlowAction::Start {
                        version: workflow,
                        trigger: Trigger::Manual,
                        key: format!("shipment-{}-{}", order, b.revision),
                        sequence: None,
                        input: FlowInput {
                            amount_minor: price,
                            values: BTreeMap::from([("brief".into(), x.standard.clone())]),
                            facts: BTreeMap::new(),
                        },
                    },
                    r,
                    at,
                )?;
                let run = self.workflows.runs.last().ok_or(BLOCKED)?;
                if run.dispatch(&self.workflows.versions, at)?.is_none() {
                    return Err(BLOCKED);
                }
                self.sales.work.insert(run.id.clone(), order);
                b.run = Some(run.id.clone());
                r.version = order;
            }
            DeliveryStep::Inspect { item, evidence } => {
                let (x, price) = q.line(&item)?;
                let i = book.index(order, &item)?;
                let b = &mut book.bookings[i];
                let run = self
                    .workflows
                    .runs
                    .iter()
                    .find(|run| Some(&run.id) == b.run.as_ref())
                    .ok_or(BLOCKED)?;
                let p = run.reports.last().ok_or(BLOCKED)?;
                let hash = p.result_digest().ok_or(BLOCKED)?;
                if !label(&evidence)
                    || !policy::inspected(
                        run.result == Some(true),
                        p.state == DispatchState::Completed,
                        self.sales.work.get(&run.id) == Some(&order)
                            && run.input.amount_minor == price
                            && run.input.values.get("brief") == Some(&x.standard),
                        actor != b.owner,
                        b.inspection.is_none(),
                    )
                {
                    return Err(BLOCKED);
                }
                let message = |accepted: bool| {
                    serde_json::to_string(&(
                        "orbit.delivery.v1",
                        db.issuer,
                        db.organization,
                        order,
                        q.revision,
                        x,
                        price,
                        b.revision,
                        &run.id,
                        p,
                        actor,
                        at,
                        &evidence,
                        accepted,
                    ))
                    .map_err(|_| Failure::Unavailable)
                };
                b.inspection = Some(QualityCheck {
                    inspector: actor.into(),
                    at,
                    accept: message(true)?,
                    reject: message(false)?,
                    evidence,
                    ticket: p.ticket.clone(),
                    digest: hash.into(),
                });
            }
            DeliveryStep::Respond {
                item,
                accepted,
                signature,
            } => {
                let (_, price) = q.line(&item)?;
                let (_, sum) = book.eligible(order, q.total)?;
                let i = book.index(order, &item)?;
                let b = &mut book.bookings[i];
                if b.response.is_some() {
                    return Err(BLOCKED);
                }
                let review = b.inspection.as_ref().ok_or(BLOCKED)?;
                let message = if accepted {
                    &review.accept
                } else {
                    &review.reject
                };
                let proof = trust.check(
                    db,
                    &q.terms.customer,
                    &q.terms.buyer_signer,
                    message,
                    signature,
                    at,
                )?;
                if proof.public_key != signed.buyer.public_key {
                    return Err(SIGNATURE);
                }
                let minor = if accepted { price } else { 0 };
                let eligible_total =
                    policy::accepted_minor(q.total, sum, minor, false).ok_or(BLOCKED)?;
                b.response = Some(CustomerResponse {
                    accepted,
                    actor: actor.into(),
                    at,
                    proof,
                    minor,
                    eligible_total,
                });
            }
            DeliveryStep::Handover {
                service_owner,
                documentation,
            } => {
                let (count, sum) = book.eligible(order, q.total)?;
                if !policy::handover_allowed(
                    q.terms.deliverables.iter().all(|x| book.ready(order, x)),
                    q.terms.deliverables.len(),
                    count,
                    sum,
                    q.total,
                    label(&service_owner) && label(&documentation),
                ) {
                    return Err(BLOCKED);
                }
                book.handovers.push(Handover {
                    order,
                    actor: actor.into(),
                    at,
                    service_owner,
                    documentation,
                    eligible_total: sum,
                });
            }
        }
        Ok(())
    }
}

impl DeliveryBook {
    // verus-boundary c0ff38e159e504eecbd614fbde102da12c1c48cded51ad7bd8ca57a959f6798f Bind project close to signed acceptance on each line and the same order's completed handover, without exporting customer evidence.
    pub(super) fn consulting_handover(&self, order: i64, q: &QuoteRecord) -> bool {
        self.eligible(order, q.total).is_ok_and(|(n, sum)| {
            policy::handover_allowed(
                q.terms.deliverables.iter().all(|x| self.ready(order, x)),
                q.terms.deliverables.len(),
                n,
                sum,
                q.total,
                self.handovers
                    .iter()
                    .any(|h| h.order == order && h.eligible_total == sum),
            )
        })
    }
}

//! One signed cycle per order. Only explicitly linked journal postings affect access.
//! Meter batches never charge a payment instrument or change a sealed statement.
use super::*;
#[path = "software.rs"]
mod software;
pub(in crate::blueprint) use software::*;

const DAY: u64 = 86_400;
const BLOCK: Failure = Failure::Conflict("subscription_conflict");

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CycleTerms {
    start: u64,
    trial_days: u32,
    grace_days: u32,
    auto_renew: bool,
    meter_sku: Option<String>,
    retention_days: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ServiceStep {
    Usage {
        event: String,
        occurred: u64,
        units: u32,
        evidence: String,
    },
    Seal,
    Dispute {
        evidence: String,
    },
    Resolve {
        evidence: String,
    },
    Cancel {
        evidence: String,
    },
    Archive {
        export: String,
        retention: String,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceEvent {
    revision: i64,
    order: i64,
    at: u64,
    actor: String,
    step: ServiceStep,
    amount: u64,
}
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServicePeriod {
    sku: String,
    from: u64,
    until: u64,
    daily: u32,
    amount: u64,
}
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    order: i64,
    periods: Vec<ServicePeriod>,
    pub(super) status: AccessState,
    current_sku: Option<String>,
    trial_end: u64,
    grace_end: u64,
    pub(super) end: u64,
    retention_end: u64,
    base: u64,
    meter_rate: Option<u32>,
    unbilled: u64,
    sealed: Vec<i64>,
    canceled: bool,
    disputed: bool,
    archived: bool,
    renewal_consent: bool,
    obligation: String,
    paid: bool,
    refunded: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum AccessState {
    Inactive,
    Upcoming,
    Trial,
    Grace,
    Suspended,
    Active,
    Ended,
    Review,
}

impl QuoteTerms {
    // verus-boundary f3f2e56b793ace5ff99140834a467f512a73d51df703b451a16587211d6d1e2f The signed daily SKU sequence determines all half-open spans. A separate optional meter uses the same immutable catalog, without tax or discretionary discounts.
    pub(super) fn cycle(&self, card: &RateCard) -> Outcome<ServiceStatus> {
        let c = self.subscription.as_ref().ok_or(BLOCK)?;
        if self.lines.is_empty()
            || !self.deliverables.is_empty()
            || c.start < self.expires
            || !c.start.is_multiple_of(DAY)
            || c.start >= self.delivery
        {
            return Err(BLOCK);
        }
        let trial_end = c.start + u64::from(c.trial_days) * DAY;
        let grace_end = trial_end + u64::from(c.grace_days) * DAY;
        let mut end = trial_end;
        let mut periods = Vec::new();
        let mut base = 0;
        let rate = |id: &str| {
            card.rates
                .iter()
                .find(|r| r.sku == id && r.tax_bps == 0 && r.price > 0)
                .map(|r| r.price)
                .ok_or(BLOCK)
        };
        for l in &self.lines {
            if l.mode != ChargeMode::Recurring
                || l.quantity != 1
                || l.discount_bps != 0
                || l.periods == 0
            {
                return Err(BLOCK);
            }
            let daily = rate(&l.sku)?;
            let amount = policy::price_round(u64::from(l.periods), daily, 1).ok_or(BLOCK)?;
            base =
                policy::accepted_minor(9_007_199_254_740_991, base, amount, false).ok_or(BLOCK)?;
            let from = end;
            end = end.checked_add(u64::from(l.periods) * DAY).ok_or(BLOCK)?;
            periods.push(ServicePeriod {
                sku: l.sku.clone(),
                from,
                until: end,
                daily,
                amount,
            });
        }
        let retention_end = end
            .checked_add(u64::from(c.retention_days) * DAY)
            .ok_or(BLOCK)?;
        if end > self.delivery || grace_end > end || retention_end > 253_402_300_799 {
            return Err(BLOCK);
        }
        Ok(ServiceStatus {
            order: 0,
            periods,
            status: AccessState::Inactive,
            current_sku: None,
            trial_end,
            grace_end,
            end,
            retention_end,
            base,
            meter_rate: c.meter_sku.as_deref().map(rate).transpose()?,
            unbilled: 0,
            sealed: vec![],
            canceled: false,
            disputed: false,
            archived: false,
            renewal_consent: c.auto_renew,
            obligation: String::new(),
            paid: false,
            refunded: false,
        })
    }
}

impl Workspace {
    // verus-boundary 68580784c1c524e09d654662d08f1a9bd650a14ce220f49a94138eb7a70a1229 Use the immutable signed order and version. A reference in a posted journal must uniquely name this cycle, currency, value and month. Disclose access and refund flags only, never journal details.
    pub(in crate::blueprint) fn service_status(
        &self,
        order: i64,
        at: u64,
    ) -> Outcome<ServiceStatus> {
        use chrono::Datelike;
        let signed = self
            .sales
            .orders
            .iter()
            .find(|o| o.revision == order)
            .ok_or(BLOCK)?;
        let q = self
            .sales
            .quotes
            .iter()
            .find(|q| q.revision == signed.quote)
            .ok_or(BLOCK)?;
        let c = q.terms.subscription.as_ref().ok_or(BLOCK)?;
        let card = self
            .sales
            .catalogs
            .iter()
            .find(|x| x.revision == q.terms.catalog)
            .ok_or(BLOCK)?;
        let mut view = q.terms.cycle(card)?;
        if view.base != q.total || signed.at >= c.start {
            return Err(BLOCK);
        }
        view.order = order;
        view.obligation = format!("subscription-{order}");
        let start = chrono::DateTime::from_timestamp(view.trial_end as i64, 0).ok_or(BLOCK)?;
        let mut found = false;
        let mut uncertain = false;
        for j in self
            .journals
            .iter()
            .filter(|j| j.year == start.year() as u32)
        {
            for v in j.active_entries() {
                let JournalEvent::Sale {
                    currency,
                    gross,
                    discount,
                    obligation,
                    ..
                } = &v.input.entry
                else {
                    continue;
                };
                if obligation != &view.obligation {
                    continue;
                }
                let d = j.schedule(v.id())?;
                uncertain |= found
                    || v.prepared.revision <= order
                    || *currency != q.currency
                    || d.currency != q.currency
                    || *discount != 0
                    || *gross != q.total
                    || d.net != view.base
                    || d.tax != 0
                    || v.input.month != start.month();
                found = true;
                view.paid = d.cash.checked_add(d.returned) == Some(view.base)
                    && d.receivable == 0
                    && d.bad_debt == 0
                    && d.returned < view.base;
                view.refunded = d.returned > 0;
                uncertain |= d.returned >= view.base || d.bad_debt > 0;
            }
        }
        for e in self.services.iter().filter(|e| e.order == order) {
            match &e.step {
                ServiceStep::Usage { .. } => {
                    view.unbilled = policy::accepted_minor(
                        9_007_199_254_740_991,
                        view.unbilled,
                        e.amount,
                        false,
                    )
                    .ok_or(BLOCK)?
                }
                ServiceStep::Seal => {
                    if e.amount != view.unbilled {
                        return Err(BLOCK);
                    }
                    view.sealed.push(e.revision);
                    view.unbilled = 0;
                }
                ServiceStep::Dispute { .. } => view.disputed = true,
                ServiceStep::Resolve { .. } => view.disputed = false,
                ServiceStep::Cancel { .. } => {
                    view.canceled = true;
                    view.renewal_consent = false;
                }
                ServiceStep::Archive { .. } => view.archived = true,
            }
        }
        view.paid &= !uncertain;
        let current = self.sales.current_order(order).is_some();
        view.status = match policy::service_access(
            current,
            uncertain || view.disputed,
            view.paid,
            at,
            [c.start, view.trial_end, view.grace_end, view.end],
        ) {
            1 => AccessState::Upcoming,
            2 => AccessState::Trial,
            3 => AccessState::Grace,
            4 => AccessState::Active,
            5 => AccessState::Suspended,
            6 => AccessState::Ended,
            7 => AccessState::Review,
            _ => AccessState::Inactive,
        };
        if matches!(view.status, AccessState::Active | AccessState::Grace) {
            view.current_sku = view
                .periods
                .iter()
                .find(|p| p.from <= at && at < p.until)
                .map(|p| p.sku.clone());
        }
        Ok(view)
    }

    // verus-boundary 51bfa57b73e256ae9ed7439be510f43d2f7ed83acd7d1b91a2ae812b557f8dec Enumerate only signed subscription orders for the current tenant without serializing the underlying accounting record.
    pub(in crate::blueprint) fn service_views(&self, at: u64) -> Option<Vec<ServiceStatus>> {
        self.sales
            .orders
            .iter()
            .filter(|o| {
                self.sales
                    .quotes
                    .iter()
                    .any(|q| q.revision == o.quote && q.terms.subscription.is_some())
            })
            .map(|o| self.service_status(o.revision, at).ok())
            .collect()
    }

    // verus-boundary c24942e8b258b7c1e5604c3833bc0f05d4bc8a98fd301ea00c46e28c46fb2f38 Preserve event IDs across all batches of an order. Late readings after close enter the next batch. A cancellation disables renewal only; dispute resolution is independent.
    pub(super) fn service_step(
        &mut self,
        order: i64,
        step: ServiceStep,
        actor: &str,
        revision: i64,
        at: u64,
    ) -> Outcome<()> {
        let v = self.service_status(order, at)?;
        let mut amount = 0;
        if v.archived {
            return Err(BLOCK);
        }
        match &step {
            ServiceStep::Usage {
                event,
                occurred,
                units,
                evidence,
            } => {
                let duplicate = self.services.iter().any(|e| {
                    e.order == order
                        && matches!(&e.step,ServiceStep::Usage{event:id,..} if id==event)
                });
                if v.disputed
                    || v.status == AccessState::Inactive
                    || v.status == AccessState::Review
                    || !identifier(event)
                    || !label(evidence)
                    || !policy::usage_event(*occurred, at, v.trial_end, v.end, *units, duplicate)
                {
                    return Err(BLOCK);
                }
                amount = policy::price_round(u64::from(*units), v.meter_rate.ok_or(BLOCK)?, 1)
                    .ok_or(BLOCK)?;
                policy::accepted_minor(9_007_199_254_740_991, v.unbilled, amount, false)
                    .ok_or(BLOCK)?;
            }
            ServiceStep::Seal => {
                if at < v.end || v.disputed || (!v.sealed.is_empty() && v.unbilled == 0) {
                    return Err(BLOCK);
                }
                amount = v.unbilled;
            }
            ServiceStep::Dispute { evidence } => {
                if v.disputed || !label(evidence) {
                    return Err(BLOCK);
                }
            }
            ServiceStep::Resolve { evidence } => {
                if !v.disputed
                    || !label(evidence)
                    || self
                        .services
                        .iter()
                        .rev()
                        .find(|e| e.order == order && matches!(e.step, ServiceStep::Dispute { .. }))
                        .is_none_or(|e| e.actor == actor)
                {
                    return Err(BLOCK);
                }
            }
            ServiceStep::Cancel { evidence } => {
                if v.canceled || at >= v.end || !label(evidence) {
                    return Err(BLOCK);
                }
            }
            ServiceStep::Archive { export, retention } => {
                if at < v.end
                    || v.disputed
                    || v.unbilled > 0
                    || v.sealed.is_empty()
                    || !label(export)
                    || !label(retention)
                {
                    return Err(BLOCK);
                }
            }
        }
        self.services.push(ServiceEvent {
            order,
            step,
            actor: actor.into(),
            at,
            revision,
            amount,
        });
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/blueprint_subscription.rs"]
mod tests;

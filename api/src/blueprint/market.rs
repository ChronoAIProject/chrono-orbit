//! Tenant-scoped customer sources. No addresses, provider credentials or outbound transport.
use super::{
    model::{identifier, label},
    policy, Failure, Outcome, Receipt, Workspace,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use utoipa::ToSchema;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Purpose {
    Marketing,
    Service,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MessageState {
    Queued,
    Suppressed,
    Simulated,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LeadStage {
    Nurture = 0,
    Qualified = 1,
    Handoff = 2,
    Lost = 3,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum MarketAction {
    Capture {
        customer: String,
        instance: String,
        segment: String,
        evidence: String,
        campaign: Option<String>,
        owner: String,
        due: u64,
    },
    Separate {
        customer: String,
        instance: String,
        target: String,
        evidence: String,
        owner: String,
        due: u64,
    },
    Consent {
        customer: String,
        purpose: Purpose,
        channel: String,
        evidence: String,
        until: Option<u64>,
    },
    Queue {
        customer: String,
        purpose: Purpose,
        channel: String,
    },
    Simulate {
        customer: String,
        queued: i64,
    },
    Advance {
        customer: String,
        stage: LeadStage,
        evidence: String,
        owner: String,
        due: u64,
    },
    Measure {
        from: u64,
        until: u64,
    },
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct MarketStamp {
    revision: i64,
    actor: String,
    at: u64,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct Acquisition {
    stamp: MarketStamp,
    instance: String,
    version: i64,
    customer: String,
    segment: String,
    owner: String,
    due: u64,
    campaign: Option<String>,
    evidence: String,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct ConsentRecord {
    stamp: MarketStamp,
    purpose: Purpose,
    channel: String,
    evidence: String,
    until: Option<u64>,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct Outreach {
    stamp: MarketStamp,
    purpose: Purpose,
    channel: String,
    permission: i64,
    status: MessageState,
    decision: Option<MarketStamp>,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct LeadStep {
    stamp: MarketStamp,
    stage: LeadStage,
    owner: String,
    due: u64,
    evidence: String,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct Customer {
    key: String,
    sources: Vec<Acquisition>,
    steps: Vec<LeadStep>,
    permissions: Vec<ConsentRecord>,
    messages: Vec<Outreach>,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct Separation {
    stamp: MarketStamp,
    customer: String,
    instance: String,
    target: String,
    evidence: String,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreditShare {
    customer: String,
    qualification: i64,
    campaign: Option<String>,
    basis_points: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Funnel {
    stamp: MarketStamp,
    from: u64,
    until: u64,
    cohort: Vec<String>,
    converted: u32,
    conversion_bps: Option<u32>,
    credits: Vec<CreditShare>,
}
#[derive(Default, Clone, Debug, Deserialize, Serialize, ToSchema)]
pub struct MarketBook {
    customers: Vec<Customer>,
    corrections: Vec<Separation>,
    reports: Vec<Funnel>,
}

const INVALID: Failure = Failure::Conflict("market_conflict");
const BLOCKED: Failure = Failure::Conflict("market_permission");

impl Customer {
    // verus-boundary 19b519590b8cf206fb9138fd97c75388278b6c6605bc51ed4ac91c4bd121099a Builds a new source chain without copying any permission or queued work, retaining the initial assignment.
    fn start(key: String, source: Acquisition, first: LeadStep) -> Self {
        Self {
            key,
            sources: vec![source],
            steps: vec![first],
            permissions: vec![],
            messages: vec![],
        }
    }
    // verus-boundary 96a7b861115ee56b563c3325b4e7a605d6080d89f25be146256d52a718c74056 Projects the exact latest channel and purpose and the queued consent revision to contact_authorized.
    fn permission(
        &self,
        channel: &str,
        purpose: Purpose,
        queued: Option<i64>,
        now: u64,
    ) -> Outcome<i64> {
        let p = self
            .permissions
            .iter()
            .rev()
            .find(|p| p.channel == channel && p.purpose == purpose)
            .ok_or(BLOCKED)?;
        let rev = p.stamp.revision;
        if !policy::contact_authorized(
            p.until.is_some(),
            self.steps
                .last()
                .is_some_and(|s| s.stage != LeadStage::Lost)
                || purpose == Purpose::Service,
            now,
            p.until.unwrap_or(0),
            queued.unwrap_or(rev),
            rev,
        ) {
            return Err(BLOCKED);
        }
        Ok(rev)
    }
    // verus-boundary 971b442505ce2e253cf00a3e2cd08f0d58ffa8251b08858bfefe204975d2cd92 Marks affected pending messages with the exact withdrawal or reassignment revision, without rewriting any previous simulation.
    fn suppress(&mut self, stamp: &MarketStamp, scope: Option<(&str, Purpose)>) {
        for m in &mut self.messages {
            if m.status == MessageState::Queued
                && scope
                    .is_none_or(|(channel, purpose)| m.channel == channel && m.purpose == purpose)
            {
                m.status = MessageState::Suppressed;
                m.decision = Some(stamp.clone())
            }
        }
    }
}

impl MarketBook {
    // verus-boundary 3d2aead2c9304a3753958ac2a1a0ea982bd3a06007fe5b610343a73ab85524e1 Looks up an exact customer reference only inside the authenticated workspace.
    fn customer(&mut self, key: &str) -> Outcome<&mut Customer> {
        self.customers
            .iter_mut()
            .find(|c| c.key == key)
            .ok_or(Failure::Missing)
    }
    // verus-boundary a24500d28db5ca8b2b8d2bf76e49b90d37b7106a0c815b6f37db60145adc10e9 Collects distinct source campaigns up to first qualification in the fixed cohort and assigns any rounding residual to unknown.
    fn measure(&self, stamp: MarketStamp, from: u64, until: u64) -> Outcome<Funnel> {
        if !policy::funnel_window(from, from, until, stamp.at) {
            return Err(INVALID);
        }
        let mut cohort = vec![];
        let mut credits = vec![];
        let mut converted = 0;
        for c in &self.customers {
            let first = c.steps.first().ok_or(Failure::Unavailable)?;
            if !policy::funnel_window(from, first.stamp.at, until, stamp.at) {
                continue;
            }
            cohort.push(c.key.clone());
            let Some(step) = c.steps.iter().find(|s| {
                s.stage == LeadStage::Qualified
                    && policy::funnel_window(from, s.stamp.at, until, stamp.at)
            }) else {
                continue;
            };
            converted += 1;
            let mut channels = c
                .sources
                .iter()
                .filter(|s| s.stamp.revision <= step.stamp.revision)
                .map(|s| s.campaign.clone())
                .collect::<BTreeSet<_>>();
            if channels.is_empty() {
                channels.insert(None);
            }
            let (share, rest) =
                policy::campaign_share(channels.len().try_into().map_err(|_| Failure::Capacity)?)
                    .ok_or(INVALID)?;
            let credit = |campaign, basis_points| CreditShare {
                customer: c.key.clone(),
                qualification: step.stamp.revision,
                campaign,
                basis_points,
            };
            for campaign in channels {
                credits.push(credit(campaign, share))
            }
            if rest != 0 {
                credits.push(credit(None, rest))
            }
        }
        let conversion_bps = policy::conversion_bps(
            converted,
            cohort.len().try_into().map_err(|_| Failure::Capacity)?,
        );
        Ok(Funnel {
            stamp,
            from,
            until,
            cohort,
            converted,
            conversion_bps,
            credits,
        })
    }
}

impl Workspace {
    // verus-boundary caa79b73a055e15914138bdad9ddec1523fb3d985d1d56ad2d0d3b1936dd9cb3 Resolves source instances, current stamps and scoped permissions inside the tenant revision write. Simulate records only an internal result.
    pub(super) fn market_change(
        &mut self,
        actor: &str,
        action: MarketAction,
        receipt: &mut Receipt,
        at: u64,
    ) -> Outcome<()> {
        use MarketAction::*;
        let stamp = MarketStamp {
            actor: actor.into(),
            at,
            revision: receipt.revision,
        };
        let book = &mut self.market;
        match action {
            Capture {
                customer,
                instance,
                segment,
                evidence,
                campaign,
                owner,
                due,
            } => {
                let row = self
                    .instances
                    .iter()
                    .find(|v| v.id == instance)
                    .ok_or(Failure::Missing)?;
                let unused = !book
                    .customers
                    .iter()
                    .any(|c| c.sources.iter().any(|s| s.instance == instance));
                if !policy::capture_source(
                    !self.templates.paused.contains(&instance),
                    unused,
                    identifier(&customer) && identifier(&owner),
                    label(&segment)
                        && label(&evidence)
                        && campaign.as_ref().is_none_or(|k| identifier(k)),
                    due,
                    at,
                ) {
                    return Err(INVALID);
                }
                receipt.instance = Some(instance.clone());
                receipt.version = row.version;
                let source = Acquisition {
                    stamp: stamp.clone(),
                    instance,
                    version: row.version,
                    customer: customer.clone(),
                    segment,
                    owner: owner.clone(),
                    due,
                    campaign,
                    evidence: evidence.clone(),
                };
                if let Some(c) = book.customers.iter_mut().find(|c| c.key == customer) {
                    c.sources.push(source)
                } else {
                    book.customers.push(Customer::start(
                        customer,
                        source,
                        LeadStep {
                            stamp,
                            stage: LeadStage::Nurture,
                            owner,
                            due,
                            evidence,
                        },
                    ))
                }
            }
            Separate {
                customer,
                instance,
                target,
                evidence,
                owner,
                due,
            } => {
                let fresh = !book.customers.iter().any(|c| c.key == target);
                let c = book.customer(&customer)?;
                let index = c
                    .sources
                    .iter()
                    .position(|s| s.instance == instance)
                    .ok_or(Failure::Missing)?;
                if !policy::separate_source(
                    c.sources.len(),
                    fresh,
                    label(&evidence),
                    identifier(&target)
                        && identifier(&owner)
                        && due > at
                        && due <= 9_007_199_254_740_991,
                ) {
                    return Err(INVALID);
                }
                let source = c.sources.remove(index);
                c.suppress(&stamp, None);
                // Consent attached to the old grouping cannot be attributed to either side.
                let mut seen = BTreeSet::new();
                let mut withdrawals = vec![];
                for p in c.permissions.iter().rev() {
                    if seen.insert((p.purpose, &p.channel)) && p.until.is_some_and(|end| end > at) {
                        withdrawals.push(ConsentRecord {
                            stamp: stamp.clone(),
                            purpose: p.purpose,
                            channel: p.channel.clone(),
                            evidence: evidence.clone(),
                            until: None,
                        });
                    }
                }
                c.permissions.extend(withdrawals);
                book.corrections.push(Separation {
                    stamp: stamp.clone(),
                    customer,
                    instance,
                    target: target.clone(),
                    evidence: evidence.clone(),
                });
                book.customers.push(Customer::start(
                    target,
                    source,
                    LeadStep {
                        stamp,
                        stage: LeadStage::Nurture,
                        owner,
                        due,
                        evidence,
                    },
                ))
            }
            Consent {
                customer,
                purpose,
                channel,
                evidence,
                until,
            } => {
                if !identifier(&channel)
                    || !label(&evidence)
                    || until.is_some_and(|end| end <= at || end > 9_007_199_254_740_991)
                {
                    return Err(INVALID);
                }
                let c = book.customer(&customer)?;
                c.suppress(&stamp, Some((&channel, purpose)));
                c.permissions.push(ConsentRecord {
                    stamp,
                    purpose,
                    channel,
                    evidence,
                    until,
                })
            }
            Queue {
                customer,
                purpose,
                channel,
            } => {
                let c = book.customer(&customer)?;
                let permission = c.permission(&channel, purpose, None, at)?;
                c.messages.push(Outreach {
                    stamp,
                    purpose,
                    channel,
                    permission,
                    status: MessageState::Queued,
                    decision: None,
                })
            }
            Simulate { customer, queued } => {
                let c = book.customer(&customer)?;
                let i = c
                    .messages
                    .iter()
                    .position(|m| m.stamp.revision == queued)
                    .ok_or(Failure::Missing)?;
                let m = &c.messages[i];
                if m.status != MessageState::Queued {
                    return Err(BLOCKED);
                }
                c.permission(&m.channel, m.purpose, Some(m.permission), at)?;
                c.messages[i].status = MessageState::Simulated;
                c.messages[i].decision = Some(stamp)
            }
            Advance {
                customer,
                stage,
                evidence,
                owner,
                due,
            } => {
                let c = book.customer(&customer)?;
                let last = c.steps.last().ok_or(Failure::Unavailable)?;
                if !policy::opportunity_step(
                    last.stage as u8,
                    stage as u8,
                    label(&evidence),
                    identifier(&owner),
                    last.owner != owner,
                    due,
                    at,
                ) {
                    return Err(INVALID);
                }
                if stage == LeadStage::Lost {
                    for m in &mut c.messages {
                        if m.status == MessageState::Queued && m.purpose == Purpose::Marketing {
                            m.status = MessageState::Suppressed;
                            m.decision = Some(stamp.clone())
                        }
                    }
                }
                c.steps.push(LeadStep {
                    stamp,
                    stage,
                    owner,
                    due,
                    evidence,
                })
            }
            Measure { from, until } => book.reports.push(book.measure(stamp, from, until)?),
        }
        Ok(())
    }
}

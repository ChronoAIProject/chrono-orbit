//! Company-bound offers. Public trust anchors come from deployment, never from a proposal.
use super::*;
#[path = "consulting.rs"]
mod consulting;
#[cfg(test)]
pub(crate) use consulting::ENGAGEMENT_AT as PROJECT_TEST_TIME;
pub(super) use consulting::*;
#[path = "delivery.rs"]
mod delivery;
#[path = "subscription.rs"]
mod subscription;
#[path = "support.rs"]
mod support;
use base64::{engine::general_purpose::STANDARD, Engine as _};
pub(super) use delivery::*;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
pub(super) use subscription::*;
pub(super) use support::*;
use utoipa::ToSchema;

const INVALID: Failure = Failure::Conflict("offer_conflict");
const SIGNATURE: Failure = Failure::Conflict("external_signatures_required");
const REVIEW: Failure = Failure::Conflict("quote_review_required");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Mandate {
    issuer: String,
    organization: String,
    party: String,
    subject: String,
    public_key: String,
    #[serde(default)]
    support_reader: Option<String>,
    start: u64,
    until: u64,
}
pub(crate) struct Signatories(Vec<Mandate>);
impl Signatories {
    // verus-boundary b623b06647295444274de1c7eed58dfe9b69b77a247949cf8b173f7968c77b05 Decodes only deployment-provided public keys. Invalid entries fail startup and an empty set disables execution.
    pub(crate) fn read(env: &crate::Settings) -> Result<Self, Box<dyn std::error::Error>> {
        let rows: Vec<Mandate> = env
            .get("ORBIT_CONTRACT_SIGNERS")
            .map(|s| serde_json::from_str(s))
            .transpose()?
            .unwrap_or_default();
        for row in &rows {
            if !label(&row.issuer)
                || !label(&row.organization)
                || !label(&row.party)
                || !label(&row.subject)
                || row.support_reader.as_deref().is_some_and(|s| !label(s))
                || row.start >= row.until
                || STANDARD.decode(&row.public_key)?.len() != 32
            {
                return Err("invalid contract signatory".into());
            }
        }
        Ok(Self(rows))
    }
    // verus-boundary 99d4d72e2065180453d887ec64ef3a5c0c6b209ff28ee80cdb185f8c7c84a6ff Binds the authenticated issuer and company to the counterparty and verifies Ed25519 over exactly the UTF-8 payload displayed by Orbit.
    fn check(
        &self,
        ledger: &Ledger<'_>,
        party: &str,
        subject: &str,
        payload: &str,
        signature: String,
        at: u64,
    ) -> Outcome<SignatureProof> {
        let mut grants = self.0.iter().filter(|g| {
            g.issuer == ledger.issuer
                && g.organization == ledger.organization
                && g.party == party
                && g.subject == subject
                && g.start <= at
                && at < g.until
        });
        let grant = grants.next().ok_or(SIGNATURE)?;
        if grants.next().is_some() {
            return Err(SIGNATURE);
        }
        let key = STANDARD.decode(&grant.public_key).map_err(|_| SIGNATURE)?;
        UnparsedPublicKey::new(&ED25519, key)
            .verify(
                payload.as_bytes(),
                &STANDARD.decode(&signature).map_err(|_| SIGNATURE)?,
            )
            .map_err(|_| SIGNATURE)?;
        Ok(SignatureProof {
            subject: subject.into(),
            public_key: grant.public_key.clone(),
            signature,
            start: grant.start,
            until: grant.until,
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignatureProof {
    subject: String,
    public_key: String,
    signature: String,
    start: u64,
    until: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
pub struct SalesBook {
    catalogs: Vec<RateCard>,
    quotes: Vec<QuoteRecord>,
    orders: Vec<OrderRecord>,
    work: BTreeMap<String, i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RateCard {
    revision: i64,
    actor: String,
    currency: String,
    source: String,
    rates: Vec<ProductRate>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductRate {
    sku: String,
    unit: String,
    price: u32,
    floor: u32,
    tax_bps: u32,
    discount_limit_bps: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChargeMode {
    Once,
    Recurring,
    Metered,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuoteLine {
    sku: String,
    mode: ChargeMode,
    quantity: u32,
    periods: u32,
    discount_bps: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct LinePrice {
    gross: u64,
    discount: u64,
    net: u64,
    tax: u64,
    total: u64,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum QuoteKind {
    Initial,
    Amend,
    Pause,
    Terminate,
    Renew,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuoteTerms {
    agreement: String,
    replaces: Option<i64>,
    kind: QuoteKind,
    catalog: i64,
    policy: i64,
    customer: String,
    seller_signer: String,
    buyer_signer: String,
    scope: String,
    obligation: String,
    capacity: String,
    delivery: u64,
    expires: u64,
    lines: Vec<QuoteLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    deliverables: Vec<MilestoneItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    subscription: Option<CycleTerms>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QuoteRecord {
    revision: i64,
    actor: String,
    at: u64,
    terms: QuoteTerms,
    currency: String,
    amounts: Vec<LinePrice>,
    total: u64,
    elevated: bool,
    basis: Option<i64>,
    run: String,
    payload: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrderRecord {
    revision: i64,
    quote: i64,
    actor: String,
    at: u64,
    seller: SignatureProof,
    buyer: SignatureProof,
    affected_tickets: Vec<String>,
    affected_runs: Vec<String>,
}
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SalesCommand {
    expected_revision: i64,
    action: SalesAction,
}
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum SalesAction {
    Publish {
        currency: String,
        source: String,
        rates: Vec<ProductRate>,
    },
    Propose {
        terms: Box<QuoteTerms>,
    },
    Subscription {
        order: i64,
        step: ServiceStep,
    },
    Deliver {
        order: i64,
        step: DeliveryStep,
    },
    Assign {
        order: i64,
        workflow: i64,
    },
    Execute {
        quote: i64,
        seller: String,
        buyer: String,
    },
}

impl ProductRate {
    // verus-boundary c540bcd6a0d49349168c4b817a9c33921ff096356b456f68cf29b7d70b140b58 Calculates the line in minor units by rate_terms, checked price_round at each price boundary and priced_total after discount and tax.
    fn price(&self, line: &QuoteLine) -> Outcome<LinePrice> {
        if !policy::rate_terms(
            line.quantity,
            line.periods,
            line.mode == ChargeMode::Recurring,
            line.discount_bps,
            self.tax_bps,
            self.floor,
            self.price,
        ) {
            return Err(INVALID);
        }
        let units = u64::from(line.quantity) * u64::from(line.periods);
        let gross = policy::price_round(units, self.price, 1).ok_or(INVALID)?;
        let floor = policy::price_round(units, self.floor, 1).ok_or(INVALID)?;
        let discount = policy::price_round(gross, line.discount_bps, 10000).ok_or(INVALID)?;
        let net = gross.checked_sub(discount).ok_or(INVALID)?;
        let tax = policy::price_round(net, self.tax_bps, 10000).ok_or(INVALID)?;
        let total = policy::priced_total(gross, discount, tax, floor).ok_or(INVALID)?;
        Ok(LinePrice {
            gross,
            discount,
            net,
            tax,
            total,
        })
    }
}
impl SalesBook {
    // verus-boundary 8d67205375d92afc13f013e612535e965dbd9990cf146e6d9e87522ae73a015f Return the exact signed order and terms only when no signed successor replaced this agreement.
    fn current_order(&self, order: i64) -> Option<(&OrderRecord, &QuoteRecord)> {
        let signed = self.orders.iter().find(|o| o.revision == order)?;
        let q = self.quotes.iter().find(|q| q.revision == signed.quote)?;
        let current = !self.quotes.iter().any(|next| {
            next.basis == Some(order) && self.orders.iter().any(|o| o.quote == next.revision)
        });
        current.then_some((signed, q))
    }
    // verus-boundary e75bc54b1a50bb276a839c0661893d07a5c0af5f09969bbe196f36d1ca604bf6 Require the current agreement and a live delivery window for new work.
    fn active_order(&self, order: i64, at: u64) -> Option<&QuoteRecord> {
        let (signed, q) = self.current_order(order)?;
        policy::obligation_live(
            true,
            !matches!(q.terms.kind, QuoteKind::Pause | QuoteKind::Terminate),
            signed.at,
            q.terms.delivery,
            at,
        )
        .then_some(q)
    }
    // verus-boundary 0c72758de7862505eeb8024155cd9649e3e8f3a7078a95e5c82c540a3e35d136 A run is bound only by the persisted assignment, never by user-controlled text in the workflow.
    pub(super) fn dispatch_current(&self, run: &str, at: u64) -> bool {
        self.work
            .get(run)
            .is_none_or(|order| self.active_order(*order, at).is_some())
    }
    // verus-boundary 2428851be6e61f722dbe6b69d712b71b32236716a3b01a5027729c289306cc09 Enforces one unambiguous rate per SKU in a currency before appending the immutable catalog version.
    fn publish(
        &mut self,
        revision: i64,
        author: &str,
        currency: String,
        source: String,
        rates: Vec<ProductRate>,
    ) -> Outcome<()> {
        let mut seen = BTreeSet::new();
        if !policy::currency_code(
            currency.len(),
            currency.bytes().all(|b| b.is_ascii_uppercase()),
        ) || !label(&source)
            || rates.is_empty()
            || rates.len() > 100
            || !rates.iter().all(|r| {
                identifier(&r.sku)
                    && label(&r.unit)
                    && seen.insert(&r.sku)
                    && policy::rate_terms(
                        1,
                        1,
                        false,
                        r.discount_limit_bps,
                        r.tax_bps,
                        r.floor,
                        r.price,
                    )
            })
        {
            return Err(INVALID);
        }
        self.catalogs.push(RateCard {
            revision,
            actor: author.into(),
            currency,
            source,
            rates,
        });
        Ok(())
    }
    // verus-boundary c87d86fbdb67db1f6d5eccd4b30cd9882dbaee3c9ba1de4b92927ff51a07a689 Resolve the last signed terms separately from the last proposed terms. A pending amendment never alters previously signed obligations.
    fn basis(&self, t: &QuoteTerms) -> Outcome<Option<i64>> {
        let last = self
            .quotes
            .iter()
            .rev()
            .find(|q| q.terms.agreement == t.agreement);
        let signed = self.orders.iter().rev().find_map(|o| {
            self.quotes
                .iter()
                .find(|q| q.revision == o.quote && q.terms.agreement == t.agreement)
                .map(|q| (o, q))
        });
        let prior = signed.map(|(_, q)| q.terms.kind);
        if !policy::offer_chain(
            last.map(|q| q.revision) == t.replaces,
            last.is_none_or(|q| q.terms.customer == t.customer),
            prior == Some(QuoteKind::Terminate),
            t.kind == QuoteKind::Initial,
            signed.is_some(),
            prior == Some(QuoteKind::Pause),
            matches!(t.kind, QuoteKind::Renew | QuoteKind::Terminate),
        ) {
            return Err(INVALID);
        }
        Ok(signed.map(|(o, _)| o.revision))
    }
}

impl Workspace {
    // verus-boundary 29d695485362a07f716a199ba5fe919fa76c16cd8c26d42e4bd9102d891e5056 Resolve catalog, party, prior obligations and decision version from this one tenant. The server fixes the exact terms and starts its own decision run in the same CAS.
    fn propose(
        &mut self,
        db: &Ledger<'_>,
        terms: QuoteTerms,
        r: &mut Receipt,
        at: u64,
    ) -> Outcome<()> {
        let card = self
            .sales
            .catalogs
            .last()
            .filter(|c| c.revision == terms.catalog)
            .ok_or(INVALID)?;
        let basis = self.sales.basis(&terms)?;
        terms.check_milestones()?;
        if !identifier(&terms.agreement)
            || !label(&terms.customer)
            || terms.customer == db.organization
            || !label(&terms.seller_signer)
            || !label(&terms.buyer_signer)
            || terms.seller_signer == terms.buyer_signer
            || ![&terms.scope, &terms.obligation, &terms.capacity]
                .iter()
                .all(|s| label(s))
            || terms.expires <= at
            || terms.delivery < terms.expires
            || terms.delivery > 253_402_300_799
            || terms.lines.len() > 100
            || terms.lines.is_empty()
                != matches!(terms.kind, QuoteKind::Pause | QuoteKind::Terminate)
        {
            return Err(INVALID);
        }
        let mut amounts = vec![];
        let mut total = 0u64;
        let mut elevated = terms.replaces.is_some();
        for line in &terms.lines {
            let rate = card
                .rates
                .iter()
                .find(|x| x.sku == line.sku)
                .ok_or(INVALID)?;
            elevated |= line.discount_bps > rate.discount_limit_bps;
            let price = rate.price(line)?;
            total = total
                .checked_add(price.total)
                .filter(|x| policy::safe_minor(*x))
                .ok_or(INVALID)?;
            amounts.push(price);
        }
        if terms.subscription.is_some() {
            terms.cycle(card)?;
        }
        let version = self
            .workflows
            .versions
            .iter()
            .find(|v| v.published && v.revision == terms.policy)
            .ok_or(REVIEW)?;
        let graph = &version.graph;
        let Action::Decision { table, .. } = &graph.node(&graph.entry)?.action else {
            return Err(REVIEW);
        };
        if table.action != "quote"
            || !graph
                .nodes
                .iter()
                .all(|n| matches!(&n.action, Action::Decision { .. } | Action::Exit { .. }))
        {
            return Err(REVIEW);
        }
        let revision = r.revision;
        let payload = serde_json::to_string(&(
            "orbit.sales.v1",
            db.issuer,
            db.organization,
            db.author,
            revision,
            at,
            &terms,
            card,
            &amounts,
            total,
            basis,
        ))
        .map_err(|_| Failure::Unavailable)?;
        let hash = ring::digest::digest(&ring::digest::SHA256, payload.as_bytes());
        let input = FlowInput {
            amount_minor: total,
            values: BTreeMap::from([("brief".into(), STANDARD.encode(hash.as_ref()))]),
            facts: BTreeMap::from([(
                "risk".into(),
                Some(if elevated {
                    "review".into()
                } else {
                    "normal".into()
                }),
            )]),
        };
        self.workflows.change(
            db.author,
            FlowAction::Start {
                version: terms.policy,
                trigger: Trigger::Manual,
                key: format!("offer-{revision}"),
                sequence: None,
                input,
            },
            r,
            at,
        )?;
        let run = r.instance.clone().ok_or(Failure::Unavailable)?;
        self.sales.quotes.push(QuoteRecord {
            revision,
            actor: db.author.into(),
            at,
            terms,
            currency: card.currency.clone(),
            amounts,
            total,
            elevated,
            basis,
            run,
            payload,
        });
        r.version = revision;
        Ok(())
    }

    // verus-boundary b1d99b46775b6e5b04843c8390ba0f2007c146c2f83c55cbf57037f16eccead1 Confirm the exact latest quote using fresh control and decision checks, two independent trusted keys, and immutable previous orders. Guild ticket references are derived only from server receipts.
    fn execute_order(
        &mut self,
        db: &Ledger<'_>,
        trust: &Signatories,
        quote: i64,
        signatures: (String, String),
        r: &mut Receipt,
        at: u64,
    ) -> Outcome<()> {
        let q = self
            .sales
            .quotes
            .iter()
            .find(|q| q.revision == quote)
            .ok_or(INVALID)?;
        let t = &q.terms;
        let latest = self
            .sales
            .quotes
            .iter()
            .rev()
            .find(|x| x.terms.agreement == t.agreement)
            .is_some_and(|x| x.revision == quote);
        let run = self
            .workflows
            .runs
            .iter()
            .find(|x| x.id == q.run)
            .ok_or(REVIEW)?;
        let live = run.result == Some(true)
            && run.version == t.policy
            && run.author == q.actor
            && run.key == format!("offer-{quote}")
            && run.input.amount_minor == q.total
            && run.input.values.get("brief")
                == Some(&STANDARD.encode(
                    ring::digest::digest(&ring::digest::SHA256, q.payload.as_bytes()).as_ref(),
                ))
            && run
                .decisions
                .first()
                .is_some_and(|d| d.binding.action == "quote")
            && run.permitted(&self.workflows.versions, at)
            && self.send_allowed(run, at);
        let reviewed = run
            .decisions
            .first()
            .is_some_and(|d| d.answers.iter().any(|a| a.approved && a.subject != q.actor));
        if !policy::order_allowed(
            latest && !self.sales.orders.iter().any(|o| o.quote == quote),
            live,
            self.sales
                .catalogs
                .last()
                .is_some_and(|c| c.revision == t.catalog),
            q.elevated,
            reviewed,
            q.at <= at,
            at < t.expires,
        ) {
            return Err(REVIEW);
        }
        let seller = trust.check(
            db,
            db.organization,
            &t.seller_signer,
            &q.payload,
            signatures.0,
            at,
        )?;
        let buyer = trust.check(
            db,
            &t.customer,
            &t.buyer_signer,
            &q.payload,
            signatures.1,
            at,
        )?;
        if !policy::signed_order(
            seller.public_key != buyer.public_key,
            seller.subject == t.seller_signer,
            buyer.subject == t.buyer_signer,
            seller.start.max(buyer.start),
            seller.until.min(buyer.until),
            at,
        ) {
            return Err(SIGNATURE);
        }
        if let Some(prior) = q.basis {
            let (_, prev) = self.sales.current_order(prior).ok_or(INVALID)?;
            if prev.terms.subscription.is_some()
                && !matches!(t.kind, QuoteKind::Pause | QuoteKind::Terminate)
                && at < self.service_status(prior, at)?.end
            {
                return Err(INVALID);
            }
        }
        let affected_runs: Vec<_> = self
            .sales
            .work
            .iter()
            .filter(|(_, order)| Some(**order) == q.basis)
            .map(|(id, _)| id.clone())
            .collect();
        let affected = self
            .workflows
            .runs
            .iter()
            .filter(|run| affected_runs.contains(&run.id))
            .flat_map(|run| run.reports.iter().map(|p| p.ticket.clone()))
            .collect::<BTreeSet<_>>();
        self.sales.orders.push(OrderRecord {
            revision: r.revision,
            quote,
            actor: db.author.into(),
            at,
            seller,
            buyer,
            affected_tickets: affected.into_iter().collect(),
            affected_runs,
        });
        r.version = quote;
        Ok(())
    }
    // verus-boundary 435da2605cc959a9ca3ae968cf5c6b0cadf11935708d9220b8998e3b4d2d6544 Check the expected tenant revision before dispatch. No request can submit its own rate calculation, review decision or trust anchors.
    fn sales_change(
        &mut self,
        db: &Ledger<'_>,
        trust: &Signatories,
        input: SalesCommand,
        at: u64,
    ) -> Outcome<Receipt> {
        let revision =
            policy::next_revision(self.revision, input.expected_revision).ok_or(INVALID)?;
        let mut r = Receipt {
            revision,
            version: revision,
            instance: None,
        };
        match input.action {
            SalesAction::Publish {
                currency,
                source,
                rates,
            } => self
                .sales
                .publish(revision, db.author, currency, source, rates)?,
            SalesAction::Propose { terms } => self.propose(db, *terms, &mut r, at)?,
            SalesAction::Subscription { order, step } => {
                self.service_step(order, step, db.author, revision, at)?;
                r.version = order;
            }
            SalesAction::Deliver { order, step } => {
                self.deliver(db, trust, order, step, &mut r, at)?
            }
            SalesAction::Assign { order, workflow } => {
                let q = self.sales.active_order(order, at).ok_or(INVALID)?;
                if q.terms.subscription.is_some()
                    || !q.terms.deliverables.is_empty()
                    || self.sales.work.values().any(|id| *id == order)
                {
                    return Err(INVALID);
                }
                self.workflows.change(
                    db.author,
                    FlowAction::Start {
                        version: workflow,
                        trigger: Trigger::Manual,
                        key: format!("obligation-{order}"),
                        sequence: None,
                        input: FlowInput {
                            amount_minor: q.total,
                            values: BTreeMap::from([("brief".into(), q.terms.obligation.clone())]),
                            facts: BTreeMap::new(),
                        },
                    },
                    &mut r,
                    at,
                )?;
                let run = self.workflows.runs.last().ok_or(INVALID)?;
                if run.dispatch(&self.workflows.versions, at)?.is_none() {
                    return Err(INVALID);
                }
                self.sales.work.insert(run.id.clone(), order);
            }
            SalesAction::Execute {
                quote,
                seller,
                buyer,
            } => self.execute_order(db, trust, quote, (seller, buyer), &mut r, at)?,
        }
        self.revision = revision;
        Ok(r)
    }
}

/// Publish rates, issue an exact offer for decision, or verify both external signatures. Read back in getOrbitBlueprint.
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/sales",operation_id="commitOrbitSales",
 security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),
 request_body=SalesCommand,responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Manager required"),(status=404,description="Unavailable"),(status=409,description="Stale, unapproved or unsigned"),(status=422,description="Invalid command"),(status=503,description="Reconcile by original key")))]
// verus-boundary c66d4f37ae4a6dde73d42b0b5cd03dae72df9b0bfcab44bde41cd63da72c600b Authenticate once at the existing management boundary and commit using the company-scoped idempotency ledger.
pub(super) async fn sales_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let cmd = parse::<SalesCommand>(&h, &b)?;
    let db = ledger(&a, &m);
    let bytes = serde_json::to_vec(&("sales", &cmd)).map_err(|_| Failure::Unavailable)?;
    let key = request_key(&h)?;
    let new_work = match &cmd.action {
        SalesAction::Propose { terms } => {
            !matches!(terms.kind, QuoteKind::Pause | QuoteKind::Terminate)
        }
        SalesAction::Execute { .. }
        | SalesAction::Assign { .. }
        | SalesAction::Deliver {
            step: DeliveryStep::Reserve { .. } | DeliveryStep::Start { .. },
            ..
        }
        | SalesAction::Subscription {
            step: ServiceStep::Usage { .. },
            ..
        } => true,
        _ => false,
    };
    let execution = match &cmd.action {
        SalesAction::Execute { quote, .. } => Some(*quote),
        _ => None,
    };
    // Classify the signed terms on the very same version as the order write.
    db.transact_funded(
        key,
        &bytes,
        super::storage::Hold::None,
        |w| {
            if new_work
                && !execution.is_some_and(|quote| {
                    w.sales.quotes.iter().any(|q| {
                        q.revision == quote
                            && matches!(q.terms.kind, QuoteKind::Pause | QuoteKind::Terminate)
                    })
                })
            {
                super::storage::Admission::New
            } else {
                super::storage::Admission::Existing
            }
        },
        |w| w.sales_change(&db, &a.signatories, cmd, crate::identity::now()),
    )
    .await
    .map(|(r, _)| Json(r))
}

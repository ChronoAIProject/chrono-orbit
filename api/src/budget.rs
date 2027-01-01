//! One bounded, append-only book per issuer, organization and accounting month.
//! Receipts are retained with the counters in the same atomic MongoDB write.
use super::*;
use crate::{budget_policy as policy, companies::CompanyAction};
use axum::{
    extract::{Path, Query},
    http::Method,
};
use mongodb::{
    bson::{doc, Document},
    Collection,
};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};

pub(crate) struct PurchaseFunding<'a> {
    pub period: u32,
    pub currency: &'a str,
    pub scope: BudgetScope,
    pub previous: Option<&'a str>,
    pub key: &'a str,
    pub amount: i64,
}
// verus-boundary c8c7a11e150395cc2d989aac461285f834266f3662824a196fadd7fc3245d862 Resize a protected purchase hold in the caller's transaction. Closing at zero releases the old hold without posting an expense. Reuse prepare for all five monthly limits and all settlement guards.
pub(crate) async fn purchase_in_session(
    app: &App,
    m: &companies::CompanyMember,
    q: PurchaseFunding<'_>,
    session: &mut mongodb::ClientSession,
) -> Result<Vec<BudgetReceipt>> {
    use mongodb::bson;
    let id = book_key(m, q.period)?;
    let rows = app.store.db.collection::<Document>("companyBudgets");
    let mut book = rows
        .clone_with_type::<BudgetBook>()
        .find_one(doc! {"_id":&id})
        .session(&mut *session)
        .await?
        .ok_or(CONFLICT)?;
    let start = book.revision;
    if !matches!(book.receipts.first().map(|r|&r.entry.command),Some(BudgetCommand::Open{currency,..}) if currency==q.currency)
    {
        return Err(CONFLICT);
    }
    let mut entries = Vec::new();
    if let Some(key) = q.previous {
        if !key.starts_with("purchase:")
            || !book.protected_effects.contains(&key.to_string())
            || book.find(key).and_then(|r| r.scope.as_ref()) != Some(&q.scope)
        {
            return Err(CONFLICT);
        }
        book.protected_effects.retain(|v| v != key);
        entries.push(BudgetEntry {
            period: q.period,
            key: format!("release:{}", q.key),
            command: BudgetCommand::Settle {
                reservation: key.into(),
                amount: 0,
                rate: None,
            },
        });
    }
    if q.amount > 0 {
        let key = format!("purchase:{}", q.key);
        book.protected_effects.push(key.clone());
        entries.push(BudgetEntry {
            period: q.period,
            key,
            command: BudgetCommand::Reserve {
                scope: q.scope,
                amount: q.amount,
            },
        });
    }
    let mut posted = Vec::new();
    for e in entries {
        if !label(&e.key) || book.find(&e.key).is_some() {
            return Err(CONFLICT);
        }
        let line = book.prepare(&m.subject, &e)?;
        book.revision = line.revision;
        book.receipts.push(line.clone());
        posted.push(line);
    }
    let change = doc! {"$set":{"revision":book.revision,"protectedEffects":&book.protected_effects},"$push":{"receipts":{"$each":bson::serialize_to_bson(&posted).map_err(|_|UNKNOWN)?}}};
    if rows
        .update_one(doc! {"_id":id,"revision":start}, change)
        .session(session)
        .await?
        .matched_count
        != 1
    {
        return Err(CONFLICT);
    }
    Ok(posted)
}
#[cfg(test)]
tokio::task_local! {
    pub(crate) static BEFORE_POST: Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
    pub(crate) static BEFORE_GUARD: Arc<(tokio::sync::Notify, tokio::sync::Notify)>;
}

const CONFLICT: ApiError = ApiError(StatusCode::CONFLICT, "budget_conflict");
const FULL: ApiError = ApiError(StatusCode::CONFLICT, "budget_capacity");
const LIMIT: ApiError = ApiError(StatusCode::CONFLICT, "budget_limit");
const UNKNOWN: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "budget_unconfirmed");
const BAD: ApiError = ApiError(StatusCode::BAD_REQUEST, "invalid_budget");

#[derive(OpenApi)]
#[openapi(
    paths(read, write),
    components(schemas(
        BudgetRequest,
        BudgetEntry,
        BudgetCommand,
        BudgetRate,
        BudgetLimits,
        BudgetScope,
        BudgetReceipt,
        BudgetBook,
        BudgetBalance
    ))
)]
pub(crate) struct BudgetApi;

// verus-boundary 2a1406d527d7dc5485cd3c6a4f971ea3a38bd83c11dc2ab24944526db873b0a3 Mounts both accounting operations and caps the HTTP body.
pub fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/budget",
            get(read).post(write),
        )
        .layer(axum::extract::DefaultBodyLimit::max(4096))
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BudgetLimits {
    pub(crate) company: i64,
    pub(crate) department: i64,
    pub(crate) project: i64,
    pub(crate) employee: i64,
    pub(crate) root: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BudgetScope {
    pub(crate) department: String,
    pub(crate) project: String,
    pub(crate) employee: String,
    pub(crate) root: String,
}

/// Source amount in minor units, rate into this budget's minor units, and evidence month.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BudgetRate {
    currency: String,
    original: i64,
    source: String,
    period: u32,
    numerator: u32,
    denominator: u32,
}

impl BudgetRate {
    // verus-boundary 3dc1380a3b47850aca3cf54ab0f25980cfcc2af4edc0e32704cf12cc9f19079d Read the original budget currency and evidence labels. Use rate_allowed and the same journal_round as accounting.
    fn converted(&self, plan: &BudgetEntry) -> Result<i64> {
        let BudgetCommand::Open { currency, .. } = &plan.command else {
            return Err(UNKNOWN);
        };
        let valid = label(&self.source)
            && self.currency.len() == 3
            && self.currency.bytes().all(|b| b.is_ascii_uppercase());
        if !policy::rate_allowed(
            plan.period,
            self.period,
            self.original,
            valid,
            *currency != self.currency,
            self.numerator,
            self.denominator,
        ) {
            return Err(BAD);
        }
        crate::blueprint::journal_round(self.original as u64, self.numerator, self.denominator)
            .map(|n| n as i64)
            .ok_or(BAD)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum BudgetCommand {
    /// Caps apply per identifier at each layer, for the whole month.
    Open {
        currency: String,
        limits: BudgetLimits,
    },
    /// Amounts are integer minor units, never floating point.
    Reserve { scope: BudgetScope, amount: i64 },
    /// One quoted total per reservation. Never posts a charge.
    Quote {
        reservation: String,
        backend: String,
        amount: i64,
    },
    /// The key is the original metering receipt. Unpriced usage leaves funds reserved.
    Usage {
        reservation: String,
        unit: String,
        quantity: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backend: Option<String>,
    },
    /// The key is the original billing receipt. Zero closes an unused reservation.
    Settle {
        reservation: String,
        amount: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rate: Option<BudgetRate>,
    },
    /// Link the original bill and most recent valuation. Only the difference posts.
    Revalue {
        invoice: String,
        previous: String,
        rate: BudgetRate,
    },
    /// The key is the refund receipt. Reference the original settlement, never the quote.
    Refund { invoice: String, amount: i64 },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BudgetEntry {
    /// YYYYMM, scoped to this bound company.
    pub(crate) period: u32,
    /// Stable operation or source receipt identifier. Reuse it verbatim after uncertainty.
    pub(crate) key: String,
    pub(crate) command: BudgetCommand,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct BudgetRequest {
    issuer: String,
    subject: String,
    entry: BudgetEntry,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, ToSchema)]
pub(crate) struct BudgetBalance {
    pub(crate) held: i64,
    pub(crate) spent: i64,
    pub(crate) available: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BudgetReceipt {
    pub(crate) revision: i64,
    pub(crate) subject: String,
    pub(crate) entry: BudgetEntry,
    pub(crate) scope: Option<BudgetScope>,
    pub(crate) hold_delta: i64,
    pub(crate) cost_delta: i64,
    pub(crate) balance: BudgetBalance,
}

#[derive(Default, Debug, Deserialize, Serialize, ToSchema)]
pub(crate) struct BudgetBook {
    pub(crate) revision: i64,
    pub(crate) receipts: Vec<BudgetReceipt>,
    /// Reservations locked by an unresolved workflow. Does not change the monetary revision.
    #[serde(
        default,
        rename = "protectedEffects",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub(crate) protected_effects: Vec<String>,
}

#[derive(Deserialize)]
struct Period {
    period: u32,
}

// verus-boundary 1e53375f5b61262331d1fd4872365d67c5f1bbec483899174233b55d1f321d56 Decodes Unicode whitespace and control characters for reference.
fn label(s: &str) -> bool {
    policy::reference(s.len(), s.trim() == s && !s.chars().any(char::is_control))
}

impl BudgetBook {
    // verus-boundary 08c712b6cce5f6f7356a171d6626d49d2d8c24c61ca22b875684a554e958b6c9 Looks up the referenced key in the MongoDB receipt sequence.
    fn find(&self, key: &str) -> Option<&BudgetReceipt> {
        self.receipts.iter().find(|r| r.entry.key == key)
    }

    // verus-boundary 198ec09e2f92626eb98068456647f3b868bb1f58924728958bc2752f6310660d Resolve the original invoice, latest valuation and refunds from the same atomic BSON receipt sequence.
    fn invoice_state(&self, invoice: &str) -> Result<(&BudgetReceipt, &BudgetReceipt, i64, i64)> {
        use BudgetCommand::*;
        let bill = self.find(invoice).ok_or(CONFLICT)?;
        if !matches!(bill.entry.command, Settle { .. }) {
            return Err(CONFLICT);
        }
        let mut latest = bill;
        let mut gross = bill.cost_delta;
        let mut credited = 0i64;
        for r in &self.receipts {
            match &r.entry.command {
                Revalue { invoice: k, .. } if k == invoice => {
                    gross = gross.checked_add(r.cost_delta).ok_or(UNKNOWN)?;
                    latest = r;
                }
                Refund { invoice: k, .. } if k == invoice => {
                    credited = credited.checked_sub(r.cost_delta).ok_or(UNKNOWN)?
                }
                _ => {}
            }
        }
        Ok((bill, latest, gross, credited))
    }

    // verus-boundary 9b94dbff91927c3fd6ac3153c47914784353179a7ff1ecff81f0ac4a713b1ae8 Maps wire variants and linked BSON receipts into within_all, quote, usage, settle, repricing and refund inputs.
    fn deltas(&self, command: &BudgetCommand) -> Result<(BudgetScope, i64, i64)> {
        use BudgetCommand::*;
        match command {
            Open { .. } => Err(CONFLICT),
            Reserve { scope, amount } => {
                if !policy::within_all(
                    policy::positive(*amount),
                    label(&scope.department),
                    label(&scope.project),
                    label(&scope.employee),
                    label(&scope.root),
                ) {
                    return Err(BAD);
                }
                Ok((scope.clone(), *amount, 0))
            }
            Quote {
                reservation,
                backend,
                amount,
            } => {
                let hold = self.find(reservation).ok_or(CONFLICT)?;
                if !policy::quote(hold.hold_delta, label(backend), *amount) {
                    return Err(BAD);
                }
                if self.receipts.iter().any(|r| {
                    matches!(&r.entry.command, Quote{reservation:k,..}|Settle{reservation:k,..} if k==reservation)
                }) {
                    return Err(CONFLICT);
                }
                Ok((hold.scope.clone().ok_or(CONFLICT)?, 0, 0))
            }
            Usage {
                reservation,
                unit,
                quantity,
                backend,
            } => {
                let hold = self.find(reservation).ok_or(CONFLICT)?;
                if !policy::usage(
                    hold.hold_delta,
                    label(unit) && backend.as_ref().is_none_or(|s| label(s)),
                    *quantity,
                ) {
                    return Err(BAD);
                }
                Ok((hold.scope.clone().ok_or(CONFLICT)?, 0, 0))
            }
            Settle {
                reservation,
                amount,
                rate,
            } => {
                if let Some(rate) = rate {
                    if rate.converted(&self.receipts.first().ok_or(UNKNOWN)?.entry)? != *amount {
                        return Err(BAD);
                    }
                }
                let hold = self.find(reservation).ok_or(CONFLICT)?;
                let protected = self.protected_effects.contains(reservation);
                let closed = self
                    .receipts
                    .iter()
                    .any(|r| matches!(&r.entry.command,Settle{reservation:k,..} if k==reservation));
                let (h, s) = policy::settle(hold.hold_delta, *amount, closed, protected).ok_or(
                    if protected {
                        ApiError(StatusCode::CONFLICT, "budget_effect_pending")
                    } else {
                        CONFLICT
                    },
                )?;
                Ok((hold.scope.clone().ok_or(CONFLICT)?, h, s))
            }
            Revalue {
                invoice,
                previous,
                rate,
            } => {
                let (bill, latest, gross, credited) = self.invoice_state(invoice)?;
                let Settle {
                    rate: Some(original),
                    ..
                } = &bill.entry.command
                else {
                    return Err(CONFLICT);
                };
                let prior = match &latest.entry.command {
                    Revalue { rate, .. } => rate,
                    _ => original,
                };
                let next = rate.converted(&self.receipts.first().ok_or(UNKNOWN)?.entry)?;
                let current = latest.entry.key == *previous
                    && rate.currency == original.currency
                    && rate.original == original.original;
                let delta =
                    policy::repricing(gross, next, credited, current, rate.period >= prior.period)
                        .ok_or(CONFLICT)?;
                Ok((bill.scope.clone().ok_or(CONFLICT)?, 0, delta))
            }
            Refund { invoice, amount } => {
                let (bill, _, gross, credited) = self.invoice_state(invoice)?;
                let remaining = gross.checked_sub(credited).ok_or(UNKNOWN)?;
                let delta = policy::refund(remaining, *amount).ok_or(CONFLICT)?;
                Ok((bill.scope.clone().ok_or(CONFLICT)?, 0, delta))
            }
        }
    }

    // verus-boundary 49d8525614a59093362fd0093ee9d372e35858b351b9ba7e8fd45e3bd35aae6e Decodes persisted dimensions into add_line and pending, calls limits, room, post and within_all, and encodes the receipt.
    fn prepare(&self, subject: &str, entry: &BudgetEntry) -> Result<BudgetReceipt> {
        use BudgetCommand::*;
        let mut receipt = BudgetReceipt {
            revision: self.revision.checked_add(1).ok_or(UNKNOWN)?,
            subject: subject.to_owned(),
            entry: entry.clone(),
            scope: None,
            hold_delta: 0,
            cost_delta: 0,
            balance: BudgetBalance::default(),
        };
        let Some(first) = self.receipts.first() else {
            let Open {
                currency,
                limits: l,
            } = &entry.command
            else {
                return Err(CONFLICT);
            };
            if !policy::limits(
                currency.len() == 3 && currency.bytes().all(|b| b.is_ascii_uppercase()),
                l.company,
                l.department,
                l.project,
                l.employee,
                l.root,
            ) {
                return Err(BAD);
            }
            receipt.balance.available = l.company;
            return Ok(receipt);
        };
        let Open { limits, .. } = &first.entry.command else {
            return Err(UNKNOWN);
        };
        let (scope, dh, ds) = self.deltas(&entry.command)?;
        let mut totals = [(0i64, 0i64); 5];
        let mut open = 0usize;
        for r in &self.receipts {
            let Some(s) = &r.scope else { continue };
            open = policy::pending(open, r.hold_delta).ok_or(UNKNOWN)?;
            let matched = [
                true,
                scope.department == s.department,
                scope.project == s.project,
                scope.employee == s.employee,
                scope.root == s.root,
            ];
            for (same, (h, c)) in matched.into_iter().zip(&mut totals) {
                (*h, *c) =
                    policy::add_line(same, *h, *c, r.hold_delta, r.cost_delta).ok_or(UNKNOWN)?;
            }
        }
        if !policy::room(self.receipts.len(), open, dh > 0, dh < 0) {
            return Err(FULL);
        }
        let caps = [
            limits.company,
            limits.department,
            limits.project,
            limits.employee,
            limits.root,
        ];
        let postings = std::array::from_fn::<_, 5, _>(|i| {
            policy::post(caps[i], totals[i].0, totals[i].1, dh, ds)
        });
        let [a, b, c, d, e] = postings.map(|v| v.is_some());
        if !policy::within_all(a, b, c, d, e) {
            return Err(LIMIT);
        }
        let (held, spent, available) = postings[0].ok_or(LIMIT)?;
        receipt.scope = Some(scope);
        receipt.hold_delta = dh;
        receipt.cost_delta = ds;
        receipt.balance = BudgetBalance {
            held,
            spent,
            available,
        };
        Ok(receipt)
    }
}

// verus-boundary b1ff48963e261f11519f7fe89b4215aed6e64d3cbf6cca82af2b139396e3b204 Encodes the fixed BSON primary key using period and the verified tenant.
fn key(issuer: &str, org: &str, period: u32) -> Result<Document> {
    if !policy::period(period) {
        return Err(BAD);
    }
    Ok(doc! {"issuer":issuer,"organizationId":org,"period":i64::from(period)})
}

// verus-boundary 762cc71bacaffc24303314b3c5971535a274b82ac35a42574f2fe0d340e5b730 Reads the scoped BSON book with majority read concern.
async fn load(collection: &Collection<Document>, id: &Document) -> Result<BudgetBook> {
    Ok(collection
        .clone_with_type::<BudgetBook>()
        .find_one(doc! {"_id":id})
        .await?
        .unwrap_or_default())
}

// verus-boundary a258a98718118689fbba00daddffa0c581fd4eae9648863c2fd1cc372ec6308f Appends with an expected MongoDB revision and converts replay and write results to HTTP errors.
async fn apply(
    collection: &Collection<Document>,
    id: &Document,
    subject: &str,
    entry: &BudgetEntry,
    reservation: Option<(&App, &companies::CompanyMember)>,
) -> Result<BudgetReceipt> {
    if !label(&entry.key) {
        return Err(BAD);
    }
    let book = load(collection, id).await?;
    if let Some(r) = book.find(&entry.key) {
        if policy::replay(r.subject == subject, r.entry == *entry) {
            return Ok(r.clone());
        }
        return Err(CONFLICT);
    }
    let next = book.prepare(subject, entry)?;
    let update = doc! {"$inc":{"revision":1_i64},"$push":{"receipts":mongodb::bson::serialize_to_document(&next).map_err(|_|BAD)?}};
    let mut filter = doc! {"_id":id,"revision":book.revision};
    if let BudgetCommand::Settle { reservation, .. } = &entry.command {
        // Guard changes do not append money or alter the financial revision.
        // The predicate must participate in the write itself, even after a fresh read.
        filter.insert("protectedEffects", doc! {"$ne":reservation});
    }
    #[cfg(test)]
    if let Ok(gate) = BEFORE_POST.try_with(Arc::clone) {
        gate.0.notify_one();
        gate.1.notified().await;
    }
    let changed = ApiError(StatusCode::CONFLICT, "budget_changed");
    let failure = match reservation {
        Some((app, member)) if transactional(&app.store.db).await? => {
            match reserve_in_transaction(app, member, filter, update).await {
                Ok(()) => return Ok(next),
                Err(e) => e,
            }
        }
        _ => match collection
            .update_one(filter, update)
            .upsert(book.revision == 0)
            .await
        {
            Ok(w) if w.modified_count == 1 || w.upserted_id.is_some() => return Ok(next),
            Err(e) if !store::duplicate_key(&e) => UNKNOWN,
            _ => changed,
        },
    };
    let current = load(collection, id).await?;
    match current.find(&entry.key) {
        Some(r) if policy::replay(r.subject == subject, r.entry == *entry) => Ok(r.clone()),
        Some(_) => Err(CONFLICT),
        None => Err(failure),
    }
}

// A standalone server cannot commit #75 decisions. Never infer standalone
// from a missing lifecycle row, a URI parameter or a failed transaction.
// verus-boundary 267dec8e6cfc44774e5a58891ce28e1c9b29ff7e44ab507c233b17ff562198ae Reads the actual server hello for reserve_transaction. Failure is never a reason to revert to a plain write.
pub(crate) async fn transactional(db: &mongodb::Database) -> Result<bool> {
    let hello = db.run_command(doc! {"hello":1}).await?;
    let primary = hello.get_bool("isWritablePrimary").map_err(|_| UNKNOWN)?;
    let clustered = ["setName", "isreplicaset", "msg", "serviceId"]
        .iter()
        .any(|k| hello.contains_key(*k));
    Ok(policy::reserve_transaction(primary, clustered))
}

// verus-boundary b471a6027615bfba0ebe209424fb25a3349e1467776e646f24be784613383aa8 Stages the monthly CAS, verifies revision_guard and acquires guard_operating in one journaled majority transaction or aborts.
async fn reserve_in_transaction(
    app: &App,
    member: &companies::CompanyMember,
    filter: Document,
    update: Document,
) -> Result<()> {
    use mongodb::options::{Acknowledgment, WriteConcern};
    let db = &app.store.db;
    let mut session = db.client().start_session().await?;
    let concern = WriteConcern::builder()
        .w(Acknowledgment::Majority)
        .journal(true)
        .build();
    session.start_transaction().write_concern(concern).await?;
    let result = async {
        let posted = db
            .collection::<Document>("companyBudgets")
            .update_one(filter, update)
            .session(&mut session)
            .await
            .map_err(|e| {
                if e.contains_label("TransientTransactionError") {
                    CONFLICT
                } else {
                    UNKNOWN
                }
            })?;
        if !crate::blueprint::revision_guard(posted.matched_count, posted.modified_count) {
            return Err(CONFLICT);
        }
        #[cfg(test)]
        if let Ok(gate) = BEFORE_GUARD.try_with(Arc::clone) {
            gate.0.notify_one();
            gate.1.notified().await;
        }
        crate::blueprint::guard_operating(app, member, &mut session).await
    }
    .await;
    if let Err(e) = result {
        let _ = session.abort_transaction().await;
        return Err(e);
    }
    session.commit_transaction().await.map_err(|_| UNKNOWN)
}

/// Read an accounting month. Requires personal administrator access and current account:read delegation on the proxy.
#[utoipa::path(get,path="/api/v1/companies/{organization}/budget",operation_id="getCompanyBudget",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path),("period"=u32,Query,description="YYYYMM")),
    responses((status=200,body=BudgetBook),(status=400,description="Invalid month"),(status=401,description="Sign in"),
    (status=403,description="Administrator required"),(status=404,description="Company unavailable"),(status=409,description="Account changed"),(status=503,description="Unavailable")))]
// verus-boundary b008077061cbe6b803d020debff92f237fede58758201efecb8efc622003bf5a Resolves live company management access and serializes the majority read.
async fn read(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    Query(period): Query<Period>,
) -> Result<Json<BudgetBook>> {
    let member =
        companies::authorize(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    read_book(&app, &member, period.period).await.map(Json)
}

// verus-boundary 834ab251518a604060d258f0fa2f5c4e055be72906f74c7c80a78c58f4c26f02 A freshly authorized company member supplies the tenant. Policy::allowed gates all internal and HTTP budget operations.
fn book_key(member: &companies::CompanyMember, period: u32) -> Result<Document> {
    if !company_policy::allowed(CompanyAction::Manage, member.role == "admin", false, false) {
        return Err(DENIED);
    }
    key(&member.issuer, &member.organization_id, period)
}

// verus-boundary da738a50e23661e0fb7fc20b47871e0d69927a36ed915b7dcfa60454aa85eb02 Resolves the authorized company key and loads the same majority-committed book used by the budget panel.
pub(crate) async fn read_book(
    app: &App,
    member: &companies::CompanyMember,
    period: u32,
) -> Result<BudgetBook> {
    let id = book_key(member, period)?;
    load(&app.store.durable_collection("companyBudgets"), &id).await
}

/// Append a budget entry using a stable key. A lost response is recovered by reading the same month.
#[utoipa::path(post,path="/api/v1/companies/{organization}/budget",operation_id="applyBudgetEntry",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),
    params(("organization"=String,Path)),request_body=BudgetRequest,
    responses((status=200,body=BudgetReceipt),(status=400,description="Invalid entry"),(status=401,description="Sign in"),
    (status=403,description="Administrator required"),(status=404,description="Company unavailable"),
    (status=409,description="Limit, changed input, account or concurrent update"),(status=503,description="Unconfirmed. Read the same month before continuing.")))]
// verus-boundary c2ebcafc5acdd3ee4a7bb4a3fde9369bdd48c3e9b46ca02ef42c85748886805d Resolves live company management access, checks same_account and forwards to the scoped MongoDB writer.
async fn write(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    Json(input): Json<BudgetRequest>,
) -> Result<Json<BudgetReceipt>> {
    let member =
        companies::authorize(&app, &headers, &Method::POST, &org, CompanyAction::Manage).await?;
    if !company_policy::same_account(
        input.issuer == member.issuer,
        input.subject == member.subject,
    ) {
        return Err(CONFLICT);
    }
    apply_entry(&app, &member, &input.entry).await.map(Json)
}

// verus-boundary 498e1bff61a97413ad81392d56313039ce68f767ca7497b8420c35544a88dbc1 Routes both the interactive budget request and authorized workflow to the same receipt and CAS, without a second ledger.
pub(crate) async fn apply_entry(
    app: &App,
    member: &companies::CompanyMember,
    entry: &BudgetEntry,
) -> Result<BudgetReceipt> {
    let id = book_key(member, entry.period)?;
    let reservation = if matches!(entry.command, BudgetCommand::Reserve { .. }) {
        if let Err(e) =
            crate::blueprint::admit_new(app, &member.issuer, &member.organization_id, None).await
        {
            let book = read_book(app, member, entry.period).await?;
            let original = book.find(&entry.key).ok_or(e)?;
            if !policy::replay(original.subject == member.subject, original.entry == *entry) {
                return Err(CONFLICT);
            }
            return Ok(original.clone());
        }
        Some((app, member))
    } else {
        None
    };
    apply(
        &app.store.durable_collection("companyBudgets"),
        &id,
        &member.subject,
        entry,
        reservation,
    )
    .await
}

/// Reference to an existing reservation, never an amount supplied by the effect caller.
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct EffectFunding {
    pub period: u32,
    pub currency: String,
    pub reservation: String,
}

impl EffectFunding {
    // verus-boundary 19da0383e1e51a78d09539a757ec75ad4e30221d27a5606eeb61763f9c500983 Decodes the authoritative scoped monthly receipts for effect_hold, yielding the exact version required by the transaction.
    pub(crate) async fn checked_book(
        &self,
        store: &store::Store,
        issuer: &str,
        org: &str,
        subject: &str,
        run: &str,
        amount: u64,
    ) -> Result<Document> {
        let id = key(issuer, org, self.period)?;
        let book = load(&store.durable_collection("companyBudgets"), &id).await?;
        let hold = book.find(&self.reservation).ok_or(CONFLICT)?;
        let currency = matches!(book.receipts.first().map(|r|&r.entry.command),Some(BudgetCommand::Open{currency,..}) if currency==&self.currency);
        let root =
            matches!(&hold.entry.command,BudgetCommand::Reserve{scope,..} if scope.root==run);
        let settled=book.receipts.iter().any(|r|matches!(&r.entry.command,BudgetCommand::Settle{reservation,..} if reservation==&self.reservation));
        if !policy::effect_hold(
            hold.subject == subject,
            currency,
            root,
            settled,
            hold.hold_delta,
            amount,
        ) {
            return Err(CONFLICT);
        }
        Ok(doc! {"_id":id,"revision":book.revision})
    }
}

#[cfg(test)]
#[path = "../tests/budget.rs"]
mod tests;

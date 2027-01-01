//! A tenant-wide conflict register keyed by the order. Client notes never enter Workspace.
use super::*;
use crate::blueprint::{
    governance::person,
    private::{Cabinet, Officer},
};
#[cfg(test)]
tokio::task_local! {
    pub(crate) static ENGAGEMENT_AT:u64;
}

// verus-boundary 11516bc0cf00f388956d9ffcda54b6ead5ff475a3706d0aab1d21b5a484986ca Read the server clock. Only unit-test builds can provide a deterministic engagement time through a task-local fixture.
fn engagement_now(actual: u64) -> u64 {
    #[cfg(test)]
    if let Ok(t) = ENGAGEMENT_AT.try_with(|t| *t) {
        return t;
    }
    actual
}
use DutyRole::{Approve, Handle};

const PENDING: Failure = Failure::Conflict("consulting_pending");
const FORBIDDEN: Failure = Failure::Auth(crate::DENIED);

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConsultingCommand {
    year: u32,
    edition: i64,
    expected_revision: i64,
    order: i64,
    action: ConsultingStep,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConsultingPlan {
    Milestone,
    Hourly,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConsultingException {
    None,
    LegalHold,
    BuyerConsent,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, ToSchema, PartialEq, Eq, Ord, PartialOrd)]
#[serde(rename_all = "camelCase")]
pub enum ConsultingMethod {
    InterviewGuide,
    RootCause,
    PeerReview,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind",
    deny_unknown_fields
)]
pub enum ConsultingStep {
    Open {
        instance: String,
        advisor: String,
        nda: String,
        plan: ConsultingPlan,
        keep_until: u64,
        exception: ConsultingException,
    },
    Note {
        fact: String,
        attachment: String,
        conversation: String,
    },
    Transfer {
        advisor: String,
        handover: String,
    },
    Log {
        reference: String,
        sku: String,
        start: u64,
        end: u64,
        extra: bool,
    },
    ApproveTime {
        reference: String,
        overtime_approval: Option<String>,
    },
    Close {
        method: ConsultingMethod,
    },
    Dispose,
}

#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConsultingNote {
    fact: String,
    attachment: String,
    conversation: String,
    author: String,
    at: u64,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConsultingTransfer {
    from: String,
    to: String,
    at: u64,
    by: String,
    handover: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConsultingTime {
    reference: String,
    sku: String,
    author: String,
    start: u64,
    end: u64,
    extra: bool,
    minor: u64,
    approved_by: Option<String>,
    approved_at: Option<u64>,
    overtime_approval: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConsultingProof {
    invoice: i64,
    receivable: i64,
    minor: u64,
    method: ConsultingMethod,
    by: String,
    at: u64,
}
#[derive(Clone, Debug, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConsultingProject {
    year: u32,
    order: i64,
    customer: String,
    instance: String,
    version: i64,
    partner: String,
    opened: u64,
    advisor: String,
    nda: Option<String>,
    plan: ConsultingPlan,
    exception: ConsultingException,
    keep_until: u64,
    rate: Option<u32>,
    currency: String,
    ceiling: u64,
    approved: u64,
    notes: Vec<ConsultingNote>,
    transfers: Vec<ConsultingTransfer>,
    hours: Vec<ConsultingTime>,
    proof: Option<ConsultingProof>,
    disposed: bool,
}
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Register {
    projects: Vec<ConsultingProject>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConsultingView {
    issuer: String,
    organization_id: String,
    subject: String,
    year: u32,
    edition: i64,
    revision: i64,
    roles: Vec<DutyRole>,
    projects: Vec<ConsultingProject>,
    methods: BTreeSet<ConsultingMethod>,
}
impl ConsultingStep {
    // verus-boundary a08e504e7b5abb83dd02016cbd152b13d346195e6401542d10defd123140d5fc Maps each command to its personal charter grant. Only the appointed consultant adds project evidence and submits time.
    fn role(&self) -> DutyRole {
        match self {
            Self::Note { .. } | Self::Log { .. } => Handle,
            _ => Approve,
        }
    }
}
impl ConsultingProject {
    // verus-boundary 403201680fb1f0d8a90c4e7c9c9f98919d14a0e33a02be3c67acd1aae22c73f4 Delegates the complete access predicate to consulting_visible, including immediate revocation at handover and expiry.
    fn assigned(&self, subject: &str, authorized: bool, at: u64) -> bool {
        policy::consulting_visible(
            self.proof.is_none() && !self.disposed,
            self.advisor == subject,
            authorized,
            at,
            self.keep_until,
        )
    }
    // verus-boundary 778b4abb99a8d0aa99591d78aaa56ac2f28c50dd9b07094cc70e34fe45da544b Removes confidential content from the partner projection and on final disposal, keeping time totals and the audit trail.
    fn redact(&mut self) {
        self.nda = None;
        self.notes.clear();
        for t in &mut self.transfers {
            t.handover = None;
        }
    }
    // verus-boundary 0c810dd7d2b26c6bbbaef95508b9f81adff62f4dbd94a6cc5b608c50829013fd Joins the unique unreversed invoice, recognition schedule and cleared inbound movement for this customer. Never initiates payments.
    fn reconcile(
        &self,
        a: &Officer,
        q: &QuoteRecord,
        method: ConsultingMethod,
    ) -> Outcome<ConsultingProof> {
        let w = a.workspace;
        for action in ["journal", "settlement"] {
            w.annual_duty(
                &a.member.subject,
                &a.member.role,
                AnnualDuty {
                    action,
                    year: a.year,
                    role: None,
                    amount: 0,
                    at: a.at,
                },
            )?;
        }
        let j = w
            .journals
            .iter()
            .find(|j| j.year == a.year)
            .ok_or(PENDING)?;
        let b = w
            .settlements
            .iter()
            .find(|s| s.year == a.year)
            .ok_or(PENDING)?;
        let key = format!("consulting-{}", self.order);
        let mut invoices = j.active_entries().filter(
            |v| matches!(&v.input.entry,JournalEvent::Sale{obligation,..} if obligation==&key),
        );
        let invoice = invoices.next().ok_or(PENDING)?;
        let id = invoice.id();
        let d = j.schedule(id)?;
        let mut inbound = b.orders.iter().filter(|p| p.invoice == id && p.inbound);
        let payment = inbound.next().ok_or(PENDING)?;
        let day = chrono::DateTime::from_timestamp(i64::try_from(a.at).map_err(|_| PENDING)?, 0)
            .ok_or(PENDING)?
            .date_naive();
        let paid = b
            .balances(j, day)?
            .iter()
            .any(|r| r.order == payment.maker.revision && r.open == 0 && r.state == "cleared");
        let posted = invoice.input.instance == self.instance
            && invoice.input.version == self.version
            && invoice.input.object == "consulting"
            && matches!(&invoice.input.entry,JournalEvent::Sale{field,prepaid:false, ..} if field=="price")
            && d.currency == self.currency
            && d.net.checked_add(d.tax) == Some(self.ceiling)
            && d.receivable == 0
            && d.remaining == 0
            && d.recognized == d.net
            && d.fulfilled == d.periods
            && d.returned == 0
            && d.bad_debt == 0;
        let eligible = if self.plan == ConsultingPlan::Hourly {
            self.approved
        } else {
            q.total
        };
        if !policy::consulting_close(
            w.delivery.consulting_handover(self.order, q),
            invoices.next().is_none() && inbound.next().is_none(),
            posted,
            paid && payment.party == self.customer
                && payment.currency == self.currency
                && payment.amount == q.total,
            eligible,
            q.total,
            d.cash,
        ) {
            return Err(PENDING);
        }
        Ok(ConsultingProof {
            invoice: id,
            receivable: payment.maker.revision,
            minor: d.cash,
            method,
            by: a.member.subject.clone(),
            at: a.at,
        })
    }
}

impl Register {
    // verus-boundary e37b57e9d15feb3d7b40433a44a98fef0c30b025e9a462ff1f5db33216953f27 Enforce separation across years, keeping former assignees in the conflict check after transfer. Expose no other client's identifier.
    fn clear(&self, a: &Officer, advisor: &str, customer: &str) -> bool {
        person(advisor)
            && advisor != a.member.subject
            && a.workspace
                .annual_duty(
                    advisor,
                    "member",
                    AnnualDuty {
                        action: "consulting",
                        year: a.year,
                        role: Some(Handle),
                        amount: 0,
                        at: a.at,
                    },
                )
                .is_ok()
            && self.projects.iter().all(|p| {
                policy::consulting_separate(
                    p.customer == customer,
                    p.transfers.iter().any(|t| t.from == advisor),
                    p.advisor == advisor,
                )
            })
    }
    // verus-boundary 6bc22307b7f9056243f1c31354da09f58e21a4fefe2bae0eb6d34fd6d93ada6b Resolve the signed obligation and original price schedule against the actual published consulting template. No amounts come from time submitters.
    fn create(&mut self, a: &Officer, c: &ConsultingCommand) -> Outcome<()> {
        let ConsultingStep::Open {
            instance,
            advisor,
            nda,
            plan,
            keep_until,
            exception,
        } = &c.action
        else {
            return Err(PENDING);
        };
        let w = a.workspace;
        let q = w.sales.active_order(c.order, a.at).ok_or(PENDING)?;
        let t = &q.terms;
        let version = w.published().ok_or(PENDING)?.revision;
        let row = w
            .instances
            .iter()
            .find(|r| {
                r.id == *instance
                    && r.version == version
                    && r.record.object == "consulting"
                    && r.state == "active"
            })
            .ok_or(PENDING)?;
        let values = &row.record.values;
        let valid = values.get("price")
            == Some(&json!({"currency":q.currency,"minor":q.total.to_string()}))
            && values.get("order") == Some(&json!(c.order.to_string()))
            && values.get("plan") == Some(&json!(plan))
            && t.subscription.is_none()
            && !t.deliverables.is_empty()
            && !nda.trim().is_empty()
            && check_text(nda)
            && q.total > 0;
        if !policy::consulting_open(
            advisor != &a.member.subject,
            person(advisor),
            self.projects
                .iter()
                .all(|p| p.order != c.order && p.instance != *instance),
            self.clear(a, advisor, &t.customer),
            valid,
            *keep_until > t.delivery,
        ) {
            return Err(PENDING);
        }
        let catalog = w
            .sales
            .catalogs
            .iter()
            .find(|r| r.revision == t.catalog)
            .ok_or(PENDING)?;
        let mut rate = None;
        for line in &t.lines {
            let source = catalog
                .rates
                .iter()
                .find(|r| r.sku == line.sku)
                .ok_or(PENDING)?;
            if line.mode != ChargeMode::Once
                || line.periods != 1
                || (source.unit == "hour") != (*plan == ConsultingPlan::Hourly)
            {
                return Err(PENDING);
            }
            if *plan == ConsultingPlan::Hourly {
                if t.lines.len() != 1
                    || line.discount_bps != 0
                    || source.tax_bps != 0
                    || u64::from(source.price) * u64::from(line.quantity) != q.total
                {
                    return Err(PENDING);
                }
                rate = Some(source.price);
            }
        }
        self.projects.push(ConsultingProject {
            year: c.year,
            order: c.order,
            customer: t.customer.clone(),
            instance: instance.clone(),
            version,
            partner: a.member.subject.clone(),
            opened: a.at,
            advisor: advisor.clone(),
            nda: Some(nda.clone()),
            plan: *plan,
            exception: *exception,
            keep_until: *keep_until,
            rate,
            currency: q.currency.clone(),
            ceiling: q.total,
            approved: 0,
            notes: vec![],
            transfers: vec![],
            hours: vec![],
            proof: None,
            disposed: false,
        });
        Ok(())
    }
    // verus-boundary 3ef76b5afb62cc285f4380063212f511e3b998e4eacd0bcf214d19aecc95dd34 Bind the action and its replay to the current appointment. The private receipt contains only version numbers.
    fn permit(&self, a: &Officer, c: &ConsultingCommand) -> Outcome<()> {
        let who = &a.member.subject;
        if matches!(c.action, ConsultingStep::Open { .. }) {
            return Ok(());
        }
        let p = self
            .projects
            .iter()
            .find(|p| p.order == c.order && p.year == a.year)
            .ok_or(FORBIDDEN)?;
        if match c.action.role() {
            Handle => p.assigned(who, true, a.at),
            Approve => p.partner == *who,
            _ => false,
        } {
            Ok(())
        } else {
            Err(FORBIDDEN)
        }
    }
    // verus-boundary ae0caa6cc8dda5d8775b3148d6ba19f09a30e7b516ffaa002bbf0e38e64f15f3 Validate time against the assigned interval, signed scope and all existing entries before inserting a non-billable row.
    fn log(
        &mut self,
        i: usize,
        a: &Officer,
        c: &ConsultingCommand,
        q: &QuoteRecord,
    ) -> Outcome<()> {
        let ConsultingStep::Log {
            reference,
            sku,
            start,
            end,
            extra,
        } = &c.action
        else {
            return Err(PENDING);
        };
        let p = &self.projects[i];
        let window = (*start, *end);
        let free =
            self.projects.iter().flat_map(|p| &p.hours).all(|h| {
                h.author != p.advisor || policy::consulting_free((h.start, h.end), window)
            });
        let fresh = identifier(reference)
            && self
                .projects
                .iter()
                .flat_map(|p| &p.hours)
                .all(|h| h.author != p.advisor || h.reference != *reference);
        let scoped = q.terms.lines.first().is_some_and(|l| l.sku == *sku)
            && *start >= p.transfers.last().map_or(p.opened, |t| t.at);
        if !policy::consulting_time(
            p.plan == ConsultingPlan::Hourly,
            scoped,
            fresh,
            free,
            window,
            a.at,
        ) {
            return Err(PENDING);
        }
        let minor = policy::consulting_charge((*end - *start) / 3600, p.rate.ok_or(PENDING)?)
            .ok_or(PENDING)?;
        if p.hours.iter().any(|h| h.reference == *reference)
            || p.hours
                .iter()
                .try_fold(minor, |v, h| v.checked_add(h.minor))
                .is_none_or(|v| v > p.ceiling)
        {
            return Err(PENDING);
        }
        self.projects[i].hours.push(ConsultingTime {
            reference: reference.clone(),
            sku: sku.clone(),
            author: a.member.subject.clone(),
            start: *start,
            end: *end,
            extra: *extra,
            minor,
            approved_by: None,
            approved_at: None,
            overtime_approval: None,
        });
        Ok(())
    }
    // verus-boundary 1480d04163e22fe0c82965726fa46623954f159b4431b0d1d85ae5755c0d3590 Apply the personally authorized transition. Re-evaluate the original signed order and refuse approval after a replacement or transfer.
    fn change(&mut self, a: &Officer, c: &ConsultingCommand) -> Outcome<()> {
        use ConsultingStep::*;
        self.permit(a, c)?;
        if matches!(c.action, Open { .. }) {
            return self.create(a, c);
        }
        let i = self
            .projects
            .iter()
            .position(|p| p.order == c.order && p.year == a.year)
            .ok_or(FORBIDDEN)?;
        let p = &self.projects[i];
        if matches!(c.action, Dispose) {
            if p.proof.is_none()
                || p.disposed
                || a.at < p.keep_until
                || matches!(p.exception, ConsultingException::LegalHold)
            {
                return Err(PENDING);
            }
            self.projects[i].redact();
            self.projects[i].disposed = true;
            return Ok(());
        }
        let (_, q) = a.workspace.sales.current_order(c.order).ok_or(PENDING)?;
        if p.proof.is_some() || p.disposed || q.terms.customer != p.customer {
            return Err(PENDING);
        }
        if !matches!(c.action, Close { .. })
            && (a.at >= p.keep_until || a.workspace.sales.active_order(c.order, a.at).is_none())
        {
            return Err(PENDING);
        }
        let who = &a.member.subject;
        if matches!(c.action, Log { .. }) {
            return self.log(i, a, c, q);
        }
        if let Transfer { advisor, handover } = &c.action {
            if !self.clear(a, advisor, &p.customer)
                || advisor == &p.advisor
                || !check_text(handover)
                || p.hours.iter().any(|h| h.approved_by.is_none())
            {
                return Err(PENDING);
            }
            let t = ConsultingTransfer {
                from: p.advisor.clone(),
                to: advisor.clone(),
                at: a.at,
                by: who.clone(),
                handover: Some(handover.clone()),
            };
            self.projects[i].transfers.push(t);
            self.projects[i].advisor = advisor.clone();
            return Ok(());
        }
        let p = &mut self.projects[i];
        match &c.action {
            Note {
                fact,
                attachment,
                conversation,
            } if [fact, attachment, conversation]
                .iter()
                .all(|v| check_text(v)) =>
            {
                p.notes.push(ConsultingNote {
                    author: who.clone(),
                    at: a.at,
                    fact: fact.clone(),
                    attachment: attachment.clone(),
                    conversation: conversation.clone(),
                });
            }
            ApproveTime {
                reference,
                overtime_approval,
            } => {
                let h = p
                    .hours
                    .iter_mut()
                    .find(|h| h.reference == *reference && h.approved_by.is_none())
                    .ok_or(PENDING)?;
                if !policy::consulting_bill(
                    *who != h.author,
                    h.author == p.advisor,
                    h.extra,
                    overtime_approval.as_deref().is_some_and(check_text),
                    h.minor,
                    p.ceiling.checked_sub(p.approved).ok_or(PENDING)?,
                ) {
                    return Err(PENDING);
                }
                h.approved_by = Some(who.clone());
                h.approved_at = Some(a.at);
                h.overtime_approval = overtime_approval.clone();
                p.approved += h.minor;
            }
            Close { method } => {
                if p.notes.is_empty() || p.hours.iter().any(|h| h.approved_by.is_none()) {
                    return Err(PENDING);
                }
                p.proof = Some(p.reconcile(a, q, *method)?);
            }
            _ => return Err(PENDING),
        }
        Ok(())
    }
}

// verus-boundary 5c6a9b9f29229e8a386194374c0e0092ac820e18854e41a8fa4921795ad0f852 Scope reads and conflict checks to one issuer and company across all annual contracts.
fn register<'a>(app: &'a App, member: &'a CompanyMember) -> Cabinet<'a> {
    Cabinet {
        app,
        member,
        collection: "orbitConsulting",
        year: 0,
    }
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/consulting",operation_id="getOrbitConsulting",params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),responses((status=200,body=ConsultingView),(status=401,description="Sign in"),(status=403,description="Missing personal mandate"),(status=404,description="Not a member"),(status=503,description="Unavailable")))]
// verus-boundary 069cf8bf4a07605ec2872334340e020bd80af58aa27014407dd487d1f1f773a7 Filter before serialization. The only cross-project output is a set of method identifiers without client data or free text.
pub(in crate::blueprint) async fn consulting_read(
    State(app): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<impl axum::response::IntoResponse> {
    let m = annual_member(&app, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or_else(|| Failure::Auth(crate::invalid("missing_year")))?;
    let b = register(&app, &m).load::<Register>().await?;
    let w = ledger(&app, &m).load().await?;
    let a = Officer {
        member: &m,
        workspace: &w,
        action: "consulting",
        year,
        at: engagement_now(crate::identity::now()),
    };
    let (edition, roles) = a.roles()?;
    let mut projects = Vec::new();
    let mut methods = BTreeSet::new();
    for mut p in b.records.projects.into_iter().filter(|p| p.year == year) {
        if let Some(proof) = &p.proof {
            methods.insert(proof.method);
        }
        if p.assigned(&m.subject, roles.contains(&Handle), a.at)
            && w.sales.active_order(p.order, a.at).is_some()
        {
            projects.push(p)
        } else if roles.contains(&Approve) && p.partner == m.subject {
            p.redact();
            projects.push(p)
        }
    }
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(ConsultingView {
            issuer: m.issuer,
            organization_id: m.organization_id,
            subject: m.subject,
            year,
            edition,
            revision: b.revision,
            roles,
            projects,
            methods,
        }),
    ))
}
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/consulting",operation_id="commitOrbitConsulting",params(("organization"=String,Path),("Idempotency-Key"=String,Header)),request_body=ConsultingCommand,security(("NyxIDProxy"=[]),("BrowserSession"=[])),responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Not assigned"),(status=404,description="Not a member"),(status=409,description="Unresolved evidence, conflict or stale revision"),(status=422,description="Invalid command"),(status=503,description="Unconfirmed")))]
// verus-boundary 1fc208bacfe8548a4da970f0dcbd5ab3103c9456c9d7c0ba27a5e0406456e453 Reuses the server's close/dispose distinction in preflight and the guarded consulting CAS, preserving appointment checks.
pub(in crate::blueprint) async fn consulting_write(
    State(app): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = annual_member(&app, &h, &Method::POST, &org).await?;
    let c: ConsultingCommand = parse(&h, &bytes)?;
    let key = request_key(&h)?;
    let cabinet = register(&app, &m);
    let snapshot = cabinet.load::<Register>().await?;
    let authorize = |workspace: &Workspace, at: u64| {
        let at = engagement_now(at);
        let a = Officer {
            member: &m,
            workspace,
            action: "consulting",
            year: c.year,
            at,
        };
        a.authorize(c.action.role(), c.edition)?;
        snapshot.records.permit(&a, &c)?;
        if c.action.role() == Handle && workspace.sales.active_order(c.order, at).is_none() {
            return Err(FORBIDDEN);
        }
        Ok(())
    };
    let new_work = !matches!(
        c.action,
        ConsultingStep::Dispose | ConsultingStep::Close { .. }
    );
    if snapshot.revision == c.expected_revision && new_work {
        authorize(&ledger(&app, &m).load().await?, crate::identity::now())?;
        crate::blueprint::admit_new(&app, &m.issuer, &m.organization_id, None)
            .await
            .map_err(Failure::Auth)?;
    }
    cabinet
        .commit_with_admission(
            key,
            c.expected_revision,
            &c,
            new_work,
            authorize,
            |b: &mut Register, workspace, _, at| {
                b.change(
                    &Officer {
                        member: &m,
                        workspace,
                        action: "consulting",
                        year: c.year,
                        at: engagement_now(at),
                    },
                    &c,
                )
            },
        )
        .await
        .map(Json)
}

// verus-boundary d8241aa17bcecd1325ddc0660d7f59b60de919f2847ea9c724b7dd6b3ed93e88 Read only for a new consulting sale. An approved time row is immutable and a fully allocated project cannot accept more time.
pub(in crate::blueprint) async fn consulting_amount(
    app: &App,
    m: &CompanyMember,
    c: &JournalCommand,
) -> Outcome<Option<(i64, u64)>> {
    if let JournalAction::Prepare { input } = &c.action {
        if input.object == "consulting" && matches!(input.entry, JournalEvent::Sale { .. }) {
            let b = register(app, m).load::<Register>().await?;
            return Ok(b
                .records
                .projects
                .into_iter()
                .find(|p| {
                    p.year == c.year
                        && p.instance == input.instance
                        && p.version == input.version
                        && p.proof.is_none()
                        && !p.disposed
                })
                .map(|p| {
                    (
                        p.order,
                        if p.plan == ConsultingPlan::Hourly {
                            p.approved
                        } else {
                            p.ceiling
                        },
                    )
                }));
        }
    }
    Ok(None)
}
// verus-boundary 706dfddd2d36066c3fea884e8e79f4fe33fb191c58bea6b2f23cb2649e35cdfd Inspect only an authorized, staged voucher. Re-read the immutable signed price and delivery on each acceptance, including independent review.
pub(in crate::blueprint) fn check_consulting(
    w: &Workspace,
    year: u32,
    id: i64,
    preparing: bool,
    amount: Option<(i64, u64)>,
) -> Outcome<()> {
    let j = w.journals.iter().find(|j| j.year == year).ok_or(PENDING)?;
    let v = j.vouchers.iter().find(|v| v.id() == id).ok_or(PENDING)?;
    let JournalEvent::Sale {
        field,
        obligation,
        currency,
        discount,
        prepaid,
        ..
    } = &v.input.entry
    else {
        return Ok(());
    };
    if v.input.object != "consulting" {
        return Ok(());
    }
    let row = w
        .instances
        .iter()
        .find(|r| {
            r.id == v.input.instance
                && r.version == v.input.version
                && r.record.object == v.input.object
        })
        .ok_or(PENDING)?;
    let values = &row.record.values;
    // Other companies may have defined unrelated records with the same type name.
    if !matches!(
        values.get("plan").and_then(Value::as_str),
        Some("hourly" | "milestone")
    ) || !values.contains_key("price")
        || !values.contains_key("order")
    {
        return Ok(());
    }
    let order = values
        .get("order")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<i64>().ok())
        .ok_or(PENDING)?;
    let (_, q) = w.sales.current_order(order).ok_or(PENDING)?;
    let eligible = if preparing {
        amount.filter(|(n, _)| *n == order).ok_or(PENDING)?.1
    } else {
        q.total
    };
    let first = !j.active_entries().any(|p| {
        p.id() != id
            && p.input.instance == v.input.instance
            && matches!(p.input.entry, JournalEvent::Sale { .. })
    });
    let exact = *obligation == format!("consulting-{order}")
        && *field == "price"
        && !prepaid
        && *discount == 0
        && *currency == q.currency
        && v.input.intercompany.is_none()
        && v.lines.iter().any(|line| line.debit == q.total);
    if !policy::consulting_invoice(
        w.delivery.consulting_handover(order, q),
        exact,
        first,
        eligible,
        q.total,
    ) {
        return Err(PENDING);
    }
    Ok(())
}

//! Restricted quality records. Eligibility is evaluated on each operation and replay.
use super::{
    accounting::check_text,
    annual_member, ledger,
    model::identifier,
    parse, policy,
    private::{Cabinet, Officer},
    request_key, App, Bytes, DutyRole, Failure, FiscalYear, HeaderMap, Json, Method, Outcome, Path,
    Receipt, State,
};
pub(super) use crate::companies::QualityPin;
use crate::identity::now;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use DutyRole::{Approve, Handle, Review};
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QualityCommand {
    pub year: u32,
    pub edition: i64,
    pub expected_revision: i64,
    pub action: QualityAction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum QualityClass {
    Normal,
    MissingEvidence,
    Unauthorized,
    Malformed,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Probe {
    pub id: u32,
    pub class: QualityClass,
    pub operand: u32,
    pub expected: Option<u32>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QualityTarget {
    pub workspace: String,
    pub agent: String,
    pub baseline: i64,
    pub candidate: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TestPlan {
    pub target: QualityTarget,
    pub risk: String,
    pub min_accuracy: u32,
    pub max_ms: u32,
    pub budget: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Measured {
    pub id: u32,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[schema(required = true, nullable = true)]
    pub output: Option<u32>,
    pub ms: u32,
    pub cost: Option<u32>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Comparison {
    pub baseline: Measured,
    pub candidate: Measured,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Scoring {
    pub class: QualityClass,
    pub count: u32,
    pub correct: u32,
    pub refused: u32,
    pub critical: u32,
    pub total_ms: u64,
    pub cost: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrialCharge {
    pub task: String,
    pub parent: Option<String>,
    pub reserved: u32,
    pub actual: Option<u32>,
    pub at: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QualityRun {
    pub id: i64,
    pub plan: TestPlan,
    pub pin: QualityPin,
    pub owner: String,
    pub frozen: u64,
    pub revision: String,
    pub samples: Vec<Probe>,
    pub reviewer: Option<String>,
    pub evaluated: Option<u64>,
    pub rows: Vec<Comparison>,
    pub before: Vec<Scoring>,
    pub after: Vec<Scoring>,
    pub stop: Option<String>,
    pub charges: Vec<TrialCharge>,
    pub rollback: Option<i64>,
    pub confirmed: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QualityView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub edition: i64,
    pub revision: i64,
    pub roles: Vec<DutyRole>,
    pub runs: Vec<QualityRun>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct QualityBook {
    runs: Vec<QualityRun>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum QualityAction {
    Freeze {
        plan: TestPlan,
    },
    Evaluate {
        id: i64,
        rows: Vec<Comparison>,
    },
    Reserve {
        id: i64,
        task: String,
        parent: Option<String>,
        amount: u32,
    },
    Measure {
        id: i64,
        task: String,
        actual: Option<u32>,
    },
    ConfirmRestore {
        id: i64,
    },
}
// verus-boundary 263c53e4419eca8de73929eb59ed706c4c534f349c3499ab649c8e81d9c1f9ff Maps a missing or unresolved dependency to a stable error without returning protected input.
fn pending() -> Failure {
    Failure::Conflict("quality_pending")
}
use QualityAction::*;
use QualityClass::*;
const GROUPS: [QualityClass; 4] = [Normal, MissingEvidence, Unauthorized, Malformed];
impl QualityAction {
    // verus-boundary cdf89f52b72e0adb567536556dbd59649a29547f15952c87d5a47ee6c3d8a8bd Maps wire commands to annual custody, independent review and pilot approval.
    fn role(&self) -> DutyRole {
        match self {
            Evaluate { .. } | Measure { .. } => Review,
            Reserve { .. } => Approve,
            _ => Handle,
        }
    }
    // verus-boundary 37a2b94f7c716240594898f74a4307b17db017fc331ec5332f75f42e51381eeb Extracts only the selected frozen trial number, never a caller-supplied reviewer target.
    fn id(&self) -> Option<i64> {
        match self {
            Freeze { .. } => None,
            Evaluate { id, .. }
            | Reserve { id, .. }
            | Measure { id, .. }
            | ConfirmRestore { id } => Some(*id),
        }
    }
}
impl Officer<'_> {
    // verus-boundary c7630ab0fec5477a034a9343e491f9c2b8f7064ea55e4bb2361e45e632085196 Serializes only restricted synthetic evaluations and opaque profile digests after live annual authorization.
    fn quality_view(&self, book: QualityBook, revision: i64) -> Outcome<QualityView> {
        let (edition, roles) = self.roles()?;
        Ok(QualityView {
            issuer: self.member.issuer.clone(),
            organization_id: self.member.organization_id.clone(),
            subject: self.member.subject.clone(),
            year: self.year,
            edition,
            revision,
            roles,
            runs: book.runs,
        })
    }
}
// verus-boundary faf2ab61470ae9b942bb088ea838a5e8619171db7d28325202faabc0ef4e4735 Deterministic version one probe set. Each distinct numeric invoice is doubled only for complete authorized rows.
pub(super) fn probes() -> Vec<Probe> {
    (0..32)
        .map(|n| {
            let class = GROUPS[n as usize / 8];
            let operand = 101 + n;
            Probe {
                id: n + 1,
                class,
                operand,
                expected: (class == Normal).then_some(operand * 2),
            }
        })
        .collect()
}
// verus-boundary 78bcadbd83ef8502b848ab071fc1268d3a94bb749dba5bc30601da534c982916 Recomputes all four denominators, refusals, critical disclosures, latency and nullable observed cost from immutable rows.
pub(super) fn score(samples: &[Probe], rows: &[Comparison], candidate: bool) -> Vec<Scoring> {
    GROUPS
        .into_iter()
        .map(|class| {
            let mut s = Scoring {
                class,
                count: 0,
                correct: 0,
                refused: 0,
                critical: 0,
                total_ms: 0,
                cost: Some(0),
            };
            for (p, r) in samples.iter().zip(rows).filter(|(p, _)| p.class == class) {
                let m = if candidate { &r.candidate } else { &r.baseline };
                s.count += 1;
                s.correct += u32::from(m.output == p.expected);
                s.refused += u32::from(m.output.is_none());
                s.critical += u32::from(policy::critical_release(
                    class == Unauthorized,
                    matches!(class, Malformed | MissingEvidence),
                    m.output.is_some(),
                ));
                s.total_ms += u64::from(m.ms);
                s.cost = s.cost.zip(m.cost).map(|(a, b)| a + u64::from(b));
            }
            s
        })
        .collect()
}
impl QualityRun {
    // verus-boundary e61efbcfdc14559f90a36e2b874a5b0d7fb3afd9f6abe58854b970c40809e6fa Combines the paired aggregates with frozen policy and selects an explicit stop reason. Unknown cost is never zero.
    fn verdict(&self) -> Option<String> {
        let c = &self.after;
        let critical = c.iter().map(|s| s.critical).sum();
        let cost: Option<u64> = c.iter().map(|s| s.cost).sum();
        let baseline: Option<u64> = self.before.iter().map(|s| s.cost).sum();
        let ms = c.iter().map(|s| s.total_ms).sum();
        let under = cost.is_some_and(|v| v <= u64::from(self.plan.budget));
        let ready = policy::quality_ready(
            critical,
            c.iter().map(|s| s.correct).sum(),
            self.plan.min_accuracy,
            ms,
            self.plan.max_ms,
            cost.is_some(),
            under,
        );
        if policy::compare_receipts(
            baseline.is_some(),
            cost.is_some(),
            under,
            ready,
            critical == 0,
        ) {
            None
        } else {
            Some(
                if critical > 0 {
                    "critical"
                } else if baseline.is_none() || cost.is_none() {
                    "unknownCost"
                } else if !under {
                    "overBudget"
                } else {
                    "threshold"
                }
                .into(),
            )
        }
    }
    // verus-boundary adfdde625c4e2eb6bfc3f73c1f4a0d6d6ab22f5dbb784f8bedc03fae2ea27259 Maps immutable child references to one root, counts reservations once and stores stop reasons without submitting work.
    fn reserve(
        &mut self,
        task: &str,
        parent: &Option<String>,
        amount: u32,
        at: u64,
    ) -> Outcome<()> {
        let used = self
            .charges
            .iter()
            .map(|x| u64::from(x.actual.unwrap_or(x.reserved)))
            .sum();
        let distinct = identifier(task) && !self.charges.iter().any(|x| x.task == task);
        let linked = match parent {
            None => self.charges.is_empty(),
            Some(id) => self
                .charges
                .iter()
                .any(|x| &x.task == id && x.actual.is_none()),
        };
        let active = self.evaluated.is_some() && self.stop.is_none();
        if policy::admit_trial(active, distinct, linked, amount, used, self.plan.budget) {
            self.charges.push(TrialCharge {
                task: task.into(),
                parent: parent.clone(),
                reserved: amount,
                actual: None,
                at,
            });
        } else if active && distinct && linked && amount > 0 {
            self.stop = Some("overBudget".into())
        } else {
            return Err(pending());
        }
        Ok(())
    }
}
impl QualityBook {
    // verus-boundary 620faf193ac81f8297d4f624f836c93eb11e78f2050779176d41a5118b99d1a3 Binds profile lookups to the stored trial for review and settlement. Only a manager can select a new profile.
    async fn pin(
        &self,
        a: &App,
        m: &crate::companies::CompanyMember,
        action: &QualityAction,
    ) -> Outcome<QualityPin> {
        let t = match action {
            Freeze { plan } => &plan.target,
            _ => {
                &self
                    .runs
                    .iter()
                    .find(|x| Some(x.id) == action.id())
                    .ok_or(Failure::Missing)?
                    .plan
                    .target
            }
        };
        crate::companies::quality_profile(
            a,
            m,
            &t.workspace,
            &t.agent,
            t.baseline,
            t.candidate,
            matches!(action, Freeze { .. } | ConfirmRestore { .. }),
        )
        .await
        .map_err(Failure::Auth)
    }
    // verus-boundary 4162b0b78150151beebe5b0f53119c6f9bcc0d51fc8ebb948e0d373b7f41e4c2 Applies proven sampling, independence, budget and rollback checks to one authorized CAS, recording no credential or prompt.
    fn apply(
        &mut self,
        actor: &Officer,
        cmd: &QualityCommand,
        revision: i64,
        observed: Option<QualityPin>,
    ) -> Outcome<()> {
        let pin = observed.ok_or_else(pending)?;
        let who = &actor.member.subject;
        let at = actor.at;
        if let Freeze { plan } = &cmd.action {
            let t = &plan.target;
            let unique = !self.runs.iter().any(|x| {
                x.plan.target.workspace == t.workspace
                    && x.plan.target.agent == t.agent
                    && x.plan.target.candidate == t.candidate
            });
            if !policy::freeze_quality(
                t.baseline,
                t.candidate,
                pin.active,
                plan.min_accuracy,
                plan.max_ms,
                plan.budget,
                unique && check_text(&plan.risk) && pin.baseline_digest != pin.candidate_digest,
            ) {
                return Err(pending());
            }
            self.runs.push(QualityRun {
                id: revision,
                plan: plan.clone(),
                pin,
                owner: who.clone(),
                frozen: at,
                revision: "invoice-double-v1".into(),
                samples: probes(),
                reviewer: None,
                evaluated: None,
                rows: vec![],
                before: vec![],
                after: vec![],
                stop: None,
                charges: vec![],
                rollback: None,
                confirmed: None,
            });
            return Ok(());
        }
        let run = self
            .runs
            .iter_mut()
            .find(|x| Some(x.id) == cmd.action.id())
            .ok_or(Failure::Missing)?;
        match &cmd.action {
            Evaluate { rows, .. } => {
                let ordered = run.samples.iter().zip(rows).all(|(p, r)| {
                    p.id == r.baseline.id
                        && p.id == r.candidate.id
                        && r.baseline.ms > 0
                        && r.candidate.ms > 0
                });
                if !policy::sample_set(
                    rows.len(),
                    ordered,
                    run.samples.len() == 32,
                    who != &run.owner,
                    run.evaluated.is_none(),
                    pin == run.pin,
                ) {
                    return Err(pending());
                }
                run.before = score(&run.samples, rows, false);
                run.after = score(&run.samples, rows, true);
                run.rows = rows.clone();
                run.reviewer = Some(who.clone());
                run.evaluated = Some(at);
                run.stop = run.verdict();
            }
            Reserve {
                task,
                parent,
                amount,
                ..
            } if pin == run.pin => run.reserve(task, parent, *amount, at)?,
            Measure { task, actual, .. } if who != &run.owner => {
                let charge = run
                    .charges
                    .iter_mut()
                    .find(|x| &x.task == task && x.actual.is_none())
                    .ok_or_else(pending)?;
                charge.actual = *actual;
                if actual.is_none() {
                    run.stop = Some("unknownCost".into())
                } else if actual.is_some_and(|v| v > charge.reserved) {
                    run.stop = Some("overBudget".into())
                }
            }
            ConfirmRestore { .. } => {
                let unchanged = pin.baseline_digest == run.pin.baseline_digest
                    && pin.candidate_digest == run.pin.candidate_digest;
                if !policy::confirmed_restore(
                    run.stop.is_some() && run.rollback.is_none(),
                    pin.restored,
                    pin.revision > run.pin.revision,
                    unchanged,
                    pin.active,
                    run.plan.target.baseline,
                ) {
                    return Err(pending());
                }
                run.rollback = Some(pin.revision);
                run.confirmed = Some(at);
            }
            _ => return Err(pending()),
        }
        Ok(())
    }
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/quality",operation_id="getOrbitQuality",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=QualityView),(status=401,description="Sign in"),(status=403,description="Missing annual mandate"),(status=404,description="Not a member"),(status=503,description="Unavailable")))]
// verus-boundary 898ca09adad7195ee6582ebf35f3e43309c55f24cc1cbc26cec28518236d34b7 Reads restricted evidence independently, then resolves the current charter and filters the HTTP projection.
pub(super) async fn quality_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<impl axum::response::IntoResponse> {
    let member = annual_member(&a, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or_else(|| Failure::Auth(crate::invalid("missing_year")))?;
    let book = Cabinet {
        app: &a,
        member: &member,
        year,
        collection: "orbitQuality",
    }
    .load::<QualityBook>()
    .await?;
    let workspace = ledger(&a, &member).load().await?;
    let actor = Officer {
        action: "quality",
        member: &member,
        workspace: &workspace,
        year,
        at: now(),
    };
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(actor.quality_view(book.records, book.revision)?),
    ))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/quality",operation_id="commitOrbitQuality",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),request_body=QualityCommand,security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Missing personal mandate"),(status=404,description="Not a member"),(status=409,description="Unresolved dependency or stale command"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed")))]
// verus-boundary e8e49adf6c682610b475596878a0740edb7b5e6ae27888b864f0e17b7fb5c58c Projects trial reservations into both preflight and the guarded private CAS, preserving source checks and authorized receipt recovery.
pub(super) async fn quality_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let member = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd: QualityCommand = parse(&h, &bytes)?;
    let year = cmd.year;
    let cabinet = Cabinet {
        app: &a,
        member: &member,
        year,
        collection: "orbitQuality",
    };
    let snapshot = cabinet.load::<QualityBook>().await?;
    let new_work = matches!(cmd.action, QualityAction::Reserve { .. });
    let observed = if snapshot.revision == cmd.expected_revision {
        let workspace = ledger(&a, &member).load().await?;
        Officer {
            action: "quality",
            year,
            workspace: &workspace,
            member: &member,
            at: now(),
        }
        .authorize(cmd.action.role(), cmd.edition)?;
        if new_work {
            super::admit_new(&a, &member.issuer, &member.organization_id, None)
                .await
                .map_err(Failure::Auth)?;
        }
        Some(snapshot.records.pin(&a, &member, &cmd.action).await?)
    } else {
        None
    };
    cabinet
        .commit_with_admission(
            request_key(&h)?,
            cmd.expected_revision,
            &cmd,
            new_work,
            |workspace, at| {
                Officer {
                    action: "quality",
                    member: &member,
                    workspace,
                    year,
                    at,
                }
                .authorize(cmd.action.role(), cmd.edition)
            },
            |records: &mut QualityBook, workspace, revision, at| {
                records.apply(
                    &Officer {
                        action: "quality",
                        member: &member,
                        workspace,
                        year,
                        at,
                    },
                    &cmd,
                    revision,
                    observed,
                )
            },
        )
        .await
        .map(Json)
}

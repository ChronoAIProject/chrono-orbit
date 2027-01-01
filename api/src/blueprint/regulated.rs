//! Restricted regulated records. Eligibility is evaluated on each operation and replay.
use super::{
    accounting::check_text,
    annual_member, ledger,
    model::identifier,
    parse, policy,
    private::{Cabinet, Officer},
    request_key, App, Bytes, DutyRole, Failure, FiscalYear, HeaderMap, Json, Method, Outcome, Path,
    Receipt, State,
};
use super::{
    governance::person, Action, CompanyMember, Dispatch, DispatchState, DispositionStage, Limit,
    Obligation, Trigger, Workspace,
};
use crate::identity::now;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ring::{
    digest::{digest, SHA256},
    signature::{UnparsedPublicKey, ED25519},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use DutyRole::{Approve, Handle, Review};
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegulatedCommand {
    pub year: u32,
    pub edition: i64,
    pub expected_revision: i64,
    pub action: RegulatedAction,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegionalRule {
    pub region: String,
    pub qualification: String,
    pub source: String,
    pub flow_version: i64,
    pub escalate_at: u8,
    pub retention_seconds: u64,
    pub renewal_seconds: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegionalEdition {
    pub version: i64,
    pub registrar: String,
    pub at: u64,
    pub rule: RegionalRule,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Professional {
    pub number: String,
    pub region: String,
    pub qualification: String,
    pub subject: String,
    pub public_key: String,
    pub source: String,
    pub from: u64,
    pub until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Accreditation {
    pub version: i64,
    pub registrar: String,
    pub at: u64,
    pub professional: Professional,
    pub revoked: Option<RegulatedEvent>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegulatedRequest {
    pub reference: String,
    pub region: String,
    pub version: i64,
    pub number: String,
    pub level: u8,
    pub consent_until: u64,
    pub consent: bool,
    pub material: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum RegulatedStep {
    Escalate,
    Complain,
    Appeal,
    Correct,
    Remind,
    Withdraw,
    Exit,
    Dispose,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegulatedEvent {
    pub revision: i64,
    pub actor: String,
    pub at: u64,
    pub operation: String,
    pub evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ServiceReceipt {
    pub revision: i64,
    pub signer: String,
    pub at: u64,
    pub message: String,
    pub signature: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ServiceCase {
    pub reference: String,
    pub edition: i64,
    pub owner: String,
    pub at: u64,
    pub region: String,
    pub version: i64,
    pub number: String,
    pub level: u8,
    pub consent_until: u64,
    pub material: Option<String>,
    pub keep_until: u64,
    pub renew_at: u64,
    pub events: Vec<RegulatedEvent>,
    pub receipt: Option<ServiceReceipt>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ServiceRecord {
    pub case: ServiceCase,
    pub active: bool,
    pub renewal_due: bool,
    pub challenge: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RegulatedView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub edition: i64,
    pub revision: i64,
    pub roles: Vec<DutyRole>,
    pub templates: Vec<RegionalEdition>,
    pub licenses: Vec<Accreditation>,
    pub cases: Vec<ServiceRecord>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RegulatedBook {
    templates: Vec<RegionalEdition>,
    licenses: Vec<Accreditation>,
    cases: Vec<ServiceCase>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum RegulatedAction {
    Publish {
        rule: RegionalRule,
    },
    Qualify {
        professional: Professional,
    },
    Revoke {
        number: String,
        evidence: String,
    },
    Open {
        request: RegulatedRequest,
    },
    Sign {
        reference: String,
        signature: String,
    },
    Follow {
        reference: String,
        step: RegulatedStep,
        evidence: String,
    },
}
// verus-boundary 85da4d21b1efe695e41bae1565263781f82539d5cbce8f83f7419703dd2385f0 Maps a missing or unresolved dependency to a stable error without returning protected input.
fn pending() -> Failure {
    Failure::Conflict("regulated_pending")
}
use RegulatedAction::*;
use RegulatedStep::*;
const FIELD: &str = "service_case";
impl RegulatedAction {
    // verus-boundary fc5b8ed37b150f135018402dc493fe2e93d839940cb8e54571c87a046effa9d7 Maps the typed action to exactly one live annual assignment. No approval from the service key itself.
    fn role(&self) -> DutyRole {
        match self {
            Open { .. }
            | Follow {
                step: Complain | Appeal | Withdraw | Exit,
                ..
            } => Handle,
            Sign { .. } => Approve,
            _ => Review,
        }
    }
    // verus-boundary 3cfeec6cff1d2a9e0565103c129997d93ddea3199ae6610de2225221f9b8e935 Limits the #75 admission check to new work. Withdrawal, revocation, disputes and disposal remain available.
    fn fresh(&self) -> bool {
        matches!(
            self,
            Open { .. }
                | Sign { .. }
                | Follow {
                    step: Escalate | Remind,
                    ..
                }
        )
    }
}
impl Accreditation {
    // verus-boundary 139bbfb7e4a28ebb1192b7ae497f6e9688723c3f28590dbea1f51e94717b873b Joins the registration to the exact synthetic jurisdiction and qualification before checking license_current.
    fn current(&self, rule: &RegionalRule, owner: &str, at: u64) -> bool {
        let p = &self.professional;
        policy::license_current(
            p.region == rule.region && p.qualification == rule.qualification,
            p.subject != owner && self.registrar != p.subject && self.registrar != owner,
            self.revoked.is_some(),
            p.from,
            at,
            p.until,
        )
    }
}
impl ServiceCase {
    // verus-boundary ad6ffed484b6fc315f246cc7b7f22c684d8c5b914faf23e2e06cdc53d8840684 Selects the named immutable history step, without trusting any client-supplied stage.
    fn has(&self, step: &str) -> bool {
        self.events.iter().any(|s| s.operation == step)
    }
    // verus-boundary 05c91f71449fdc4ce9710ecc1bba03377bb95505d9410ed365b908b78261b434 One common consent deadline applies to view, dispatch, renewals and signatures.
    fn consent(&self, at: u64) -> bool {
        !self.has("withdraw") && !self.has("exit") && at < self.consent_until
    }
    // verus-boundary 985b41dabbbb7810d1985bf438f3e7c73764b672d5d445a4e6d2e2449179d85d Resolves the original edition and registration; never silently migrates a case to a replacement regional rule.
    fn authorized(&self, b: &RegulatedBook, at: u64) -> bool {
        let Some(rule) = b.templates.iter().find(|r| r.version == self.version) else {
            return false;
        };
        b.licenses
            .iter()
            .any(|p| p.professional.number == self.number && p.current(&rule.rule, &self.owner, at))
            && policy::service_live(
                self.has("withdraw") || self.has("exit"),
                self.receipt.is_some(),
                self.level,
                rule.rule.escalate_at,
                self.has("escalate"),
                self.consent_until,
                at,
            )
    }
    // verus-boundary 66f83ec8efd0d0f7677d2c383c6012a768ad7bf213140bed8f0271a62df17718 Only a previously verified server report and a current #43 qualified handoff may form the exact synthetic signing bytes.
    fn challenge(&self, b: &RegulatedBook, a: &Officer) -> Option<String> {
        let actor = &a.member.subject;
        let p = b
            .licenses
            .iter()
            .find(|l| l.professional.number == self.number && l.professional.subject == *actor)?;
        let rule = b.templates.iter().find(|r| r.version == self.version)?;
        let w = a.workspace;
        let edition = w.governance.effective(a.at)?;
        let handoff = w.controls.cases.iter().find(|c| {
            c.action == "sign"
                && c.item.object == self.reference
                && c.stage == DispositionStage::Handoff
                && c.steps.len() == 1
                && c.steps[0].actor == self.owner
                && c.steps[0].edition == edition.version
                && c.steps[0].at >= self.at
                && c.item.amount_minor == 0
                && c.item.emergency.is_none()
                && c.item.run.is_none()
                && c.steps[0].chain.iter().all(|g| {
                    g.subject == self.owner && policy::duty_path_time(g.from, g.until, a.at)
                })
        })?;
        let qualified = edition
            .charter
            .article("sign")
            .is_some_and(|x| x.limit == Limit::Qualified)
            && edition
                .charter
                .controls
                .as_ref()?
                .rules
                .iter()
                .any(|r| r.action == "sign" && r.obligation == Obligation::Signature);
        let run = w.workflows.runs.iter().find(|r| {
            r.key == self.reference
                && r.version == rule.rule.flow_version
                && r.trigger == Trigger::Manual
                && r.author == self.owner
                && r.input.values.len() == 1
                && r.input.values.get(FIELD) == Some(&self.reference)
                && r.input.facts.is_empty()
                && r.input.amount_minor == 0
        })?;
        let report = run.reports.first()?;
        let released = !w.controls.halted("sign", Some(actor))
            && !w.controls.halted("sign", Some(&self.owner))
            && !w.controls.halted(&run.flow, Some(&self.owner))
            && w.send_allowed(run, a.at)
            && run.permitted(&w.workflows.versions, a.at)
            && a.grant(Approve).ok() == Some(self.edition);
        if !policy::service_proof(
            self.authorized(b, a.at),
            handoff.steps[0].facts.present,
            qualified,
            run.reports.len() == 1,
            run.result == Some(true)
                && report.state == DispatchState::Completed
                && report.evidence.starts_with("guild:"),
            released,
        ) {
            return None;
        }
        let fingerprint =
            URL_SAFE_NO_PAD.encode(digest(&SHA256, self.material.as_ref()?.as_bytes()).as_ref());
        serde_json::to_string(&(
            "orbit-regulated-simulation-v1",
            &a.member.issuer,
            &a.member.organization_id,
            a.year,
            self.edition,
            &self.reference,
            &self.owner,
            self.consent_until,
            self.level,
            &fingerprint,
            rule,
            p,
            handoff.steps[0].revision,
            report,
        ))
        .ok()
    }
    // verus-boundary aa9ded9c18e1d00ccaccf307ee4999b7c2d2f810cdda6bd671ac0b0a2bdacccb Maps the recorded owner and independent registrar to follow_step, renew_service and service_release. No material in the audit trail.
    fn follow(&mut self, event: RegulatedEvent, step: RegulatedStep) -> Outcome<()> {
        let owner = event.actor == self.owner;
        let live = self.consent(event.at);
        let issued = self.receipt.is_some();
        let independent = !owner
            && self
                .receipt
                .as_ref()
                .is_none_or(|r| r.signer != event.actor);
        let progress = if self.has("correct") {
            3
        } else if self.has("appeal") {
            2
        } else if self.has("complain") {
            1
        } else {
            0
        };
        let permitted = match step {
            Escalate => live && !issued && independent && !self.has("escalate"),
            Complain => policy::follow_step(live, issued, owner, 0, progress),
            Appeal => policy::follow_step(live, issued, owner, 1, progress),
            Correct => policy::follow_step(live, issued, independent, 2, progress),
            Remind => policy::renew_service(
                live && independent,
                issued,
                self.has("remind"),
                self.renew_at,
                event.at,
            ),
            Withdraw => owner && live,
            Exit => owner && !self.has("exit"),
            Dispose => {
                independent
                    && policy::service_release(
                        !live,
                        self.material.is_some(),
                        event.at,
                        self.keep_until,
                    )
            }
        };
        if !permitted || !identifier(&event.evidence) {
            return Err(pending());
        }
        if step == Dispose {
            self.material = None
        }
        self.events.push(event);
        Ok(())
    }
}
impl RegulatedBook {
    // verus-boundary a029b9b0343e3329f42a68a7e6640b0f729a7cec370c9ed2b938c5626bc18e67 Uses the server-published #35 version with one minimal Guild step, no extra input and no prerequisite payload.
    fn validate_rule(rule: &RegionalRule, w: &Workspace) -> bool {
        let single=w.workflows.versions.iter()
            .find(|v| v.revision==rule.flow_version && v.published)
            .is_some_and(|v|{
                let g=&v.graph;
                let Some(entry)=g.nodes.iter().find(|n| n.key==g.entry) else {return false};
                let Action::Decision{allow,..}=&entry.action else{return false};
                g.fields==[FIELD] && g.triggers.contains(&Trigger::Manual) && allow!=&g.entry && g.nodes.iter().any(|n|n.key==*allow)
                && g.nodes.iter().all(|n|{
                  if n.key==g.entry {return true}
                  if n.key==*allow {matches!(&n.action,Action::Guild{parent:None,blockers,..} if blockers.is_empty())}
                  else {matches!(n.action,Action::Exit{..})}
                })
            });
        policy::regional_rule(
            identifier(&rule.region) && identifier(&rule.qualification),
            single,
            check_text(&rule.source),
            rule.escalate_at,
            rule.retention_seconds,
            rule.renewal_seconds,
        )
    }
    // verus-boundary b52ba34d82cca1dade3b942b607392ba02c6130ff546c25b0e0783e20a03037d Parses the public Ed25519 verifier in the independent synthetic register; ring handles signature validation.
    fn register(&mut self, who: &str, p: &Professional, revision: i64, at: u64) -> Outcome<()> {
        if !identifier(&p.number)
            || !person(&p.subject)
            || p.subject == who
            || !check_text(&p.source)
            || !self
                .templates
                .iter()
                .any(|r| r.rule.region == p.region && r.rule.qualification == p.qualification)
            || !URL_SAFE_NO_PAD
                .decode(&p.public_key)
                .is_ok_and(|k| k.len() == 32)
            || self.licenses.iter().any(|r| {
                r.professional.number == p.number
                    || (r.professional.public_key == p.public_key
                        && r.professional.subject != p.subject)
            })
            || !policy::license_current(true, true, false, p.from, at, p.until)
        {
            return Err(pending());
        }
        self.licenses.push(Accreditation {
            version: revision,
            registrar: who.to_owned(),
            professional: p.clone(),
            at,
            revoked: None,
        });
        Ok(())
    }
    // verus-boundary a70b4dd72e87e6da237490b2a9f15be29c91aa02d944eae65b876d50047c93fa Binds personal consent, the explicit business reference, regional edition and independent license. A new rule does not silently reclassify stored work.
    fn open(&mut self, a: &Officer, edition: i64, r: &RegulatedRequest) -> Outcome<()> {
        let who = &a.member.subject;
        let rule = self
            .templates
            .iter()
            .rev()
            .find(|t| t.rule.region == r.region)
            .ok_or_else(pending)?;
        let p = self
            .licenses
            .iter()
            .find(|l| l.professional.number == r.number)
            .ok_or_else(pending)?;
        let valid = r
            .reference
            .strip_prefix(&format!("{}:", a.year))
            .is_some_and(person)
            && !self.cases.iter().any(|c| c.reference == r.reference)
            && !a
                .workspace
                .workflows
                .runs
                .iter()
                .any(|x| x.key == r.reference)
            && !a
                .workspace
                .controls
                .cases
                .iter()
                .any(|x| x.action == "sign" && x.item.object == r.reference);
        if !policy::case_open(
            p.current(&rule.rule, who, a.at),
            r.version == rule.version,
            valid,
            rule.registrar != *who && rule.registrar != p.professional.subject,
            r.consent
                && r.consent_until > a.at
                && r.consent_until <= 253402300799
                && identifier(&r.material),
            r.level,
        ) {
            return Err(pending());
        }
        self.cases.push(ServiceCase {
            reference: r.reference.clone(),
            edition,
            owner: who.clone(),
            at: a.at,
            region: r.region.clone(),
            version: r.version,
            number: r.number.clone(),
            level: r.level,
            consent_until: r.consent_until,
            material: Some(r.material.clone()),
            keep_until: a.at + rule.rule.retention_seconds,
            renew_at: a.at + rule.rule.renewal_seconds,
            events: vec![],
            receipt: None,
        });
        Ok(())
    }
    // verus-boundary 4a5fe8621221736c543e9f0292437e000b800d3d769d9c1dfa3caa1f73fcb0b3 The challenge is regenerated from both authority sources in the guarded charter revision. A replay never advances the case twice.
    fn apply(&mut self, a: &Officer, c: &RegulatedCommand, revision: i64) -> Outcome<()> {
        let at = a.at;
        let who = &a.member.subject;
        let event = |op: String, evidence: &str| RegulatedEvent {
            revision,
            actor: who.clone(),
            at,
            operation: op,
            evidence: evidence.into(),
        };
        match &c.action {
            Publish { rule } => {
                if !Self::validate_rule(rule, a.workspace) {
                    return Err(pending());
                }
                self.templates.push(RegionalEdition {
                    version: revision,
                    registrar: who.clone(),
                    at,
                    rule: rule.clone(),
                });
            }
            Qualify { professional } => self.register(who, professional, revision, at)?,
            Revoke { number, evidence } => {
                let p = self
                    .licenses
                    .iter_mut()
                    .find(|p| p.professional.number == *number)
                    .ok_or(Failure::Missing)?;
                if p.revoked.is_some() || p.professional.subject == *who || !identifier(evidence) {
                    return Err(pending());
                }
                p.revoked = Some(event("revoke".into(), evidence));
            }
            Open { request } => self.open(a, c.edition, request)?,
            Sign {
                reference,
                signature,
            } => {
                let i = self
                    .cases
                    .iter()
                    .position(|s| s.reference == *reference)
                    .ok_or_else(pending)?;
                let row = &self.cases[i];
                let msg = row.challenge(self, a).ok_or_else(pending)?;
                let p = self
                    .licenses
                    .iter()
                    .find(|l| l.professional.number == row.number)
                    .ok_or_else(pending)?;
                let key = URL_SAFE_NO_PAD
                    .decode(&p.professional.public_key)
                    .map_err(|_| pending())?;
                let sig = URL_SAFE_NO_PAD.decode(signature).map_err(|_| pending())?;
                let verified = UnparsedPublicKey::new(&ED25519, key)
                    .verify(msg.as_bytes(), &sig)
                    .is_ok();
                if !policy::professional_sign(
                    p.professional.subject == *who,
                    row.receipt.is_none(),
                    row.edition == c.edition,
                    verified,
                ) {
                    return Err(pending());
                }
                self.cases[i].receipt = Some(ServiceReceipt {
                    revision,
                    signer: who.clone(),
                    at,
                    message: msg,
                    signature: signature.clone(),
                });
            }
            Follow {
                reference,
                step,
                evidence,
            } => {
                let i = self
                    .cases
                    .iter()
                    .position(|s| s.reference == *reference)
                    .ok_or(Failure::Missing)?;
                let row = &self.cases[i];
                let p = self
                    .licenses
                    .iter()
                    .find(|l| l.professional.number == row.number)
                    .ok_or_else(pending)?;
                if matches!(step, Escalate | Correct | Remind) && p.professional.subject == *who {
                    return Err(pending());
                }
                self.cases[i].follow(
                    event(format!("{step:?}").to_ascii_lowercase(), evidence),
                    *step,
                )?;
            }
        }
        Ok(())
    }
}
impl Officer<'_> {
    // verus-boundary 055ef775b5cc001606e65cebf8efe906929669d8ef2699541920668c084213b6 Project the applicant's material reference only to them and the named professional while consent is active. Reviewers see the retention checklist.
    fn regulated_view(&self, b: RegulatedBook, revision: i64) -> Outcome<RegulatedView> {
        let (edition, roles) = self.roles()?;
        let who = &self.member.subject;
        let reviewer = roles.contains(&Review);
        let mut cases = vec![];
        for item in &b.cases {
            let owner = roles.contains(&Handle) && item.owner == *who;
            let signer = roles.contains(&Approve)
                && b.licenses.iter().any(|l| {
                    l.professional.number == item.number && l.professional.subject == *who
                });
            let active = item.consent(self.at);
            let challenge = if signer {
                item.challenge(&b, self)
            } else {
                None
            };
            if !policy::case_visible(
                owner,
                reviewer,
                signer,
                challenge.is_some(),
                item.receipt.as_ref().is_some_and(|r| r.signer == *who),
            ) {
                continue;
            }
            let mut case = item.clone();
            if !policy::can_examine(owner, signer, active, challenge.is_some()) {
                case.material = None
            }
            let renewal_due = policy::renew_service(
                active,
                item.receipt.is_some(),
                item.has("remind"),
                item.renew_at,
                self.at,
            );
            cases.push(ServiceRecord {
                case,
                active,
                renewal_due,
                challenge,
            });
        }
        let licenses = b
            .licenses
            .into_iter()
            .filter(|l| reviewer || l.professional.subject == *who)
            .collect();
        Ok(RegulatedView {
            issuer: self.member.issuer.clone(),
            organization_id: self.member.organization_id.clone(),
            subject: who.clone(),
            year: self.year,
            edition,
            revision,
            roles,
            templates: b.templates,
            licenses,
            cases,
        })
    }
}
// verus-boundary 0cdd1a5edd99667dac16f03006d63ff645553c36c76d097df75aaed4e98f0f52 Check the single reserved step input on pending-list generation and again before each external send. No private record is serialized to Guild.
pub(crate) async fn service_job(
    app: &App,
    m: &CompanyMember,
    job: &Dispatch,
) -> crate::Result<bool> {
    let Some(reference) = job.values.get(FIELD) else {
        return Ok(true);
    };
    let Some(year) = reference
        .split_once(':')
        .and_then(|(y, _)| y.parse::<u32>().ok())
    else {
        return Ok(false);
    };
    let book = Cabinet {
        app,
        member: m,
        year,
        collection: "orbitRegulated",
    }
    .load::<RegulatedBook>()
    .await
    .map_err(|_| {
        crate::ApiError(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "regulated_unavailable",
        )
    })?
    .records;
    let Some(c) = book.cases.iter().find(|x| x.reference == *reference) else {
        return Ok(false);
    };
    let w = ledger(app, m).load().await.map_err(|_| {
        crate::ApiError(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "regulated_unavailable",
        )
    })?;
    let Some(run) = w.workflows.runs.iter().find(|r| r.id == job.run) else {
        return Ok(false);
    };
    let at = now();
    let a = Officer {
        member: m,
        year,
        workspace: &w,
        at,
        action: "regulated",
    };
    Ok(policy::case_job(
        c.owner == m.subject && job.subject == m.subject,
        book.templates.iter().any(|t| {
            t.version == c.version
                && t.rule.flow_version == job.version
                && run.version == job.version
        }),
        run.trigger == Trigger::Manual,
        job.values.len() == 1 && run.input.facts.is_empty() && run.input.amount_minor == 0,
        run.key == *reference && run.reports.is_empty() && run.input.values == job.values,
        w.send_allowed(run, at)
            && run.permitted(&w.workflows.versions, at)
            && a.grant(Handle).ok() == Some(c.edition)
            && c.authorized(&book, at)
            && !w.controls.halted("sign", Some(&m.subject)),
    ))
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/regulated",operation_id="getOrbitRegulated",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=RegulatedView),(status=401,description="Sign in"),(status=403,description="Missing annual mandate"),(status=404,description="Not a member"),(status=503,description="Unavailable")))]
// verus-boundary 2ab7fd8d10dfcf713aadba8313163447074abdbfc4684435478b57d615348209 Reads restricted evidence independently, then resolves the current charter and filters the HTTP projection.
pub(super) async fn regulated_read(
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
        collection: "orbitRegulated",
    }
    .load::<RegulatedBook>()
    .await?;
    let workspace = ledger(&a, &member).load().await?;
    let actor = Officer {
        action: "regulated",
        member: &member,
        workspace: &workspace,
        year,
        at: now(),
    };
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(actor.regulated_view(book.records, book.revision)?),
    ))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/regulated",operation_id="commitOrbitRegulated",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),request_body=RegulatedCommand,security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Missing personal mandate"),(status=404,description="Not a member"),(status=409,description="Unresolved dependency or stale command"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed")))]
// verus-boundary 8c2ac542651e56a4c5cc2969bf1981f03d80aa8c4bd69e54866b7f5a0a58e28d Uses the same typed fresh predicate for preflight and transaction admission. Rechecks the signing challenge under the charter guard.
pub(super) async fn regulated_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let member = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd: RegulatedCommand = parse(&h, &bytes)?;
    let year = cmd.year;
    let cabinet = Cabinet {
        app: &a,
        member: &member,
        year,
        collection: "orbitRegulated",
    };
    // Retain the same private revision for the second clock check under the charter guard.
    let new_work = cmd.action.fresh();
    let staged = if new_work {
        let context = ledger(&a, &member).load().await?;
        Officer {
            action: "regulated",
            member: &member,
            workspace: &context,
            year,
            at: now(),
        }
        .authorize(cmd.action.role(), cmd.edition)?;
        let snapshot = cabinet.load::<RegulatedBook>().await?;
        if snapshot.revision < cmd.expected_revision {
            return Err(pending());
        }
        if snapshot.revision == cmd.expected_revision {
            super::admit_new(&a, &member.issuer, &member.organization_id, None)
                .await
                .map_err(Failure::Auth)?;
            Some(snapshot.records)
        } else {
            None
        }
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
                let officer = Officer {
                    action: "regulated",
                    member: &member,
                    workspace,
                    year,
                    at,
                };
                officer.authorize(cmd.action.role(), cmd.edition)?;
                if let (Some(b), Sign { reference, .. }) = (&staged, &cmd.action) {
                    b.cases
                        .iter()
                        .find(|c| c.reference == *reference)
                        .and_then(|c| c.challenge(b, &officer))
                        .ok_or_else(pending)?;
                }
                Ok(())
            },
            |records: &mut RegulatedBook, workspace, revision, at| {
                records.apply(
                    &Officer {
                        action: "regulated",
                        member: &member,
                        workspace,
                        year,
                        at,
                    },
                    &cmd,
                    revision,
                )
            },
        )
        .await
        .map(Json)
}

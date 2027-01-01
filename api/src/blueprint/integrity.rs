//! No risk, report, reporter identity or receipt is part of the general blueprint.
use super::{
    accounting::check_text, annual_member, governance::person, ledger, model::identifier, parse,
    policy, private::Cabinet, request_key, AnnualDuty, App, Bytes, CompanyMember, DutyRole,
    Failure, FiscalYear, HeaderMap, JournalStamp, Json, Method, Outcome, Path, Receipt, State,
    Workspace,
};
use crate::identity::now;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum RiskTreatment {
    Avoid,
    Reduce,
    Transfer,
    Accept,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ConcernKind {
    Report,
    Conflict,
    Gift,
    ThirdParty,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum RiskState {
    Unknown,
    OutOfScope,
    Assess,
    Escalate,
    Reassess,
    Remediate,
    Retest,
    Sample,
    Ready,
    Closed,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ObligationInput {
    pub key: String,
    pub region: String,
    pub business: String,
    pub source: String,
    pub from: u64,
    pub until: u64,
    pub position: String,
    pub control: String,
    pub evidence: String,
    pub cycle: u64,
    pub impact: u8,
    pub likelihood: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RiskNote {
    pub stamp: JournalStamp,
    pub evidence: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RiskAssessment {
    pub record: RiskNote,
    pub applicable: Option<bool>,
    pub appetite: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RiskDecision {
    pub record: RiskNote,
    pub treatment: RiskTreatment,
    pub residual: u8,
    pub until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AuditResult {
    pub record: RiskNote,
    pub passed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AuditSample {
    pub population: Vec<i64>,
    pub selected: i64,
    pub result: AuditResult,
    pub repairs: Vec<RiskNote>,
    pub retests: Vec<AuditResult>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ControlRisk {
    pub obligation: ObligationInput,
    pub registered: JournalStamp,
    pub assessments: Vec<RiskAssessment>,
    pub decisions: Vec<RiskDecision>,
    pub executions: Vec<RiskNote>,
    pub audits: Vec<AuditSample>,
    pub closures: Vec<RiskNote>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RiskRow {
    pub risk: ControlRisk,
    pub state: RiskState,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ConcernFinding {
    pub record: RiskNote,
    pub risk: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ConfidentialConcern {
    pub category: ConcernKind,
    pub handler: String,
    pub submission: RiskNote,
    pub finding: Option<ConcernFinding>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IntegrityCommand {
    pub year: u32,
    pub edition: i64,
    pub expected_revision: i64,
    pub action: IntegrityAction,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IntegrityView {
    pub issuer: String,
    pub subject: String,
    pub organization_id: String,
    pub year: u32,
    pub edition: i64,
    pub revision: i64,
    pub roles: Vec<DutyRole>,
    pub intake: Vec<ConcernKind>,
    pub risks: Vec<RiskRow>,
    pub inbox: Vec<ConfidentialConcern>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Register {
    pub risks: Vec<ControlRisk>,
    pub concerns: Vec<ConfidentialConcern>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(
    deny_unknown_fields,
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum IntegrityAction {
    Register {
        obligation: ObligationInput,
    },
    Assess {
        key: String,
        applicable: Option<bool>,
        appetite: u8,
        evidence: String,
    },
    Respond {
        key: String,
        treatment: RiskTreatment,
        residual: u8,
        until: u64,
        evidence: String,
    },
    Execute {
        key: String,
        evidence: String,
    },
    Sample {
        key: String,
        selected: i64,
        passed: bool,
        evidence: String,
    },
    Repair {
        key: String,
        evidence: String,
    },
    Retest {
        key: String,
        passed: bool,
        evidence: String,
    },
    Close {
        key: String,
        evidence: String,
    },
    Submit {
        category: ConcernKind,
        handler: String,
        evidence: String,
    },
    Resolve {
        category: ConcernKind,
        submission: i64,
        key: String,
        evidence: String,
    },
}

use DutyRole::{Approve, Handle, Review};
use IntegrityAction::*;
// verus-boundary 96cdc7d6e8129503c02d63c5eb9c7f52d4abb18c55cd95bcae307a7280e58fd1 Encodes the fixed error without disclosing personal information.
fn denied() -> Failure {
    Failure::Auth(crate::DENIED)
}
// verus-boundary 9792a080db786e1c07cef30987e15a2dbda0e6a678b7460272a043e75c0f4688 Encodes an unmet control dependency with a stable transport code.
fn blocked() -> Failure {
    Failure::Conflict("risk_pending")
}

impl ConcernKind {
    // verus-boundary 7547e91ff5ea154ae003de3ef5d1c7de0e2a0d6e449f9696726ec779eca4af76 Maps the four wire categories to named charter objects.
    fn scope(self, year: u32) -> String {
        let key = match self {
            Self::Report => "report",
            Self::Conflict => "conflict",
            Self::Gift => "gift",
            Self::ThirdParty => "thirdParty",
        };
        format!("{year}:{key}")
    }
}

pub(super) struct Authority<'a> {
    pub member: &'a CompanyMember,
    pub year: u32,
    pub workspace: &'a Workspace,
    pub at: u64,
}

impl Authority<'_> {
    // verus-boundary e83fd5c420ab6e4d5d54e7c7edbd512aa74dd54d3b9bf0e71dcf3aac70754da5 Looks up the effective personal annual_duty chain, optionally narrowed to a reporting class.
    fn mandate(
        &self,
        actor: &str,
        role: DutyRole,
        category: Option<ConcernKind>,
        amount: u8,
    ) -> Outcome<(i64, Vec<super::DutyGrant>)> {
        let scope = category.map(|c| c.scope(self.year));
        let action = if scope.is_some() {
            "confidence"
        } else {
            "integrity"
        };
        let request = AnnualDuty {
            action,
            role: Some(role),
            year: self.year,
            amount: u64::from(amount),
            at: self.at,
        };
        if actor != self.member.subject {
            return Err(denied());
        }
        self.workspace
            .scoped_duty(actor, &self.member.role, request, scope.as_ref())
    }

    // verus-boundary 93b73e7383ef284a51fbfb7c6853df2de7c8f467065eda2ab162f98f0a915cc6 Resolves annual_duty and exact action before receipt recovery; historical journal stamps capture its original grant chain.
    pub(super) fn stamp(&self, cmd: &IntegrityCommand, revision: i64) -> Outcome<JournalStamp> {
        let (role, category, score) = match &cmd.action {
            Submit {
                category, handler, ..
            } => {
                let scope = category.scope(self.year);
                let nominate = self
                    .workspace
                    .governance
                    .effective(self.at)
                    .and_then(|e| e.charter.controls.as_ref())
                    .and_then(|p| p.rules.iter().find(|r| r.action == "confidence"))
                    .is_some_and(|r| {
                        r.grants.iter().any(|g| {
                            g.subject == *handler
                                && g.role == Review
                                && g.via.is_none()
                                && g.need.personal()
                                && g.need.scope == "confidence"
                                && policy::duty_path_time(g.from, g.until, self.at)
                                && g.objects.contains(&self.year.to_string())
                                && g.objects.contains(&scope)
                        })
                    });
                if !policy::confidential_recipient(
                    person(handler),
                    *handler != self.member.subject,
                    nominate,
                    !self.workspace.controls.halted("confidence", Some(handler)),
                ) {
                    return Err(denied());
                }
                (Handle, Some(*category), 0)
            }
            Resolve { category, .. } => {
                self.mandate(&self.member.subject, Review, None, 0)?;
                (Review, Some(*category), 0)
            }
            Assess { appetite, .. } => (Approve, None, *appetite),
            Respond {
                treatment: RiskTreatment::Accept,
                residual,
                ..
            } => (Approve, None, *residual),
            Sample { .. } | Retest { .. } => (Review, None, 0),
            Close { .. } => (Approve, None, 0),
            _ => (Handle, None, 0),
        };
        let actor = &self.member.subject;
        let (edition, chain) = self.mandate(actor, role, category, score)?;
        if !policy::integrity_mandate(
            person(actor),
            !chain.is_empty(),
            cmd.year == self.year,
            policy::current_publication(edition, cmd.edition),
        ) {
            return Err(denied());
        }
        Ok(JournalStamp {
            revision,
            subject: actor.clone(),
            chain,
            edition,
            at: self.at,
        })
    }

    // verus-boundary 24da2115b797448de126fc57765397bf474017abc46ea8c542c40e8ca9679e79 Filters each private case by confidential_recipient and current class-specific mandate; the general register is projected separately.
    pub(super) fn view(&self, register: Register, revision: i64) -> Outcome<IntegrityView> {
        let actor = &self.member.subject;
        let roles: Vec<_> = [Handle, Approve, Review]
            .into_iter()
            .filter(|r| self.mandate(actor, *r, None, 0).is_ok())
            .collect();
        let categories = [
            ConcernKind::Report,
            ConcernKind::Conflict,
            ConcernKind::Gift,
            ConcernKind::ThirdParty,
        ];
        let can = |r, c| self.mandate(actor, r, Some(c), 0).is_ok();
        let intake: Vec<_> = categories.into_iter().filter(|c| can(Handle, *c)).collect();
        let reviewers: Vec<_> = categories.into_iter().filter(|c| can(Review, *c)).collect();
        if roles.is_empty() && intake.is_empty() && reviewers.is_empty() {
            return Err(denied());
        }
        let edition = self
            .workspace
            .governance
            .effective(self.at)
            .ok_or_else(denied)?
            .version;
        let risks = if roles.is_empty() {
            vec![]
        } else {
            register
                .risks
                .into_iter()
                .map(|risk| RiskRow {
                    state: risk.state(self.at),
                    risk,
                })
                .collect()
        };
        let inbox = register
            .concerns
            .into_iter()
            .filter(|c| {
                policy::confidential_recipient(
                    person(actor),
                    c.submission.stamp.subject != *actor,
                    c.handler == *actor,
                    reviewers.contains(&c.category),
                )
            })
            .collect();
        Ok(IntegrityView {
            issuer: self.member.issuer.clone(),
            subject: actor.clone(),
            organization_id: self.member.organization_id.clone(),
            year: self.year,
            revision,
            edition,
            roles,
            intake,
            risks,
            inbox,
        })
    }
}

impl ControlRisk {
    // verus-boundary 8619ffa5b2db657eb8d31ef76ea96dae8a9abac4eccf69f5f87cd973b7e4f104 Project the latest independent audit and outstanding repair into exception status without discarding preceding failed results.
    fn pending(&self) -> Option<RiskState> {
        let a = self.audits.last()?;
        let result = a.retests.last().unwrap_or(&a.result);
        match policy::repair_state(
            result.passed,
            a.repairs.last().map_or(0, |x| x.stamp.revision),
            result.record.stamp.revision,
        ) {
            0 => None,
            1 => Some(RiskState::Remediate),
            _ => Some(RiskState::Retest),
        }
    }

    // verus-boundary e49f50269aeaf7e8f8e3d849fe60c296829236ed91cb960fcb55dbbcea9bcf54 Resolve the latest dated records into control_effective. New assessments, treatments or executions invalidate prior samples.
    pub(super) fn state(&self, at: u64) -> RiskState {
        use RiskState::*;
        let o = &self.obligation;
        if let Some(open) = self.pending() {
            return open;
        }
        let Some(a) = self.assessments.last() else {
            return Unknown;
        };
        if !policy::duty_path_time(o.from, o.until, at) {
            return Reassess;
        }
        let decision = self.decisions.last();
        match policy::treatment_state(
            a.applicable.is_some(),
            a.applicable == Some(true),
            decision.is_some(),
            decision
                .is_some_and(|d| d.record.stamp.revision > a.record.stamp.revision && at < d.until),
            decision.is_some_and(|d| d.residual <= a.appetite),
        ) {
            0 => return Unknown,
            1 => return OutOfScope,
            2 => return Assess,
            3 => return Reassess,
            4 => return Escalate,
            _ => {}
        }
        let Some(d) = decision else { return Assess };
        let Some(last) = self.executions.last() else {
            return Sample;
        };
        if !policy::control_fresh(last.stamp.at, at, o.until, o.cycle)
            && self
                .audits
                .last()
                .and_then(|a| a.repairs.last())
                .is_none_or(|r| !policy::control_fresh(r.stamp.at, at, o.until, o.cycle))
        {
            return Escalate;
        }
        let Some(audit) = self.audits.last() else {
            return Sample;
        };
        let result = audit.retests.last().unwrap_or(&audit.result);
        if !policy::control_effective(
            a.applicable == Some(true),
            policy::duty_path_time(o.from, d.until, at),
            audit.population.last() == Some(&last.stamp.revision)
                && last.stamp.revision > d.record.stamp.revision,
            policy::control_fresh(
                audit.repairs.last().unwrap_or(last).stamp.at,
                at,
                o.until,
                o.cycle,
            ),
            result.passed,
            d.residual <= a.appetite,
            policy::control_fresh(result.record.stamp.at, at, d.until, o.cycle),
        ) {
            return Escalate;
        }
        if self
            .closures
            .last()
            .is_some_and(|c| c.stamp.revision > result.record.stamp.revision)
        {
            Closed
        } else {
            Ready
        }
    }

    // verus-boundary 01c4759600efc552de81db9dc3356b22369046ca612faffe9eb7349888547f71 Maps snapshots of the execution population and recorded principal paths to independent_sample and exception_retest.
    fn audit(&mut self, note: RiskNote, selected: Option<i64>, passed: bool) -> Outcome<()> {
        let at = note.stamp.at;
        let o = &self.obligation;
        let independent = self
            .executions
            .iter()
            .all(|x| super::settlement::independent(&x.stamp, &note.stamp))
            && super::settlement::independent(&self.registered, &note.stamp);
        let previous = self.pending();
        if let Some(id) = selected {
            let decision = self.decisions.last().ok_or_else(blocked)?;
            let population: Vec<_> = self
                .executions
                .iter()
                .filter(|e| {
                    e.stamp.revision > decision.record.stamp.revision
                        && policy::control_fresh(e.stamp.at, at, decision.until, o.cycle)
                })
                .map(|e| e.stamp.revision)
                .collect();
            if !policy::independent_sample(
                independent,
                population.contains(&id),
                self.assessments.last().is_some_and(|a| {
                    a.applicable == Some(true)
                        && a.record.stamp.revision < decision.record.stamp.revision
                }),
                self.executions.iter().all(|e| e.evidence != note.evidence),
                previous.is_some(),
            ) {
                return Err(blocked());
            }
            self.audits.push(AuditSample {
                population,
                selected: id,
                result: AuditResult {
                    record: note,
                    passed,
                },
                repairs: vec![],
                retests: vec![],
            });
        } else {
            let a = self.audits.last_mut().ok_or_else(blocked)?;
            let repair = a.repairs.last().ok_or_else(blocked)?;
            if !policy::exception_retest(
                previous == Some(RiskState::Retest),
                repair.stamp.revision > a.retests.last().unwrap_or(&a.result).record.stamp.revision,
                independent && super::settlement::independent(&repair.stamp, &note.stamp),
                repair.evidence != note.evidence
                    && note.evidence != a.result.record.evidence
                    && a.retests.iter().all(|r| r.record.evidence != note.evidence),
                policy::control_fresh(repair.stamp.at, at, o.until, o.cycle),
            ) {
                return Err(blocked());
            }
            a.retests.push(AuditResult {
                record: note,
                passed,
            });
        }
        Ok(())
    }

    // verus-boundary c9c621dd146f25d3c2520d83c7cca98f5c994114f83809cc4eec3eb28da84e96 Decodes applicability, control ownership, dated evidence and retained approval chain into verified risk and closure predicates.
    fn update(&mut self, action: &IntegrityAction, note: RiskNote) -> Outcome<()> {
        use IntegrityAction::*;
        let s = &note.stamp;
        let at = s.at;
        let o = &self.obligation;
        let owner = s.subject == self.registered.subject;
        let current = policy::duty_path_time(o.from, o.until, at);
        let assessment = self.assessments.last();
        let applicable = assessment.is_some_and(|a| a.applicable == Some(true));
        let prior = self.pending();
        if !current {
            return Err(blocked());
        }
        match action {
            Assess {
                applicable,
                appetite,
                ..
            } => {
                if !policy::set_appetite(
                    *appetite,
                    super::settlement::independent(&self.registered, s),
                    prior.is_some(),
                ) {
                    return Err(blocked());
                }
                self.assessments.push(RiskAssessment {
                    record: note,
                    applicable: *applicable,
                    appetite: *appetite,
                });
            }
            Respond {
                treatment,
                residual,
                until,
                ..
            } => {
                let a = assessment.ok_or_else(blocked)?;
                let accept = *treatment == RiskTreatment::Accept;
                let last = self.decisions.last();
                let authorized = if accept {
                    super::settlement::independent(&self.registered, s)
                } else {
                    owner
                };
                if !policy::risk_response(
                    policy::treatment_allowed(
                        applicable,
                        prior.is_none(),
                        authorized,
                        last.is_some_and(|x| x.treatment == RiskTreatment::Accept),
                        last.is_some_and(|x| at < x.until),
                        last.is_some_and(|x| x.record.stamp.revision < a.record.stamp.revision),
                    ),
                    *residual,
                    o.impact * o.likelihood,
                    *treatment == RiskTreatment::Avoid,
                    accept,
                    a.appetite,
                    at < *until && *until <= o.until && s.chain.iter().all(|g| *until <= g.until),
                ) {
                    return Err(blocked());
                }
                self.decisions.push(RiskDecision {
                    record: note,
                    treatment: *treatment,
                    residual: *residual,
                    until: *until,
                });
            }
            Execute { .. } => {
                let d = self.decisions.last().ok_or_else(blocked)?;
                if !policy::control_execution(
                    applicable,
                    assessment.is_some_and(|a| a.record.stamp.revision < d.record.stamp.revision),
                    prior.is_none() && at < d.until,
                    owner,
                    self.executions.iter().all(|e| e.evidence != note.evidence),
                ) {
                    return Err(blocked());
                }
                self.executions.push(note);
            }
            Sample {
                selected, passed, ..
            } => self.audit(note, Some(*selected), *passed)?,
            Repair { .. } => {
                let a = self.audits.last_mut().ok_or_else(blocked)?;
                let stale = a
                    .repairs
                    .last()
                    .is_some_and(|x| !policy::control_fresh(x.stamp.at, at, o.until, o.cycle));
                if !policy::repair_due(
                    owner,
                    prior == Some(RiskState::Remediate),
                    prior == Some(RiskState::Retest),
                    stale,
                    a.repairs.iter().all(|r| r.evidence != note.evidence),
                    super::settlement::independent(&a.result.record.stamp, s),
                ) {
                    return Err(blocked());
                }
                a.repairs.push(note);
            }
            Retest { passed, .. } => self.audit(note, None, *passed)?,
            Close { .. } => {
                let d = self.decisions.last().ok_or_else(blocked)?;
                if !policy::risk_closure(
                    self.state(at) == RiskState::Ready,
                    super::settlement::independent(&self.registered, s),
                    s.chain
                        .iter()
                        .all(|g| g.amount_minor >= u64::from(d.residual)),
                ) {
                    return Err(blocked());
                }
                self.closures.push(note);
            }
            _ => return Err(blocked()),
        }
        Ok(())
    }
}

impl Register {
    // verus-boundary f403d9d7ae463672263b283a5c2ceaf25b7bcd31c0a23df601eb998df7ac99a1 Projects typed requests into obligation_period, confidential_recipient and the dated control history. Confidential links point only towards a closed control.
    pub(super) fn apply(
        &mut self,
        actor: &Authority,
        cmd: &IntegrityCommand,
        revision: i64,
    ) -> Outcome<()> {
        let stamp = actor.stamp(cmd, revision)?;
        let note = |evidence: &String| {
            if check_text(evidence) {
                Ok(RiskNote {
                    stamp: stamp.clone(),
                    evidence: evidence.clone(),
                })
            } else {
                Err(blocked())
            }
        };
        let risk = |key: &String| self.risks.iter().position(|r| r.obligation.key == *key);
        match &cmd.action {
            IntegrityAction::Register { obligation: o } => {
                if !identifier(&o.key)
                    || risk(&o.key).is_some()
                    || ![
                        &o.region,
                        &o.business,
                        &o.source,
                        &o.position,
                        &o.control,
                        &o.evidence,
                    ]
                    .into_iter()
                    .all(|s| check_text(s))
                    || !policy::safe_minor(o.until)
                    || !policy::obligation_period(
                        o.impact,
                        o.likelihood,
                        o.from,
                        o.until,
                        stamp.at,
                        o.cycle,
                    )
                {
                    return Err(blocked());
                }
                self.risks.push(ControlRisk {
                    obligation: o.clone(),
                    registered: stamp,
                    assessments: vec![],
                    decisions: vec![],
                    executions: vec![],
                    audits: vec![],
                    closures: vec![],
                });
            }
            Submit {
                category,
                handler,
                evidence,
            } => {
                self.concerns.push(ConfidentialConcern {
                    category: *category,
                    handler: handler.clone(),
                    submission: note(evidence)?,
                    finding: None,
                });
            }
            Resolve {
                category,
                submission,
                key,
                evidence,
            } => {
                let c = self
                    .concerns
                    .iter_mut()
                    .find(|c| {
                        c.submission.stamp.revision == *submission
                            && policy::confidential_recipient(
                                c.category == *category,
                                c.submission.stamp.subject != stamp.subject,
                                c.handler == stamp.subject,
                                c.finding.is_none(),
                            )
                    })
                    .ok_or_else(denied)?;
                if self.risks[risk(key).ok_or_else(blocked)?].state(stamp.at) != RiskState::Closed {
                    return Err(blocked());
                }
                c.finding = Some(ConcernFinding {
                    record: note(evidence)?,
                    risk: key.clone(),
                });
            }
            Assess { key, evidence, .. }
            | Respond { key, evidence, .. }
            | Execute { key, evidence }
            | Sample { key, evidence, .. }
            | Repair { key, evidence }
            | Retest { key, evidence, .. }
            | Close { key, evidence } => {
                let i = risk(key).ok_or_else(blocked)?;
                self.risks[i].update(&cmd.action, note(evidence)?)?;
            }
        }
        Ok(())
    }
}

#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/integrity",operation_id="getOrbitIntegrity",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=IntegrityView),(status=401,description="Sign in"),(status=403,description="Missing annual mandate"),(status=404,description="Not a member"),(status=503,description="Unavailable")))]
// verus-boundary 144049fe9240ab05f91ebe14ee38e7205a84cac73ed03ce727688cebf2cd5121 Reads restricted evidence independently, then resolves the current charter and filters the HTTP projection.
pub(super) async fn integrity_read(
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
        collection: "orbitIntegrity",
    }
    .load::<Register>()
    .await?;
    let workspace = ledger(&a, &member).load().await?;
    let actor = Authority {
        member: &member,
        workspace: &workspace,
        year,
        at: now(),
    };
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(actor.view(book.records, book.revision)?),
    ))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/integrity",operation_id="commitOrbitIntegrity",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),request_body=IntegrityCommand,security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Missing personal mandate"),(status=404,description="Not a member"),(status=409,description="Unresolved control or stale command"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed")))]
// verus-boundary 590361f0aa566136976e436456a4e53654429591fbef99866900c00207f09399 Authenticates the original request once and submits a private CAS with fresh typed authorization on replay.
pub(super) async fn integrity_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let member = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd: IntegrityCommand = parse(&h, &bytes)?;
    let year = cmd.year;
    let cabinet = Cabinet {
        app: &a,
        member: &member,
        year,
        collection: "orbitIntegrity",
    };
    cabinet
        .commit(
            request_key(&h)?,
            cmd.expected_revision,
            &cmd,
            |workspace, at| {
                Authority {
                    member: &member,
                    workspace,
                    year,
                    at,
                }
                .stamp(&cmd, 0)
                .map(|_| ())
            },
            |records: &mut Register, workspace, revision, at| {
                records.apply(
                    &Authority {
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

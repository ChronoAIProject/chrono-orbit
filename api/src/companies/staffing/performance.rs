//! Manual evidence is retained in immutable commands. A score never grants access or transfers funds.
use super::*;
use crate::performance_policy as rules;

#[derive(Serialize, Deserialize, Clone, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Weights {
    quality: u32,
    time: u32,
    customer: u32,
    safety: u32,
    cost: u32,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Period {
    position: String,
    start: i64,
    end: i64,
    minimum: u32,
    baseline_minor: i64,
    weights: Weights,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct WorkSample {
    work: String,
    at: i64,
    evidence: Option<String>,
    rework: Option<bool>,
    on_time: Option<bool>,
    accepted: Option<bool>,
    safe: Option<bool>,
    cost_minor: Option<i64>,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum ReviewOrder {
    Publish {
        terms: Period,
    },
    Assess {
        period: String,
        appointment: String,
        samples: Vec<WorkSample>,
        conflict: bool,
    },
    Appeal {
        result: String,
        reason: String,
    },
    Reconsider {
        result: String,
        samples: Vec<WorkSample>,
        conflict: bool,
        reason: String,
    },
    Develop {
        result: String,
        plan: String,
        points: u32,
    },
    Retest {
        result: String,
        before: String,
        after: String,
    },
    Nominate {
        result: String,
        trial: String,
        track: String,
    },
    Appoint {
        nomination: String,
        share: u32,
        #[serde(rename = "costMinor")]
        cost_minor: i64,
    },
}
#[derive(Serialize, Deserialize, ToSchema)]
pub(super) struct Evaluation {
    id: String,
    author: String,
    period: String,
    appointment: String,
    prior: Option<String>,
    count: u32,
    quality: u32,
    time: u32,
    customer: u32,
    safety: u32,
    cost: u32,
    points: Option<u64>,
    reasons: BTreeSet<String>,
}
#[derive(Serialize, Deserialize, ToSchema)]
pub(super) struct Incentive {
    id: String,
    result: String,
    plan: String,
    points: u32,
}
#[derive(Serialize, Deserialize, ToSchema)]
pub(super) struct Training {
    id: String,
    result: String,
    before: u32,
    after: u32,
}
#[derive(Serialize, Deserialize, Default, ToSchema)]
pub(super) struct Performance {
    results: Vec<Evaluation>,
    incentives: Vec<Incentive>,
    training: Vec<Training>,
}

use ReviewOrder::*;

// verus-boundary 06dd5e6174b0c4c87e1b495671457cbacd314ba19f9f1cc45b58f4499f401342 Count each work reference once. Conflicting copies, another term's work, missing evidence and unobserved costs block the entire result instead of biasing its denominator.
fn grade(
    row: &mut Evaluation,
    terms: &Period,
    a: &Appointment,
    samples: &[WorkSample],
    conflict: bool,
    now: i64,
) -> Result<()> {
    let w = &terms.weights;
    let mut seen = std::collections::BTreeMap::new();
    let issues = &mut row.reasons;
    if !rules::weights(w.quality, w.time, w.customer, w.safety, w.cost) {
        issues.insert("weights".into());
    }
    if conflict {
        issues.insert("conflict".into());
    }
    for s in samples {
        if !text(&s.work) {
            return Err(BAD);
        }
        if let Some(original) = seen.insert(&s.work, s) {
            if original != s {
                issues.insert("inconsistent".into());
            }
            continue;
        }
        if !rules::in_term(
            s.at,
            terms.start,
            terms.end,
            a.from,
            a.until.unwrap_or(i64::MAX),
            now,
        ) || !a.onboarded_at.is_some_and(|t| s.at >= t)
        {
            issues.insert("outsideTerm".into());
        }
        if s.rework.is_none()
            || s.on_time.is_none()
            || s.accepted.is_none()
            || s.safe.is_none()
            || !s.evidence.as_deref().is_some_and(text)
        {
            issues.insert("missingEvidence".into());
        }
        if !s
            .cost_minor
            .is_some_and(|c| (0..=9_007_199_254_740_991).contains(&c))
        {
            issues.insert("unknownCost".into());
        }
        row.quality += u32::from(s.rework == Some(false));
        row.time += u32::from(s.on_time == Some(true));
        row.customer += u32::from(s.accepted == Some(true));
        row.safety += u32::from(s.safe == Some(true));
        row.cost += u32::from(
            s.cost_minor
                .is_some_and(|v| v >= 0 && v <= terms.baseline_minor),
        );
    }
    row.count = u32::try_from(seen.len()).map_err(|_| BAD)?;
    if row.count == 0 {
        issues.insert("empty".into());
    }
    if row.count < terms.minimum {
        issues.insert("insufficient".into());
    }
    if issues.is_empty() {
        let total = u64::from(w.quality) * u64::from(row.quality)
            + u64::from(w.time) * u64::from(row.time)
            + u64::from(w.customer) * u64::from(row.customer)
            + u64::from(w.safety) * u64::from(row.safety)
            + u64::from(w.cost) * u64::from(row.cost);
        row.points = rules::score(total, row.count);
    }
    Ok(())
}
impl StaffBook {
    // verus-boundary 71f5879eabe818e24492edbb6dd63f68c376001b6d2ca28426ec22c8544ff9d7 Link derived decisions to an immutable operation of this tenant's roster, never to an externally supplied score.
    pub(super) fn review_order(&self, id: &str) -> Result<&ReviewOrder> {
        let record = self
            .history
            .iter()
            .find(|r| r.input.request_id == id)
            .ok_or(CHANGED)?;
        match &record.input.change {
            StaffingAction::Performance { order } => Ok(order),
            _ => Err(CHANGED),
        }
    }
    // verus-boundary 9515186cdfefb07ee879bd647a68d22a8e63df6e97d28beff3793c7bd93cfc77 Return the original appellant for an open review. A new version has a separate result ID.
    fn appellant(&self, id: &str) -> Option<&str> {
        self.history.iter().find_map(|r| match &r.input.change {
            StaffingAction::Performance {
                order: Appeal { result, .. },
            } if result == id => Some(r.input.subject.as_str()),
            _ => None,
        })
    }
    // verus-boundary ddad0b1c24dfcb57fbc40b152be3434549a4ec7d8bb9e219172a9116135afd73 Keep superseded assessments visible but never base a new action on a superseded, appealed, unscored or frozen assessment.
    fn evaluated(&self, id: &str, action: bool) -> Result<(&Evaluation, &Appointment)> {
        let row = self
            .performance
            .results
            .iter()
            .find(|r| r.id == id)
            .ok_or(CHANGED)?;
        let a = self
            .appointments
            .iter()
            .find(|a| a.id == row.appointment)
            .ok_or(CHANGED)?;
        let replaced = self
            .performance
            .results
            .iter()
            .any(|r| r.prior.as_deref() == Some(id));
        if replaced
            || (action
                && !rules::actionable(
                    row.points.is_some(),
                    self.appellant(id).is_some(),
                    replaced,
                    self.duty.frozen(&a.agent_id),
                ))
        {
            return Err(CHANGED);
        }
        Ok((row, a))
    }
    // verus-boundary 49f14e0a6fe66234c8b02dbaab0dac5ab3e85f8a9bb52219a04a636d533014c2 Check the same assessed worker's independent qualification for a different job, both at nomination and activation. Neither step reuses work permissions.
    pub(super) fn nominee(&self, result: &str, trial: &str, at: i64) -> Result<()> {
        let (_, a) = self.evaluated(result, true)?;
        let t = self.trials.iter().find(|t| t.id == trial).ok_or(CHANGED)?;
        let job = self.position(&t.position)?;
        if !rules::candidate(
            a.agent_id == t.agent_id,
            a.position != t.position,
            a.until.is_none() && a.valid_until > at && a.onboarded_at.is_some(),
            job.retired,
            self.appointments.iter().any(|n| n.trial == trial),
            t.valid_until,
            at,
        ) || t.score < job.job.pass
            || !self
                .performance
                .incentives
                .iter()
                .any(|p| p.result == result)
        {
            return Err(CHANGED);
        }
        Ok(())
    }
    // verus-boundary 278454edb6edfeb5066b12004a22d394f1238b0a9d501918d3a9f6e81a47b000 Produce a new version only from the published terms and the target appointment. Never count an earlier version twice or silently award points.
    fn evaluate(
        &self,
        order: &ReviewOrder,
        input: &StaffingCommand,
        at: i64,
    ) -> Result<Evaluation> {
        let author = &input.subject;
        let (period, appointment, samples, conflict, prior) = match order {
            Assess {
                period,
                appointment,
                samples,
                conflict,
            } => {
                if self
                    .performance
                    .results
                    .iter()
                    .any(|r| r.period == *period && r.appointment == *appointment)
                {
                    return Err(CHANGED);
                }
                (period, appointment, samples, conflict, None)
            }
            Reconsider {
                result,
                samples,
                conflict,
                reason,
            } => {
                if !text(reason) {
                    return Err(BAD);
                }
                let (r, _) = self.evaluated(result, false)?;
                let appellant = self.appellant(result);
                if !rules::independent(
                    r.author == *author,
                    appellant == Some(author.as_str()),
                    appellant.is_some(),
                    r.points.is_none(),
                    false,
                ) {
                    return Err(DENIED);
                }
                (
                    &r.period,
                    &r.appointment,
                    samples,
                    conflict,
                    Some(result.clone()),
                )
            }
            _ => return Err(BAD),
        };
        let Publish { terms } = self.review_order(period)? else {
            return Err(CHANGED);
        };
        let a = self
            .appointments
            .iter()
            .find(|a| a.id == *appointment && a.position == terms.position)
            .ok_or(CHANGED)?;
        let mut row = Evaluation {
            id: input.request_id.clone(),
            author: author.clone(),
            period: period.clone(),
            appointment: a.id.clone(),
            prior,
            count: 0,
            quality: 0,
            time: 0,
            customer: 0,
            safety: 0,
            cost: 0,
            points: None,
            reasons: BTreeSet::new(),
        };
        grade(&mut row, terms, a, samples, *conflict, at)?;
        // A prior appointment, even under a different position, already claimed this work.
        let ids: BTreeSet<_> = samples.iter().map(|s| &s.work).collect();
        for earlier in self.performance.results.iter().filter(|r| {
            (r.appointment != row.appointment || r.period != row.period) && r.points.is_some()
        }) {
            let prior_samples = match self.review_order(&earlier.id)? {
                Assess { samples, .. } | Reconsider { samples, .. } => samples,
                _ => return Err(LOST),
            };
            if prior_samples.iter().any(|s| ids.contains(&s.work)) {
                row.reasons.insert("duplicateCredit".into());
                row.points = None;
                break;
            }
        }
        Ok(row)
    }
    // verus-boundary 8daccf9d80d1da471434562e219316ef3d80e973c3ebbdfb564add9b58fc8cbd Apply one versioned decision in the same CAS as staffing. A nomination is a plan until the normal hiring and onboarding checks succeed.
    pub(super) fn review(
        &mut self,
        order: &ReviewOrder,
        input: &StaffingCommand,
        at: i64,
    ) -> Result<()> {
        let id = input.request_id.clone();
        match order {
            Publish { terms } => {
                if self.position(&terms.position)?.retired
                    || terms.start < 0
                    || terms.start >= terms.end
                    || terms.end > 253_402_300_799
                    || terms.minimum == 0
                    || !(0..=9_007_199_254_740_991).contains(&terms.baseline_minor)
                {
                    return Err(BAD);
                }
                for r in &self.history {
                    if let StaffingAction::Performance {
                        order: Publish { terms: t },
                    } = &r.input.change
                    {
                        let w = &t.weights;
                        if t.position == terms.position
                            && t.start < terms.end
                            && terms.start < t.end
                            && rules::weights(w.quality, w.time, w.customer, w.safety, w.cost)
                        {
                            return Err(CHANGED);
                        }
                    }
                }
            }
            Assess { .. } | Reconsider { .. } => {
                let row = self.evaluate(order, input, at)?;
                self.performance.results.push(row)
            }
            Appeal { result, reason } => {
                self.evaluated(result, false)?;
                if !text(reason) || self.appellant(result).is_some() {
                    return Err(CHANGED);
                }
            }
            Develop {
                result,
                points,
                plan,
            } => {
                self.evaluated(result, true)?;
                if !text(plan)
                    || self
                        .performance
                        .incentives
                        .iter()
                        .any(|p| p.result == *result)
                {
                    return Err(CHANGED);
                }
                self.performance.incentives.push(Incentive {
                    id,
                    result: result.clone(),
                    plan: plan.clone(),
                    points: *points,
                });
            }
            Retest {
                result,
                before,
                after,
            } => {
                let (_, a) = self.evaluated(result, true)?;
                let plan = self
                    .performance
                    .incentives
                    .iter()
                    .find(|p| p.result == *result)
                    .ok_or(CHANGED)?;
                let revision = |id: &str| {
                    self.history
                        .iter()
                        .find(|r| r.input.request_id == id)
                        .map(|r| r.receipt.revision)
                        .ok_or(CHANGED)
                };
                let samples: Vec<_> = self
                    .trials
                    .iter()
                    .filter(|t| t.agent_id == a.agent_id && t.position == a.position)
                    .collect();
                let b = samples.iter().find(|t| t.id == *before).ok_or(CHANGED)?;
                let n = samples.iter().find(|t| t.id == *after).ok_or(CHANGED)?;
                if revision(after)? <= revision(&plan.id)?
                    || revision(before)? >= revision(after)?
                    || self
                        .performance
                        .training
                        .iter()
                        .any(|v| v.result == *result)
                {
                    return Err(CHANGED);
                }
                self.performance.training.push(Training {
                    id,
                    result: result.clone(),
                    before: b.score,
                    after: n.score,
                });
            }
            Nominate {
                result,
                trial,
                track,
            } => {
                if !matches!(track.as_str(), "promotion" | "succession") {
                    return Err(BAD);
                }
                self.nominee(result, trial, at)?;
            }
            Appoint { .. } => return Err(BAD),
        }
        Ok(())
    }
}

use super::{
    governance::*,
    model::{identifier, label},
    policy, Failure, Outcome,
};

impl Proposal {
    // verus-boundary 69a6861a6b9cda03ece40926637a42177f128b8638e15ac3b3e84746a5d4a2bb Decodes the three protected change forms separately from named internal mandates for charter lookup.
    pub(super) fn subject_matter(&self) -> Outcome<&str> {
        match self {
            Self::Charter { .. } => Ok("amend"),
            Self::Issue { .. } => Ok("issue"),
            Self::Transfer { .. } => Ok("transfer"),
            Self::Mandate {
                action,
                text,
                executor,
            } if identifier(action)
                && !matches!(action.as_str(), "amend" | "issue" | "transfer")
                && label(text)
                && person(executor) =>
            {
                Ok(action)
            }
            _ => Err(Failure::Conflict("motion_invalid")),
        }
    }
    // verus-boundary eef7e3df1bca0a9369f5027d3c51a94a1c87ebad6fa84f5181fa19d6e0142322 Copies the previous holdings and supplies checked integer totals to policy::capital_update.
    pub(super) fn revised(&self, original: &Charter) -> Outcome<Option<Charter>> {
        let invalid = || Failure::Conflict("capital_invalid");
        let (from, to, units) = match self {
            Self::Issue { to, units } => (None, to, *units),
            Self::Transfer { from, to, units } => (Some(from), to, *units),
            Self::Charter { document, .. } => {
                if document.holdings != original.holdings {
                    return Err(invalid());
                }
                let preserved = original
                    .articles
                    .iter()
                    .filter(|c| c.level == Level::Statute)
                    .all(|upper| {
                        document.articles.iter().any(|next| {
                            next.level == Level::Statute
                                && next.action == upper.action
                                && policy::constitutional_limit(
                                    true,
                                    upper.limit as u8,
                                    next.limit as u8,
                                    next.assembly == upper.assembly,
                                )
                        })
                    });
                if !policy::statute_preserved(
                    original.jurisdiction == document.jurisdiction,
                    original.reviewer == document.reviewer,
                    preserved,
                ) {
                    return Err(Failure::Conflict("statute_unconfirmed"));
                }
                return Ok(Some(*document.clone()));
            }
            Self::Mandate { .. } => return Ok(None),
        };
        let mut next = original.clone();
        let recipient = next
            .holdings
            .iter_mut()
            .find(|h| h.subject == *to)
            .ok_or_else(invalid)?;
        let class = recipient.class.clone();
        recipient.units = recipient.units.checked_add(units).ok_or_else(invalid)?;
        if let Some(source) = from {
            let h = next
                .holdings
                .iter_mut()
                .find(|h| h.subject == *source && h.class == class)
                .ok_or_else(invalid)?;
            h.units = h
                .units
                .checked_sub(units)
                .filter(|n| *n > 0)
                .ok_or_else(invalid)?;
        }
        if !policy::capital_update(
            from != Some(to),
            from.is_none(),
            original.equity()?,
            next.equity()?,
            units,
        ) {
            return Err(invalid());
        }
        Ok(Some(next))
    }
}

impl Motion {
    // verus-boundary f2d72fc5da62a07ed75d0c4b9b22fe85c35c8469057126c7447b44d67f6ae310 Indexes a frozen roll by unique principals and projects the choices to policy::assembly_pass and voting_threshold.
    pub(super) fn tally(&self) -> Count {
        let mut count = Count {
            yes: 0,
            no: 0,
            eligible: 0,
            participants: 0,
            veto: false,
            passed: false,
        };
        for v in &self.electorate {
            let choice = self
                .votes
                .iter()
                .find(|b| b.principal == v.subject)
                .map(|b| b.choice);
            if choice == Some(BallotChoice::Recuse) {
                continue;
            }
            count.eligible += v.weight;
            if choice.is_some() {
                count.participants += 1
            }
            match choice {
                Some(BallotChoice::Yes) => count.yes += v.weight,
                Some(BallotChoice::No) => {
                    count.no += v.weight;
                    count.veto |= v.class.is_some() && self.procedure.veto_class == v.class;
                }
                _ => {}
            }
        }
        let p = &self.procedure;
        let all = self.base.is_none() || p.numerator == p.denominator;
        let all_consented = self.votes.len() == self.electorate.len()
            && self.votes.iter().all(|v| v.choice == BallotChoice::Yes);
        let source_consent = match &self.proposal {
            Proposal::Transfer { from, .. } => self
                .votes
                .iter()
                .any(|v| v.principal == *from && v.actor == *from && v.choice == BallotChoice::Yes),
            _ => true,
        };
        count.passed = policy::assembly_pass(
            count.participants >= p.quorum,
            policy::voting_threshold(count.yes, count.eligible, p.numerator, p.denominator),
            count.yes > count.no && source_consent,
            count.veto,
            all,
            all_consented,
        );
        count
    }

    // verus-boundary 46ba77ac5549414455f4af9ddcb0435745abed11e618e9a0aa482abcf4d37a67 Projects per-motion owners, actors, recusal and delegation dates to approval_actor, ballot_open, proxy_grant and report_once.
    pub(super) fn ballot_change(
        &mut self,
        actor: &str,
        command: GovernanceAction,
        now: u64,
    ) -> Outcome<()> {
        let denied = || Failure::Conflict("ballot_denied");
        match command {
            GovernanceAction::Report { evidence, .. } => {
                let outcome = self.outcome.as_mut().ok_or_else(denied)?;
                let task = outcome.task.as_mut().ok_or_else(denied)?;
                if !policy::report_once(
                    task.executor == actor,
                    outcome.count.passed,
                    task.report.is_none(),
                    label(&evidence),
                ) {
                    return Err(denied());
                }
                task.report = Some(Minute {
                    actor: actor.into(),
                    at: now,
                    evidence,
                });
            }
            GovernanceAction::Review { evidence, .. } => {
                let Proposal::Charter { document, .. } = &self.proposal else {
                    return Err(denied());
                };
                if !policy::report_once(
                    document.reviewer == actor,
                    now < self.closes,
                    self.review.is_none(),
                    label(&evidence),
                ) {
                    return Err(denied());
                }
                self.review = Some(Minute {
                    actor: actor.into(),
                    at: now,
                    evidence,
                })
            }
            GovernanceAction::Delegate { agent, until, .. } => {
                if !policy::proxy_grant(
                    self.procedure.proxy,
                    self.electorate.iter().any(|v| v.subject == actor),
                    !self.votes.iter().any(|v| v.principal == actor)
                        && !self.electorate.iter().any(|v| v.subject == agent),
                    !self
                        .proxies
                        .iter()
                        .any(|p| p.principal == actor || p.agent == agent),
                    now < until && self.opens < until && until <= self.closes,
                    person(&agent)
                        && !matches!(&self.proposal, Proposal::Charter{document,..} if document.reviewer==agent)
                        && !matches!(&self.proposal, Proposal::Mandate{executor,..} if *executor==agent),
                ) {
                    return Err(denied());
                }
                self.proxies.push(ProxyVote {
                    principal: actor.into(),
                    agent,
                    at: now,
                    until,
                })
            }
            GovernanceAction::Vote {
                principal, choice, ..
            } => {
                let eligible = self.electorate.iter().any(|v| v.subject == principal);
                let proxy = self.proxies.iter().any(|p| {
                    p.principal == principal
                        && p.agent == actor
                        && policy::approval_actor(eligible, false, true, now, p.at, p.until)
                });
                let unique = !self
                    .votes
                    .iter()
                    .any(|v| v.principal == principal || v.actor == actor);
                let conflict = matches!(&self.proposal,Proposal::Mandate{executor,..} if executor==actor || *executor==principal);
                if !policy::ballot_open(
                    now,
                    self.opens,
                    self.closes,
                    policy::voter_eligible(
                        unique,
                        eligible,
                        conflict,
                        choice == BallotChoice::Recuse,
                        actor == principal,
                        proxy,
                    ),
                ) {
                    return Err(denied());
                }
                self.votes.push(Ballot {
                    principal,
                    actor: actor.into(),
                    choice,
                    at: now,
                });
            }
            GovernanceAction::Withdraw { .. } if actor == self.author => {
                self.withdrawn_at = Some(now)
            }
            _ => return Err(denied()),
        }
        Ok(())
    }
}

impl Governance {
    // verus-boundary 7d46be74768eb33bf375c32c9f69d08bef795a52d53a3b00539746b533766dbb Resolves the effective articles and freezes the exact voter record after constitution_authority and notice_period.
    pub(super) fn convene(
        &self,
        action: GovernanceAction,
        actor: &str,
        creator: bool,
        id: i64,
        now: u64,
    ) -> Outcome<Motion> {
        let GovernanceAction::Convene {
            base,
            opens,
            closes,
            written,
            proposal,
        } = action
        else {
            return Err(Failure::Missing);
        };
        let denied = || Failure::Conflict("motion_denied");
        let current = self.effective(now);
        let first = self.editions.is_empty();
        let action = proposal.subject_matter()?;
        let body = current.and_then(|e| {
            e.charter
                .article(action)
                .and_then(|c| c.assembly.as_ref())
                .and_then(|a| e.charter.assemblies.iter().find(|b| b.key == *a))
        });
        if !policy::constitution_authority(
            first,
            creator,
            body.is_some_and(|b| b.convener == actor),
            base == current.map(|e| e.version),
            base == self.editions.last().map(|e| e.version),
        ) || (first
            && self
                .motions
                .iter()
                .any(|m| m.withdrawn_at.is_none() && m.outcome.is_none()))
        {
            return Err(denied());
        }
        if let Proposal::Charter {
            document,
            effective_at,
        } = &proposal
        {
            document.charter_valid(actor)?;
            if *effective_at != 0 && (*effective_at < now || *effective_at > 253402300799) {
                return Err(denied());
            }
        }
        let (assembly, procedure, electorate) = if let (Some(e), Some(b)) = (current, body) {
            proposal.revised(&e.charter)?;
            let seats = b
                .seats
                .iter()
                .map(|s| {
                    let h = e.charter.holdings.iter().find(|h| h.subject == *s);
                    Elector {
                        subject: s.clone(),
                        class: h.map(|v| v.class.clone()),
                        weight: if b.procedure.weighted {
                            h.map_or(0, |v| v.units)
                        } else {
                            1
                        },
                    }
                })
                .collect::<Vec<_>>();
            if let Proposal::Transfer { from, .. } = &proposal {
                if !seats.iter().any(|s| s.subject == *from) {
                    return Err(denied());
                }
            }
            (Some(b.key.clone()), b.procedure.clone(), seats)
        } else {
            let Proposal::Charter { document, .. } = &proposal else {
                return Err(denied());
            };
            if !document.holdings.iter().any(|h| h.subject == actor) {
                return Err(denied());
            }
            // No authority has been delegated before founding. Each initial
            // holder consents in person. The submitted charter sets the count window.
            let assembly = document
                .article("amend")
                .and_then(|a| a.assembly.as_ref())
                .ok_or_else(denied)?;
            let count_window_seconds = document
                .assemblies
                .iter()
                .find(|b| b.key == *assembly)
                .ok_or_else(denied)?
                .procedure
                .count_window_seconds;
            let p = Procedure {
                weighted: false,
                numerator: 1,
                denominator: 1,
                quorum: document.holdings.len() as u32,
                notice_seconds: 0,
                count_window_seconds,
                written: true,
                proxy: false,
                veto_class: None,
            };
            (
                None,
                p,
                document
                    .holdings
                    .iter()
                    .map(|h| Elector {
                        subject: h.subject.clone(),
                        class: Some(h.class.clone()),
                        weight: 1,
                    })
                    .collect(),
            )
        };
        let opens = if opens == 0 { now } else { opens };
        if !policy::notice_period(
            now,
            procedure.notice_seconds,
            opens,
            closes,
            written,
            procedure.written,
        ) {
            return Err(Failure::Conflict("notice_invalid"));
        }
        Ok(Motion {
            id,
            base,
            author: actor.into(),
            at: now,
            opens,
            closes,
            written,
            assembly,
            proposal,
            procedure,
            electorate,
            proxies: vec![],
            votes: vec![],
            withdrawn_at: None,
            review: None,
            outcome: None,
        })
    }
}

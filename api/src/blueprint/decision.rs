use super::{
    execution::FlowRun,
    flow::{publication, Action, FlowInput, FlowVersion},
    model::{identifier, label},
    policy, Failure, Outcome,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DecisionTable {
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub simulation: Option<super::effect::Provider>,
    pub seconds: u32,
    pub valid_until: u64,
    pub rows: Vec<DecisionRow>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DecisionRow {
    pub key: String,
    pub priority: u32,
    pub minimum: u64,
    pub ceiling: Option<u64>,
    pub conditions: Vec<Predicate>,
    pub verdict: Verdict,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Predicate {
    pub field: String,
    pub test: FactTest,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum FactTest {
    Equal { value: String },
    Null {},
    Missing {},
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum Verdict {
    Permit {},
    Deny {},
    Evidence {},
    Escalate {},
    Review {
        serial: bool,
        veto: bool,
        quorum: u32,
        seats: Vec<Seat>,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Seat {
    pub role: String,
    pub principal: String,
    pub delegate: Option<Delegation>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Delegation {
    pub subject: String,
    pub start: u64,
    pub until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DecisionBinding {
    pub run: String,
    pub subject: String,
    pub object: String,
    pub action: String,
    pub digest: String,
    pub amount_minor: u64,
    pub deadline: u64,
    pub version: i64,
    pub step: String,
    pub activation: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DecisionAnswer {
    pub subject: String,
    pub seat: u32,
    pub approved: bool,
    pub at: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DecisionRecord {
    pub binding: DecisionBinding,
    pub hits: Vec<String>,
    pub selected: Option<String>,
    pub status: DecisionStatus,
    pub reason: String,
    pub answers: Vec<DecisionAnswer>,
    pub revoked_by: Option<String>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DecisionStatus {
    Waiting,
    Allowed,
    Denied,
    Evidence,
    Escalated,
    Expired,
    Unanswered,
    Revoked,
}
use DecisionStatus::*;

impl DecisionTable {
    // verus-boundary 750ce425026a200599a1cf2db48575fb2a1ff3131835856b501d52b3068818e5 Projects row ranges, distinct wire identities and field cardinalities into decision_range, plan_items and approval_chain.
    pub(super) fn valid_table(&self) -> bool {
        if !identifier(&self.action)
            || !policy::deadline_valid(self.seconds)
            || !policy::safe_minor(self.valid_until)
            || self.valid_until == 0
            || !policy::simulation_limit(self.rows.len())
        {
            return false;
        }
        let mut keys = BTreeSet::new();
        self.rows.iter().all(|r| {
            if !identifier(&r.key)
                || !keys.insert(&r.key)
                || !policy::decision_range(
                    policy::safe_minor(r.minimum) && r.ceiling.is_none_or(policy::safe_minor),
                    r.ceiling.is_some(),
                    r.minimum,
                    r.ceiling.unwrap_or_default(),
                    0,
                    self.valid_until,
                )
            {
                return false;
            }
            let mut fields = BTreeSet::new();
            if !policy::plan_items(
                r.conditions.len(),
                true,
                r.conditions.iter().all(|c| {
                    identifier(&c.field)
                        && fields.insert(&c.field)
                        && match &c.test {
                            FactTest::Equal { value } => label(value),
                            _ => true,
                        }
                }),
            ) {
                return false;
            }
            if let Verdict::Review {
                serial,
                veto,
                quorum,
                seats,
            } = &r.verdict
            {
                let mut identities = BTreeSet::new();
                let valid = seats.iter().all(|s| {
                    label(&s.role)
                        && label(&s.principal)
                        && identities.insert(&s.principal)
                        && s.delegate.as_ref().is_none_or(|d| {
                            label(&d.subject)
                                && identities.insert(&d.subject)
                                && policy::decision_range(
                                    policy::safe_minor(d.until),
                                    false,
                                    0,
                                    0,
                                    d.start,
                                    d.until,
                                )
                        })
                });
                return policy::approval_chain(
                    seats.len(),
                    *quorum as usize,
                    *serial,
                    *veto,
                    valid,
                );
            }
            true
        })
    }
    // verus-boundary 9cffe6708afd367f3877702b35f818ac87151be904e05bb0430f10255c35e12f Indexes typed approval seats for policy::role_preserved during upgrades.
    pub(super) fn requires_role(&self, role: &str) -> bool {
        self.rows.iter().any(
            |r| matches!(&r.verdict,Verdict::Review{seats,..} if seats.iter().any(|s|s.role==role)),
        )
    }
    // verus-boundary a473cdaf8ed3cc60c8d6404471d4267d88a38dd52d983dd5fa46e58fb350b74d Extracts optional facts and sorts the matches of policy::decision_hit for policy::decision_leader.
    fn select_rule(&self, input: &FlowInput) -> (Vec<String>, Option<&DecisionRow>, &'static str) {
        let mut matches = self
            .rows
            .iter()
            .filter(|r| {
                let facts = r.conditions.iter().all(|c| {
                    let actual = input.facts.get(&c.field);
                    match &c.test {
                        FactTest::Equal { value } => {
                            actual
                                .and_then(Option::as_ref)
                                .or_else(|| input.values.get(&c.field))
                                == Some(value)
                        }
                        FactTest::Null {} => actual == Some(&None),
                        FactTest::Missing {} => {
                            actual.is_none() && !input.values.contains_key(&c.field)
                        }
                    }
                });
                policy::decision_hit(
                    input.amount_minor,
                    r.minimum,
                    r.ceiling.is_some(),
                    r.ceiling.unwrap_or_default(),
                    facts,
                )
            })
            .collect::<Vec<_>>();
        matches.sort_by_key(|r| std::cmp::Reverse(r.priority));
        let hits = matches.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
        let leaders = matches
            .iter()
            .take_while(|r| r.priority == matches[0].priority)
            .count();
        match policy::decision_leader(matches.len(), leaders) {
            0 => (hits, None, "no_match"),
            1 => (hits, Some(matches[0]), "matched"),
            _ => (hits, None, "ambiguous_priority"),
        }
    }
}

impl Seat {
    // verus-boundary 35b8f051e8789ea8b958595e030a57ca587b6ca17d9962db017a1c2ca6bd0be5 Projects seat identities and delegate timestamps into policy::approval_actor.
    fn permits(&self, actor: &str, requester: &str, now: u64) -> bool {
        let delegated = actor != self.principal;
        let d = self.delegate.as_ref();
        policy::approval_actor(
            !delegated || d.is_some_and(|d| d.subject == actor),
            actor == requester || self.principal == requester,
            delegated,
            now,
            d.map_or(0, |d| d.start),
            d.map_or(0, |d| d.until),
        )
    }
}

// verus-boundary 2f491845739fd42b4c8e53030d768deb8e57d239ff76ae9669b3cca818d82530 Serializes ordered immutable input for the ring SHA256 digest.
fn content_digest(input: &FlowInput, work: Option<&super::WorkBinding>) -> String {
    use ring::digest::{digest, SHA256};
    let bytes = match work {
        Some(w) => serde_json::to_vec(&(input, &w.request, w.source_revision)),
        None => serde_json::to_vec(input),
    }
    .expect("bounded flow input serializes");
    digest(&SHA256, &bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl DecisionBinding {
    // verus-boundary 36f0f01973bf03d621210f3e76d29f9a99544461d0be7936551e21f168b6c21e Maps the serialized run identity and decision attributes to policy::approval_binding.
    pub(super) fn same_binding(&self, other: &Self) -> bool {
        policy::approval_binding(
            self.subject == other.subject,
            self.object == other.object,
            self.action == other.action,
            self.digest == other.digest,
            self.amount_minor == other.amount_minor,
            self.deadline == other.deadline,
            self.run == other.run
                && self.version == other.version
                && self.step == other.step
                && self.activation == other.activation,
        )
    }
}

impl DecisionRecord {
    // verus-boundary 5ec633d548a181a7f916cc79bc9d599a5fb68c21be515ddffa0de06911e2661a Resolves pinned row and subsequent versions and maps seat and clock facts to policy::approval_live.
    pub(super) fn current_rights(&self, versions: &[FlowVersion], now: u64) -> bool {
        let b = &self.binding;
        let Ok(v) = publication(versions, b.version) else {
            return false;
        };
        let Ok(node) = v.graph.node(&b.step) else {
            return false;
        };
        let Action::Decision { table, .. } = &node.action else {
            return false;
        };
        let unchanged = b.version == 0
            || versions
                .iter()
                .filter(|item| {
                    item.published && item.revision > b.version && item.graph.key == v.graph.key
                })
                .all(|item| {
                    item.graph
                        .node(&b.step)
                        .is_ok_and(|n| n.action == node.action)
                });
        let selected = table
            .rows
            .iter()
            .find(|r| Some(&r.key) == self.selected.as_ref());
        let valid = selected.is_some_and(|r| match &r.verdict {
            Verdict::Permit {} => true,
            Verdict::Review { seats, .. } => self.answers.iter().filter(|a| a.approved).all(|a| {
                seats
                    .get(a.seat as usize)
                    .is_some_and(|s| s.permits(&a.subject, &b.subject, now))
            }),
            _ => false,
        });
        policy::approval_live(
            b.action == table.action,
            unchanged,
            self.revoked_by.is_some(),
            valid,
            now,
            b.deadline,
        )
    }
}

impl FlowRun {
    // verus-boundary 4b8bde687f73f7f9e2c4976a6bcd340fc0cc87a6965e9decd9bec4d2248054a0 Projects the run and each recorded approval into policy::executable_decision.
    pub(super) fn permitted(&self, versions: &[FlowVersion], now: u64) -> bool {
        self.decisions.iter().all(|d| {
            let b = &d.binding;
            policy::executable_decision(
                d.status == Allowed,
                d.current_rights(versions, now),
                b.subject == self.author && b.run == self.id,
                b.object == self.key,
                b.digest == content_digest(&self.input, self.work.as_ref()),
                b.amount_minor == self.input.amount_minor,
            )
        })
    }

    // verus-boundary 38c83f60777f1ebb8663f56a41c64b8461215843a99a20c5bf6002f11e7cccfc Persists the actor and follows the rejection edge after policy::may_revoke.
    pub(super) fn revoke_decision(
        &mut self,
        versions: &[FlowVersion],
        activation: u32,
        author: &str,
        now: u64,
    ) -> Outcome<()> {
        let d = self
            .decisions
            .iter_mut()
            .find(|d| d.binding.activation == activation)
            .ok_or(Failure::Missing)?;
        let waiting = d.status == Waiting;
        if !policy::may_revoke(
            waiting || d.status == Allowed,
            d.revoked_by.is_some(),
            waiting,
            activation,
            self.activation,
        ) {
            return Err(Failure::Conflict("decision_closed"));
        }
        d.revoked_by = Some(author.into());
        d.status = Revoked;
        d.reason = "revoked".into();
        self.log_step(now, author, &format!("revoked:{activation}"), None);
        if waiting {
            let Action::Decision { deny, .. } = self.action(versions)? else {
                return Err(Failure::Unavailable);
            };
            self.route(deny);
            self.advance(versions, now)?
        }
        Ok(())
    }

    // verus-boundary d970fc63c57f1e9da88baa90774453815df099b1f629f7c7bcb0c55738b3d8b7 Encodes matched row, clock and seat count for policy::decision_path and records its outcome and binding.
    pub(super) fn new_decision(
        &mut self,
        table: &DecisionTable,
        now: u64,
        versions: &[FlowVersion],
    ) -> DecisionStatus {
        let (hits, row, reason) = table.select_rule(&self.input);
        let deadline = table.valid_until.min(now + u64::from(table.seconds));
        let binding = DecisionBinding {
            run: self.id.clone(),
            subject: self.author.clone(),
            object: self.key.clone(),
            action: table.action.clone(),
            digest: content_digest(&self.input, self.work.as_ref()),
            amount_minor: self.input.amount_minor,
            deadline,
            version: self.current().version,
            step: self.current().step.clone(),
            activation: self.activation,
        };
        let mut record = DecisionRecord {
            binding,
            hits,
            selected: row.map(|r| r.key.clone()),
            answers: vec![],
            reason: reason.into(),
            status: Denied,
            revoked_by: None,
        };
        let (kind, available, required) = match row.map(|r| &r.verdict) {
            None => (0, 0, 0),
            Some(Verdict::Deny {}) => (0, 0, 0),
            Some(Verdict::Evidence {}) => (1, 0, 0),
            Some(Verdict::Escalate {}) => (2, 0, 0),
            Some(Verdict::Permit {}) => (3, 0, 0),
            Some(Verdict::Review { seats, quorum, .. }) => (
                4,
                seats
                    .iter()
                    .filter(|s| s.permits(&s.principal, &self.author, now))
                    .count(),
                *quorum as usize,
            ),
        };
        let (status, why) = match policy::decision_path(
            now,
            deadline,
            kind,
            record.current_rights(versions, now),
            available,
            required,
        ) {
            1 => (Expired, "authority_expired"),
            2 => (Evidence, "needs_evidence"),
            3 => (Escalated, "escalated"),
            4 => (Revoked, "authority_changed"),
            5 => (Allowed, "preauthorized"),
            6 => (Escalated, "no_reviewer"),
            7 => {
                self.deadline = Some(deadline);
                (Waiting, "awaiting_decision")
            }
            _ => (Denied, if row.is_none() { reason } else { "denied" }),
        };
        record.status = status;
        record.reason = why.into();
        self.log_step(now, "system", why, None);
        self.decisions.push(record);
        status
    }

    // verus-boundary ac4a7cf7330acfb7dcdf370bbe3cb8852dcf61f8fb9653768665d0c30f5a65ab Maps identity and slot facts to policy::answer_once and records the outcome of policy::decision_tally.
    pub(super) fn answer(
        &mut self,
        versions: &[FlowVersion],
        now: u64,
        author: &str,
        key: String,
        reply: DecisionReply,
    ) -> Outcome<DecisionStatus> {
        let Action::Decision { table, .. } = self.action(versions)? else {
            return Err(Failure::Conflict("not_decision"));
        };
        let record = self.decisions.last_mut().ok_or(Failure::Missing)?;
        let invalid = || Failure::Conflict("invalid_approval");
        if record.status != Waiting
            || !record.binding.same_binding(&reply.binding)
            || !record.current_rights(versions, now)
        {
            return Err(invalid());
        }
        let row = table
            .rows
            .iter()
            .find(|r| Some(&r.key) == record.selected.as_ref())
            .ok_or_else(invalid)?;
        let Verdict::Review {
            serial,
            veto,
            quorum,
            seats,
        } = &row.verdict
        else {
            return Err(invalid());
        };
        let slot = reply.seat as usize;
        let permitted = seats
            .get(slot)
            .is_some_and(|s| s.permits(author, &self.author, now));
        if !policy::answer_once(
            record.answers.iter().any(|a| a.seat == reply.seat),
            !record.answers.iter().any(|a| a.subject == author),
            *serial,
            record.answers.len(),
            slot,
            permitted,
            record.binding.digest == content_digest(&self.input, self.work.as_ref()),
        ) {
            return Err(invalid());
        }
        record.answers.push(DecisionAnswer {
            subject: author.into(),
            seat: reply.seat,
            approved: reply.approved,
            at: now,
        });
        let count = record.answers.iter().filter(|a| a.approved).count();
        let remaining = seats
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                s.principal != self.author && !record.answers.iter().any(|a| a.seat as usize == *i)
            })
            .count();
        let (status, reason) = match policy::decision_tally(
            count,
            remaining,
            *quorum as usize,
            *veto,
            !reply.approved,
        ) {
            1 => (Allowed, "approved"),
            2 if *veto => (Denied, "veto"),
            2 => (Denied, "insufficient_votes"),
            _ => (Waiting, "awaiting_decision"),
        };
        record.status = status;
        record.reason = reason.into();
        self.log_step(now, author, reason, Some(key));
        Ok(status)
    }

    // verus-boundary 6408b81c74b69670f8ab76b66e39e2c8b1d5984148a5e93e0fcb98638189baf9 Converts policy::authority_first into the recorded clock event.
    pub(super) fn expired_decision(
        &mut self,
        table: &DecisionTable,
        now: u64,
    ) -> Outcome<DecisionStatus> {
        let item = self.decisions.last_mut().ok_or(Failure::Missing)?;
        let (status, reason) = if policy::authority_first(item.binding.deadline, table.valid_until)
        {
            (Expired, "authority_expired")
        } else {
            (Unanswered, "unanswered")
        };
        item.status = status;
        item.reason = reason.into();
        self.log_step(now, "clock", reason, None);
        Ok(status)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DecisionReply {
    pub binding: DecisionBinding,
    pub seat: u32,
    pub approved: bool,
}

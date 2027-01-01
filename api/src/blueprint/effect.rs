//! Synthetic provider and durable intent handoff. No caller supplies an outcome or a provider URL.
#[cfg(test)]
use super::effect_tests::{checkpoint, Cut};
use super::{
    decision::DecisionBinding,
    flow::FlowBook,
    model::{instance_id, label},
    policy,
    workspace::Receipt,
    Failure, Ledger, Outcome,
};
use crate::{budget::EffectFunding, identity::now};
use mongodb::bson::{self, doc, Document};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum EffectRequest {
    Prepare {
        run: String,
        key: String,
        owner: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        funding: Option<EffectFunding>,
    },
    Recover {
        key: String,
    },
    Compensate {
        key: String,
        reason: String,
    },
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EffectPhase {
    Prepared,
    Checking,
    Confirmed,
    Compensating,
    Reversed,
    Corrected,
    Frozen,
}
use EffectPhase::*;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    SyntheticOrder,
    SyntheticPublication,
    SyntheticBlind,
    Unavailable,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EffectStep {
    Original,
    Reversal,
    Correction,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct EffectIntent {
    pub key: String,
    pub owner: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub funding: Option<EffectFunding>,
    pub binding: DecisionBinding,
    pub provider: Provider,
    pub phase: EffectPhase,
    pub attempts: Vec<Attempt>,
    pub proofs: Vec<EffectProof>,
    pub compensation: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Attempt {
    pub generation: i64,
    pub token: String,
    pub holder: String,
    pub step: EffectStep,
    pub started: u64,
    pub until: u64,
    pub armed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct EffectProof {
    pub key: String,
    pub provider: Provider,
    pub binding: DecisionBinding,
    pub step: EffectStep,
    pub reference: String,
    pub previous: Option<String>,
    pub reason: Option<String>,
    pub observed_at: u64,
}

pub(super) enum Observation {
    Found(Box<EffectProof>),
    Absent,
    NoContract,
}

impl Provider {
    // verus-boundary 91b4e9d516a7f2c371f03da06e99de14cdc2ebe7edb867b9755237c83ecb5147 Maps the three named synthetic exercise actions to their fixed provider contracts. Every other action lacks a provider.
    fn for_action(action: &str) -> Self {
        match action {
            "simulate_order" => Self::SyntheticOrder,
            "simulate_publish" => Self::SyntheticPublication,
            "simulate_blind" => Self::SyntheticBlind,
            _ => Self::Unavailable,
        }
    }
    // verus-boundary 6ed845564ca94a6c9583ac93e1a0a304058161f057103fd1d9c61e153c4f0bf6 Encodes which synthetic provider collections have a scoped step index and a read contract.
    fn queryable(self) -> bool {
        matches!(self, Self::SyntheticOrder | Self::SyntheticPublication)
    }
}

impl EffectIntent {
    // verus-boundary 09d89ee7cbf6a400bbfc78f47d419c7cab3f392ed243b9571b13704ac5d556db Maps pinned provider and correction request to policy::effect_step.
    fn effect_step(&self) -> EffectStep {
        match policy::effect_step(
            self.compensation.is_some(),
            self.provider == Provider::SyntheticPublication,
        ) {
            1 => EffectStep::Reversal,
            2 => EffectStep::Correction,
            _ => EffectStep::Original,
        }
    }
    // verus-boundary 00c27cffee5850804953490d45e6af3b5c3d20951cddab61bc29b1f1c2412a34 Projects persisted attempt and clock fields to policy::effect_fence.
    pub(super) fn holds(&self, lease: &Attempt, at: u64) -> bool {
        self.attempts.last().is_some_and(|current| {
            policy::effect_fence(
                current.holder == lease.holder,
                current.token == lease.token,
                current.generation,
                lease.generation,
                at,
                current.until,
                matches!(self.phase, Checking | Compensating) && lease.step == self.effect_step(),
            )
        })
    }
    // verus-boundary 1922d9a910652d6d3a515b075b039306ba4ae9385b775bfab5959f6e0e6ff51f Projects the stored provider result and original binding to policy::effect_proof.
    fn verify_proof(&self, p: &EffectProof) -> bool {
        policy::effect_proof(
            self.provider.queryable() && self.provider == p.provider,
            p.key == self.key,
            self.binding.same_binding(&p.binding),
            p.step == self.effect_step()
                && p.previous.as_ref()
                    == self
                        .proofs
                        .first()
                        .filter(|_| self.compensation.is_some())
                        .map(|prior| &prior.reference)
                && p.reason == self.compensation,
            label(&p.reference),
        )
    }
}

impl FlowBook {
    // verus-boundary fea2851ff6d27410b8225f6212742c5aa5e2f0d445384d5c17e7fab0108e0a53 Indexes the run and operation and encodes policy::effect_intent, effect_replay, effect_claim and effect_compensate outcomes as persisted attempts.
    pub(super) fn effect_request(
        &mut self,
        author: &str,
        request: EffectRequest,
        receipt: &mut Receipt,
        at: u64,
    ) -> Outcome<()> {
        let key = match &request {
            EffectRequest::Prepare { key, .. }
            | EffectRequest::Recover { key }
            | EffectRequest::Compensate { key, .. } => key,
        };
        let prior = self.effects.iter_mut().find(|x| &x.key == key);
        let mismatch = Failure::Conflict("effect_key_conflict");
        let item = match request {
            EffectRequest::Prepare {
                run,
                key,
                owner,
                funding,
            } => {
                if let Some(item) = prior {
                    if !policy::effect_replay(
                        item.binding.run == run,
                        item.owner == owner,
                        item.binding.subject == author,
                        item.funding == funding,
                    ) {
                        return Err(mismatch);
                    }
                    item
                } else {
                    let r = self
                        .runs
                        .iter()
                        .find(|r| r.id == run)
                        .ok_or(Failure::Missing)?;
                    let binding = r
                        .decisions
                        .last()
                        .ok_or(Failure::Conflict("decision_required"))?
                        .binding
                        .clone();
                    if !policy::effect_intent(
                        r.result == Some(true),
                        binding.subject == author,
                        r.permitted(&self.versions, at),
                        !self.effects.iter().any(|x| x.binding.run == run),
                        label(&owner)
                            && policy::operation_key(
                                true,
                                key.len(),
                                key.bytes()
                                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'),
                            ),
                    ) {
                        return Err(Failure::Conflict("effect_not_permitted"));
                    }
                    let provider = Provider::for_action(&binding.action);
                    let phase = if provider == Provider::Unavailable {
                        Frozen
                    } else {
                        Prepared
                    };
                    self.effects.push(EffectIntent {
                        key,
                        owner,
                        funding,
                        binding,
                        provider,
                        phase,
                        attempts: vec![],
                        proofs: vec![],
                        compensation: None,
                    });
                    self.effects.last_mut().ok_or(Failure::Unavailable)?
                }
            }
            EffectRequest::Compensate { reason, .. } => {
                let item = prior.ok_or(Failure::Missing)?;
                if !policy::effect_compensate(
                    item.binding.subject == author,
                    item.phase == Confirmed,
                    item.compensation.is_none(),
                    label(&reason),
                ) {
                    return Err(Failure::Conflict("compensation_not_permitted"));
                }
                item.compensation = Some(reason);
                item.phase = Compensating;
                item
            }
            EffectRequest::Recover { .. } => {
                let item = prior.ok_or(Failure::Missing)?;
                let last = item
                    .attempts
                    .last()
                    .filter(|a| a.step == item.effect_step());
                if !policy::effect_claim(
                    author == item.binding.subject,
                    matches!(item.phase, Prepared | Checking | Compensating),
                    last.is_some(),
                    at,
                    last.map_or(0, |a| a.until),
                ) {
                    return Err(Failure::Conflict("effect_unavailable"));
                }
                let step = item.effect_step();
                item.attempts.push(Attempt {
                    generation: receipt.revision,
                    holder: author.into(),
                    step,
                    token: instance_id(),
                    started: at,
                    until: at + 30,
                    armed: false,
                });
                if step == EffectStep::Original {
                    item.phase = Checking
                }
                item
            }
        };
        receipt.instance = Some(item.binding.run.clone());
        receipt.version = item.binding.version;
        Ok(())
    }

    // verus-boundary 1fbdde742b75eec021bcbf30b1aa992384aafac172150b356d9501e77f9ce282 Projects the current run and pre-send record to effect_authority and effect_send, appending only a fenced, verified provider result.
    pub(super) fn advance_effect(
        &mut self,
        key: &str,
        lease: &Attempt,
        proof: Observation,
        at: u64,
    ) -> Outcome<()> {
        let item = self
            .effects
            .iter_mut()
            .find(|e| e.key == key)
            .ok_or(Failure::Missing)?;
        let held = item.holds(lease, at);
        if let Observation::Found(p) = proof {
            if !held || !item.verify_proof(&p) {
                return Err(Failure::Conflict("effect_unverified"));
            }
            item.phase = match p.step {
                EffectStep::Original => Confirmed,
                EffectStep::Reversal => Reversed,
                EffectStep::Correction => Corrected,
            };
            item.proofs.push(*p);
        } else {
            let live = self
                .runs
                .iter()
                .find(|r| r.id == item.binding.run)
                .is_some_and(|r| {
                    r.permitted(&self.versions, at)
                        && r.decisions
                            .last()
                            .is_some_and(|d| item.binding.same_binding(&d.binding))
                });
            let permitted = policy::effect_authority(
                lease.step == EffectStep::Original,
                live,
                item.compensation.is_some(),
                item.proofs.len(),
            );
            let fresh = !item
                .attempts
                .iter()
                .any(|a| a.step == lease.step && a.armed);
            if !policy::effect_send(
                held,
                permitted,
                item.attempts.last().is_none_or(|a| a.armed),
                fresh,
                item.provider.queryable(),
                matches!(proof, Observation::Absent),
            ) {
                return Err(Failure::Conflict("effect_not_permitted"));
            }
            item.attempts.last_mut().ok_or(Failure::Missing)?.armed = true;
            // The blind exercise never has a lookup or resend path, even on process loss.
            if !item.provider.queryable() {
                item.phase = Frozen
            }
        }
        Ok(())
    }
}

impl Ledger<'_> {
    // verus-boundary d8d639eed321379d931b7c1db31da80f1d28df8b95b236d00538a8707c0f0d38 Serializes the tenant and operation step into the synthetic provider primary key.
    fn provider_id(&self, item: &EffectIntent) -> Document {
        doc! {"issuer":self.issuer,"organization":self.organization,"key":&item.key,"step":format!("{:?}",item.effect_step())}
    }

    // The provider owns a separate majority record. It cannot mutate the Orbit intent.
    // verus-boundary 8fb48f05c72645ef9442600aac0a11e61bdd298b57e913610dd6435de712d2d0 Checks the incident gate and supplies the original effect, lease and current clock to the local receipt writer.
    pub(super) async fn simulate_delivery(
        &self,
        item: &EffectIntent,
        lease: &Attempt,
        clock: impl FnOnce() -> u64,
    ) -> Outcome<()> {
        super::incident::admit_effect(self, item, lease.step).await?;
        let w = self.load().await?;
        self.insert_simulated(
            "orbitSyntheticDeliveries",
            lease.step == EffectStep::Original,
            w.revision,
            item.provider.queryable(),
            || self.delivery_document(&w, item, lease, clock()),
        )
        .await
    }

    // verus-boundary 7bf04ebe9edbf4cb674b348db497035cc8f974a38ab992d78d3f5fe30ea1aa71 Routes local bank and effect inserts via local_delivery_transaction. Acquire both version guards before final time checks. Abort on guard or insert error.
    pub(super) async fn insert_simulated(
        &self,
        collection: &str,
        original: bool,
        revision: i64,
        queryable: bool,
        encode: impl FnOnce() -> Outcome<Document>,
    ) -> Outcome<()> {
        let db = &self.store.db;
        // A correction has its own authority and never needs an open company.
        // Failed topology discovery or a transaction failure cannot enable a plain insert.
        let topology = if original {
            crate::budget::transactional(db).await.ok()
        } else {
            None
        };
        let guarded =
            policy::local_delivery_transaction(original, topology).ok_or(Failure::Unavailable)?;
        #[cfg(test)]
        checkpoint(Cut::BeforeSend).await;
        let result = if guarded {
            use mongodb::options::{Acknowledgment, WriteConcern};
            let mut session = db.client().start_session().await?;
            let concern = WriteConcern::builder()
                .w(Acknowledgment::Majority)
                .journal(true)
                .build();
            session.start_transaction().write_concern(concern).await?;
            let write: Outcome<_> = async {
                // Same order as a lifecycle decision: charter, then company state.
                super::storage::guard_ledger_revision(self, &mut session, revision)
                    .await
                    .map_err(Failure::Auth)?;
                super::lifecycle::guard_ledger_operating(self, &mut session)
                    .await
                    .map_err(Failure::Auth)?;
                let row = encode()?;
                Ok(db
                    .collection::<Document>(collection)
                    .insert_one(row)
                    .session(&mut session)
                    .await)
            }
            .await;
            match write {
                Ok(Ok(insert)) => {
                    #[cfg(test)]
                    checkpoint(Cut::BeforeCommit).await;
                    session.commit_transaction().await?;
                    Ok(insert)
                }
                other => {
                    let _ = session.abort_transaction().await;
                    other?
                }
            }
        } else {
            let row = encode()?;
            self.store
                .durable_collection(collection)
                .insert_one(row)
                .await
        };
        match result {
            Ok(_) => {
                #[cfg(test)]
                checkpoint(Cut::BeforeReply).await;
                Ok(())
            }
            // The caller still has to fetch and verify the original proof.
            Err(e) if crate::store::duplicate_key(&e) && queryable => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    // verus-boundary a7d442e78a7c484c96a2acfe499642c4d0da293f457f22b98adf1eb1ce32e1c8 Projects the pinned binding, controls and current lease to effect_authority and delivery_ready, then encodes the provider-owned BSON result.
    fn delivery_document(
        &self,
        w: &super::Workspace,
        item: &EffectIntent,
        lease: &Attempt,
        at: u64,
    ) -> Outcome<Document> {
        let book = &w.workflows;
        if !book
            .runs
            .iter()
            .any(|r| r.id == item.binding.run && w.send_allowed(r, at))
        {
            return Err(Failure::Conflict("control_stopped"));
        }
        if item.provider == Provider::Unavailable || !item.holds(lease, at) {
            return Err(Failure::Conflict("effect_unavailable"));
        }
        let current = book
            .effects
            .iter()
            .find(|e| e.key == item.key)
            .ok_or(Failure::Missing)?;
        let last = current.attempts.last().ok_or(Failure::Missing)?;
        let ready = book
            .runs
            .iter()
            .find(|r| r.id == item.binding.run)
            .is_some_and(|r| r.permitted(&book.versions, at));
        let entitled = policy::effect_authority(
            lease.step == EffectStep::Original,
            ready,
            current.compensation.is_some(),
            current.proofs.len(),
        );
        if !policy::delivery_ready(
            last.token == lease.token
                && last.generation == lease.generation
                && current.binding.same_binding(&item.binding)
                && current.funding == item.funding,
            last.armed,
            at < last.until,
            current.provider == Provider::SyntheticBlind && current.phase == Frozen,
            current.holds(lease, at),
        ) || !entitled
        {
            return Err(Failure::Conflict("effect_not_permitted"));
        }
        let proof = EffectProof {
            key: item.key.clone(),
            provider: item.provider,
            binding: item.binding.clone(),
            step: item.effect_step(),
            reference: instance_id(),
            previous: item.proofs.first().map(|p| p.reference.clone()),
            reason: item.compensation.clone(),
            observed_at: at,
        };
        let mut doc = bson::serialize_to_document(&proof).map_err(|_| Failure::Unavailable)?;
        // Blind service does not deduplicate. Every send would be an independent effect.
        let mut id = self.provider_id(item);
        if !item.provider.queryable() {
            id.insert("delivery", instance_id());
        }
        doc.insert("_id", id);
        Ok(doc)
    }
    // verus-boundary 3d1dbe8ab7f2da64397a43e1d4473447be360609202ad88798212a2427ff7669 Reads and decodes the provider-owned majority result using the scoped key before verify_proof.
    pub(super) async fn probe_effect(&self, item: &EffectIntent) -> Outcome<Option<EffectProof>> {
        if !item.provider.queryable() {
            return Err(Failure::Conflict("missing_contract"));
        }
        let found = self
            .store
            .durable_collection("orbitSyntheticDeliveries")
            .find_one(doc! {"_id":self.provider_id(item)})
            .await?;
        found
            .map(|mut row| {
                row.remove("_id");
                let proof =
                    bson::deserialize_from_document(row).map_err(|_| Failure::Unavailable)?;
                if !item.verify_proof(&proof) {
                    return Err(Failure::Conflict("effect_unverified"));
                }
                Ok(proof)
            })
            .transpose()
    }

    // verus-boundary a53ece410f2d4c303b30a5b853a1bfb771f3df810d54cc7466edd776dad432ce Serializes original step or proof and applies advance_effect through the tenant revision CAS.
    pub(super) async fn effect_transition(
        &self,
        item: &EffectIntent,
        lease: &Attempt,
        proof: Observation,
        clock: impl FnOnce() -> u64,
    ) -> Outcome<()> {
        let ledger = Ledger {
            author: "orbit:effects",
            ..*self
        };
        let operation = format!(
            "{}-{}",
            lease.token,
            if matches!(&proof, Observation::Found(_)) {
                "proof"
            } else {
                "arm"
            }
        );
        let bytes = serde_json::to_vec(&(
            &item.key,
            lease,
            match &proof {
                Observation::Found(p) => Some(p),
                _ => None,
            },
        ))
        .map_err(|_| Failure::Unavailable)?;
        ledger
            .transact_funded(
                &operation,
                &bytes,
                if matches!(&proof, Observation::Found(_)) {
                    super::storage::Hold::Unblock
                } else {
                    super::storage::Hold::Protect
                },
                |_| super::storage::Admission::Existing,
                |w| {
                    let revision =
                        policy::next_revision(w.revision, w.revision).ok_or(Failure::Capacity)?;
                    let at = clock();
                    if !matches!(&proof, Observation::Found(_))
                        && !w
                            .workflows
                            .runs
                            .iter()
                            .any(|r| r.id == item.binding.run && w.send_allowed(r, at))
                    {
                        return Err(Failure::Conflict("control_stopped"));
                    }
                    w.workflows.advance_effect(&item.key, lease, proof, at)?;
                    w.revision = revision;
                    Ok(Receipt {
                        revision,
                        version: item.binding.version,
                        instance: Some(item.binding.run.clone()),
                    })
                },
            )
            .await
            .map(|_| ())
    }

    // verus-boundary b2e1b3cf55f94325e34c6a7e2d843be9247ac0501e5354abdafc0247b5db56e1 Performs the provider query, durable pre-send marker, delivery and independent readback around fenced effect_transition writes.
    pub(super) async fn drive_effect(&self, item: &EffectIntent, lease: &Attempt) -> Outcome<()> {
        let observed = if item.provider.queryable() {
            match self.probe_effect(item).await? {
                Some(proof) => {
                    return self
                        .effect_transition(item, lease, Observation::Found(Box::new(proof)), now)
                        .await
                }
                None => Observation::Absent,
            }
        } else {
            Observation::NoContract
        };
        super::incident::admit_effect(self, item, lease.step).await?;
        self.effect_transition(item, lease, observed, now).await?;
        self.simulate_delivery(item, lease, now).await?;
        if item.provider.queryable() {
            let proof = self.probe_effect(item).await?.ok_or(Failure::Unavailable)?;
            #[cfg(test)]
            checkpoint(Cut::BeforeRecord).await;
            self.effect_transition(item, lease, Observation::Found(Box::new(proof)), now)
                .await?;
            #[cfg(test)]
            checkpoint(Cut::AfterRecord).await;
        }
        Ok(())
    }
}

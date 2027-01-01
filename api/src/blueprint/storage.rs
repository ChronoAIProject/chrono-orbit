use super::{workspace::*, Failure, Outcome};
use crate::store::{duplicate_key, Store};
use mongodb::bson::{self, doc, Document};
use ring::digest::{digest, SHA256};

pub struct Ledger<'a> {
    pub store: &'a Store,
    pub issuer: &'a str,
    pub organization: &'a str,
    pub author: &'a str,
}

// Legacy readers reject new fields inside Definition, but permit version metadata.
// Keep a single stored copy on Version and project it into the editable API definition.
// verus-boundary 432f4d3713c1d29519a2b485eaa9f91b945428112a97c4faccc58d5776094a34 mechanical: projects the editable role list to and from BSON version metadata for strict legacy definition readers.
fn version_roles(document: &mut Document, encode: bool) -> Outcome<()> {
    for value in document
        .get_array_mut("versions")
        .map_err(|_| Failure::Unavailable)?
    {
        let version = value.as_document_mut().ok_or(Failure::Unavailable)?;
        if encode {
            if let Some(roles) = version
                .get_document_mut("definition")
                .map_err(|_| Failure::Unavailable)?
                .remove("roles")
            {
                version.insert("roles", roles);
            }
        } else if let Some(roles) = version.remove("roles") {
            version
                .get_document_mut("definition")
                .map_err(|_| Failure::Unavailable)?
                .insert("roles", roles);
        }
    }
    Ok(())
}

// The CAS replaces the entire row. Hold only explicitly retired fields apart
// from the live model, without JSON conversion, redaction, or reinterpretation.
// Unknown top-level and FlowBook fields still fail deny_unknown_fields.
#[derive(Clone, Default)]
pub(super) struct Archive {
    roots: Document,
    desk: Option<bson::Bson>,
    plans: std::collections::BTreeMap<i64, bson::Bson>,
}

impl std::fmt::Debug for Archive {
    // verus-boundary 31aa1a75e52bcba1a8a50b49fa5fe31be03aa65226acb928575855202b292496 mechanical: exclude stored ledgers and sample inputs from workspace diagnostics.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Archive").finish_non_exhaustive()
    }
}

impl Archive {
    // verus-boundary db58ee826ecaa48cdcbd77cf6d966e64136de59a6cd5bdbefb19c0f1fd477505 mechanical: collect stored run references in retired BSON, including maps indexed by run ID.
    fn links(value: &bson::Bson, ids: &mut std::collections::BTreeSet<String>) {
        match value {
            bson::Bson::Array(items) => {
                for item in items {
                    Self::links(item, ids);
                }
            }
            bson::Bson::Document(d) => {
                if let Ok(id) = d.get_str("run") {
                    ids.insert(id.into());
                }
                if let Ok(runs) = d.get_array("runs") {
                    ids.extend(runs.iter().filter_map(|id| id.as_str().map(str::to_owned)));
                }
                if let Ok(work) = d.get_document("work") {
                    ids.extend(work.keys().cloned());
                }
                for item in d.values() {
                    Self::links(item, ids);
                }
            }
            _ => {}
        }
    }

    // verus-boundary b7d9742acbdd06a569398c35b7baf7fc7c1af963507897e1c714d457acfbb228 mechanical: separate the known retired ledgers and version metadata before strict decoding. Retain their BSON and index their exact run references.
    fn decode(mut row: Document) -> Outcome<Workspace> {
        let mut archive = Self::default();
        for key in [
            "editorial",
            "market",
            "sales",
            "support",
            "releases",
            "delivery",
            "services",
            "strategy",
            "improvements",
            "journals",
            "settlements",
            "reports",
            "plans",
        ] {
            if let Some(value) = row.remove(key) {
                archive.roots.insert(key, value);
            }
        }
        if let Ok(book) = row.get_document_mut("workflows") {
            archive.desk = book.remove("desk");
        }
        version_roles(&mut row, false)?;
        for entry in row
            .get_array_mut("versions")
            .map_err(|_| Failure::Unavailable)?
        {
            let version = entry.as_document_mut().ok_or(Failure::Unavailable)?;
            if version
                .get_document("plan")
                .and_then(|p| p.get_document("request"))
                .is_ok_and(|r| r.contains_key("goal"))
            {
                let revision = version
                    .get_i64("revision")
                    .map_err(|_| Failure::Unavailable)?;
                let plan = version.remove("plan").ok_or(Failure::Unavailable)?;
                if archive.plans.insert(revision, plan).is_some() {
                    return Err(Failure::Unavailable);
                }
            }
        }
        let mut w: Workspace =
            bson::deserialize_from_document(row).map_err(|_| Failure::Unavailable)?;
        let mut ids = std::collections::BTreeSet::new();
        for record in ["sales", "support", "releases", "delivery", "improvements"]
            .iter()
            .filter_map(|key| archive.roots.get(*key))
            .chain(&archive.desk)
        {
            Self::links(record, &mut ids);
        }
        for run in &mut w.workflows.runs {
            run.archived = ids.contains(&run.id) || !run.input.admissible();
        }
        w.archive = archive;
        Ok(w)
    }

    // verus-boundary a468177f937e7dee9951f9a3c5b71bca383997d3bcd6f5f0d30a34d9998ec36d mechanical: restore the exact saved BSON values at their original paths and version numbers before size checks and revision CAS.
    fn encode(w: &Workspace) -> Outcome<Document> {
        let mut row = bson::serialize_to_document(w).map_err(|_| Failure::Unavailable)?;
        version_roles(&mut row, true)?;
        let archive = &w.archive;
        row.extend(archive.roots.clone());
        if let Some(desk) = &archive.desk {
            row.get_document_mut("workflows")
                .map_err(|_| Failure::Unavailable)?
                .insert("desk", desk.clone());
        }
        let mut plans = archive.plans.clone();
        for entry in row
            .get_array_mut("versions")
            .map_err(|_| Failure::Unavailable)?
        {
            let version = entry.as_document_mut().ok_or(Failure::Unavailable)?;
            let revision = version
                .get_i64("revision")
                .map_err(|_| Failure::Unavailable)?;
            if let Some(original) = plans.remove(&revision) {
                if !matches!(version.get("plan"), None | Some(bson::Bson::Null)) {
                    return Err(Failure::Unavailable);
                }
                version.insert("plan", original);
            }
        }
        if !plans.is_empty() {
            return Err(Failure::Unavailable);
        }
        Ok(row)
    }

    // verus-boundary 04304bdbc95a3ebaf8be8a4d8ee3069037374883d5d91d5719db757d2b5ac676 mechanical: look up archived metadata by immutable version.
    pub(super) fn has_plan(&self, revision: i64) -> bool {
        self.plans.contains_key(&revision)
    }

    // verus-boundary 0d806cbc591737c58df4f16e13deeed35dbc14f1d6f74cb57f2f24ff3820b1ee Project unresolved prior holds into policy::legacy_hold. No retired financial result is inferred from a stored total.
    pub(super) fn pending(&self) -> bool {
        super::policy::legacy_hold(
            ["journals", "settlements"].iter().any(|k| {
                self.roots
                    .get(*k)
                    .is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()))
            }),
            self.roots.get("plans").is_some_and(|v| {
                v.as_array().is_none_or(|jobs| {
                    jobs.iter().any(|job| {
                        job.as_document()
                            .is_none_or(|j| j.get_i64("result").is_err())
                    })
                })
            }),
        )
    }
}

#[derive(Clone, Copy)]
pub(super) enum Admission {
    Existing,
    New,
    Scheduled(u64),
}

#[derive(Clone, Copy)]
pub(super) enum Hold {
    None,
    Check,
    Protect,
    Unblock,
}

impl Ledger<'_> {
    // verus-boundary 62ee809b0444594552c41f2828a5e98c5b69acf6f3c4ada8cf730a2672bbc348 mechanical: subscribes to a tenant and author scoped MongoDB change stream before reading the job and waits for one completion within the deadline.
    pub async fn wait_once(&self, id: i64) -> Outcome<()> {
        use futures_util::TryStreamExt;
        let collection = self.store.durable_collection("orbitBlueprints");
        let mut events=collection.watch().pipeline(vec![doc!{"$match":{
            "documentKey._id":self.tenant(),
            "operationType":"replace",
            "fullDocument.generationJobs":{"$elemMatch":{"id":id,"author":self.author,"result":{"$gt":0_i64}}}
        }}]).await?;
        // Subscribe before reading to cover completion between the initial request and this GET.
        if self
            .load()
            .await?
            .work(self.author, id)?
            .job
            .result
            .is_none()
        {
            if let Ok(event) =
                tokio::time::timeout(std::time::Duration::from_secs(90), events.try_next()).await
            {
                event?;
            }
        }
        Ok(())
    }
    // verus-boundary 87618405202bc84c3b231f29dd81d38223619713f872ae5bd7c4a3966d5a44e1 mechanical: serializes the complete issuer and organization key into a BSON primary key.
    pub(super) fn tenant(&self) -> Document {
        doc! { "issuer": self.issuer, "organization": self.organization }
    }

    // verus-boundary 8f8a4070fd09d94b09fe9f2ee21e24299ead837908ac43336ab7f2d7a49a25e4 mechanical: reads the majority-committed tenant document and decodes its stored BSON.
    pub async fn load(&self) -> Outcome<Workspace> {
        let row = self
            .store
            .durable_collection("orbitBlueprints")
            .find_one(doc! { "_id": self.tenant() })
            .await?;
        match row {
            Some(mut row) => {
                // Only Mongo's document key and the derived wake-up index are outside Workspace.
                row.remove("_id");
                row.remove("wakeAt");
                Archive::decode(row)
            }
            None => Ok(Workspace::default()),
        }
    }

    /// A single majority-acknowledged CAS includes the new version and original receipt.
    // verus-boundary d281208b5184d67ad4477aad4b3b4d89b6ca5ca1549d6e21e96af8a054751ebe mechanical: serializes the administrator command for the shared MongoDB transaction and receipt lookup.
    pub async fn commit(&self, key: &str, command: Command) -> Outcome<Receipt> {
        let bytes = serde_json::to_vec(&command).map_err(|_| Failure::Unavailable)?;
        let new_work = matches!(
            &command.change,
            Change::RequestPlan { .. }
                | Change::RequestWork { .. }
                | Change::ClaimPlan { .. }
                | Change::Create { .. }
                | Change::Flow {
                    action: super::FlowAction::Start { .. }
                        | super::FlowAction::Schedule { .. }
                        | super::FlowAction::Effect {
                            request: super::EffectRequest::Prepare { .. }
                        }
                }
        );
        let mut work = None;
        let hold = match &command.change {
            Change::Flow {
                action: super::FlowAction::Effect { request },
            } => match request {
                super::EffectRequest::Prepare {
                    funding: Some(_), ..
                } => Hold::Check,
                super::EffectRequest::Compensate { .. } => Hold::Protect,
                _ => Hold::None,
            },
            _ => Hold::None,
        };
        let (receipt, fresh) = self
            .transact_funded(
                key,
                &bytes,
                hold,
                |_| {
                    if new_work {
                        Admission::New
                    } else {
                        Admission::Existing
                    }
                },
                |book| {
                    let recover = match &command.change {
                        Change::Flow {
                            action:
                                super::FlowAction::Effect {
                                    request: super::EffectRequest::Recover { key },
                                },
                        } => Some(key.clone()),
                        _ => None,
                    };
                    let receipt = book.apply(self.author, command)?;
                    if let Some(key) = recover {
                        let item = book
                            .workflows
                            .effects
                            .iter()
                            .find(|item| item.key == key)
                            .ok_or(Failure::Unavailable)?;
                        work = Some((
                            item.clone(),
                            item.attempts.last().ok_or(Failure::Unavailable)?.clone(),
                        ));
                    }
                    Ok(receipt)
                },
            )
            .await?;
        // Only a fresh claim may drive. Replay returns the original acceptance, never a second send.
        if let (true, Some((item, lease))) = (fresh, work) {
            if let Err(error) = self.drive_effect(&item, &lease).await {
                // The claim was committed. A failure may already have reached the provider.
                summer::tracing::warn!(
                    generation = lease.generation,
                    ?error,
                    "effect unresolved, check by original key"
                );
            }
        }
        Ok(receipt)
    }

    // verus-boundary 9ba5c5902dbdfc3a23627780759340b4bbb3b7318f497c47ebf74d1cf0c9b16c Returns only the original journal receipt from transact_fresh to callers without a send phase.
    pub(super) async fn transact(
        &self,
        key: &str,
        bytes: &[u8],
        mutate: impl FnOnce(&mut Workspace) -> Outcome<Receipt>,
    ) -> Outcome<Receipt> {
        self.transact_fresh(key, bytes, false, mutate)
            .await
            .map(|(receipt, _)| receipt)
    }
    // verus-boundary 9250f91dc8ae66abfe9487c503b13a0c51bbb9261588e6ab9f5bc15db1a6a03b Forwards the positive acknowledgement flag for non-funded commands.
    pub(super) async fn transact_fresh(
        &self,
        key: &str,
        bytes: &[u8],
        new_work: bool,
        mutate: impl FnOnce(&mut Workspace) -> Outcome<Receipt>,
    ) -> Outcome<(Receipt, bool)> {
        self.transact_funded(
            key,
            bytes,
            Hold::None,
            |_| {
                if new_work {
                    Admission::New
                } else {
                    Admission::Existing
                }
            },
            mutate,
        )
        .await
    }

    // verus-boundary 6252be50e8b935bdb2280ad23d9884836c44d00188a44c5fbcf4b3ebf8663ed1 Performs version-conditional writes of the scoped reservation guard and the tenant blueprint in one journaled majority transaction. No provider operation occurs inside it.
    async fn persist_funded(
        &self,
        reservation: &str,
        id: Document,
        hold: Hold,
        filter: Document,
        row: Document,
    ) -> Outcome<()> {
        use mongodb::options::{Acknowledgment, WriteConcern};
        let db = &self.store.db;
        let mut session = db.client().start_session().await?;
        let concern = WriteConcern::builder()
            .w(Acknowledgment::Majority)
            .journal(true)
            .build();
        session.start_transaction().write_concern(concern).await?;
        let guard = match hold {
            Hold::Unblock => doc! {"$pull":{"protectedEffects":reservation}},
            Hold::Protect => doc! {"$addToSet":{"protectedEffects":reservation}},
            _ => return Err(Failure::Unavailable),
        };
        let written = db
            .collection::<Document>("companyBudgets")
            .update_one(id, guard)
            .session(&mut session)
            .await?;
        if written.matched_count != 1 {
            return Err(Failure::Conflict("budget_changed"));
        }
        let stored = db
            .collection::<Document>("orbitBlueprints")
            .replace_one(filter, row)
            .session(&mut session)
            .await?;
        if stored.matched_count != 1 {
            return Err(Failure::Conflict("revision_conflict"));
        }
        session.commit_transaction().await?;
        Ok(())
    }

    // verus-boundary c00d19d06a75753d2be818e6b623346c93d89b37c4c3008818435ac74ed4af19 Stages a single tenant replacement and verifies check_staged_work in the same majority transaction. A failed guard cannot publish either the operation or its receipt.
    async fn persist_operating(
        &self,
        filter: Document,
        row: Document,
        first: bool,
        due: Option<u64>,
    ) -> Outcome<()> {
        use mongodb::options::{Acknowledgment, WriteConcern};
        let db = &self.store.db;
        let mut session = db.client().start_session().await?;
        let concern = WriteConcern::builder()
            .w(Acknowledgment::Majority)
            .journal(true)
            .build();
        session.start_transaction().write_concern(concern).await?;
        let result: Outcome<()> = async {
            let stored = db
                .collection::<Document>("orbitBlueprints")
                .replace_one(filter, row)
                .upsert(first)
                .session(&mut session)
                .await
                .map_err(|e| {
                    if duplicate_key(&e) || e.contains_label("TransientTransactionError") {
                        Failure::Conflict("revision_conflict")
                    } else {
                        Failure::Unavailable
                    }
                })?;
            if stored.matched_count != 1 && stored.upserted_id.is_none() {
                return Err(Failure::Conflict("revision_conflict"));
            }
            #[cfg(test)]
            super::effect_tests::checkpoint(super::effect_tests::Cut::JournalStaged).await;
            self.check_staged_work(&mut session, due).await
        }
        .await;
        if let Err(error) = result {
            let _ = session.abort_transaction().await;
            return Err(error);
        }
        session.commit_transaction().await?;
        Ok(())
    }

    // verus-boundary d6aadd87dcdc64326f496867ffb64072c2a76df69f5f261e1047972f3e14fe55 Waits at most once for a concurrent tenant journal insert or replacement. Only an authoritative majority snapshot can supply a receipt.
    async fn after_contention(&self, previous: i64) -> Outcome<Workspace> {
        use futures_util::TryStreamExt;
        let rows = self.store.durable_collection("orbitBlueprints");
        // A transaction can lose the write conflict before the winner is visible.
        // Subscribe before reading to cover a commit between the read and wait.
        let mut events = rows.watch().pipeline(vec![
            doc!{"$match":{"documentKey._id":self.tenant(),"operationType":{"$in":["insert","replace"]}}},
            doc!{"$project":{"operationType":1}},
        ]).await?;
        let current = self.load().await?;
        if current.revision != previous {
            return Ok(current);
        }
        #[cfg(test)]
        super::effect_tests::checkpoint(super::effect_tests::Cut::JournalContended).await;
        // Spend at most one ordinary request's latency target waiting for a winner.
        // A write can precede the stream start yet reach majority only after the
        // first read. The event is a wake-up, never proof of success or absence.
        let signal =
            tokio::time::timeout(std::time::Duration::from_millis(500), events.try_next()).await;
        let confirmed = self.load().await?;
        #[cfg(test)]
        println!(
            "journal collision {} event={} revision={previous}->{}",
            self.organization,
            matches!(signal, Ok(Ok(Some(_)))),
            confirmed.revision
        );
        if confirmed.revision == previous && matches!(signal, Ok(Err(_) | Ok(None))) {
            return Err(Failure::Unavailable);
        }
        Ok(confirmed)
    }

    // verus-boundary 94188acf90f7596167ef5ad879daf770c14f6818372ace158d99aa0f12ea0864 Replays the original receipt before any fresh-work checks. Applies fits_workspace and local_delivery_transaction to select a guarded replacement, retaining the funded reservation and recovery paths.
    pub(super) async fn transact_funded(
        &self,
        key: &str,
        bytes: &[u8],
        hold: Hold,
        admission: impl FnOnce(&Workspace) -> Admission,
        mutate: impl FnOnce(&mut Workspace) -> Outcome<Receipt>,
    ) -> Outcome<(Receipt, bool)> {
        let fingerprint = digest(&SHA256, bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let mut ledger = self.load().await?;
        if let Some(receipt) = ledger.replay(self.author, key, &fingerprint)? {
            return Ok((receipt, false));
        }
        let (new_work, due) = match admission(&ledger) {
            Admission::Existing => (false, None),
            Admission::New => (true, None),
            Admission::Scheduled(slot) => (true, Some(slot)),
        };
        if new_work && !self.operating(due).await? {
            return Err(Failure::Conflict("company_paused"));
        }
        let previous = ledger.revision;
        let receipt = mutate(&mut ledger)?;
        ledger.operations.push(Operation {
            author: self.author.into(),
            key: key.into(),
            fingerprint: fingerprint.clone(),
            receipt: receipt.clone(),
        });
        let mut row = Archive::encode(&ledger)?;
        row.insert("_id", self.tenant());
        if let Some(at) = ledger.next_wake() {
            row.insert("wakeAt", at as i64);
        }
        if !super::policy::fits_workspace(
            bson::serialize_to_vec(&row)
                .map_err(|_| Failure::Unavailable)?
                .len(),
        ) {
            return Err(Failure::Capacity);
        }
        let filter = doc! { "_id": self.tenant(), "revision": previous };
        if !matches!(hold, Hold::None) {
            let effect = ledger
                .workflows
                .effects
                .iter()
                .find(|e| Some(&e.binding.run) == receipt.instance.as_ref())
                .ok_or(Failure::Unavailable)?;
            if let Some(reference) = &effect.funding {
                // Preparing an intent does not arm it. The arming transaction rechecks this version.
                let id = reference
                    .checked_book(
                        self.store,
                        self.issuer,
                        self.organization,
                        &effect.binding.subject,
                        &effect.binding.run,
                        effect.binding.amount_minor,
                    )
                    .await
                    .map_err(Failure::Auth)?;
                if !matches!(hold, Hold::Check) {
                    return match self
                        .persist_funded(&reference.reservation, id, hold, filter, row)
                        .await
                    {
                        Ok(()) => Ok((receipt, true)),
                        Err(error) => self
                            .load()
                            .await?
                            .replay(self.author, key, &fingerprint)?
                            .map(|r| (r, false))
                            .ok_or(error),
                    };
                }
            }
        }
        #[cfg(test)]
        super::effect_tests::checkpoint(super::effect_tests::Cut::BeforeJournal).await;
        let topology = if new_work {
            crate::budget::transactional(&self.store.db).await.ok()
        } else {
            None
        };
        if super::policy::local_delivery_transaction(new_work, topology)
            .ok_or(Failure::Unavailable)?
        {
            return match self
                .persist_operating(filter, row, previous == 0, due)
                .await
            {
                Ok(()) => Ok((receipt, true)),
                Err(error) => {
                    let current = if matches!(error, Failure::Conflict("revision_conflict")) {
                        self.after_contention(previous).await?
                    } else {
                        self.load().await?
                    };
                    current
                        .replay(self.author, key, &fingerprint)?
                        .map(|r| (r, false))
                        .ok_or(error)
                }
            };
        }
        let write = self
            .store
            .durable_collection("orbitBlueprints")
            .replace_one(filter, row)
            .upsert(previous == 0)
            .await;
        let conflict = match write {
            Ok(result) if result.matched_count == 1 || result.upserted_id.is_some() => {
                return Ok((receipt, true))
            }
            Ok(_) => true,
            Err(error) => duplicate_key(&error),
        };
        // An absent result after transport loss leaves the original key unresolved.
        let current = self.load().await?;
        if let Some(receipt) = current.replay(self.author, key, &fingerprint)? {
            return Ok((receipt, false));
        }
        if conflict {
            Err(Failure::Conflict("revision_conflict"))
        } else {
            Err(Failure::Unavailable)
        }
    }
}

/// Acquire a real write conflict with concurrent edits of the charter. Requires the
/// caller's active transaction, which must abort on any error. No replacement or
/// private field is ever sent to the shared blueprint collection.
// verus-boundary 4c77aab8920d71c6c4beccc2058fe8143c8190f07dd6b173ed09cc949c09c747 Passes the authorized member's ledger, transaction and expected revision to guard_ledger_revision.
pub(crate) async fn guard_revision(
    app: &crate::App,
    member: &crate::companies::CompanyMember,
    session: &mut mongodb::ClientSession,
    revision: i64,
) -> crate::Result<()> {
    guard_ledger_revision(&super::ledger(app, member), session, revision).await
}

// verus-boundary fba1c6ad0d3cf1609ed4eb2e921b3631973c62221cb3d226cfbfdb49fccf42b7 MongoDB session writes at next_revision and its inverse, checking each driver result with revision_guard.
pub(super) async fn guard_ledger_revision(
    ledger: &Ledger<'_>,
    session: &mut mongodb::ClientSession,
    revision: i64,
) -> crate::Result<()> {
    let conflict = crate::ApiError(axum::http::StatusCode::CONFLICT, "revision_conflict");
    let next = super::policy::next_revision(revision, revision).ok_or(conflict)?;
    let key = ledger.tenant();
    let collection = ledger.store.db.collection::<Document>("orbitBlueprints");
    for (prior, fresh) in [(revision, next), (next, revision)] {
        let result = collection
            .update_one(
                doc! {"_id": &key, "revision":prior},
                doc! {"$set":{"revision":fresh}},
            )
            .session(&mut *session)
            .await?;
        if !super::policy::revision_guard(result.matched_count, result.modified_count) {
            return Err(conflict);
        }
    }
    Ok(())
}

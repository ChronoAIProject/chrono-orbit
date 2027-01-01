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

impl Ledger<'_> {
    // verus-boundary 7fc7a4eb890fdaf6a9282a5df74f81206b75de3f99a9c298569a26c8920279c6 mechanical: subscribes to a tenant and author scoped MongoDB change stream before reading the job and waits for one completion within the deadline.
    pub async fn wait_once(&self, id: i64) -> Outcome<()> {
        use futures_util::TryStreamExt;
        let collection = self.store.durable_collection("orbitBlueprints");
        let mut events=collection.watch().pipeline(vec![doc!{"$match":{
            "documentKey._id":self.tenant(),
            "operationType":"replace",
            "fullDocument.plans":{"$elemMatch":{"id":id,"author":self.author,"result":{"$gt":0_i64}}}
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
    // verus-boundary a1193e2c043981756b7238aed6f09daabbc5aa69d6a24c1b08a210eda600895e mechanical: serializes the complete issuer and organization key into a BSON primary key.
    fn tenant(&self) -> Document {
        doc! { "issuer": self.issuer, "organization": self.organization }
    }

    // verus-boundary 8c7d038daf8b4994da8640993a1156e7f240286d206d664824558bc9cd806a7f mechanical: reads the majority-committed tenant document and decodes its stored BSON.
    pub async fn load(&self) -> Outcome<Workspace> {
        let row = self
            .store
            .durable_collection("orbitBlueprints")
            .find_one(doc! { "_id": self.tenant() })
            .await?;
        match row {
            Some(mut row) => {
                version_roles(&mut row, false)?;
                bson::deserialize_from_document(row).map_err(|_| Failure::Unavailable)
            }
            None => Ok(Workspace::default()),
        }
    }

    /// A single majority-acknowledged CAS includes the new version and original receipt.
    // verus-boundary e55d2c9e06a27dbb2b9d4b4c0ca7d743467c0c41782e9bf0d7bac42399c9139d mechanical: serializes the administrator command for the shared MongoDB transaction and receipt lookup.
    pub async fn commit(&self, key: &str, command: Command) -> Outcome<Receipt> {
        let bytes = serde_json::to_vec(&command).map_err(|_| Failure::Unavailable)?;
        let mut work = None;
        let receipt = self
            .transact(key, &bytes, |book| {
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
            })
            .await?;
        // Only a fresh claim may drive. Replay returns the original acceptance, never a second send.
        if let Some((item, lease)) = work {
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

    // verus-boundary af6dd8649e4c7f84ff99530fc203bc9f3915920b02cebd628b211847aa8e1dc4 Serializes the candidate for super::policy::fits_workspace and performs the journaled MongoDB CAS and receipt reconciliation.
    pub(super) async fn transact(
        &self,
        key: &str,
        bytes: &[u8],
        mutate: impl FnOnce(&mut Workspace) -> Outcome<Receipt>,
    ) -> Outcome<Receipt> {
        let fingerprint = digest(&SHA256, bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let mut ledger = self.load().await?;
        if let Some(receipt) = ledger.replay(self.author, key, &fingerprint)? {
            return Ok(receipt);
        }
        let previous = ledger.revision;
        let receipt = mutate(&mut ledger)?;
        ledger.operations.push(Operation {
            author: self.author.into(),
            key: key.into(),
            fingerprint: fingerprint.clone(),
            receipt: receipt.clone(),
        });
        let mut row = bson::serialize_to_document(&ledger).map_err(|_| Failure::Unavailable)?;
        version_roles(&mut row, true)?;
        row.insert("_id", self.tenant());
        if let Some(at) = ledger.workflows.next_due() {
            row.insert("wakeAt", at as i64);
        }
        if !super::policy::fits_workspace(
            bson::serialize_to_vec(&row)
                .map_err(|_| Failure::Unavailable)?
                .len(),
        ) {
            return Err(Failure::Capacity);
        }
        let write = self
            .store
            .durable_collection("orbitBlueprints")
            .replace_one(doc! { "_id": self.tenant(), "revision": previous }, row)
            .upsert(previous == 0)
            .await;
        let conflict = match write {
            Ok(result) if result.matched_count == 1 || result.upserted_id.is_some() => {
                return Ok(receipt)
            }
            Ok(_) => true,
            Err(error) => duplicate_key(&error),
        };
        // An absent result after transport loss leaves the original key unresolved.
        let current = self.load().await?;
        if let Some(receipt) = current.replay(self.author, key, &fingerprint)? {
            return Ok(receipt);
        }
        if conflict {
            Err(Failure::Conflict("revision_conflict"))
        } else {
            Err(Failure::Unavailable)
        }
    }
}

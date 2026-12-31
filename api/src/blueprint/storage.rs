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

    // verus-boundary c07fa82c6790cadb6ae0c42a7322f316c98d463466231fe9329f5d71a3c82bef mechanical: reads the majority-committed tenant document and decodes its stored BSON.
    pub async fn load(&self) -> Outcome<Workspace> {
        let row = self
            .store
            .durable_collection("orbitBlueprints")
            .find_one(doc! { "_id": self.tenant() })
            .await?;
        match row {
            Some(row) => bson::deserialize_from_document(row).map_err(|_| Failure::Unavailable),
            None => Ok(Workspace::default()),
        }
    }

    /// A single majority-acknowledged CAS includes the new version and original receipt.
    // verus-boundary 605c0a3da95f3c8e2f67ac381e95b737466c3ade164445a1baa95cdeebb83cd0 Serializes the candidate for super::policy::fits_workspace and performs the journaled MongoDB CAS and receipt reconciliation.
    pub async fn commit(&self, key: &str, command: Command) -> Outcome<Receipt> {
        let bytes = serde_json::to_vec(&command).map_err(|_| Failure::Unavailable)?;
        let fingerprint = digest(&SHA256, &bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let mut ledger = self.load().await?;
        if let Some(receipt) = ledger.replay(self.author, key, &fingerprint)? {
            return Ok(receipt);
        }
        let previous = ledger.revision;
        let receipt = ledger.apply(self.author, command)?;
        ledger.operations.push(Operation {
            author: self.author.into(),
            key: key.into(),
            fingerprint: fingerprint.clone(),
            receipt: receipt.clone(),
        });
        let mut row = bson::serialize_to_document(&ledger).map_err(|_| Failure::Unavailable)?;
        row.insert("_id", self.tenant());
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

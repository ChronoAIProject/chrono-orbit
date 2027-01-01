//! These books and their command fingerprints never enter Workspace or its receipt index.
use super::{policy, App, CompanyMember, Failure, Operation, Outcome, Receipt, Workspace};
use mongodb::{
    bson::{self, doc, Document},
    options::{Acknowledgment, WriteConcern},
};
use ring::digest::{digest, SHA256};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PrivateBook<T> {
    pub revision: i64,
    pub records: T,
    operations: Vec<Operation>,
}

pub(super) struct Cabinet<'a> {
    pub app: &'a App,
    pub member: &'a CompanyMember,
    pub year: u32,
    pub collection: &'static str,
}

impl Cabinet<'_> {
    // verus-boundary ab2f22faa30ddd0bc05fd5d68efdfd1366792cce90e02032f02bf09350278c9f Encodes issuer, tenant and period into the Mongo primary key.
    fn tenant(&self) -> Document {
        doc! {"issuer":&self.member.issuer,"organization":&self.member.organization_id}
    }
    // verus-boundary 13ef114d613d1736c8b255478b8fcc447bf5b4237a456c3a4005d6e1671f212b Appends the authorized year to the independent collection key.
    pub(super) fn id(&self) -> Document {
        let mut key = self.tenant();
        key.insert("year", i64::from(self.year));
        key
    }
    // verus-boundary cd50a739bd18980e4c5a7939ce27403e3a4fa4e00e53e2a6008be6c73c680615 Decodes a majority read of the private year before reading the authorizing charter. Unknown fields fail closed.
    pub async fn load<T: Default + DeserializeOwned>(&self) -> Outcome<PrivateBook<T>> {
        let value = self
            .app
            .store
            .durable_collection(self.collection)
            .find_one(doc! {"_id":self.id()})
            .await?;
        let Some(mut row) = value else {
            return Ok(PrivateBook::default());
        };
        row.remove("_id");
        bson::deserialize_from_document(row).map_err(|_| Failure::Unavailable)
    }

    // verus-boundary 880ddfa24970fd0799ebe8c95c10a41abdaa483968f143f7304901c48286194b Acquires guard_revision before updating the private lifecycle book. Rechecks personal duty and aborts on guard or MongoDB failure.
    async fn persist(
        &self,
        charter_revision: i64,
        old: i64,
        row: Document,
        recheck: impl FnOnce(u64) -> Outcome<()>,
    ) -> Outcome<()> {
        let db = &self.app.store.db;
        let mut session = db.client().start_session().await?;
        let concern = WriteConcern::builder()
            .w(Acknowledgment::Majority)
            .journal(true)
            .build();
        session.start_transaction().write_concern(concern).await?;
        let result = async {
            super::guard_revision(self.app, self.member, &mut session, charter_revision)
                .await
                .map_err(Failure::Auth)?;
            recheck(crate::identity::now())?;
            let stored = db
                .collection::<Document>(self.collection)
                .replace_one(doc! {"_id":self.id(),"revision":old}, row)
                .upsert(old == 0)
                .session(&mut session)
                .await?;
            if stored.matched_count != 1 && stored.upserted_id.is_none() {
                return Err(Failure::Conflict("revision_conflict"));
            }
            Ok(())
        }
        .await;
        if let Err(e) = result {
            let _ = session.abort_transaction().await;
            return Err(e);
        }
        session.commit_transaction().await?;
        Ok(())
    }

    // verus-boundary 69fefc26dd35a25e4e2cd70e6f87a28f5a2fe79364f0ea90d8718f0bff81b047 Reconcile the authorized private command through replay_matches and next_revision. A lifecycle decision must remain possible while paused.
    pub async fn commit<T: Default + Serialize + DeserializeOwned, C: Serialize>(
        &self,
        key: &str,
        expected: i64,
        command: &C,
        authorize: impl Fn(&Workspace, u64) -> Outcome<()>,
        mutate: impl FnOnce(&mut T, &Workspace, i64, u64) -> Outcome<()>,
    ) -> Outcome<Receipt> {
        let bytes = serde_json::to_vec(command).map_err(|_| Failure::Unavailable)?;
        let fingerprint = digest(&SHA256, &bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let replay = |ops: &[Operation]| -> Outcome<Option<Receipt>> {
            let Some(stored) = ops
                .iter()
                .find(|x| x.key == key && x.author == self.member.subject)
            else {
                return Ok(None);
            };
            if !policy::replay_matches(
                stored.fingerprint == fingerprint,
                stored.author == self.member.subject,
            ) {
                return Err(Failure::Conflict("idempotency_conflict"));
            }
            Ok(Some(stored.receipt.clone()))
        };
        let mut book = self.load::<T>().await?;
        let workspace = super::ledger(self.app, self.member).load().await?;
        let at = crate::identity::now();
        authorize(&workspace, at)?;
        if let Some(receipt) = replay(&book.operations)? {
            return Ok(receipt);
        }
        let revision = policy::next_revision(book.revision, expected)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        mutate(&mut book.records, &workspace, revision, at)?;
        book.revision = revision;
        let receipt = Receipt {
            revision,
            version: revision,
            instance: None,
        };
        book.operations.push(Operation {
            author: self.member.subject.clone(),
            key: key.into(),
            fingerprint: fingerprint.clone(),
            receipt: receipt.clone(),
        });
        let mut row = bson::serialize_to_document(&book).map_err(|_| Failure::Unavailable)?;
        row.insert("_id", self.id());
        if !policy::fits_workspace(
            bson::serialize_to_vec(&row)
                .map_err(|_| Failure::Unavailable)?
                .len(),
        ) {
            return Err(Failure::Capacity);
        }
        #[cfg(test)]
        super::effect_tests::checkpoint(super::effect_tests::Cut::BeforeJournal).await;
        if let Err(error) = self
            .persist(workspace.revision, expected, row, |t| {
                authorize(&workspace, t)
            })
            .await
        {
            let current = self.load::<T>().await?;
            authorize(
                &super::ledger(self.app, self.member).load().await?,
                crate::identity::now(),
            )?;
            if let Some(receipt) = replay(&current.operations)? {
                return Ok(receipt);
            }
            if current.revision != expected {
                return Err(Failure::Conflict("revision_conflict"));
            }
            return Err(error);
        }
        Ok(receipt)
    }
}

pub(super) struct Officer<'a> {
    pub member: &'a CompanyMember,
    pub year: u32,
    pub workspace: &'a Workspace,
    pub at: u64,
    pub action: &'static str,
}
impl Officer<'_> {
    // verus-boundary 5935b6e8651ddda50a1750742369c824a0071e4e7f7b22b6f69d1ee35ddb8a3e Resolves the effective personal annual_duty chain for a named operation, including current stop orders.
    pub fn grant(&self, role: super::DutyRole) -> Outcome<i64> {
        self.workspace
            .annual_duty(
                &self.member.subject,
                &self.member.role,
                super::AnnualDuty {
                    action: self.action,
                    year: self.year,
                    role: Some(role),
                    amount: 0,
                    at: self.at,
                },
            )
            .map(|v| v.0)
    }
    // verus-boundary 0fb3070b9d517996d6b15c2228a5c56f96da63f2d6adaec2a156d62135a24ee8 Projects live annual_duty choices into the requested restricted view and refuses absent authority.
    pub fn roles(&self) -> Outcome<(i64, Vec<super::DutyRole>)> {
        use super::DutyRole::*;
        let mut roles = vec![];
        let mut edition = None;
        for role in [Handle, Approve, Review] {
            if let Ok(current) = self.grant(role) {
                edition = Some(current);
                roles.push(role)
            }
        }
        Ok((edition.ok_or(Failure::Auth(crate::DENIED))?, roles))
    }
    // verus-boundary ec8a4270d588b26a2aa3f0680c1c7ee22c69e5d937830c582bd9ec363922ba84 Compares the original charter edition to a fresh annual_duty lookup before any private operation or recovery.
    pub fn authorize(&self, role: super::DutyRole, edition: i64) -> Outcome<()> {
        if policy::current_publication(self.grant(role)?, edition) {
            Ok(())
        } else {
            Err(Failure::Auth(crate::DENIED))
        }
    }
}

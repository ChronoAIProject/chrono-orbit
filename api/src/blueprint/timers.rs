use super::{
    execution::FlowRun,
    flow::*,
    model::{instance_id, issue},
    policy,
    workspace::{Receipt, Workspace},
    Failure, Ledger, Outcome,
};
use crate::{identity::now, App};
use chrono::{Days, NaiveDate, TimeZone};
use futures_util::TryStreamExt;
use mongodb::bson::doc;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Calendar {
    pub zone: String,
    pub first: String,
    pub days: u32,
    pub hour: u32,
    pub minute: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Schedule {
    pub version: i64,
    pub flow: String,
    pub author: String,
    pub calendar: Calendar,
    pub slots: Vec<u64>,
    pub input: FlowInput,
    pub consumed: u32,
    pub paused: bool,
}

impl Calendar {
    // verus-boundary fbcc4cd2c4d455e58a17b0f484c7019735dd6cffee83fd30eba3637b5f1a5a63 Uses chrono-tz local time conversion on each date permitted by policy::schedule_range and encodes its earliest UTC instant.
    pub(super) fn slots(&self) -> Outcome<Vec<u64>> {
        let invalid = || Failure::Invalid(vec![issue("/calendar", "invalid_schedule")]);
        if !policy::schedule_range(self.days, self.hour, self.minute) {
            return Err(invalid());
        }
        let start = NaiveDate::parse_from_str(&self.first, "%Y-%m-%d").map_err(|_| invalid())?;
        let zone = self.zone.parse::<chrono_tz::Tz>().map_err(|_| invalid())?;
        let mut slots = Vec::new();
        for d in 0..self.days {
            let local = start
                .checked_add_days(Days::new(u64::from(d)))
                .and_then(|date| date.and_hms_opt(self.hour, self.minute, 0))
                .ok_or_else(invalid)?;
            // A gap has no occurrence. In a fold the first UTC instant owns the local date.
            if let Some(time) = zone.from_local_datetime(&local).earliest() {
                slots.push(u64::try_from(time.timestamp()).map_err(|_| invalid())?);
            }
        }
        Ok(slots)
    }
}

impl FlowBook {
    // verus-boundary 748b4f85fdd794137cbc889b33ae0d39803423203045620aa239a8d61966ae3b mechanical: projects the earliest pending schedule or active deadline into the MongoDB wakeAt field.
    pub(super) fn next_due(&self) -> Option<u64> {
        let starts = self
            .schedules
            .iter()
            .filter(|s| !s.paused && s.input.admissible())
            .filter_map(|s| s.slots.get(s.consumed as usize).copied());
        let deadlines = self
            .runs
            .iter()
            .filter(|r| !r.archived && r.paused.is_empty())
            .filter_map(|r| r.deadline);
        starts.chain(deadlines).min()
    }
    // verus-boundary 22cd2c1e542412be3f12e070af6fa1979deec06d6e0eeb44282e23302f799dae Maps a due UTC instant to the stored run or schedule selected by policy::time_due.
    fn fire(&mut self, due: u64, at: u64, revision: i64) -> Outcome<Receipt> {
        if !policy::time_due(self.next_due() == Some(due), due, at) {
            return Err(Failure::Conflict("clock_changed"));
        }
        let run = if let Some(run) = self
            .runs
            .iter_mut()
            .find(|r| !r.archived && r.paused.is_empty() && r.deadline == Some(due))
        {
            run.expire(&self.versions, at)?;
            run
        } else {
            let slot = self
                .schedules
                .iter_mut()
                .find(|s| {
                    !s.paused
                        && s.input.admissible()
                        && s.slots.get(s.consumed as usize) == Some(&due)
                })
                .ok_or(Failure::Missing)?;
            let g = &publication(&self.versions, slot.version)?.graph;
            let mut run = FlowRun::begin(
                g,
                slot.version,
                &slot.author,
                format!("utc-{due}"),
                (Trigger::Daily, Some(due)),
                slot.input.clone(),
                instance_id(),
            )?;
            run.advance(&self.versions, at)?;
            slot.consumed += 1;
            self.runs.push(run);
            self.runs.last().unwrap()
        };
        Ok(Receipt {
            revision,
            version: run.version,
            instance: Some(run.id.clone()),
        })
    }
}

impl Workspace {
    // verus-boundary c1ccd652b43ff0203b50c2b8af50b6b50172f70d95ba5dda84d9842a9bc68a18 Consumes the expired occurrence without creating work. An existing run deadline is still evaluated independently.
    pub(super) fn skip_paused_slot(
        &mut self,
        expected: i64,
        due: u64,
        at: u64,
        allowed: bool,
    ) -> Outcome<Option<Receipt>> {
        if !policy::skip_slot(!allowed, self.workflows.next_due() == Some(due), due, at) {
            return Ok(None);
        }
        let Some(slot) = self.workflows.schedules.iter_mut().find(|s| {
            !s.paused && s.input.admissible() && s.slots.get(s.consumed as usize) == Some(&due)
        }) else {
            return Ok(None);
        };
        let revision = policy::next_revision(self.revision, expected)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        slot.consumed = slot.consumed.checked_add(1).ok_or(Failure::Capacity)?;
        self.revision = revision;
        Ok(Some(Receipt {
            revision,
            version: slot.version,
            instance: None,
        }))
    }
    // verus-boundary 03481820087e26d286acf48f5ec304ce7ac56d7c6de1820e577b5b3c8c6c7d20  Project the earliest workflow deadline into the existing shared Mongo clock.
    pub(super) fn next_wake(&self) -> Option<u64> {
        self.workflows.next_due()
    }
    // verus-boundary ec633dc4aa5678cf43f45253fc6e612f7001d74a2d4e753d3f1639ed50a644d6 Maps the timer's observed MongoDB revision to policy::next_revision before committing a single wake.
    pub(super) fn fire_once(&mut self, expected: i64, due: u64, at: u64) -> Outcome<Receipt> {
        let revision = policy::next_revision(self.revision, expected)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        if !policy::time_due(self.next_wake() == Some(due), due, at) {
            return Err(Failure::Conflict("clock_changed"));
        }
        let receipt = self.workflows.fire(due, at, revision)?;
        self.revision = revision;
        Ok(receipt)
    }
}

// One subscription and one deadline per replica. Subscribe before loading pending work on restart.
// verus-boundary 49c7d29d108277e863f84e2f18261e2cee19667d176d3382c5195ed4b6677925 Subscribes to MongoDB changes before loading deadlines and passes each elapsed Tokio timer to the journaled CAS.
pub(super) async fn clock(app: &App) -> Outcome<()> {
    let collection = app.store.durable_collection("orbitBlueprints");
    // Only workspaces with outstanding deadlines participate in the ordered lookup.
    collection
        .create_index(
            mongodb::IndexModel::builder()
                .keys(doc! {"wakeAt":1})
                .options(
                    mongodb::options::IndexOptions::builder()
                        .sparse(true)
                        .build(),
                )
                .build(),
        )
        .await?;
    let mut changes = collection
        .watch()
        .pipeline(vec![
            doc! {"$match":{"fullDocument.wakeAt":{"$exists":true}}},
            doc! {"$project":{"fullDocument":0}},
        ])
        .await?;
    loop {
        let first = collection
            .find_one(doc! {"wakeAt":{"$exists":true}})
            .projection(doc! {"revision":1,"wakeAt":1})
            .sort(doc! {"wakeAt":1})
            .await?;
        let Some(row) = first else {
            changes.try_next().await?.ok_or(Failure::Unavailable)?;
            continue;
        };
        let due = row.get_i64("wakeAt").map_err(|_| Failure::Unavailable)? as u64;
        let expected = row.get_i64("revision").map_err(|_| Failure::Unavailable)?;
        let id = row.get_document("_id").map_err(|_| Failure::Unavailable)?;
        let tenant = Ledger {
            store: &app.store,
            issuer: id.get_str("issuer").map_err(|_| Failure::Unavailable)?,
            organization: id
                .get_str("organization")
                .map_err(|_| Failure::Unavailable)?,
            author: "orbit:clock",
        };
        if due > now() {
            let delay = std::time::Duration::from_secs(due.saturating_sub(now()));
            tokio::select! {
              changed=changes.try_next()=>{changed?.ok_or(Failure::Unavailable)?;continue}
              _=tokio::time::sleep(delay)=>{}
            }
        }
        let key = format!("clock-{expected}-{due}");
        let allowed = tenant.operating(Some(due)).await?;
        let result = tenant
            .transact_funded(
                &key,
                key.as_bytes(),
                super::storage::Hold::None,
                |workspace| {
                    if allowed
                        && workspace.workflows.schedules.iter().any(|s| {
                            !s.paused
                                && s.input.admissible()
                                && s.slots.get(s.consumed as usize) == Some(&due)
                        })
                    {
                        super::storage::Admission::Scheduled(due)
                    } else {
                        super::storage::Admission::Existing
                    }
                },
                |workspace| {
                    if let Some(receipt) =
                        workspace.skip_paused_slot(expected, due, now(), allowed)?
                    {
                        return Ok(receipt);
                    }
                    workspace.fire_once(expected, due, now())
                },
            )
            .await;
        match result {
            // A pre-cutover wake may only refer to an archived task. Repair
            // the derived index under the exact observed revision, without
            // creating a receipt, firing a task or changing the tenant journal.
            Err(Failure::Conflict("clock_changed")) => {
                let current = tenant.load().await?;
                if current.revision == expected {
                    let update = match current.next_wake() {
                        Some(next) => doc! {"$set":{"wakeAt":next as i64}},
                        None => doc! {"$unset":{"wakeAt":""}},
                    };
                    collection
                        .update_one(
                            doc! {"_id":id, "revision":expected, "wakeAt":due as i64},
                            update,
                        )
                        .await?;
                }
            }
            Ok(_) | Err(Failure::Conflict(_)) => {}
            Err(err) => return Err(err),
        }
    }
}

// verus-boundary 4dd63d580b7f39a076a08f2a34daa9f31110abae17f6b0cdfdfb5e1cd6f6a9f7 Owns exactly one MongoDB subscription or one Tokio backoff timer until the HTTP server terminates. Each failed stream is replaced before resuming durable deadlines.
pub(crate) async fn with_clock<T>(app: &App, server: impl std::future::Future<Output = T>) -> T {
    let supervise = async {
        let mut delay = 0;
        loop {
            let started = tokio::time::Instant::now();
            let result = clock(app).await;
            delay = policy::clock_backoff(delay, started.elapsed().as_secs());
            summer::tracing::warn!(
                ?result,
                delay,
                "Workflow clock disconnected, resubscribing after delay in seconds"
            );
            tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
        }
    };
    tokio::select! {
        result = server => result,
        _ = supervise => unreachable!(),
    }
}

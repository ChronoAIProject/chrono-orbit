//! Industry requirements are pinned to active tenant blueprint instances.
//! Customer records, arbitrary code and caller-supplied declarations are never credentials.
use super::*;
use crate::blueprint::{facility_records, FacilityRecord};
#[derive(Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Facilities {
    cards: Vec<AssetCard>,
    incidents: Vec<Incident>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct AssetRule {
    version: i64,
    product: String,
    line: String,
    region: String,
    response: String,
    report: String,
    licence: String,
    until: u64,
    qualification: String,
    credential_type: String,
    interval_days: u32,
    currency: String,
    initial_minor: i64,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct AssetCard {
    asset: String,
    rule: AssetRule,
    location: String,
    owner: String,
    due: u64,
    cost_minor: i64,
    bookings: Vec<Booking>,
    offer: Option<CustodyOffer>,
    isolation: Option<Isolation>,
    disposal: Option<Disposal>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct CustodyOffer {
    owner: String,
    location: String,
    record: String,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Booking {
    cancelled: bool,
    batch: String,
    start: u64,
    end: u64,
    operator: String,
    credential: String,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Isolation {
    case: String,
    repair: Option<String>,
    technician: Option<String>,
    check: Option<String>,
    examiner: Option<String>,
    credential: Option<String>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Incident {
    case: String,
    asset: String,
    region: String,
    response: String,
    report: String,
    owner: String,
    affected: Vec<String>,
    resolution: Option<String>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Disposal {
    custodian: String,
    destination: String,
    residual_minor: i64,
    erasure: String,
    recovery: String,
    record: String,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ResourceNotice {
    asset: String,
    batches: Vec<String>,
    blocked: bool,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct FacilityBasis {
    pub(super) revision: i64,
    asset: String,
    version: i64,
    pub(super) until: u64,
}
// verus-boundary 5e2897553e6a0190cb5622edbeff6c40d5f2692677eb4ce0f2fb54e9978a3111 Only the selected tenant template may supply the typed operational fields. Other fields never enter the response.
fn value<'a>(r: &'a FacilityRecord, k: &str) -> Result<&'a str> {
    r.values
        .get(k)
        .and_then(|v| v.as_str())
        .filter(|v| named(v))
        .ok_or(BAD)
}
// verus-boundary cc84138c6364cd4f973ad8767e672876e4c4edb1ac3608a99780089a68dcfbe2 Reject unknown dates and expired or nonpositive cutoffs. Whole UTC seconds round expiry down.
fn expiry(r: &FacilityRecord) -> Result<u64> {
    chrono::DateTime::parse_from_rfc3339(value(r, "expires")?)
        .ok()
        .and_then(|t| u64::try_from(t.timestamp()).ok())
        .ok_or(BAD)
}
impl AssetCard {
    // verus-boundary d8e080105939c98319227138fcbca858f6548837171568e447b85b12ea7f15a0 The operator, scope, date and independent activation must all come from the same current company credential, separate from the device.
    async fn verify(&self, a: &Actor<'_>, credential: &str, at: u64) -> Result<FacilityBasis> {
        a.account.guild_grant()?;
        let records = facility_records(a.app, a.m).await?;
        let device = records.active(&self.asset)?;
        let cert = records.active(credential)?;
        let until = expiry(&cert)?.min(self.rule.until);
        if device.revision != cert.revision
            || device.version != self.rule.version
            || cert.version != device.version
            || cert.object != self.rule.credential_type
            || self.asset == credential
            || cert.approver == a.m.subject
            || value(&cert, "operator")? != a.m.subject
            || value(&cert, "qualification")? != self.rule.qualification
            || value(&cert, "region")? != self.rule.region
            || until <= at
        {
            return Err(STOPPED);
        }
        Ok(FacilityBasis {
            revision: device.revision,
            asset: self.asset.clone(),
            version: device.version,
            until,
        })
    }
    // verus-boundary 2e6f0486e20a91df4a6f3590fe0197a96653e85845c1f0f781fa17d995c79be6 Map the immutable licence and next inspection time to the actual interval and responsible operator.
    fn ready(&self, at: u64, present: bool, qualified: bool) -> bool {
        rule::ready(
            at,
            self.rule.until,
            self.due,
            self.disposal.is_some(),
            self.isolation.is_some(),
            present,
            qualified,
        )
    }
    // verus-boundary 8ff4df74efebdef391f5207d62c86909ebb1468bd39e6d0fe1da28308cf53602 Require a valid non-overlapping reservation and personal authority spanning the entire proposed window.
    async fn book(&mut self, a: &Actor<'_>, c: &PlantCommand, at: u64) -> Result<FacilityBasis> {
        let PlantAction::Book {
            batch,
            start,
            end,
            credential,
            ..
        } = &c.change
        else {
            return Err(BAD);
        };
        if !named(batch)
            || start >= end
            || *end <= at
            || *end > self.due
            || !self.ready(at, true, true)
            || self
                .bookings
                .iter()
                .any(|b| !b.cancelled && rule::overlap(*start, *end, b.start, b.end))
        {
            return Err(CONFLICT);
        }
        let mut basis = self.verify(a, credential, at).await?;
        if *end > basis.until {
            return Err(STOPPED);
        }
        basis.until = *end;
        self.bookings.push(Booking {
            cancelled: false,
            batch: batch.clone(),
            operator: c.subject.clone(),
            start: *start,
            end: *end,
            credential: credential.clone(),
        });
        Ok(basis)
    }
    // verus-boundary 2ea50e1f7e480564e9928824b5e554670840572b580f634a1ae332dd48670e82 Quarantine on hazard or planned maintenance. Each new fault invalidates prior repair or test evidence without losing the prior case.
    fn isolate(&mut self, case: &str) {
        self.offer = None;
        self.isolation = Some(Isolation {
            case: case.to_owned(),
            repair: None,
            technician: None,
            check: None,
            examiner: None,
            credential: None,
        })
    }
    // verus-boundary 8bb3f699af9d3202b4235afbd24bafda2ef1965627dab18fb4cea5abbba2ed44 A failed personal test forces another repair. Success still requires the same qualified examiner to sign the first article.
    async fn test(
        &mut self,
        a: &Actor<'_>,
        credential: &str,
        passed: bool,
        record: &str,
        at: u64,
    ) -> Result<FacilityBasis> {
        let basis = self.verify(a, credential, at).await?;
        let s = self.isolation.as_mut().ok_or(CONFLICT)?;
        if !rule::recommission(
            s.check.is_none(),
            s.repair.is_some(),
            s.technician.as_ref() != Some(&a.m.subject),
            named(record),
            basis.until > at,
            passed,
        ) {
            if passed
                || s.repair.is_none()
                || s.technician.as_ref() == Some(&a.m.subject)
                || s.check.is_some()
            {
                return Err(CONFLICT);
            }
            s.repair = None;
            s.technician = None;
        } else {
            s.check = Some(record.to_owned());
            s.examiner = Some(a.m.subject.clone());
            s.credential = Some(credential.to_owned());
        }
        Ok(basis)
    }
}
impl Facilities {
    // verus-boundary 605fed5b10115e38239e7627752b0e7c0a51bdcd11bb82b249e5dc208e0a009e Project stopped or time-expired assets and affected reservations without changing the stored journal on read.
    pub(super) async fn notices(
        &self,
        app: &App,
        m: &CompanyMember,
        at: u64,
    ) -> Result<Vec<ResourceNotice>> {
        if self.cards.is_empty() {
            return Ok(Vec::new());
        }
        let records = facility_records(app, m).await?;
        Ok(self
            .cards
            .iter()
            .map(|v| {
                let active = records
                    .active(&v.asset)
                    .is_ok_and(|r| r.version == v.rule.version);
                let pending = v.bookings.iter().filter(|b| !b.cancelled && at < b.end);
                let valid = pending.clone().all(|b| {
                    records.active(&b.credential).is_ok_and(|r| {
                        r.object == v.rule.credential_type
                            && r.approver != b.operator
                            && r.version == v.rule.version
                            && expiry(&r).is_ok_and(|n| at < n)
                    })
                });
                ResourceNotice {
                    asset: v.asset.clone(),
                    batches: pending
                        .map(|b| b.batch.clone())
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect(),
                    blocked: !v.ready(at, active, valid),
                }
            })
            .collect())
    }
    // verus-boundary 03b3d761002a84dfb5891ac8222936f8bc2191f00916e0db58defd0471b07172 Once a product or line is governed, a free-text alternate line or unassigned batch cannot bypass the booking. Recheck both credentials on each start and step.
    pub(super) async fn admit(
        &self,
        p: &Production,
        a: &Actor<'_>,
        c: &PlantCommand,
        at: u64,
    ) -> Result<Option<FacilityBasis>> {
        let (batch, line, route) = match &c.change {
            PlantAction::Begin {
                batch, line, route, ..
            } => (batch, line, *route),
            PlantAction::Perform { batch, .. } => {
                let b = p
                    .batches
                    .iter()
                    .find(|b| b.batch == *batch)
                    .ok_or(CONFLICT)?;
                (batch, &b.line, b.route)
            }
            _ => return Ok(None),
        };
        let product = &p.route(route)?.product;
        if !self.cards.iter().any(|v| {
            v.rule.product == *product
                || v.rule.line == *line
                || v.bookings.iter().any(|b| b.batch == *batch)
        }) {
            return Ok(None);
        }
        let card = self
            .cards
            .iter()
            .find(|v| v.rule.product == *product && v.rule.line == *line)
            .ok_or(STOPPED)?;
        let b = card
            .bookings
            .iter()
            .find(|b| !b.cancelled && b.batch == *batch && b.start <= at && at < b.end)
            .ok_or(STOPPED)?;
        if !card.ready(at, b.operator == c.subject, named(&b.credential)) {
            return Err(STOPPED);
        }
        let mut basis = card.verify(a, &b.credential, at).await?;
        basis.until = basis.until.min(b.end).min(card.due);
        Ok(Some(basis))
    }
    // verus-boundary 019e35ce59a6002d690b10d210919d68ff19b96c6c38ec5ef4c377780815a16e Accept the active asset instance only once, binding the original cost, maintenance interval, permit and regional tasks.
    async fn accept(&mut self, a: &Actor<'_>, c: &PlantCommand, at: u64) -> Result<FacilityBasis> {
        let PlantAction::AcceptAsset {
            asset,
            location,
            owner,
            ..
        } = &c.change
        else {
            return Err(BAD);
        };
        a.account.guild_grant()?;
        if !canonical_uuid(owner.as_bytes()) || *owner != c.subject || !named(location) {
            return Err(BAD);
        }
        let r = facility_records(a.app, a.m).await?.active(asset)?;
        let cost = r.values.get("cost").ok_or(BAD)?;
        let initial_minor = cost["minor"]
            .as_str()
            .and_then(|n| n.parse().ok())
            .and_then(|n| rule::total_cost(0, n))
            .ok_or(BAD)?;
        let interval_days = value(&r, "interval_days")?
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0 && *n <= 36500)
            .ok_or(BAD)?;
        if expiry(&r)? <= at {
            return Err(STOPPED);
        }
        let rule = AssetRule {
            version: r.version,
            line: value(&r, "line")?.into(),
            product: value(&r, "product")?.into(),
            region: value(&r, "region")?.into(),
            qualification: value(&r, "qualification")?.into(),
            credential_type: r.credential_type.clone().ok_or(CONFLICT)?,
            response: value(&r, "response")?.into(),
            report: value(&r, "report")?.into(),
            licence: value(&r, "licence")?.into(),
            until: expiry(&r)?,
            interval_days,
            currency: cost["currency"]
                .as_str()
                .filter(|v| named(v))
                .ok_or(BAD)?
                .into(),
            initial_minor,
        };
        if self.cards.iter().any(|v| {
            v.asset == *asset || v.rule.line == rule.line || v.rule.licence == rule.licence
        }) {
            return Err(CONFLICT);
        }
        let basis = FacilityBasis {
            revision: r.revision,
            asset: asset.clone(),
            version: r.version,
            until: rule.until,
        };
        self.cards.push(AssetCard {
            asset: asset.clone(),
            rule,
            location: location.clone(),
            owner: owner.clone(),
            cost_minor: initial_minor,
            due: at + u64::from(interval_days) * 86400,
            bookings: vec![],
            offer: None,
            isolation: None,
            disposal: None,
        });
        Ok(basis)
    }
    // verus-boundary addf39542a36258a19e0ef02a5ef8ddc81a4356cf7c9a81f2bb3fcf37b763c47 Stop even if an upstream licence is revoked or unreachable. Resolve regional action only on a qualified restart. No action asserts official submission.
    pub(super) async fn change(
        &mut self,
        a: &Actor<'_>,
        c: &PlantCommand,
        at: u64,
    ) -> Result<Option<FacilityBasis>> {
        use PlantAction::*;
        let asset = match &c.change {
            AcceptAsset { .. } => return self.accept(a, c, at).await.map(Some),
            Offer { asset, .. }
            | Hazard { asset, .. }
            | Maintain { asset, .. }
            | Book { asset, .. }
            | CheckAsset { asset, .. }
            | Restart { asset, .. }
            | Handover { asset, .. }
            | Retire { asset, .. } => asset,
            _ => return Err(BAD),
        };
        let card = self
            .cards
            .iter_mut()
            .find(|v| v.asset == *asset && v.disposal.is_none())
            .ok_or(CONFLICT)?;
        if !matches!(c.change, Hazard { .. }) {
            a.account.guild_grant()?;
        }
        match &c.change {
            Book { .. } => return card.book(a, c, at).await.map(Some),
            Hazard { reason, .. } => {
                if !named(reason) {
                    return Err(BAD);
                }
                card.isolate(&c.request_id);
                self.incidents.push(Incident {
                    case: c.request_id.clone(),
                    asset: asset.clone(),
                    region: card.rule.region.clone(),
                    response: card.rule.response.clone(),
                    report: card.rule.report.clone(),
                    owner: card.owner.clone(),
                    affected: card
                        .bookings
                        .iter()
                        .filter(|b| !b.cancelled && b.end > at)
                        .map(|b| b.batch.clone())
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect(),
                    resolution: None,
                });
            }
            Maintain {
                cost_minor, record, ..
            } => {
                if card.owner != c.subject {
                    return Err(DENIED);
                }
                if card.isolation.is_none() {
                    card.isolate(&c.request_id)
                }
                let s = card.isolation.as_mut().ok_or(CONFLICT)?;
                if s.repair.is_some() {
                    return Err(CONFLICT);
                }
                card.cost_minor = rule::total_cost(card.cost_minor, *cost_minor).ok_or(BAD)?;
                s.technician = Some(c.subject.clone());
                s.repair = Some(record.clone());
            }
            CheckAsset {
                credential,
                passed,
                record,
                ..
            } => {
                return card
                    .test(a, credential, *passed, record, at)
                    .await
                    .map(Some)
            }
            Restart { record, .. } => {
                let s = card.isolation.as_ref().ok_or(CONFLICT)?;
                if s.examiner.as_ref() != Some(&c.subject) || s.check.is_none() {
                    return Err(CONFLICT);
                }
                let basis = card
                    .verify(a, s.credential.as_ref().ok_or(CONFLICT)?, at)
                    .await?;
                if let Some(event) = self.incidents.iter_mut().find(|e| e.case == s.case) {
                    event.resolution = Some(record.clone())
                }
                card.isolation = None;
                card.due = at + u64::from(card.rule.interval_days) * 86400;
                return Ok(Some(basis));
            }
            Offer {
                owner,
                location,
                record,
                ..
            } => {
                if card.owner != c.subject
                    || !canonical_uuid(owner.as_bytes())
                    || *owner == card.owner
                    || !named(location)
                    || card.isolation.is_some()
                {
                    return Err(CONFLICT);
                }
                card.offer = Some(CustodyOffer {
                    owner: owner.clone(),
                    location: location.clone(),
                    record: record.clone(),
                });
            }
            Handover {
                owner, location, ..
            } => {
                if !named(location)
                    || !canonical_uuid(owner.as_bytes())
                    || *owner != c.subject
                    || *owner == card.owner
                    || card.isolation.is_some()
                {
                    return Err(CONFLICT);
                }
                let offer = card.offer.take().ok_or(CONFLICT)?;
                if offer.owner != *owner || offer.location != *location {
                    return Err(CONFLICT);
                }
                card.owner = owner.clone();
                card.location = location.clone();
                for b in card.bookings.iter_mut().filter(|b| b.end > at) {
                    b.cancelled = true;
                }
            }
            Retire {
                destination,
                residual_minor,
                erasure,
                recovery,
                record,
                ..
            } => {
                if card.owner != c.subject
                    || !named(destination)
                    || !named(erasure)
                    || !named(recovery)
                    || erasure == recovery
                    || recovery == record
                    || erasure == record
                    || rule::total_cost(0, *residual_minor).is_none()
                {
                    return Err(BAD);
                }
                card.offer = None;
                card.disposal = Some(Disposal {
                    custodian: c.subject.clone(),
                    destination: destination.clone(),
                    residual_minor: *residual_minor,
                    erasure: erasure.clone(),
                    recovery: recovery.clone(),
                    record: record.clone(),
                });
            }
            _ => return Err(BAD),
        }
        Ok(None)
    }
}

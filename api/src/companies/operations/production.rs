use super::*;

#[derive(Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Production {
    routes: Vec<ProcessRoute>,
    substitutions: Vec<Substitution>,
    pub(super) batches: Vec<Batch>,
    stops: Vec<LineStop>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ProcessRoute {
    revision: i64,
    pub(super) product: String,
    material: String,
    pub(super) steps: Vec<String>,
    critical: Vec<String>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Substitution {
    route: i64,
    material: String,
    until: u64,
    approver: String,
    record: String,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Batch {
    pub(super) batch: String,
    pub(super) route: i64,
    material: String,
    lot: String,
    pub(super) quantity: u32,
    pub(super) line: String,
    substitute: Option<String>,
    pub(super) steps: Vec<StepEvidence>,
    pub(super) inspection: Option<LotInspection>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct StepEvidence {
    step: String,
    pub(super) operator: String,
    record: String,
    work: Option<VerifiedWork>,
    witness: Option<String>,
    independent_record: Option<String>,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct VerifiedWork {
    key: String,
    ticket: String,
    approval: String,
    result_digest: String,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct LotInspection {
    pub(super) accepted: u32,
    pub(super) rework: u32,
    pub(super) scrap: u32,
    inspector: String,
    record: String,
}
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct LineStop {
    case: String,
    line: String,
    owner: String,
    reason: String,
    repair: Option<String>,
    retest: Option<String>,
    examiner: Option<String>,
    first: Option<String>,
}
impl Production {
    // verus-boundary 07ac26a7ab8164930b0b3106540c1751321ed3cedcc97c2891c64bddfc22a155 Inspect the last operation against the original critical set before advancing the route or releasing the lot.
    fn complete(route: &ProcessRoute, step: &StepEvidence) -> bool {
        rule::operation(
            false,
            false,
            true,
            named(&step.record),
            route.critical.contains(&step.step),
            step.work.is_some(),
            step.witness.as_ref().is_some_and(|w| w != &step.operator)
                && step.independent_record.is_some(),
        )
    }
    // verus-boundary 235818105a2540013aad5914e0107caf4bafd037d1733935b684518a1ae062f1 Resolve the immutable version used when this lot began, including after a new version is published.
    pub(super) fn route(&self, id: i64) -> Result<&ProcessRoute> {
        self.routes
            .iter()
            .find(|r| r.revision == id)
            .ok_or(CONFLICT)
    }
    // verus-boundary fe60a429067b90ff72bc46bbcf40f99974b0ef5025e007169674b61d92211f02 Keep the line stopped until the responsible technician, independent retest and first article are all present.
    pub(super) fn halted(&self, line: &str) -> bool {
        self.stops
            .iter()
            .any(|s| s.line == line && s.first.is_none())
    }
    // verus-boundary c2ef037ea71d2dc1f9d2e7f31443757f3e172ea412fc6e028f8c27af693acf0c A failed retest cancels the repair claim, but the original failed report remains in the command journal.
    fn resolve(&mut self, c: &PlantCommand, case: &str, record: &str) -> Result<()> {
        let s = self
            .stops
            .iter_mut()
            .find(|s| s.case == case && s.first.is_none())
            .ok_or(CONFLICT)?;
        match &c.change {
            PlantAction::Repair { .. } if s.owner == c.subject && s.repair.is_none() => {
                s.repair = Some(record.to_owned())
            }
            PlantAction::Retest { passed, .. }
                if s.owner != c.subject && s.repair.is_some() && s.retest.is_none() =>
            {
                if *passed {
                    s.retest = Some(record.to_owned());
                    s.examiner = Some(c.subject.clone())
                } else {
                    s.repair = None
                }
            }
            PlantAction::Resume { .. }
                if rule::resume(
                    true,
                    s.repair.is_some(),
                    s.retest.is_some(),
                    c.subject != s.owner,
                    s.examiner.as_ref() == Some(&c.subject),
                    named(record),
                ) =>
            {
                s.first = Some(record.to_owned())
            }
            _ => return Err(CONFLICT),
        }
        Ok(())
    }
    // verus-boundary 3e210cb8a6ede22d350386df3582e232266a8b42fa09d3704e1d982d84101944 The selected step must belong to the next position in the locked route. Only verified Guild results with this batch brief and step may support critical work.
    async fn report(&mut self, a: &Actor<'_>, c: &PlantCommand) -> Result<()> {
        let PlantAction::Perform {
            batch,
            step,
            work,
            record,
        } = &c.change
        else {
            return Err(BAD);
        };
        let i = self
            .batches
            .iter()
            .position(|b| b.batch == *batch)
            .ok_or(CONFLICT)?;
        let b = &self.batches[i];
        let r = self.route(b.route)?;
        if self.halted(&b.line) {
            return Err(STOPPED);
        }
        if b.inspection.is_some()
            || r.steps.get(b.steps.len()) != Some(step)
            || b.steps.last().is_some_and(|s| !Self::complete(r, s))
        {
            return Err(CONFLICT);
        }
        let link = if let Some(key) = work {
            if self
                .batches
                .iter()
                .flat_map(|v| &v.steps)
                .any(|s| s.work.as_ref().is_some_and(|w| w.key == *key))
            {
                return Err(CONFLICT);
            }
            let (ticket, approval, result_digest) =
                dispatch::production_work(a.app, a.account, a.m, key, batch, step).await?;
            Some(VerifiedWork {
                key: key.clone(),
                ticket,
                approval,
                result_digest,
            })
        } else if r.critical.contains(step) {
            return Err(CONFLICT);
        } else {
            None
        };
        self.batches[i].steps.push(StepEvidence {
            step: step.clone(),
            operator: c.subject.clone(),
            record: record.clone(),
            work: link,
            witness: None,
            independent_record: None,
        });
        Ok(())
    }
    // verus-boundary 0696e7e508b3fb371a6679f73419a05fa73041c2cf720df893c4938fee21d106 Apply the material, route, independent human release, stop and correction decisions to a single candidate revision.
    pub(super) async fn change(&mut self, a: &Actor<'_>, c: &PlantCommand, at: u64) -> Result<()> {
        use PlantAction::*;
        match &c.change {
            Route {
                product,
                material,
                steps,
                critical,
            } => {
                if !named(product)
                    || !named(material)
                    || steps.is_empty()
                    || !steps.iter().all(|s| named(s))
                    || steps.iter().collect::<BTreeSet<_>>().len() != steps.len()
                    || !critical.iter().all(|s| steps.contains(s))
                    || critical.iter().collect::<BTreeSet<_>>().len() != critical.len()
                {
                    return Err(BAD);
                }
                self.routes.push(ProcessRoute {
                    revision: c.expected_revision + 1,
                    product: product.clone(),
                    material: material.clone(),
                    steps: steps.clone(),
                    critical: critical.clone(),
                });
            }
            Substitute {
                route,
                material,
                until,
                record,
            } => {
                a.account.guild_grant()?;
                if self.route(*route)?.material == *material
                    || !named(material)
                    || *until <= at
                    || *until > 253402300799
                {
                    return Err(BAD);
                }
                self.substitutions.push(Substitution {
                    route: *route,
                    material: material.clone(),
                    until: *until,
                    approver: c.subject.clone(),
                    record: record.clone(),
                })
            }
            Begin {
                batch,
                route,
                material,
                lot,
                quantity,
                line,
                ..
            } => {
                if ![batch, lot, line, material].iter().all(|s| named(s)) || *quantity == 0 {
                    return Err(BAD);
                }
                if self.halted(line) {
                    return Err(STOPPED);
                }
                if self.batches.iter().any(|b| b.batch == *batch) {
                    return Err(CONFLICT);
                }
                let r = self.route(*route)?;
                let sub = self
                    .substitutions
                    .iter()
                    .rev()
                    .find(|s| s.route == *route && s.material == *material);
                if !rule::material(
                    r.material == *material,
                    sub.is_some(),
                    sub.is_some_and(|s| s.approver != c.subject),
                    sub.is_some_and(|s| s.material == *material),
                    at,
                    sub.map_or(0, |s| s.until),
                ) {
                    return Err(CONFLICT);
                }
                self.batches.push(Batch {
                    batch: batch.clone(),
                    route: *route,
                    material: material.clone(),
                    lot: lot.clone(),
                    quantity: *quantity,
                    line: line.clone(),
                    substitute: sub.map(|s| s.record.clone()),
                    steps: vec![],
                    inspection: None,
                })
            }
            Perform { .. } => self.report(a, c).await?,
            Witness {
                batch,
                step,
                record,
            } => {
                a.account.guild_grant()?;
                let b = self
                    .batches
                    .iter_mut()
                    .find(|b| b.batch == *batch && b.inspection.is_none())
                    .ok_or(CONFLICT)?;
                let s = b
                    .steps
                    .last_mut()
                    .filter(|s| {
                        s.step == *step
                            && s.witness.is_none()
                            && s.operator != c.subject
                            && s.work.is_some()
                    })
                    .ok_or(CONFLICT)?;
                s.witness = Some(c.subject.clone());
                s.independent_record = Some(record.clone());
            }
            Inspect {
                batch,
                accepted,
                rework,
                scrap,
                record,
            } => {
                a.account.guild_grant()?;
                let i = self
                    .batches
                    .iter()
                    .position(|b| b.batch == *batch && b.inspection.is_none())
                    .ok_or(CONFLICT)?;
                let b = &self.batches[i];
                let route = self.route(b.route)?;
                let complete = b.steps.len() == route.steps.len()
                    && b.steps.iter().all(|s| Self::complete(route, s));
                if !rule::balance(
                    b.quantity,
                    *accepted,
                    *rework,
                    *scrap,
                    b.steps.iter().all(|s| s.operator != c.subject),
                    complete,
                    self.halted(&b.line),
                ) {
                    return Err(CONFLICT);
                }
                self.batches[i].inspection = Some(LotInspection {
                    accepted: *accepted,
                    rework: *rework,
                    scrap: *scrap,
                    record: record.clone(),
                    inspector: c.subject.clone(),
                });
            }
            Stop {
                line,
                reason,
                owner,
                ..
            } => {
                if !named(line) || !named(reason) || !canonical_uuid(owner.as_bytes()) {
                    return Err(BAD);
                }
                self.stops.push(LineStop {
                    case: c.request_id.clone(),
                    line: line.clone(),
                    reason: reason.clone(),
                    owner: owner.clone(),
                    repair: None,
                    retest: None,
                    examiner: None,
                    first: None,
                });
            }
            Repair { case, record } | Retest { case, record, .. } | Resume { case, record } => {
                a.account.guild_grant()?;
                self.resolve(c, case, record)?;
            }
            _ => return Err(BAD),
        }
        Ok(())
    }
}

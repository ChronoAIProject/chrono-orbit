//! Company-local editorial records. Only the manual is a portable template.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use utoipa::ToSchema;
#[path = "editorial_learning.rs"]
mod learning;
pub(super) use learning::*;
#[path = "editorial_outbox.rs"]
mod outbox;
pub(super) use outbox::*;
#[path = "editorial_review.rs"]
mod review;
pub(super) use review::*;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Channel {
    key: String,
    brand: String,
    language: String,
    audience: String,
    connector: String,
    offset_minutes: i16,
    from: u16,
    until: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Manual {
    principles: String,
    columns: Vec<String>,
    skills: Vec<String>,
    sources: Vec<String>,
    competitors: Vec<String>,
    channels: Vec<Channel>,
    independent: bool,
    windows: [u32; 2],
    minimum: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(super) struct Stamp {
    revision: i64,
    actor: String,
    at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(super) struct Guide {
    stamp: Stamp,
    manual: Manual,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Roster {
    channel: String,
    account: Option<String>,
    owner: String,
    writer: Option<String>,
    checker: Option<String>,
    editor: Option<String>,
    publisher: Option<String>,
    start: u64,
    due: u64,
    reason: String,
    next: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(super) struct Shift {
    stamp: Stamp,
    guide: i64,
    roster: Roster,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub(super) struct EditorialBook {
    guides: Vec<Guide>,
    findings: Vec<Finding>,
    checks: Vec<EvidenceCheck>,
    briefs: Vec<EditorialBrief>,
    drafts: Vec<Manuscript>,
    reviews: Vec<CopyReview>,
    calendar: Vec<SlotRecord>,
    notes: Vec<EditorialNote>,
    permits: Vec<PostPermit>,
    revocations: Vec<PostRevocation>,
    sandbox: Vec<SandboxPost>,
    lookups: Vec<PostLookup>,
    pairs: Vec<SlotPair>,
    samples: Vec<WindowRead>,
    touches: Vec<ReaderTouch>,
    lessons: Vec<EditorialLesson>,
    shifts: Vec<Shift>,
}

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(
    tag = "kind",
    deny_unknown_fields,
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(super) enum EditorialAction {
    Pair {
        plan: TimingTest,
    },
    Snapshot {
        sample: AudienceSample,
    },
    Respond {
        touch: TouchInput,
    },
    Learn {
        pair: i64,
        course: LessonCourse,
        reason: String,
        principles: Option<String>,
    },
    AuthorizePost {
        scope: PostScope,
    },
    RevokePost {
        permit: i64,
        reason: String,
    },
    SimulatePost {
        permit: i64,
        response: SandboxResponse,
    },
    LookupPost {
        post: i64,
    },
    Draft {
        copy: EditorialCopy,
    },
    Review {
        draft: i64,
        facts: bool,
        verdict: CopyVerdict,
        reason: String,
    },
    Schedule {
        draft: i64,
        slot: SlotKind,
    },
    Note {
        account: Option<String>,
        draft: Option<i64>,
        text: String,
    },
    Observe {
        entry: SourceEntry,
    },
    VerifySource {
        finding: i64,
        basis: String,
        asset: Option<String>,
    },
    Pitch {
        pitch: Pitch,
    },
    Install {
        manual: Manual,
    },
    Handover {
        roster: Roster,
    },
}

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct EditorialCommand {
    expected_revision: i64,
    action: EditorialAction,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) struct EditorialView {
    issuer: String,
    organization_id: String,
    subject: String,
    revision: i64,
    portable: Option<Manual>,
    ready: Vec<String>,
    counts: SourceCounts,
    queue: Vec<i64>,
    confirmed: Vec<i64>,
    observations: Vec<WindowDue>,
    comparisons: Vec<PairResult>,
    book: EditorialBook,
}

// verus-boundary 2d2c8b09b78d8b8e1a1bbdc8f9a7deef4faca863db3ba4978867e181c8248468 Encodes a field diagnostic for the common blueprint HTTP response.
fn invalid(code: &'static str) -> Failure {
    Failure::Invalid(vec![issue("/action", code)])
}

impl Manual {
    // verus-boundary 5f9b422f3e8405d299c09829c0d42082542804bd97e61cb3d22085179bf05c9e Maps wire lists, unique column labels and channel keys to editorial_manual and editorial_channel.
    fn validate(&self) -> Outcome<()> {
        let mut seen = BTreeSet::new();
        let lists = [
            &self.columns,
            &self.skills,
            &self.sources,
            &self.competitors,
        ]
        .into_iter()
        .all(|list| {
            list.iter().all(|s| label(s))
                && list.iter().collect::<BTreeSet<_>>().len() == list.len()
        });
        let channels = self.channels.iter().all(|c| {
            policy::editorial_channel(
                c.from,
                c.until,
                c.offset_minutes,
                seen.insert(&c.key),
                identifier(&c.key)
                    && identifier(&c.connector)
                    && [&c.language, &c.brand, &c.audience]
                        .into_iter()
                        .all(|s| label(s)),
            )
        });
        if !policy::editorial_manual(
            lists
                && label(&self.principles)
                && !self.columns.is_empty()
                && !self.sources.is_empty(),
            channels && !seen.is_empty(),
            self.windows[0],
            self.windows[1],
            self.minimum,
        ) {
            return Err(invalid("invalid_manual"));
        }
        Ok(())
    }
}

impl EditorialBook {
    // verus-boundary 362c0b70cc54b3cfb3712dece47acc899f072d10e80ea8390557b3a17dfb6efe Looks up the most recent installed guide within the current MongoDB document.
    fn guide(&self) -> Outcome<&Guide> {
        self.guides
            .last()
            .ok_or(Failure::Conflict("manual_required"))
    }

    // verus-boundary c3a1df4ef55edbc7cd2c412215e2eb2f69bb3fe742be7f4cd7d09dd8030f0902 Projects only the latest handover for a channel of the currently installed guide.
    fn shift(&self, channel: &str) -> Option<&Shift> {
        let id = self.guides.last()?.stamp.revision;
        self.shifts
            .iter()
            .rev()
            .find(|s| s.guide == id && s.roster.channel == channel)
    }

    // verus-boundary c825f89ac2392587a7071d818818380fa2fe3af19cc2be2e4510102d7d6a47f1 Decodes the actual account, supported connector and occupied seats for editorial_ready. No external channel is installed.
    fn ready(&self, c: &Channel, at: u64) -> bool {
        let Some(shift) = self.shift(&c.key) else {
            return false;
        };
        let r = &shift.roster;
        policy::editorial_ready(
            c.connector == "sandbox",
            r.account.is_some(),
            [&r.writer, &r.checker, &r.editor, &r.publisher]
                .iter()
                .all(|s| s.is_some()),
            self.guides.last().is_some_and(|g| g.manual.independent),
            r.writer != r.checker && r.writer != r.editor && r.checker != r.editor,
            (r.start, r.due),
            at,
        )
    }

    // verus-boundary 63d7295cf6bdef80f8afa449c501f16b2a507e772dc3da72f9e59d5651d0c9b6 Applies one typed journal record. Operational identities are supplied separately from the portable definition.
    fn apply(&mut self, action: EditorialAction, stamp: Stamp) -> Outcome<()> {
        match action {
            EditorialAction::Pair { plan } => self.pair(stamp, plan)?,
            EditorialAction::Snapshot { sample } => self.snapshot(stamp, sample)?,
            EditorialAction::Respond { touch } => self.respond(stamp, touch)?,
            EditorialAction::Learn {
                pair,
                course,
                reason,
                principles,
            } => self.learn(stamp, pair, course, reason, principles)?,
            EditorialAction::AuthorizePost { scope } => self.authorize_post(stamp, scope)?,
            EditorialAction::RevokePost { permit, reason } => {
                self.revoke_post(stamp, permit, reason)?
            }
            EditorialAction::SimulatePost { permit, response } => {
                self.simulate_post(stamp, permit, response)?
            }
            EditorialAction::LookupPost { post } => self.lookup_post(stamp, post)?,
            EditorialAction::Draft { copy } => self.write_copy(stamp, copy)?,
            EditorialAction::Review {
                draft,
                facts,
                verdict,
                reason,
            } => self.review_copy(stamp, draft, facts, verdict, reason)?,
            EditorialAction::Schedule { draft, slot } => self.schedule(stamp, draft, slot)?,
            EditorialAction::Note {
                account,
                draft,
                text,
            } => self.annotate(stamp, account, draft, text)?,
            EditorialAction::Observe { entry } => self.observe(stamp, entry)?,
            EditorialAction::VerifySource {
                finding,
                basis,
                asset,
            } => self.check_source(stamp, finding, basis, asset)?,
            EditorialAction::Pitch { pitch } => self.pitch(stamp, pitch)?,
            EditorialAction::Install { manual } => {
                manual.validate()?;
                self.guides.push(Guide { stamp, manual });
            }
            EditorialAction::Handover { roster: r } => {
                let g = self.guide()?;
                if !policy::editorial_handover(
                    g.manual.channels.iter().any(|c| c.key == r.channel),
                    policy::editorial_interval(r.start, r.due),
                    [&r.owner, &r.reason, &r.next].into_iter().all(|v| label(v)),
                    [&r.account, &r.writer, &r.checker, &r.editor, &r.publisher]
                        .into_iter()
                        .flatten()
                        .all(|s| label(s) && s.trim() == s),
                ) {
                    return Err(invalid("invalid_shift"));
                }
                self.shifts.push(Shift {
                    guide: g.stamp.revision,
                    stamp,
                    roster: r,
                });
            }
        }
        Ok(())
    }
}

impl Workspace {
    // verus-boundary 25f5c892ddc67cf887dcf7257fb80e5070ca901dcd61d3773f208b76f2558c4c Converts the authorized subject and server clock into an immutable stamp after the shared next_revision check.
    fn editorial_change(
        &mut self,
        actor: &str,
        cmd: EditorialCommand,
        at: u64,
    ) -> Outcome<Receipt> {
        let revision = policy::next_revision(self.revision, cmd.expected_revision)
            .ok_or(Failure::Conflict("revision_conflict"))?;
        let book = self.editorial.get_or_insert_with(EditorialBook::default);
        book.apply(
            cmd.action,
            Stamp {
                revision,
                actor: actor.into(),
                at,
            },
        )?;
        self.revision = revision;
        Ok(Receipt {
            revision,
            version: revision,
            instance: None,
        })
    }
}

/// Read the company desk. Only portable contains the importable configuration.
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/editorial",operation_id="getOrbitEditorial",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])), params(("organization"=String,Path)),
    responses((status=200,body=EditorialView),(status=401,description="Sign in"),(status=403,description="Manager required"),(status=404,description="Company unavailable"),(status=503,description="Unconfirmed")))]
// verus-boundary fc1a3019bbf9984a65cb30574d5c635e32dfcf1b195f111a6cb2ec5673e35b65 Reads a majority snapshot after live company authorization. Derives readiness at response time.
pub(super) async fn editorial_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
) -> Outcome<Json<EditorialView>> {
    let m = companies::authorize(&a, &h, &Method::GET, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let w = ledger(&a, &m).load().await?;
    let book = w.editorial.unwrap_or_default();
    let portable = book.guides.last().map(|g| g.manual.clone());
    let at = crate::identity::now();
    let ready = portable
        .iter()
        .flat_map(|g| &g.channels)
        .filter(|c| book.ready(c, at))
        .map(|c| c.key.clone())
        .collect();
    let mut view = EditorialView {
        issuer: m.issuer,
        organization_id: m.organization_id,
        subject: m.subject,
        revision: w.revision,
        portable,
        ready,
        counts: book.counts(),
        observations: book.observations(at)?,
        comparisons: book
            .pairs
            .iter()
            .map(|pair| book.compare(pair, at))
            .collect::<Outcome<_>>()?,
        confirmed: book
            .sandbox
            .iter()
            .filter(|p| book.confirmed(p))
            .map(|p| p.stamp.revision)
            .collect(),
        queue: book
            .drafts
            .iter()
            .filter(|d| {
                policy::post_candidate(
                    book.queued(d, at),
                    book.sandbox
                        .iter()
                        .any(|p| p.scope.draft == d.stamp.revision && p.reference.is_some()),
                )
            })
            .map(|d| d.stamp.revision)
            .collect(),
        book,
    };
    // Hide the sandbox's internal reference until the caller has received or reconciled an acknowledgement.
    for p in &mut view.book.sandbox {
        if !view.confirmed.contains(&p.stamp.revision) {
            p.reference = None;
        }
    }
    Ok(Json(view))
}

/// Commit one editorial change. A lost acknowledgement is recoverable through getOrbitBlueprintReceipt.
#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/editorial",operation_id="commitOrbitEditorial",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("Idempotency-Key"=String,Header)),
    request_body=EditorialCommand,responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="No authority"),(status=404,description="Unavailable"),(status=409,description="Stale or conflicting"),(status=422,description="Invalid input"),(status=503,description="Reconcile by original key")))]
// verus-boundary 2aea1bbdd0e517ad79d2bfbc09b40ef829238af16b1daaa5bfbc40445b2379c9 Authenticate the company manager and use the shared canonical fingerprint, replay and majority CAS path.
pub(super) async fn editorial_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    b: Bytes,
) -> Outcome<Json<Receipt>> {
    let m = companies::authorize(&a, &h, &Method::POST, &org, CompanyAction::Manage)
        .await
        .map_err(Failure::Auth)?;
    let cmd = parse::<EditorialCommand>(&h, &b)?;
    let bytes = serde_json::to_vec(&("editorial", &cmd)).map_err(|_| Failure::Unavailable)?;
    let db = ledger(&a, &m);
    let key = request_key(&h)?;
    if matches!(cmd.action, EditorialAction::SimulatePost { .. }) {
        db.admit_command(key, &bytes).await?;
    }
    db.transact(key, &bytes, |w| {
        w.editorial_change(&m.subject, cmd, crate::identity::now())
    })
    .await
    .map(Json)
}

// SourceEntrys retain missing data. Only a complete original can be checked.
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceEntry {
    source: String,
    locator: String,
    original: String,
    parent: Option<String>,
    account: String,
    class: String,
    theme: String,
    quote: Option<String>,
    inference: String,
    interaction: Option<String>,
    from: u64,
    until: u64,
    published: Option<u64>,
    truncated: bool,
    available: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(super) struct Finding {
    stamp: Stamp,
    guide: i64,
    entry: SourceEntry,
    duplicate: bool,
    complete: bool,
    peers: Vec<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(super) struct EvidenceCheck {
    stamp: Stamp,
    finding: i64,
    basis: String,
    asset: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(super) enum PitchKind {
    Reply,
    Feature,
    Product,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Pitch {
    finding: i64,
    purpose: PitchKind,
    audience: String,
    goal: String,
    risk: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(super) struct EditorialBrief {
    stamp: Stamp,
    pitch: Pitch,
    parent: String,
}

#[derive(Serialize, ToSchema)]
pub(super) struct SourceCounts {
    originals: usize,
    accounts: usize,
    expressions: usize,
    interactions: usize,
}

impl EditorialBook {
    // verus-boundary c4124ddc697bb1ef32eb9c4d00abb6d91406fc81dc468066be7e0ab68aa041b3 Counts distinct original locators, authors, quotations and interaction IDs, not impressions.
    fn counts(&self) -> SourceCounts {
        let mut originals = BTreeSet::new();
        let mut accounts = BTreeSet::new();
        let mut expressions = BTreeSet::new();
        let mut interactions = BTreeSet::new();
        for f in &self.findings {
            let e = &f.entry;
            if f.complete && e.original == e.locator {
                originals.insert(&e.original);
            }
            accounts.insert(&e.account);
            expressions.extend(e.quote.iter());
            interactions.extend(e.interaction.iter());
        }
        SourceCounts {
            originals: originals.len(),
            accounts: accounts.len(),
            expressions: expressions.len(),
            interactions: interactions.len(),
        }
    }

    // verus-boundary 43c6809846a9800c92aaf7d27b1f4bad1e800a97182345a3010ce5fed62cc69c Projects the configured source list, sample boundaries and previously captured IDs into sample_complete and peer_pair.
    fn observe(&mut self, stamp: Stamp, entry: SourceEntry) -> Outcome<()> {
        let g = self.guide()?;
        let e = &entry;
        if !g.manual.sources.contains(&e.source)
            || e.from >= e.until
            || e.until > stamp.at
            || e.published.is_some_and(|at| at > 8640000000000)
            || ![
                &e.locator,
                &e.original,
                &e.account,
                &e.class,
                &e.theme,
                &e.inference,
            ]
            .into_iter()
            .all(|s| label(s) && s.trim() == s)
            || [&e.parent, &e.quote, &e.interaction]
                .into_iter()
                .flatten()
                .any(|s| !label(s) || s.trim() != s)
            || self.findings.iter().any(|f| f.entry.locator == e.locator)
        {
            return Err(invalid("invalid_source"));
        }
        let duplicate = e.interaction.is_some()
            && self
                .findings
                .iter()
                .any(|f| f.entry.interaction == e.interaction);
        let complete = policy::sample_complete(
            e.available,
            e.published.is_some_and(|p| e.from <= p && p < e.until),
            !e.truncated,
            e.quote.is_some(),
            !duplicate,
        );
        let peers = self
            .findings
            .iter()
            .filter(|f| {
                let p = &f.entry;
                policy::peer_pair(
                    complete && f.complete && f.guide == g.stamp.revision,
                    (p.from, p.until) == (e.from, e.until),
                    p.class == e.class,
                    p.account != e.account,
                    g.manual.competitors.contains(&p.account)
                        || g.manual.competitors.contains(&e.account),
                )
            })
            .map(|f| f.stamp.revision)
            .collect();
        self.findings.push(Finding {
            stamp,
            guide: g.stamp.revision,
            entry,
            duplicate,
            complete,
            peers,
        });
        Ok(())
    }

    // verus-boundary 3a9add8b17d9b533558c1f7f91cbfdf688e7c33a17c2ff26f557efaeefa43881 Retrieves the original observation by the tenant journal revision.
    fn finding(&self, id: i64) -> Outcome<&Finding> {
        self.findings
            .iter()
            .find(|f| f.stamp.revision == id)
            .ok_or(invalid("missing_finding"))
    }

    // verus-boundary 0861bf5382a655a2014d0db517afce3a9904322e240fc23f46d3e3debe01c625 Maps checker's authenticated subject, source revision and written basis into source_check.
    fn check_source(
        &mut self,
        stamp: Stamp,
        finding: i64,
        basis: String,
        asset: Option<String>,
    ) -> Outcome<()> {
        let f = self.finding(finding)?;
        let g = self.guide()?;
        if !policy::source_check(
            f.complete && f.entry.original == f.entry.locator && f.guide == g.stamp.revision,
            g.manual.independent,
            stamp.actor != f.stamp.actor,
            asset.as_ref().is_none_or(|a| label(a))
                && label(&basis)
                && !self.checks.iter().any(|c| c.finding == finding),
        ) {
            return Err(invalid("insufficient_evidence"));
        }
        self.checks.push(EvidenceCheck {
            stamp,
            finding,
            basis,
            asset,
        });
        Ok(())
    }

    // verus-boundary 1e0c5dcc4387e78feb1fd218d7cc464ffb4f43ca1734edbea68560edbd14d1a6 Resolves the original and its check before deduplicating each editorial use by parent and purpose.
    fn pitch(&mut self, stamp: Stamp, pitch: Pitch) -> Outcome<()> {
        let f = self.finding(pitch.finding)?;
        let parent = f.entry.locator.clone();
        if ![&pitch.audience, &pitch.goal, &pitch.risk]
            .into_iter()
            .all(|s| label(s))
            || !policy::source_use(
                f.entry.original == parent && f.guide == self.guide()?.stamp.revision,
                self.checks.iter().any(|c| c.finding == pitch.finding),
                self.briefs
                    .iter()
                    .any(|b| b.parent == parent && b.pitch.purpose == pitch.purpose),
            )
        {
            return Err(invalid("unchecked_or_duplicate"));
        }
        self.briefs.push(EditorialBrief {
            stamp,
            pitch,
            parent,
        });
        Ok(())
    }
}
#[cfg(test)]
#[path = "../../tests/blueprint_editorial.rs"]
mod tests;

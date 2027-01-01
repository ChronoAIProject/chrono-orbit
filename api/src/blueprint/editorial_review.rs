//! Reviews and reservations reference exact immutable copy and shift revisions.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EditorialCopy {
    pub(super) replaces: Option<i64>,
    pub(super) brief: i64,
    pub(super) channel: String,
    pub(super) column: String,
    pub(super) body: String,
    pub(super) link: Option<String>,
    pub(super) asset: Option<String>,
    pub(super) start: u64,
    pub(super) end: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct Manuscript {
    pub(super) stamp: Stamp,
    pub(super) shift: i64,
    pub(super) account: Option<String>,
    pub(super) copy: EditorialCopy,
    pub(super) supported: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CopyVerdict {
    Approve,
    Return,
    Hold,
    Revoke,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct CopyReview {
    stamp: Stamp,
    draft: i64,
    facts: bool,
    verdict: CopyVerdict,
    reason: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SlotKind {
    Tentative,
    Column,
    Experiment,
    Confirmed,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct SlotRecord {
    pub(super) stamp: Stamp,
    pub(super) draft: i64,
    pub(super) slot: SlotKind,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct EditorialNote {
    stamp: Stamp,
    account: Option<String>,
    draft: Option<i64>,
    text: String,
}

// verus-boundary a34f693b5c0f304ef329cfa460a78aaf02919ea18a867a7a0de2bcaf10bb8657 Tokenizes decimal strings for literal comparison. Human reviewers still check units, meaning and context.
fn figures(text: &str) -> BTreeSet<&str> {
    text.split(|c: char| !c.is_numeric() && !matches!(c, '.' | '%' | '-' | '+' | ',' | '％'))
        .map(|s| s.trim_matches(['.', ',']))
        .filter(|s| s.chars().any(char::is_numeric))
        .collect()
}

impl EditorialBook {
    // verus-boundary 2906711f771203951e36e8d39f320f45b501a8565272cae652313b0b15a7b5e0 Reads a single immutable draft from the current tenant.
    pub(super) fn draft(&self, id: i64) -> Outcome<&Manuscript> {
        self.drafts
            .iter()
            .find(|x| x.stamp.revision == id)
            .ok_or(invalid("unknown_draft"))
    }
    // verus-boundary 96c96479e7e1c95df627b799313fbf4d17d9f135155100375b11127f0bca21f4 Joins a brief to its reviewed evidence by revision.
    pub(super) fn assignment(&self, id: i64) -> Outcome<&EditorialBrief> {
        self.briefs
            .iter()
            .find(|x| x.stamp.revision == id)
            .ok_or(invalid("unknown_brief"))
    }
    // verus-boundary 713a9bfbcfac74c6c58c16556fe946f935f9648aab6e36256997678d26d526db Checks the append-only predecessor index for a newer copy.
    pub(super) fn latest(&self, id: i64) -> bool {
        !self.drafts.iter().any(|x| x.copy.replaces == Some(id))
    }
    // verus-boundary c7b3c92aab5537406b0ce239287cd670af7e322f8c62d727a6ed0a6b5108e5b9 Loads normalized source text, exact approved attachment and HTTPS locator. copy_evidence combines these facts.
    fn supported(&self, c: &EditorialCopy, f: &Finding) -> bool {
        let source = &f.entry;
        let link = c.link.as_ref().is_none_or(|s| {
            s == &source.locator
                && url::Url::parse(s).is_ok_and(|u| {
                    u.scheme() == "https"
                        && u.host().is_some()
                        && u.username().is_empty()
                        && u.password().is_none()
                })
        });
        let rights = c.asset.is_none()
            || self
                .checks
                .iter()
                .any(|x| x.finding == f.stamp.revision && x.asset == c.asset);
        let lower = c.body.to_lowercase();
        policy::copy_evidence(
            figures(&c.body).is_subset(&figures(source.quote.as_deref().unwrap_or_default())),
            link,
            rights,
            !lower.contains("://") && !lower.contains("www.") && !lower.contains("mailto:"),
        )
    }
    // verus-boundary 5627002fa802a12f72e0d1d4b0fc99f4de456c4d95a9288bbd137c104f449868 Resolves the live writer, immutable brief and optional predecessor, then appends the version with server-derived account.
    pub(super) fn write_copy(&mut self, stamp: Stamp, copy: EditorialCopy) -> Outcome<()> {
        let g = self.guide()?;
        let shift = self.shift(&copy.channel).ok_or(invalid("shift_required"))?;
        let brief = self.assignment(copy.brief)?;
        let f = self.finding(brief.pitch.finding)?;
        let ok = copy.replaces.is_none_or(|id| {
            self.latest(id) && self.draft(id).is_ok_and(|old| old.copy.brief == copy.brief)
        });
        if !policy::editorial_version(
            g.manual.columns.contains(&copy.column)
                && !copy.body.trim().is_empty()
                && copy.body.len() <= 4096
                && [&copy.link, &copy.asset]
                    .into_iter()
                    .flatten()
                    .all(|s| label(s)),
            shift.roster.writer.as_ref().unwrap_or(&shift.roster.owner) == &stamp.actor,
            f.guide == g.stamp.revision && brief.pitch.purpose != PitchKind::Product,
            ok,
            copy.start,
            copy.end,
        ) {
            return Err(invalid("invalid_copy_scope"));
        }
        self.drafts.push(Manuscript {
            stamp,
            shift: shift.stamp.revision,
            account: shift.roster.account.clone(),
            supported: self.supported(&copy, f),
            copy,
        });
        Ok(())
    }
    // verus-boundary 59b463f7b92d320f2af42f3355df51899a121adb41d3967abf9e57fed2b435ac Projects the active channel of the same shift, including account, roster, and clock.
    pub(super) fn live_shift(&self, d: &Manuscript, at: u64) -> Option<&Shift> {
        let g = self.guides.last()?;
        let c = g.manual.channels.iter().find(|c| c.key == d.copy.channel)?;
        let s = self.shift(&c.key)?;
        (s.stamp.revision == d.shift && self.ready(c, at)).then_some(s)
    }
    // verus-boundary 8c4a5636ea363ad6c2046073a600dfc245750e9fc4d201c7aae9f31af78e6a2b Reads the last decision in exactly one review lane.
    fn approved(&self, id: i64, facts: bool) -> bool {
        self.reviews
            .iter()
            .rev()
            .find(|r| r.draft == id && r.facts == facts)
            .is_some_and(|r| r.verdict == CopyVerdict::Approve)
    }
    // verus-boundary 8f383cfed8251c3f713c21737a99e27012d0f04abc6d97a4e8324036c8554668 Resolves the designated reviewer and decision lane against the immutable version before review_allowed.
    pub(super) fn review_copy(
        &mut self,
        stamp: Stamp,
        draft: i64,
        facts: bool,
        verdict: CopyVerdict,
        reason: String,
    ) -> Outcome<()> {
        let d = self.draft(draft)?;
        let s = self
            .shift(&d.copy.channel)
            .ok_or(invalid("shift_required"))?;
        let assigned = if facts {
            &s.roster.checker
        } else {
            &s.roster.editor
        };
        if !policy::review_allowed(
            self.latest(draft) && label(&reason) && s.stamp.revision == d.shift,
            assigned.as_ref() == Some(&stamp.actor),
            self.live_shift(d, stamp.at).is_some() && stamp.at < d.copy.end,
            verdict == CopyVerdict::Approve,
            facts,
            d.supported,
        ) {
            return Err(invalid("review_scope_or_evidence"));
        }
        self.reviews.push(CopyReview {
            stamp,
            draft,
            facts,
            verdict,
            reason,
        });
        Ok(())
    }
    // verus-boundary b55e13695a771f20a8ff6172bafd33c8d4fff8d5688d902f446fa51e7bdc90bf Projects current staffing, revision head and last decisions for copy_live.
    fn qualified(&self, d: &Manuscript, at: u64) -> bool {
        let id = d.stamp.revision;
        policy::copy_live(
            d.supported,
            self.live_shift(d, at).is_some(),
            self.latest(id),
            self.approved(id, true),
            self.approved(id, false),
            at,
            d.copy.end,
        )
    }
    // verus-boundary 94854f6ae35a3da3488cf498b8806b706e672ab7d6999318abf881d04e677c7d Looks up the last reservation and requires that neither approval has since changed.
    pub(super) fn confirmation(&self, id: i64) -> Option<&SlotRecord> {
        self.calendar
            .iter()
            .rev()
            .find(|x| x.draft == id)
            .filter(|x| {
                x.slot == SlotKind::Confirmed
                    && !self
                        .reviews
                        .iter()
                        .any(|r| r.draft == id && r.stamp.revision > x.stamp.revision)
            })
    }
    // verus-boundary 16a4ae18eba9da07e9632276de158f8985d9217ab44b292ee72d3579d51d7996 Joins the current queue entry to a valid review pair.
    pub(super) fn queued(&self, d: &Manuscript, at: u64) -> bool {
        self.qualified(d, at) && self.confirmation(d.stamp.revision).is_some()
    }
    // verus-boundary 1de1be51cd5f343e62284fa89a4e2d557babcb0c8d20fcb66f3936580d86d918 Converts UTC seconds to the channel's local day and resolves earlier account reservations for copy_slot.
    pub(super) fn schedule(&mut self, stamp: Stamp, draft: i64, slot: SlotKind) -> Outcome<()> {
        let d = self.draft(draft)?;
        let c = &d.copy;
        let s = self
            .live_shift(d, stamp.at)
            .ok_or(invalid("inactive_shift"))?;
        if !self.latest(draft) || s.roster.editor.as_ref() != Some(&stamp.actor) {
            return Err(invalid("editor_required"));
        }
        let ch = self
            .guide()?
            .manual
            .channels
            .iter()
            .find(|x| x.key == c.channel)
            .ok_or(invalid("channel_required"))?;
        let local = (c.start as i64 + i64::from(ch.offset_minutes) * 60).rem_euclid(86400) as u64;
        let fits = policy::editorial_slot_fits(
            c.start >= s.roster.start && c.end <= s.roster.due,
            stamp.at,
            c.end,
            ch.from,
            ch.until,
            local,
            c.end - c.start,
        );
        let overlap = self.drafts.iter().any(|other| {
            let id = other.stamp.revision;
            id != draft
                && policy::copy_overlap(
                    other.account == d.account,
                    c.start,
                    c.end,
                    other.copy.start,
                    other.copy.end,
                )
                && self.latest(id)
                && self.live_shift(other, stamp.at).is_some()
                && self
                    .calendar
                    .iter()
                    .rev()
                    .find(|x| x.draft == id)
                    .is_some_and(|x| x.slot != SlotKind::Tentative)
        });
        if !policy::copy_slot(
            slot != SlotKind::Tentative,
            overlap,
            slot == SlotKind::Confirmed,
            self.qualified(d, stamp.at),
            fits,
        ) {
            return Err(Failure::Conflict("slot_or_review_conflict"));
        }
        self.calendar.push(SlotRecord { stamp, draft, slot });
        Ok(())
    }
    // verus-boundary 898071be295ee13d9cc5220f73ce38d0b98519ad0123a7ed1a1988bbc9a12a08 Maps exclusive account or revision target to copy_annotation.
    pub(super) fn annotate(
        &mut self,
        stamp: Stamp,
        account: Option<String>,
        draft: Option<i64>,
        text: String,
    ) -> Outcome<()> {
        if !policy::copy_annotation(account.is_some(), draft.is_some(), label(&text))
            || account.as_ref().is_some_and(|a| {
                !self
                    .shifts
                    .iter()
                    .any(|s| s.roster.account.as_ref() == Some(a))
            })
            || draft.is_some_and(|id| self.draft(id).is_err())
        {
            return Err(invalid("note_scope"));
        }
        self.notes.push(EditorialNote {
            stamp,
            account,
            draft,
            text,
        });
        Ok(())
    }
}

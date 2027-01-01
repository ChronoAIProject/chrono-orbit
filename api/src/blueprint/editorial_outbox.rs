//! Local sandbox only. The channel ledger and the editor's acknowledgement are distinct.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PostKind {
    Original,
    Reply,
    Quote,
    Correct,
    Withdraw,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PostScope {
    pub(super) draft: i64,
    pub(super) channel: String,
    pub(super) account: String,
    pub(super) operation: PostKind,
    pub(super) parent: Option<String>,
    pub(super) target: Option<i64>,
    pub(super) start: u64,
    pub(super) end: u64,
    reason: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct PostPermit {
    pub(super) stamp: Stamp,
    pub(super) scope: PostScope,
    reservation: i64,
    executor: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct PostRevocation {
    stamp: Stamp,
    permit: i64,
    reason: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SandboxResponse {
    Accept,
    LoseResponse,
    Reject,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct SandboxPost {
    pub(super) stamp: Stamp,
    permit: i64,
    pub(super) scope: PostScope,
    response: SandboxResponse,
    pub(super) reference: Option<String>,
    body: String,
    link: Option<String>,
    asset: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct PostLookup {
    stamp: Stamp,
    post: i64,
    reference: String,
}

impl EditorialBook {
    // verus-boundary af3f05518842b0f8c07882d9466214ec1540296a919f7a73f5ebb2e6ca760a36 Joins an immutable sandbox record to a received acknowledgement or later exact-key lookup.
    pub(super) fn confirmed(&self, p: &SandboxPost) -> bool {
        policy::post_readback(
            p.reference.is_some(),
            p.response == SandboxResponse::Accept,
            self.lookups
                .iter()
                .any(|l| l.post == p.stamp.revision && Some(&l.reference) == p.reference.as_ref()),
        )
    }

    // verus-boundary 4fa5c802cf0c2904f0aded29957b701f42f64f9cc1030a57462761801270d3a1 Looks up a confirmed local result. Unknown and refused sends cannot be used as a success.
    pub(super) fn confirmed_post(&self, id: i64) -> Outcome<&SandboxPost> {
        self.sandbox
            .iter()
            .find(|p| p.stamp.revision == id && self.confirmed(p))
            .ok_or(invalid("unconfirmed_post"))
    }

    // verus-boundary 0445d71aae1ecdafa31ad7496cd3105bc37f2bcad5ac029073d9da1eb0d2b875 Reads the target version and any later compensation from the same company journal.
    fn target_matches(&self, s: &PostScope, d: &Manuscript) -> Outcome<bool> {
        let brief = self.assignment(d.copy.brief)?;
        let correction = matches!(s.operation, PostKind::Correct | PostKind::Withdraw);
        if !correction {
            let needs_parent = matches!(s.operation, PostKind::Reply | PostKind::Quote);
            let single = !self
                .sandbox
                .iter()
                .any(|p| p.reference.is_some() && p.scope.draft == s.draft);
            return Ok(single
                && s.target.is_none()
                && (s.operation == PostKind::Reply) == (brief.pitch.purpose == PitchKind::Reply)
                && policy::post_parent(
                    needs_parent,
                    s.parent.as_ref() == Some(&brief.parent),
                    s.parent.is_some(),
                ));
        }
        let target = s.target.ok_or(invalid("target_required"))?;
        let prior = self.confirmed_post(target)?;
        let fresh = prior.scope.operation != PostKind::Withdraw
            && !self
                .sandbox
                .iter()
                .any(|p| p.reference.is_some() && p.scope.target == Some(target));
        let same = s.account == prior.scope.account
            && s.channel == prior.scope.channel
            && s.parent == prior.reference;
        let matching = match s.operation {
            PostKind::Withdraw => s.draft == prior.scope.draft,
            _ => {
                d.copy.replaces == Some(prior.scope.draft)
                    && !self
                        .sandbox
                        .iter()
                        .any(|p| p.reference.is_some() && p.scope.draft == s.draft)
            }
        };
        Ok(policy::effect_compensate(
            same,
            matching,
            fresh,
            label(&s.reason),
        ))
    }

    // verus-boundary 041e3e1e2ca052ba8d3d6bec6a6482d27089867a11d22ff0324931aeef0b027d Resolves the same active shift, approved slot, exact target and two named principals for authorization and use.
    fn scope_binding(&self, s: &PostScope, authorizer: &str, now: u64) -> Outcome<(i64, String)> {
        let d = self.draft(s.draft)?;
        let shift = self.live_shift(d, now).ok_or(invalid("inactive_shift"))?;
        let r = &shift.roster;
        let executor = r.publisher.as_ref().ok_or(invalid("publisher_required"))?;
        let same = r.editor.as_deref() == Some(authorizer)
            && d.account.as_ref() == Some(&s.account)
            && d.copy.channel == s.channel;
        let withdrawal = s.operation == PostKind::Withdraw;
        let (start, end, reservation) = if withdrawal {
            (r.start, r.due, shift.stamp.revision)
        } else {
            let slot = self
                .confirmation(s.draft)
                .ok_or(invalid("unconfirmed_slot"))?;
            (d.copy.start, d.copy.end, slot.stamp.revision)
        };
        if !policy::post_range(
            same,
            executor != authorizer,
            label(&s.reason) && (withdrawal || self.queued(d, now)) && self.target_matches(s, d)?,
            (start, end),
            s.start,
            s.end,
            now,
        ) {
            return Err(invalid("post_scope_mismatch"));
        }
        Ok((reservation, executor.clone()))
    }

    // verus-boundary ac03002326caf87f50156aeb480534999396a648332d0a81a296ed05ba0c13dd Appends a separate one-shot authorization and freezes the exact confirmation revision and executor.
    pub(super) fn authorize_post(&mut self, stamp: Stamp, scope: PostScope) -> Outcome<()> {
        let (reservation, executor) = self.scope_binding(&scope, &stamp.actor, stamp.at)?;
        self.permits.push(PostPermit {
            stamp,
            scope,
            reservation,
            executor,
        });
        Ok(())
    }

    // verus-boundary 34c994efa9d71c69f70251979135c9bce83fd460d48692da7add3fd94dfe077b Resolves a single unused, unrevoked permit within the company.
    fn unused_permit(&self, id: i64) -> Outcome<&PostPermit> {
        self.permits
            .iter()
            .find(|p| {
                policy::post_unused(
                    p.stamp.revision == id,
                    self.sandbox.iter().any(|post| post.permit == id),
                    self.revocations.iter().any(|r| r.permit == id),
                )
            })
            .ok_or(invalid("post_not_authorized"))
    }

    // verus-boundary aa1de2dca3e1819f10445b8211e6b0f67d83d375407fe982a52776a33928f62f Records the original authorizer's revocation before the effect, preserving the authorization history.
    pub(super) fn revoke_post(&mut self, stamp: Stamp, permit: i64, reason: String) -> Outcome<()> {
        if self.unused_permit(permit)?.stamp.actor != stamp.actor || !label(&reason) {
            return Err(invalid("revocation_not_allowed"));
        }
        self.revocations.push(PostRevocation {
            stamp,
            permit,
            reason,
        });
        Ok(())
    }

    // verus-boundary 86f3ba68ba1549187386990563a4943fe148b942ade7dca1837dd41b5dd3ab38 The sole sandbox send. The existing majority CAS appends the channel record and result together. No network I/O.
    pub(super) fn simulate_post(
        &mut self,
        stamp: Stamp,
        permit: i64,
        response: SandboxResponse,
    ) -> Outcome<()> {
        let p = self.unused_permit(permit)?;
        let s = &p.scope;
        let (reservation, actor) = self.scope_binding(s, &p.stamp.actor, stamp.at)?;
        if !policy::post_live(
            reservation == p.reservation,
            actor == p.executor,
            actor == stamp.actor,
            s.start,
            stamp.at,
            s.end,
        ) {
            return Err(invalid("invalid_executor_or_time"));
        }
        let d = self.draft(s.draft)?;
        let reference =
            (response != SandboxResponse::Reject).then(|| format!("sandbox-{}", stamp.revision));
        self.sandbox.push(SandboxPost {
            stamp,
            permit,
            scope: s.clone(),
            response,
            reference,
            body: d.copy.body.clone(),
            link: d.copy.link.clone(),
            asset: d.copy.asset.clone(),
        });
        Ok(())
    }

    // verus-boundary 98aa966d7ae8acdfb2c791539b99bcadf5bbec7d87aba5f7ac78ea61fc8cd416 Read-only channel lookup by original attempt. Only the local reconciliation receipt is appended.
    pub(super) fn lookup_post(&mut self, stamp: Stamp, post: i64) -> Outcome<()> {
        let record = self
            .sandbox
            .iter()
            .find(|p| p.stamp.revision == post)
            .ok_or(invalid("unknown_attempt"))?;
        let reference = record.reference.clone().ok_or(invalid("rejected_post"))?;
        if !policy::effect_proof(
            stamp.actor == record.stamp.actor,
            record.response == SandboxResponse::LoseResponse,
            !self.confirmed(record),
            record.scope.draft > 0,
            !reference.is_empty(),
        ) {
            return Err(invalid("lookup_not_allowed"));
        }
        self.lookups.push(PostLookup {
            stamp,
            post,
            reference,
        });
        Ok(())
    }
}

//! Restricted privacy records. Eligibility is evaluated on each operation and replay.
use super::{
    accounting::check_text,
    annual_member, ledger,
    model::identifier,
    parse, policy,
    private::{Cabinet, Officer},
    request_key, App, Bytes, DutyRole, Failure, FiscalYear, HeaderMap, Json, Method, Outcome, Path,
    Receipt, State,
};
use crate::identity::now;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use DutyRole::{Approve, Handle, Review};

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PrivacyCommand {
    pub year: u32,
    pub edition: i64,
    pub expected_revision: i64,
    pub action: PrivacyAction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum DataClass {
    Internal,
    Personal,
    Restricted,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum Location {
    Template,
    Context,
    Original,
    Log,
    External,
    Backup,
    Index,
    Cache,
    Attachment,
    Knowledge,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DataInput {
    pub field: String,
    pub purpose: String,
    pub basis: String,
    pub region: String,
    pub classification: DataClass,
    pub locations: Vec<Location>,
    pub until: u64,
    pub retain_until: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UseLicense {
    pub instrument: String,
    pub author: String,
    pub region: String,
    pub purpose: String,
    pub expires: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CopyImage {
    pub id: i64,
    pub generation: i64,
    pub organization_id: String,
    pub issuer: String,
    pub year: u32,
    pub subject: String,
    pub value: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PrivacyEvent {
    pub revision: i64,
    pub edition: i64,
    pub at: u64,
    pub actor: String,
    pub item: i64,
    pub action: String,
    pub reference: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DataAccess {
    pub id: i64,
    pub generation: i64,
    pub terms: DataInput,
    pub held: bool,
    pub withdrawn: bool,
    pub cleared: bool,
    pub external_pending: bool,
    pub license: Option<UseLicense>,
    pub image: Option<CopyImage>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PrivacyView {
    pub issuer: String,
    pub organization_id: String,
    pub subject: String,
    pub year: u32,
    pub edition: i64,
    pub revision: i64,
    pub roles: Vec<DutyRole>,
    pub items: Vec<DataAccess>,
    pub history: Vec<PrivacyEvent>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PrivacyBook {
    items: Vec<DataItem>,
    history: Vec<PrivacyEvent>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DataItem {
    id: i64,
    owner: String,
    terms: DataInput,
    generation: i64,
    held: bool,
    withdrawn: bool,
    license: Option<UseLicense>,
    value: Option<String>,
    index: Option<String>,
    cache: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(
    deny_unknown_fields,
    rename_all = "camelCase",
    tag = "kind",
    rename_all_fields = "camelCase"
)]
pub enum PrivacyAction {
    Collect {
        terms: DataInput,
        value: String,
    },
    Correct {
        id: i64,
        value: String,
    },
    Withdraw {
        id: i64,
    },
    Hold {
        id: i64,
        freeze: bool,
        reference: String,
    },
    License {
        id: i64,
        permit: UseLicense,
    },
    CheckUse {
        id: i64,
        region: String,
        purpose: String,
    },
    Restore {
        image: CopyImage,
    },
    Sweep,
}
// verus-boundary e1b40fd3bd2d1b4f6da7160d2a556eeffb64099a69fb487a207101cb8432711e Maps a missing or unresolved dependency to a stable error without returning protected input.
fn pending() -> Failure {
    Failure::Conflict("privacy_pending")
}

use PrivacyAction::*;
impl PrivacyAction {
    // verus-boundary c60e62dde9655786e10038bdf1d562bd49c1d52ddc6bd2c85098b2c46a56635d Maps the restricted wire action to the required personal charter role.
    fn role(&self) -> DutyRole {
        match self {
            Hold { .. } | Sweep => Review,
            License { .. } => Approve,
            _ => Handle,
        }
    }
}
impl DataItem {
    // verus-boundary 1a3aafd70148c03622d8ac7857adf8770e536b312e8628e42adcdf942df14547 Locate third-party obligations in the declared custody map.
    fn external(&self) -> bool {
        self.terms.locations.contains(&Location::External)
    }
    // verus-boundary 6fe0c04339c18af5b6f73e1b88e5acc06a8339e7a3bbb3683e442bf2f2f1cea1 Project current retention, ownership and hold status for personal_copy.
    fn readable(&self, actor: &Officer) -> bool {
        policy::personal_copy(
            actor.member.subject == self.owner,
            self.withdrawn,
            self.held,
            self.value.is_some(),
            actor.at,
            self.terms.until,
        )
    }
    // verus-boundary 25389fb020d51a8c637c810af5f446144f28aa63e54c2218b5987658b57e8414 Rebuild the exact-match projection and return cache atomically with the current value only.
    fn project(&mut self) {
        let live = self
            .value
            .as_ref()
            .filter(|_| !self.held && !self.withdrawn);
        self.index = live.map(|x| x.to_lowercase());
        self.cache = live.cloned();
    }
    // verus-boundary 01eb9f31814eac0c6bc9a57def4222032f07edbe1a56c97435cf479419d70379 Scrub primary content and both projections once dispose_field authorizes local disposal.
    fn dispose(&mut self, at: u64) -> bool {
        let erase = policy::dispose_field(
            self.withdrawn || at >= self.terms.until,
            self.held,
            self.value.is_none(),
            at,
            self.terms.retain_until,
        );
        if erase {
            self.value = None;
            self.withdrawn = true;
            self.license = None;
            self.project()
        }
        erase
    }
    // verus-boundary 2dcb52496e5df5975dff7d24298902e6b2344992b7110798b6cae1efc496c634 Filter exact-match projections by current owner, personal_copy and consistency with the source, reporting external work via cleared_field.
    fn access(&self, actor: &Officer) -> DataAccess {
        let image = self
            .cache
            .as_ref()
            .filter(|v| {
                policy::projected_content(
                    self.readable(actor),
                    self.value.is_some(),
                    self.value.as_ref() == Some(*v),
                    self.index.as_ref() == Some(&v.to_lowercase()),
                )
            })
            .map(|v| CopyImage {
                id: self.id,
                generation: self.generation,
                subject: self.owner.clone(),
                organization_id: actor.member.organization_id.clone(),
                issuer: actor.member.issuer.clone(),
                year: actor.year,
                value: v.clone(),
            });
        DataAccess {
            id: self.id,
            generation: self.generation,
            terms: self.terms.clone(),
            held: self.held,
            withdrawn: self.withdrawn || actor.at >= self.terms.until,
            cleared: policy::cleared_field(self.value.is_none(), self.external(), self.held),
            external_pending: self.external() && (self.withdrawn || actor.at >= self.terms.until),
            license: self.license.clone(),
            image,
        }
    }
}
impl Officer<'_> {
    // verus-boundary b74a21b3b0d95566df6c6b5014bcf42c58c4f99e18cfa6a629558efbcc58ccb0 Project only the data subject's own export. Independent legal reviewers get classifications and references, never another person's payload.
    fn privacy_view(&self, book: PrivacyBook, revision: i64) -> Outcome<PrivacyView> {
        let (edition, roles) = self.roles()?;
        let oversight = roles.contains(&Review) || roles.contains(&Approve);
        let mut items = Vec::new();
        for i in book
            .items
            .iter()
            .filter(|i| i.owner == self.member.subject || oversight)
        {
            let mut projected = i.access(self);
            if !roles.contains(&Handle) {
                projected.image = None
            }
            items.push(projected)
        }
        let history = book
            .history
            .into_iter()
            .filter(|e| oversight || items.iter().any(|i| i.id == e.item))
            .collect();
        Ok(PrivacyView {
            issuer: self.member.issuer.clone(),
            organization_id: self.member.organization_id.clone(),
            subject: self.member.subject.clone(),
            year: self.year,
            edition,
            revision,
            roles,
            items,
            history,
        })
    }
}
impl PrivacyBook {
    // verus-boundary ac9fbf348188526865cd5343d2246fe6ceb87de57b0cdf81cc47d0de74092877 Deserialize scoped copy operations and apply verified rules to the retained source, projection, license and payload-free custody history.
    pub(super) fn apply(
        &mut self,
        actor: &Officer,
        cmd: &PrivacyCommand,
        revision: i64,
    ) -> Outcome<()> {
        let at = actor.at;
        let who = &actor.member.subject;
        let event = |item, action: &str, reference| PrivacyEvent {
            revision,
            edition: cmd.edition,
            at,
            actor: who.clone(),
            item,
            action: action.into(),
            reference,
        };
        let id = match &cmd.action {
            Collect { terms: t, value } => {
                if !policy::data_terms(
                    identifier(&t.field) && t.locations.contains(&Location::Original),
                    [value, &t.purpose, &t.basis, &t.region]
                        .into_iter()
                        .all(|x| check_text(x)),
                    t.locations
                        .iter()
                        .enumerate()
                        .all(|(i, x)| !t.locations[..i].contains(x))
                        && !self
                            .items
                            .iter()
                            .any(|i| i.owner == *who && i.terms.field == t.field),
                    at,
                    t.until,
                    t.retain_until,
                ) {
                    return Err(pending());
                }
                let mut terms = t.clone();
                for required in [Location::Index, Location::Cache, Location::Backup] {
                    if !terms.locations.contains(&required) {
                        terms.locations.push(required)
                    }
                }
                let mut item = DataItem {
                    id: revision,
                    owner: who.clone(),
                    terms,
                    generation: revision,
                    held: false,
                    withdrawn: false,
                    license: None,
                    value: Some(value.clone()),
                    index: None,
                    cache: None,
                };
                item.project();
                self.items.push(item);
                self.history.push(event(revision, "collect", None));
                return Ok(());
            }
            Sweep => {
                let mut removed = false;
                for item in &mut self.items {
                    if item.dispose(at) {
                        self.history.push(event(item.id, "dispose", None));
                        removed = true;
                    }
                }
                return if removed { Ok(()) } else { Err(pending()) };
            }
            Restore { image } => image.id,
            Correct { id, .. }
            | Withdraw { id }
            | Hold { id, .. }
            | License { id, .. }
            | CheckUse { id, .. } => *id,
        };
        let item = self
            .items
            .iter_mut()
            .find(|i| i.id == id && (cmd.action.role() != Handle || i.owner == *who))
            .ok_or(Failure::Missing)?;
        let mut reference = None;
        let action = match &cmd.action {
            Correct { value, .. } => {
                if !item.readable(actor) || !check_text(value) || item.value.as_ref() == Some(value)
                {
                    return Err(pending());
                }
                item.license = None;
                item.generation = revision;
                item.value = Some(value.clone());
                item.project();
                "correct"
            }
            Withdraw { .. } => {
                if item.withdrawn || item.value.is_none() {
                    return Err(pending());
                }
                item.withdrawn = true;
                item.license = None;
                item.generation = revision;
                item.project();
                item.dispose(at);
                "withdraw"
            }
            Hold {
                freeze,
                reference: r,
                ..
            } => {
                if !policy::hold_field(
                    item.owner != *who,
                    item.held,
                    *freeze,
                    item.value.is_none(),
                    cmd.action.role() == Review,
                    identifier(r),
                ) {
                    return Err(pending());
                }
                item.held = *freeze;
                reference = Some(r.clone());
                item.dispose(at);
                item.project();
                if *freeze {
                    "hold"
                } else {
                    "release"
                }
            }
            License { permit: p, .. } => {
                if !policy::issue_license(
                    item.owner != *who,
                    item.held || item.withdrawn,
                    [&p.instrument, &p.author, &p.region, &p.purpose]
                        .into_iter()
                        .all(|x| check_text(x)),
                    p.region == item.terms.region && p.purpose == item.terms.purpose,
                    at,
                    p.expires,
                    item.terms.until,
                ) {
                    return Err(pending());
                }
                item.license = Some(p.clone());
                "license"
            }
            CheckUse {
                region, purpose, ..
            } => {
                let p = item.license.as_ref().ok_or_else(pending)?;
                if !policy::license_permits(
                    item.readable(actor),
                    check_text(&p.instrument),
                    check_text(&p.author),
                    *region == p.region,
                    *purpose == p.purpose,
                    at,
                    p.expires,
                ) {
                    return Err(pending());
                }
                "permitted"
            }
            Restore { image } => {
                let same = actor.year == image.year
                    && image.issuer == actor.member.issuer
                    && image.organization_id == actor.member.organization_id
                    && image.subject == *who;
                if !same {
                    return Err(Failure::Missing);
                }
                if policy::restore_field(
                    item.readable(actor),
                    same,
                    image.generation == item.generation,
                    item.value.as_ref() == Some(&image.value),
                    !item.terms.locations.contains(&Location::Backup),
                ) {
                    item.project();
                    "restored"
                } else {
                    item.dispose(at);
                    item.project();
                    "discarded"
                }
            }
            _ => return Err(pending()),
        };
        self.history.push(event(id, action, reference));
        Ok(())
    }
}
#[utoipa::path(get,path="/api/v1/companies/{organization}/blueprint/privacy",operation_id="getOrbitPrivacy",
 params(("organization"=String,Path),("year"=u32,Query)),security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=PrivacyView),(status=401,description="Sign in"),(status=403,description="Missing annual mandate"),(status=404,description="Not a member"),(status=503,description="Unavailable")))]
// verus-boundary a5b5248938b7e90679d7f9da124f2862b9b0ed632da1d5b64859c3b3933158c8 Reads restricted evidence independently, then resolves the current charter and filters the HTTP projection.
pub(super) async fn privacy_read(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<FiscalYear>,
) -> Outcome<impl axum::response::IntoResponse> {
    let member = annual_member(&a, &h, &Method::GET, &org).await?;
    let year = q
        .year
        .ok_or_else(|| Failure::Auth(crate::invalid("missing_year")))?;
    let book = Cabinet {
        app: &a,
        member: &member,
        year,
        collection: "orbitPrivacy",
    }
    .load::<PrivacyBook>()
    .await?;
    let workspace = ledger(&a, &member).load().await?;
    let actor = Officer {
        action: "privacy",
        member: &member,
        workspace: &workspace,
        year,
        at: now(),
    };
    Ok((
        [(axum::http::header::CACHE_CONTROL, "private, no-store")],
        Json(actor.privacy_view(book.records, book.revision)?),
    ))
}

#[utoipa::path(post,path="/api/v1/companies/{organization}/blueprint/privacy",operation_id="commitOrbitPrivacy",
 params(("organization"=String,Path),("Idempotency-Key"=String,Header)),request_body=PrivacyCommand,security(("NyxIDProxy"=[]),("BrowserSession"=[])),
 responses((status=200,body=Receipt),(status=401,description="Sign in"),(status=403,description="Missing personal mandate"),(status=404,description="Not a member"),(status=409,description="Unresolved dependency or stale command"),(status=422,description="Invalid input"),(status=503,description="Unconfirmed")))]
// verus-boundary 04c67a9e6eb681f54992677779fdd9af258e6e9972783a7b79b7635ee5c21108 Authenticates the original request once and submits a private CAS with fresh typed authorization on replay.
pub(super) async fn privacy_write(
    State(a): State<App>,
    Path(org): Path<String>,
    h: HeaderMap,
    bytes: Bytes,
) -> Outcome<Json<Receipt>> {
    let member = annual_member(&a, &h, &Method::POST, &org).await?;
    let cmd: PrivacyCommand = parse(&h, &bytes)?;
    let year = cmd.year;
    let cabinet = Cabinet {
        app: &a,
        member: &member,
        year,
        collection: "orbitPrivacy",
    };
    cabinet
        .commit(
            request_key(&h)?,
            cmd.expected_revision,
            &cmd,
            |workspace, at| {
                Officer {
                    action: "privacy",
                    member: &member,
                    workspace,
                    year,
                    at,
                }
                .authorize(cmd.action.role(), cmd.edition)
            },
            |records: &mut PrivacyBook, workspace, revision, at| {
                records.apply(
                    &Officer {
                        action: "privacy",
                        member: &member,
                        workspace,
                        year,
                        at,
                    },
                    &cmd,
                    revision,
                )
            },
        )
        .await
        .map(Json)
}

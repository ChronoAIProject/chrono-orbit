//! One department per live local node. Guild owns the roster and work. Orbit stores
//! the exact administrator intent and always reconciles against fresh Guild records.
use super::*;
use crate::{departments_policy as policy, guild::Guild};
use axum::extract::{rejection::JsonRejection, Query};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use mongodb::bson;
use ring::digest;
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet};

const CHANGED: ApiError = ApiError(StatusCode::CONFLICT, "department_conflict");
const UNSUPPORTED: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "department_unsupported");
const LOST: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "department_unconfirmed");
const BAD: ApiError = ApiError(StatusCode::BAD_REQUEST, "invalid_department");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct DepartmentBinding {
    node: String,
    id: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct DepartmentMapping {
    leader_relation: String,
    member_relation: String,
    routing: String,
    parties: Vec<DepartmentBinding>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct DepartmentCommand {
    issuer: String,
    subject: String,
    request_id: String,
    version: i64,
    expected_revision: i64,
    /// Only an explicit null archives a node that has left the effective chart.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    mapping: Option<DepartmentMapping>,
}
#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone, Debug, ToSchema)]
struct DepartmentParty {
    #[serde(rename = "type")]
    kind: String,
    id: String,
}
#[derive(Deserialize, PartialEq, Clone)]
struct Snapshot {
    id: String,
    revision: i64,
    external_id: String,
    state: String,
    name: String,
    leader: Option<DepartmentParty>,
    members: Vec<DepartmentParty>,
    routing: String,
}
#[derive(Serialize, Deserialize, PartialEq, Clone)]
struct Design {
    name: String,
    leader: DepartmentParty,
    members: BTreeSet<DepartmentParty>,
    routing: String,
}
#[derive(Serialize, Deserialize, Clone)]
struct Intent {
    input: DepartmentCommand,
    design: Option<Design>,
    body: String,
    started: i64,
    department: Option<String>,
    pending: bool,
    rejected: bool,
    revision: i64,
}
#[derive(Serialize, Deserialize, Default)]
struct Journal {
    generation: i64,
    seen: Vec<String>,
    #[serde(default)]
    archive_work: BTreeSet<String>,
    latest: Option<Intent>,
}
#[derive(Deserialize)]
struct Page<T> {
    items: Vec<T>,
    next_cursor: Option<String>,
}
#[derive(Deserialize)]
struct Agent {
    id: String,
    state: String,
    enabled: bool,
    removed: Option<Value>,
    takes_work: Option<bool>,
    may_start: Option<Start>,
}
#[derive(Deserialize)]
struct Start {
    allowed: bool,
    obstacles: Vec<String>,
}
#[derive(Deserialize)]
struct Member {
    id: String,
    active: bool,
    effective_role: Option<String>,
}
#[derive(Deserialize, PartialEq)]
struct Work {
    id: String,
    workspace_id: String,
    department_id: Option<String>,
    assignee: Option<DepartmentParty>,
    status: String,
    run_id: Option<String>,
}
#[derive(Serialize, ToSchema)]
struct DepartmentWork {
    id: String,
    status: String,
    decision: String,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct DepartmentView {
    issuer: String,
    subject: String,
    organization_id: String,
    workspace_id: String,
    node: String,
    version: i64,
    mapped_version: Option<i64>,
    external_id: String,
    department_id: Option<String>,
    revision: i64,
    mapping: Option<DepartmentMapping>,
    request_id: Option<String>,
    state: String,
    differences: Vec<String>,
    leader: Option<DepartmentParty>,
    members: Vec<DepartmentParty>,
    name: Option<String>,
    routing: Option<String>,
    ready: bool,
    work: Vec<DepartmentWork>,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DispatchTarget {
    pub(crate) department_id: String,
    pub(crate) revision: i64,
    pub(crate) leader_id: String,
    pub(crate) routing: String,
}

// verus-boundary 761139e5f9a40aababd4966d76768440c286b806807a3e6f794b83c9ea0ddc63 Encode the department's tenant-scoped MongoDB key in the same order for reads and writes.
fn journal_id(issuer: &str, org: &str, workspace: &str, node: &str) -> Document {
    let mut id = tenant(issuer, org);
    id.insert("workspace", workspace);
    id.insert("node", node);
    id
}

impl DispatchTarget {
    // verus-boundary 4fee9ed0fcffbbb4d779058921ead00e79257314fba0a8e6d1749159f3169ce9 After remote authorization, bind the observed Guild revision to the latest local mapping and effective chart via send_current, then reread restrictions on exactly those agents.
    pub(super) async fn confirm_send(
        &self,
        app: &App,
        member: &CompanyMember,
        workspace: &str,
        node: &str,
        version: i64,
    ) -> Result<()> {
        let issuer = &member.issuer;
        let org = &member.organization_id;
        let id = journal_id(issuer, org, workspace, node);
        let last = app
            .store
            .durable_collection("companyDepartments")
            .clone_with_type::<Journal>()
            .find_one(doc! {"_id":id})
            .await?
            .and_then(|row| row.latest)
            .ok_or(CHANGED)?;
        let (current, graph) = chart::current(app, issuer, org).await?;
        let Some(saved) = last.design else {
            return Err(CHANGED);
        };
        let projected = design(&graph, node, last.input.mapping.as_ref());
        if !policy::send_current(
            version,
            current,
            !last.pending && !last.rejected && last.input.version == version,
            last.department.as_ref() == Some(&self.department_id),
            self.revision,
            last.revision,
            saved.leader.id == self.leader_id
                && saved.routing == self.routing
                && matches!(projected, Ok(Some(ref d)) if *d == saved),
        ) {
            return Err(CHANGED);
        }
        let agents = saved
            .members
            .into_iter()
            .chain([saved.leader])
            .filter(|p| p.kind == "agent")
            .map(|p| p.id)
            .collect();
        backends::department_clear(app, issuer, org, workspace, &agents).await?;
        staffing::unrestricted_department(app, issuer, org, workspace, node, &agents).await
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Version {
    version: i64,
}

// verus-boundary a70caa7e244d30ec6ae7683eb2f2c674b59556138f7f85cc229601e59659a7e0 Validate the provider's fixed type prefix and the canonical ULID before using an ID as a path component.
pub(super) fn valid(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix)
        .is_some_and(|s| crate::key_policy::guild_id(s.as_bytes()))
}
// verus-boundary 7b45ccde89202694ffdc1b7c40355747cf15585e4d1ef873c67777d6b3a7f794 Hash the length-delimited tuple to avoid embedding a user label, path or issuer in a Guild identifier.
pub(super) fn stable(parts: &[&str]) -> Result<String> {
    let bytes = serde_json::to_vec(parts).map_err(|_| LOST)?;
    Ok(format!(
        "orbit-{}",
        URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, &bytes))
    ))
}
// verus-boundary 7a6b825ca75d9805ee7f333e49529f902ad112b2c085c38a9ed8cbbf5625933f Project exactly the two selected incoming relation types. A missing node never means implicit archival.
fn design(
    graph: &chart::OrgChart,
    node: &str,
    mapping: Option<&DepartmentMapping>,
) -> Result<Option<Design>> {
    let target = graph.nodes.iter().find(|n| n.id == node);
    let Some(m) = mapping else {
        return if target.is_none() {
            Ok(None)
        } else {
            Err(CHANGED)
        };
    };
    let name = &target.ok_or(CHANGED)?.label;
    let mut sources = BTreeSet::new();
    let mut leads = Vec::new();
    for e in graph.edges.iter().filter(|e| {
        e.target == node && (e.kind == m.leader_relation || e.kind == m.member_relation)
    }) {
        if e.source == node {
            return Err(UNSUPPORTED);
        }
        sources.insert(e.source.as_str());
        if e.kind == m.leader_relation {
            leads.push(e.source.as_str());
        }
    }
    if !policy::supported(
        name.chars().count(),
        graph.declares(&m.leader_relation)
            && graph.declares(&m.member_relation)
            && m.leader_relation != m.member_relation,
        m.routing == "open",
        m.routing == "leader",
        leads.len(),
        m.parties.len(),
    ) {
        return Err(UNSUPPORTED);
    }
    let mut leader = None;
    let mut members = BTreeSet::new();
    for binding in &m.parties {
        let agent = valid(&binding.id, "agt_");
        let is_lead = leads.first().copied() == Some(binding.node.as_str());
        if !sources.remove(binding.node.as_str())
            || !policy::party(agent, valid(&binding.id, "mem_"), is_lead)
        {
            return Err(UNSUPPORTED);
        }
        let p = DepartmentParty {
            kind: if agent { "agent" } else { "member" }.into(),
            id: binding.id.clone(),
        };
        if !members.insert(p.clone()) {
            return Err(UNSUPPORTED);
        }
        if is_lead {
            leader = Some(p)
        }
    }
    if !sources.is_empty() {
        return Err(UNSUPPORTED);
    }
    let leader = leader.ok_or(UNSUPPORTED)?;
    members.remove(&leader);
    Ok(Some(Design {
        name: name.clone(),
        leader,
        members,
        routing: m.routing.clone(),
    }))
}
impl Design {
    // verus-boundary c91931d97dca595e850836fbd37e10eebe0008c804a5a1caf8fc38c213903bce Compare sets with the implicit leader accounted for exactly once. No unrelated field is writable.
    fn differences(&self, row: &Snapshot) -> Vec<String> {
        let mut observed: BTreeSet<_> = row.members.iter().cloned().collect();
        let unique = observed.len() == row.members.len();
        observed.remove(&self.leader);
        [
            ("name", row.name != self.name),
            ("leader", row.leader.as_ref() != Some(&self.leader)),
            ("members", !unique || observed != self.members),
            ("routing", row.routing != self.routing),
            ("state", row.state != "active"),
        ]
        .into_iter()
        .filter(|v| v.1)
        .map(|v| v.0.to_owned())
        .collect()
    }
}

// verus-boundary 8653502939ac5aea347d1d3878fbd987a09217f119b94f500f8ef2aa79270a18 Follow the official next_cursor on distinct pages only. A repeated cursor or a truncated scan cannot establish absence.
pub(super) async fn pages<T: DeserializeOwned>(guild: &Guild<'_>, url: &str) -> Result<Vec<T>> {
    let mut path = url.to_owned();
    let mut cursors = BTreeSet::new();
    let mut all = Vec::new();
    loop {
        let page: Page<T> = guild.get(&path).await?;
        all.extend(page.items);
        let Some(next) = page.next_cursor else {
            return Ok(all);
        };
        if next.is_empty() || cursors.len() >= 100 || !cursors.insert(next.clone()) {
            return Err(LOST);
        }
        let q = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("cursor", &next)
            .finish();
        path = format!("{url}&{q}");
    }
}
struct Department<'a> {
    guild: Guild<'a>,
    app: &'a App,
    account: &'a CompanyAccount,
    org: &'a str,
    workspace: &'a str,
    node: &'a str,
    root: String,
    external: String,
    collection: Collection<Document>,
    id: Document,
}
impl<'a> Department<'a> {
    // verus-boundary 0545aa47b290da7e93c5c0c8c63224bcfe467f8abe40ff94053c7da2d34c380b Reuse the already authorized company account. Verify the same person, workspace state and immutable organization before reading any department.
    async fn open(
        app: &'a App,
        account: &'a CompanyAccount,
        org: &'a str,
        workspace: &'a str,
        node: &'a str,
    ) -> Result<Self> {
        let guild = Guild::personal(app, account)?;
        if node.trim() != node
            || !company_policy::valid_name(node.len(), node.chars().any(char::is_control))
        {
            return Err(BAD);
        }
        guild.verify_workspace(org, workspace).await?;
        let id = journal_id(&account.issuer, org, workspace, node);
        Ok(Self {
            guild,
            app,
            account,
            org,
            workspace,
            node,
            root: format!("/v1/workspaces/{workspace}"),
            external: stable(&[&account.issuer, org, workspace, node])?,
            collection: app.store.durable_collection("companyDepartments"),
            id,
        })
    }
    // verus-boundary 6d6ea0cc8c42a0ac7f7b84e675e3ef6194d3bcbb9207d65e307b0d74475415d2 Lookup by immutable external ID, then read that exact department. Never select by display name or accept an ambiguous page.
    async fn lookup(&self) -> Result<Option<Snapshot>> {
        let base = format!("{}/departments", self.root);
        let mut rows = pages::<Snapshot>(
            &self.guild,
            &format!("{base}?external_id={}&limit=200", self.external),
        )
        .await?;
        let Some(row) = rows.pop() else {
            return Ok(None);
        };
        if !rows.is_empty() || !valid(&row.id, "dep_") || row.external_id != self.external {
            return Err(LOST);
        }
        let detail: Snapshot = self.guild.get(&format!("{base}/{}", row.id)).await?;
        if row.id != detail.id
            || detail.external_id != self.external
            || detail.revision < row.revision
            || !(1..=9_007_199_254_740_991).contains(&detail.revision)
        {
            return Err(LOST);
        }
        Ok(Some(detail))
    }
    // verus-boundary 66c8289328439ced016c422df0c7ec6cd3d4d242b64a3a56ea694b25a146cdaf Verify every referenced party from the live workspace directory. Guild decides access for new work, including member-owned agents.
    async fn roster(&self, d: &Design) -> Result<(bool, bool)> {
        let agents = pages::<Agent>(
            &self.guild,
            &format!("{}/agents?may_start_for=new&limit=200", self.root),
        )
        .await?;
        let people = if d.members.iter().any(|p| p.kind == "member") {
            pages::<Member>(&self.guild, &format!("{}/members?limit=200", self.root)).await?
        } else {
            vec![]
        };
        let mut worker = false;
        for p in std::iter::once(&d.leader).chain(d.members.iter()) {
            if p.kind == "member" {
                let mut found = people.iter().filter(|a| a.id == p.id);
                let Some(a) = found.next() else {
                    return Ok((false, false));
                };
                if found.next().is_some()
                    || !a.active
                    || !matches!(
                        a.effective_role.as_deref(),
                        Some("owner" | "admin" | "member")
                    )
                {
                    return Ok((false, false));
                }
            } else {
                let mut found = agents.iter().filter(|a| a.id == p.id);
                let Some(a) = found.next() else {
                    return Ok((false, false));
                };
                let start = a.may_start.as_ref().ok_or(LOST)?;
                if found.next().is_some()
                    || !policy::eligible(
                        a.state == "active",
                        a.enabled,
                        a.removed.is_some(),
                        a.takes_work.unwrap_or(true),
                        start.allowed,
                        start.obstacles.len(),
                    )
                {
                    return Ok((false, false));
                }
                worker |= p != &d.leader;
            }
        }
        Ok((true, worker))
    }

    // verus-boundary 64d49a48c0f6f1fc2321e9e4fa0026e23a31eb8962fc9184dc769ff0271d2d05 Read both department and assignee links, reject inconsistent copies, and display the observed decision for each work item.
    async fn work(&self, id: &str, known: &BTreeSet<String>) -> Result<Vec<DepartmentWork>> {
        let mut rows = BTreeMap::new();
        for filter in ["department_id", "assignee_id"] {
            let url = format!("{}/work-items?{filter}={id}&limit=200", self.root);
            for w in pages::<Work>(&self.guild, &url).await? {
                let assigned = w
                    .assignee
                    .as_ref()
                    .is_some_and(|p| p.kind == "department" && p.id == id);
                if !valid(&w.id, "wrk_")
                    || w.workspace_id != self.workspace
                    || !(w.department_id.as_deref() == Some(id) || assigned)
                {
                    return Err(LOST);
                }
                if rows.get(&w.id).is_some_and(|old| *old != w) {
                    return Err(LOST);
                }
                rows.insert(w.id.clone(), w);
            }
        }
        // A transfer can make a previously known item disappear from both lists.
        for key in known {
            if rows.contains_key(key) {
                continue;
            }
            if !valid(key, "wrk_") {
                return Err(LOST);
            }
            let item: Work = self
                .guild
                .get(&format!("{}/work-items/{key}", self.root))
                .await
                .map_err(|_| LOST)?;
            if item.id != *key || item.workspace_id != self.workspace {
                return Err(LOST);
            }
            rows.insert(key.clone(), item);
        }
        Ok(rows
            .into_values()
            .map(|w| {
                let moved = policy::reassigned(
                    w.department_id
                        .as_deref()
                        .is_some_and(|dep| valid(dep, "dep_") && dep != id),
                    w.assignee.as_ref().is_some_and(|a| {
                        a.kind == "department" && valid(&a.id, "dep_") && a.id != id
                    }),
                    w.assignee
                        .as_ref()
                        .is_some_and(|a| a.kind == "department" && a.id == id),
                );
                let terminal = matches!(
                    w.status.as_str(),
                    "completed" | "failed" | "canceled" | "rejected"
                );
                let decision = match policy::disposition(
                    terminal,
                    w.status == "working",
                    w.run_id.is_some(),
                    moved,
                ) {
                    0 => "terminal",
                    1 => "continue",
                    2 => "reassigned",
                    _ => "wait",
                };
                DepartmentWork {
                    id: w.id,
                    status: w.status,
                    decision: decision.into(),
                }
            })
            .collect())
    }
    // verus-boundary 8c6b027f2b266182941b77d480c36139f26b86e0a24e03d67913bef20f645c72 Load only the majority-committed intent for this tenant, workspace and node.
    async fn load(&self) -> Result<Journal> {
        Ok(self
            .collection
            .clone_with_type::<Journal>()
            .find_one(doc! {"_id":&self.id})
            .await?
            .unwrap_or_default())
    }
    // verus-boundary 251371663fc8e3cebf6f7fe4132a03ea38e642a7950712647ad587680fff33a2 A single CAS records either an original write or its independent readback. An uncertain MongoDB write can never authorize a Guild write.
    async fn save(&self, j: &mut Journal) -> Result<()> {
        let old = j.generation;
        j.generation = old.checked_add(1).ok_or(LOST)?;
        let mut row = bson::serialize_to_document(j).map_err(|_| LOST)?;
        row.insert("_id", &self.id);
        if !crate::chart_policy::fits(bson::serialize_to_vec(&row).map_err(|_| LOST)?.len()) {
            return Err(ApiError(
                StatusCode::PAYLOAD_TOO_LARGE,
                "department_capacity",
            ));
        }
        match self
            .collection
            .replace_one(doc! {"_id":&self.id,"generation":old}, row)
            .upsert(old == 0)
            .await
        {
            Ok(r) if r.modified_count == 1 || r.upserted_id.is_some() => Ok(()),
            Ok(_) => Err(CHANGED),
            Err(e) if store::duplicate_key(&e) => Err(CHANGED),
            Err(_) => Err(LOST),
        }
    }
    // verus-boundary cbd728ba01d0173749ef465d15e13edcd458ae67c455dc6a4e880588da64c7ed Reconcile the original revision and target even after a dropped response. A new revision with different contents stays isolated for explicit repair.
    async fn recover(&self, j: &mut Journal, row: Option<&Snapshot>) -> Result<()> {
        let Some(i) = j.latest.as_mut() else {
            return Ok(());
        };
        if let Some(id) = &i.department {
            if row.is_none_or(|s| s.id != *id || s.revision < i.revision) {
                return Err(LOST);
            }
        }
        if !i.pending {
            return Ok(());
        }
        let Some(r) = row else { return Ok(()) };
        if r.revision <= i.input.expected_revision {
            return Ok(());
        }
        i.pending = false;
        i.revision = r.revision;
        i.department = Some(r.id.clone());
        i.rejected = match &i.design {
            Some(d) => !d.differences(r).is_empty(),
            None => r.state != "archived",
        };
        self.save(j).await
    }
    // verus-boundary b3ec4dcdff828a5b9bb54008b3870010081f2e1f03c3cda1224d36869f64d329 Resolve the current chart before comparison. A publication, temporal edge change, out-of-band Guild change or missing worker prevents dispatch.
    async fn view(&self) -> Result<DepartmentView> {
        let mut j = self.load().await?;
        let snap = self.lookup().await?;
        let row = snap.as_ref();
        self.recover(&mut j, row).await?;
        let (version, graph) = chart::current(self.app, &self.account.issuer, self.org).await?;
        let i = j.latest.as_ref();
        let mut diff = vec![];
        let mut ready = false;
        let archived = row.is_some_and(|r| r.state == "archived");
        let state = if let Some(last) = i {
            if version != last.input.version
                || design(&graph, self.node, last.input.mapping.as_ref())
                    .as_ref()
                    .ok()
                    != Some(&last.design)
            {
                diff.push("chart".into())
            }
            if last.rejected {
                diff.push("rejected".into())
            }
            if let Some(r) = row {
                if r.revision != last.revision {
                    diff.push("revision".into())
                }
                if let Some(d) = &last.design {
                    diff.extend(d.differences(r));
                    if diff.is_empty() && !last.pending {
                        let (valid, worker) = self.roster(d).await?;
                        if !valid {
                            diff.push("eligibility".into())
                        }
                        ready = valid && worker;
                    }
                } else if !archived {
                    diff.push("state".into())
                }
            } else {
                diff.push("missing".into())
            }
            if last.pending {
                "pending"
            } else if !diff.is_empty() {
                "diverged"
            } else if archived {
                "archived"
            } else {
                "matched"
            }
        } else if row.is_some() {
            diff.push("unconfirmed".into());
            "diverged"
        } else {
            "unmapped"
        };
        let work = match row {
            Some(r) if archived || !graph.nodes.iter().any(|n| n.id == self.node) => {
                self.work(&r.id, &j.archive_work).await?
            }
            _ => vec![],
        };
        if self.load().await?.generation != j.generation {
            return Err(CHANGED);
        }
        Ok(DepartmentView {
            issuer: self.account.issuer.clone(),
            subject: self.account.subject.clone(),
            organization_id: self.org.into(),
            workspace_id: self.workspace.into(),
            node: self.node.into(),
            version,
            mapped_version: i.map(|e| e.input.version),
            external_id: self.external.clone(),
            department_id: row.map(|r| r.id.clone()),
            revision: row.map_or(0, |r| r.revision),
            mapping: i.and_then(|e| e.input.mapping.clone()),
            request_id: i.map(|e| e.input.request_id.clone()),
            state: state.into(),
            differences: diff,
            leader: row.and_then(|r| r.leader.clone()),
            members: row.map(|r| r.members.clone()).unwrap_or_default(),
            name: row.map(|r| r.name.clone()),
            routing: row.map(|r| r.routing.clone()),
            ready,
            work,
        })
    }
    // verus-boundary 6a479d7e1958eb0cf45a4eb89cf0725d0c16d0b910156bfc7784ffa4497a9cf8 Persist the exact payload before sending. A missing mapping is accepted only for a removed node and an existing identified department.
    async fn apply(&self, input: DepartmentCommand) -> Result<DepartmentView> {
        if !company_policy::same_account(
            self.account.issuer == input.issuer,
            self.account.subject == input.subject,
        ) {
            return Err(CHANGED);
        }
        if !canonical_uuid(input.request_id.as_bytes()) {
            return Err(BAD);
        }
        let mut j = self.load().await?;
        let snap = self.lookup().await?;
        let row = snap.as_ref();
        self.recover(&mut j, row).await?;
        let last = j.latest.as_ref();
        let same = last.is_some_and(|i| i.input == input);
        if same && last.is_some_and(|i| !i.pending) {
            return self.view().await;
        }
        if !same && (j.seen.contains(&input.request_id) || last.is_some_and(|i| i.pending)) {
            return Err(CHANGED);
        }
        let (version, graph) = chart::current(self.app, &self.account.issuer, self.org).await?;
        let revision = row.map_or(0, |r| r.revision);
        let present = graph.nodes.iter().any(|n| n.id == self.node);
        let known = last.and_then(|i| i.department.as_ref());
        if !policy::writable(
            known == row.map(|r| &r.id),
            version == input.version,
            revision,
            input.expected_revision,
            present,
            input.mapping.is_some(),
        ) {
            return Err(CHANGED);
        }
        let target = design(&graph, self.node, input.mapping.as_ref())?;
        if let Some(d) = &target {
            if row.is_some_and(|r| r.state != "active") {
                return Err(UNSUPPORTED);
            }
            if !self.roster(d).await?.0 {
                return Err(UNSUPPORTED);
            }
        } else {
            let r = row.ok_or(CHANGED)?;
            let work = self.work(&r.id, &j.archive_work).await?;
            if !same {
                j.archive_work.extend(work.into_iter().map(|w| w.id));
            }
        }
        let now = identity::now() as i64;
        if !same {
            let mut value = match &target {
                Some(d) => serde_json::to_value(d).map_err(|_| LOST)?,
                None => json!({"state":"archived"}),
            };
            if row.is_none() {
                value["external_id"] = json!(&self.external)
            }
            let equal = row.is_some_and(|r| match &target {
                Some(d) => d.differences(r).is_empty(),
                None => r.state == "archived",
            });
            j.seen.push(input.request_id.clone());
            j.latest = Some(Intent {
                input,
                design: target,
                body: serde_json::to_string(&value).map_err(|_| LOST)?,
                started: now,
                department: row.map(|r| r.id.clone()),
                pending: !equal,
                rejected: false,
                revision,
            });
            self.save(&mut j).await?;
            if equal {
                return self.view().await;
            }
        } else if last.is_none_or(|i| {
            !policy::replay(i.started, now, i.design == target, revision == i.revision)
        }) {
            return Err(CHANGED);
        }
        let intent = j.latest.as_ref().ok_or(LOST)?;
        let key = stable(&[&self.external, &intent.input.request_id])?;
        let base = format!("{}/departments", self.root);
        let (method, path, precondition) = match row {
            Some(r) => (Method::PATCH, format!("{base}/{}", r.id), Some(r.revision)),
            None => (Method::POST, base, None),
        };
        let sent = self
            .guild
            .send_json(method, &path, &key, intent.body.as_bytes(), precondition)
            .await;
        if let Err(e) = sent {
            if matches!(
                e.0,
                StatusCode::CONFLICT | StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
            ) {
                let i = j.latest.as_mut().ok_or(LOST)?;
                i.rejected = true;
                i.pending = false;
                self.save(&mut j).await?;
                return Err(e);
            }
        }
        let view = self.view().await?;
        if view.state == "pending" {
            Err(LOST)
        } else {
            Ok(view)
        }
    }
}

// verus-boundary b23b7c46bd2fbe26f82305c9a23f08e344312d751dd0820c590bab63bc0d2777 Called by both the HTTP preview and dispatch after one company authorization. No assertion is consumed twice.
pub(crate) async fn dispatch_target(
    app: &App,
    account: &auth::CompanyAccount,
    org: &str,
    workspace: &str,
    node: &str,
    version: i64,
) -> Result<DispatchTarget> {
    let (target, mut workers) =
        staffing_roster(app, account, org, workspace, node, version).await?;
    // A department-wide open claim cannot enforce a position's narrower scope.
    workers.insert(target.leader_id.clone());
    staffing::unrestricted_department(app, &account.issuer, org, workspace, node, &workers).await?;
    backends::department_clear(app, &account.issuer, org, workspace, &workers).await?;
    Ok(target)
}

// verus-boundary b75f319d8fe3d81f7f5c58caa7f8fe072c367e70b13c379d82c7e6f42efb5e3a Reuse the same live target proof for staffing, with the actual eligible worker IDs distinct from the leader.
pub(super) async fn staffing_roster(
    app: &App,
    account: &CompanyAccount,
    org: &str,
    workspace: &str,
    node: &str,
    version: i64,
) -> Result<(DispatchTarget, BTreeSet<String>)> {
    let v = Department::open(app, account, org, workspace, node)
        .await?
        .view()
        .await?;
    if !policy::dispatch(
        v.state == "matched",
        v.department_id.is_some(),
        v.mapped_version == Some(v.version),
        version,
        v.version,
        v.differences.len(),
        v.ready,
    ) {
        return Err(CHANGED);
    }
    let leader_id = v.leader.ok_or(CHANGED)?.id;
    let workers = v
        .members
        .into_iter()
        .filter(|p| p.kind == "agent" && p.id != leader_id)
        .map(|p| p.id)
        .collect();
    Ok((
        DispatchTarget {
            department_id: v.department_id.ok_or(CHANGED)?,
            revision: v.revision,
            leader_id,
            routing: v.routing.ok_or(CHANGED)?,
        },
        workers,
    ))
}

#[derive(OpenApi)]
#[openapi(
    paths(read, update, target),
    components(schemas(
        DepartmentBinding,
        DepartmentMapping,
        DepartmentCommand,
        DepartmentView,
        DepartmentParty,
        DepartmentWork,
        DispatchTarget
    ))
)]
pub(crate) struct DepartmentsApi;
// verus-boundary a72ba5f78b4e8866a768d7e12978b0df187a8c1121477c74a0dafb126de96f5e Mount the department operations and bound the size of a 201-party command.
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/departments/{node}",
            get(read).put(update),
        )
        .route(
            "/api/v1/companies/{organization}/workspaces/{workspace}/departments/{node}/target",
            get(target),
        )
        .layer(axum::extract::DefaultBodyLimit::max(128 * 1024))
}

/// Compare the active chart with the current Guild roster and archive decisions.
/// Requires a live company administrator and a personal Guild grant. A delegated proxy alone cannot act as that person.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/departments/{node}",operation_id="getCompanyDepartment",
security(("NyxIDProxy"=[]),("BrowserSession"=[])), params(("organization"=String,Path),("workspace"=String,Path),("node"=String,Path)),
responses((status=200,body=DepartmentView),(status=400,description="Invalid request"),(status=401,description="Sign in"),(status=403,description="Personal administrator grant required"),(status=404,description="Unavailable"),(status=409,description="Stale or conflicting mapping"),(status=422,description="Unsupported mapping or unavailable roster"),(status=503,description="Read the original mapping before retrying")))]
// verus-boundary f3676159476059bf8a46d4a788d352966d5139a2025ccd63524d8000620e4f7e Compare the active chart with the current Guild roster and archive decisions. Authenticate the exact company and HTTP method once.
async fn read(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, workspace, node)): Path<(String, String, String)>,
) -> Result<Json<DepartmentView>> {
    let (account, _, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    Department::open(&app, &account, &org, &workspace, &node)
        .await?
        .view()
        .await
        .map(Json)
}

/// Confirm the exact current revision. Send mapping null to archive a removed chart node.
/// Requires a live company administrator and a personal Guild grant. A delegated proxy alone cannot act as that person.
#[utoipa::path(put,path="/api/v1/companies/{organization}/workspaces/{workspace}/departments/{node}",operation_id="updateCompanyDepartment",
security(("NyxIDProxy"=[]),("BrowserSession"=[])), params(("organization"=String,Path),("workspace"=String,Path),("node"=String,Path)),request_body=DepartmentCommand,
responses((status=200,body=DepartmentView),(status=400,description="Invalid request"),(status=401,description="Sign in"),(status=403,description="Personal administrator grant required"),(status=404,description="Unavailable"),(status=409,description="Stale or conflicting mapping"),(status=422,description="Unsupported mapping or unavailable roster"),(status=503,description="Read the original mapping before retrying")))]
// verus-boundary c6bfd79e6230ad52ca1cb43fea4a8bf8ca52b5946c060e952fe2a940dd0337d9 Confirm the exact current revision. Send mapping null to archive a removed chart node. Authenticate the exact company and HTTP method once.
async fn update(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, workspace, node)): Path<(String, String, String)>,
    payload: std::result::Result<Json<DepartmentCommand>, JsonRejection>,
) -> Result<Json<DepartmentView>> {
    let (account, _, _) = bound(&app, &headers, &Method::PUT, &org, CompanyAction::Manage).await?;
    Department::open(&app, &account, &org, &workspace, &node)
        .await?
        .apply(payload.map_err(|_| BAD)?.0)
        .await
        .map(Json)
}

/// Verify a published role before dispatch, including its leader and an independent worker.
/// Requires a live company administrator and a personal Guild grant. A delegated proxy alone cannot act as that person.
#[utoipa::path(get,path="/api/v1/companies/{organization}/workspaces/{workspace}/departments/{node}/target",operation_id="getCompanyDepartmentTarget",
security(("NyxIDProxy"=[]),("BrowserSession"=[])), params(("organization"=String,Path),("workspace"=String,Path),("node"=String,Path),("version"=i64,Query)),
responses((status=200,body=DispatchTarget),(status=400,description="Invalid request"),(status=401,description="Sign in"),(status=403,description="Personal administrator grant required"),(status=404,description="Unavailable"),(status=409,description="Stale or conflicting mapping"),(status=422,description="Unsupported mapping or unavailable roster"),(status=503,description="Read the original mapping before retrying")))]
// verus-boundary d5030e040a93eafda3cbb2cb8b4e560a010a352e9780474ff596d8a94ba14b52 Verify a published role before dispatch, including its leader and an independent worker. Authenticate the exact company and HTTP method once.
async fn target(
    State(app): State<App>,
    headers: HeaderMap,
    Path((org, workspace, node)): Path<(String, String, String)>,
    Query(v): Query<Version>,
) -> Result<Json<DispatchTarget>> {
    let (account, _, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    dispatch_target(&app, &account, &org, &workspace, &node, v.version)
        .await
        .map(Json)
}

// verus-boundary b4b61215c31c4ccef68e9c3a9afcbb1472442dcffff28ebafa5cb9eb27cae780 Check the recorded workspace and current chart before disclosing mandate terms. This is a local binding check, never permission to dispatch.
pub(super) async fn mandate_mapping(
    app: &App,
    issuer: &str,
    org: &str,
    workspace: &str,
    node: &str,
) -> Result<bool> {
    let id = journal_id(issuer, org, workspace, node);
    let Some(last) = app
        .store
        .durable_collection("companyDepartments")
        .clone_with_type::<Journal>()
        .find_one(doc! {"_id":id})
        .await?
        .and_then(|row| row.latest)
    else {
        return Ok(false);
    };
    let (version, graph) = chart::current(app, issuer, org).await?;
    let projected = design(&graph, node, last.input.mapping.as_ref());
    Ok(company_policy::mandate_mapping(
        !last.pending && !last.rejected,
        last.department.is_some() && last.revision > 0,
        last.input.version == version,
        matches!(projected, Ok(Some(ref d)) if last.design.as_ref()==Some(d)),
    ))
}

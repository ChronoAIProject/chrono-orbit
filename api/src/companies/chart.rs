//! Published organization design. A reporting line or a collaboration never grants access.
use super::*;
use crate::chart_policy as policy;
use axum::extract::{rejection::JsonRejection, Query};
use mongodb::bson;
use std::collections::HashSet;

const CHANGED: ApiError = ApiError(StatusCode::CONFLICT, "chart_conflict");
const BAD: ApiError = ApiError(StatusCode::BAD_REQUEST, "invalid_chart");
const LOST: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "chart_unconfirmed");
const END: i64 = 253_402_300_800;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OrgChart {
    node_kinds: Vec<String>,
    pub nodes: Vec<ChartNode>,
    relations: Vec<ChartRelation>,
    pub edges: Vec<ChartEdge>,
    agreements: Vec<ChartAgreement>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChartNode {
    pub id: String,
    pub kind: String,
    pub label: String,
    from: i64,
    until: Option<i64>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChartRelation {
    kind: String,
    acyclic: bool,
    max_outgoing: Option<u32>,
    max_incoming: Option<u32>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChartEdge {
    pub id: String,
    /// Optional display name. Neither the relationship type nor the duty scope changes when renamed.
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    pub kind: String,
    pub source: String,
    pub target: String,
    pub scope: String,
    from: i64,
    until: Option<i64>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(deny_unknown_fields)]
struct ChartAgreement {
    id: String,
    peer: String,
    scope: String,
    from: i64,
    until: Option<i64>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum ChartChange {
    Draft {
        chart: OrgChart,
    },
    Publish {
        draft: i64,
        #[serde(rename = "effectiveAt")]
        effective_at: i64,
    },
}
#[derive(Clone, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChartCommand {
    issuer: String,
    subject: String,
    request_id: String,
    expected_revision: i64,
    change: ChartChange,
}
#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct ChartReceipt {
    revision: i64,
    request_id: String,
    recorded_at: i64,
}
#[derive(Deserialize, Serialize)]
struct Event {
    input: ChartCommand,
    receipt: ChartReceipt,
}

#[derive(Default, Deserialize, Serialize)]
struct Book {
    revision: i64,
    events: Vec<Event>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct ChartVersion {
    version: i64,
    draft: i64,
    effective_at: i64,
}
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct ChartView {
    issuer: String,
    subject: String,
    organization_id: String,
    at: i64,
    revision: i64,
    version: Option<i64>,
    active: Option<OrgChart>,
    draft: Option<OrgChart>,
    schedule: Vec<ChartVersion>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Time {
    at: Option<i64>,
}

struct Problem(ApiError, String);
impl From<ApiError> for Problem {
    // verus-boundary 944b1fa974d8c7ee79a1af6a0c072a9490119dd05ca0e0d48a2d60271837aeea Preserve the authorization or storage response without leaking driver details.
    fn from(error: ApiError) -> Self {
        Self(error, String::new())
    }
}
impl IntoResponse for Problem {
    // verus-boundary 595ced5f82c01b8139c51e93bbf04d5cb16139286b26a6259fa506c0bdc937c9 Attach an index in the submitted collection to a rejected record.
    fn into_response(self) -> Response {
        let Self(ApiError(status, error), path) = self;
        if path.is_empty() {
            ApiError(status, error).into_response()
        } else {
            (status, Json(json!({"error":error,"path":path}))).into_response()
        }
    }
}

// verus-boundary 1e54f498fb5373aa0161554c1ad4deb137b1d950e7f6c11a8d9b500360b471fc Reports a stable zero-based location in the original payload, never an index in the temporal sort.
fn issue(code: &'static str, group: &str, index: usize) -> Problem {
    Problem(
        ApiError(StatusCode::UNPROCESSABLE_ENTITY, code),
        format!("/{group}/{index}"),
    )
}
// verus-boundary 97dcdcb2e103c7f1550b796aeea2eba67c8861a0d9080df1eec1aabccb6819cc Convert UTF-8 and control characters to the existing company label policy.
fn label(s: &str) -> bool {
    s.trim() == s && company_policy::valid_name(s.len(), s.chars().any(char::is_control))
}
// verus-boundary 5fd24daee3c328fb1c54178bf041e4bdebe121021b220f06daa0be04f9045a50 Walk only the already active edges of one relation without a recursion limit. The destination-to-source path supplies permits_edge with the closing edge predicate.
fn reaches(edges: &[&ChartEdge], start: &str, end: &str) -> bool {
    let mut graph: HashMap<&str, Vec<&str>> = HashMap::new();
    for edge in edges {
        graph.entry(&edge.source).or_default().push(&edge.target);
    }
    let mut seen = HashSet::new();
    let mut work = vec![start];
    while let Some(next) = work.pop() {
        if next == end {
            return true;
        }
        if seen.insert(next) {
            if let Some(children) = graph.get(next) {
                work.extend(children.iter().copied());
            }
        }
    }
    false
}
impl OrgChart {
    // verus-boundary 6dbec267befa71054786d28c4eeb6f236f9f8ab43ada42df3c079e12aa8dddae Read a declared relationship by its exact local kind, including a declared kind with no currently active edges.
    pub(super) fn declares(&self, kind: &str) -> bool {
        self.relations.iter().any(|r| r.kind == kind)
    }
    // verus-boundary 665139beb8da4e4338cde0ce532ad03884bd4d131b413650780a4d323c222600 Index declared kinds and nodes, resolve endpoints and evaluate interval, covered, room and permits_edge. Expiring an edge can only remove a cycle or reduce degree, so only edge starts require a graph check.
    fn validate(&self, org: &str) -> std::result::Result<(), Problem> {
        if self.nodes.is_empty() {
            return Err(issue("empty_chart", "nodes", 0));
        }
        let mut kinds = HashSet::new();
        for (i, k) in self.node_kinds.iter().enumerate() {
            if !label(k) || !kinds.insert(k) {
                return Err(issue("chart_type", "nodeKinds", i));
            }
        }
        let mut nodes = HashMap::new();
        for (i, n) in self.nodes.iter().enumerate() {
            if !policy::record(
                label(&n.id),
                nodes.insert(&n.id, n).is_none(),
                kinds.contains(&n.kind) && label(&n.label),
                policy::interval(n.from, n.until.unwrap_or(END)),
            ) {
                return Err(issue("chart_node", "nodes", i));
            }
        }
        let mut rules = HashMap::new();
        for (i, r) in self.relations.iter().enumerate() {
            if !label(&r.kind) || rules.insert(&r.kind, r).is_some() {
                return Err(issue("chart_type", "relations", i));
            }
        }
        let mut ids = HashSet::new();
        let mut order = self.edges.iter().enumerate().collect::<Vec<_>>();
        order.sort_by_key(|(_, edge)| edge.from);
        let mut previous: Vec<&ChartEdge> = vec![];
        for (i, e) in order {
            let (Some(a), Some(b), Some(rule)) = (
                nodes.get(&e.source),
                nodes.get(&e.target),
                rules.get(&e.kind),
            ) else {
                return Err(issue("chart_reference", "edges", i));
            };
            if !policy::record(
                label(&e.id),
                ids.insert(&e.id),
                label(&e.scope) && e.label.as_deref().is_none_or(label),
                policy::covered(
                    e.from,
                    e.until.unwrap_or(END),
                    a.from,
                    a.until.unwrap_or(END),
                    b.from,
                    b.until.unwrap_or(END),
                ),
            ) {
                return Err(issue("chart_edge", "edges", i));
            }
            previous.retain(|p| policy::live(p.from, p.until.unwrap_or(END), e.from));
            let same: Vec<_> = previous
                .iter()
                .copied()
                .filter(|v| v.kind == e.kind)
                .collect();
            if !policy::room(
                same.iter().filter(|x| x.source == e.source).count(),
                rule.max_outgoing.unwrap_or(u32::MAX) as usize,
                same.iter().filter(|x| x.target == e.target).count(),
                rule.max_incoming.unwrap_or(u32::MAX) as usize,
            ) {
                return Err(issue("chart_cardinality", "edges", i));
            }
            if !policy::permits_edge(
                rule.acyclic,
                rule.acyclic && reaches(&same, &e.target, &e.source),
            ) {
                return Err(issue("chart_cycle", "edges", i));
            }
            previous.push(e);
        }
        let mut pairs = HashSet::new();
        for (i, a) in self.agreements.iter().enumerate() {
            if !policy::record(
                label(&a.id),
                pairs.insert((&a.peer, &a.id)),
                canonical_uuid(a.peer.as_bytes()) && a.peer != org && label(&a.scope),
                policy::interval(a.from, a.until.unwrap_or(END)),
            ) {
                return Err(issue("chart_agreement", "agreements", i));
            }
        }
        Ok(())
    }
    // verus-boundary 1647eece1873662f32d75e4515d51b3a98561a7b65fa113288924c5fd8586e97 Slice nodes and assignments on half-open time intervals, including the exact start and excluding the end.
    fn slice(mut self, at: i64) -> Self {
        self.nodes
            .retain(|n| policy::live(n.from, n.until.unwrap_or(END), at));
        self.edges
            .retain(|e| policy::live(e.from, e.until.unwrap_or(END), at));
        self.agreements
            .retain(|a| policy::live(a.from, a.until.unwrap_or(END), at));
        self
    }
}
#[derive(Deserialize, Serialize)]
struct PeerBook {
    events: Vec<PeerEvent>,
}
#[derive(Deserialize, Serialize)]
struct PeerEvent {
    input: PeerInput,
    receipt: ChartReceipt,
}
#[derive(Deserialize, Serialize)]
struct PeerInput {
    change: PeerChange,
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum PeerChange {
    Draft {
        chart: PeerChart,
    },
    Publish {
        draft: i64,
        #[serde(rename = "effectiveAt")]
        effective_at: i64,
    },
}
#[derive(Deserialize, Serialize)]
struct PeerChart {
    agreements: Vec<ChartAgreement>,
}

// verus-boundary f78b7fdcc6b2f7b9cfe2b41f417cc31040f30623ed438b96a5ce6ee8f0a92373 Project only peer agreement declarations and publication metadata. Never retrieve a peer's nodes, members, other scopes of work or administrator account.
async fn reciprocal(
    collection: &Collection<Document>,
    issuer: &str,
    org: &str,
    a: &ChartAgreement,
    at: i64,
) -> Result<bool> {
    let Some(book)=collection.clone_with_type::<PeerBook>().find_one(doc!{"_id":tenant(issuer,&a.peer)})
        .projection(doc!{"events.input.change.kind":1,"events.input.change.draft":1,"events.input.change.effectiveAt":1,"events.input.change.chart.agreements":1,"events.receipt":1}).await? else{return Ok(false);};
    let selected = select(
        book.events.iter().filter_map(|e| match e.input.change {
            PeerChange::Publish {
                draft,
                effective_at,
            } => Some(version(&e.receipt, draft, effective_at)),
            _ => None,
        }),
        at,
    );
    let Some(v) = selected else {
        return Ok(false);
    };
    let Some(e) = book.events.iter().find(|e| e.receipt.revision == v.draft) else {
        return Err(LOST);
    };
    let PeerChange::Draft { chart } = &e.input.change else {
        return Err(LOST);
    };
    Ok(chart.agreements.iter().any(|b| {
        policy::agreed(
            b.peer == org,
            b.id == a.id,
            b.scope == a.scope,
            b.from == a.from,
            b.until == a.until,
            policy::live(b.from, b.until.unwrap_or(END), at),
        )
    }))
}

// verus-boundary 4b8051014e24f697e46cd8f8050dcb763a2135c81602488e51e0344038d24011 The recorded publish time is authoritative for an immediate publication.
fn version(receipt: &ChartReceipt, draft: i64, at: i64) -> ChartVersion {
    ChartVersion {
        version: receipt.revision,
        draft,
        effective_at: if at == 0 { receipt.recorded_at } else { at },
    }
}
// verus-boundary 65d36cb38683891ea8dcca8877b1c22ce9e6c477918b5eb03a21b4c8385b266c Reduce by effective time and then publication revision using supersedes, independent of insertion order.
fn select(items: impl Iterator<Item = ChartVersion>, at: i64) -> Option<ChartVersion> {
    let mut chosen = None;
    let mut prior = (-1, 0);
    for item in items {
        if policy::supersedes(item.effective_at, at, item.version, prior.0, prior.1) {
            prior = (item.effective_at, item.version);
            chosen = Some(item);
        }
    }
    chosen
}
impl Book {
    // verus-boundary f3258e7b2aea37d3f8b5a28d650712681670e9a77529444add4b60f0e221bef8 Read the majority-confirmed journal scoped by the verified issuer and the bound immutable organization.
    async fn load(store: &Collection<Document>, id: &Document) -> Result<Self> {
        Ok(store
            .clone_with_type::<Self>()
            .find_one(doc! {"_id":id})
            .await?
            .unwrap_or_default())
    }
    // verus-boundary 8a89c5387f8e9c37738594e541a0550b2d01ae4b5239a69bb608c945c68b4cdb Extract only publications, preserving their immutable draft revision.
    fn schedule(&self) -> impl Iterator<Item = ChartVersion> + '_ {
        self.events.iter().filter_map(|e| match e.input.change {
            ChartChange::Publish {
                draft,
                effective_at,
            } => Some(version(&e.receipt, draft, effective_at)),
            _ => None,
        })
    }
    // verus-boundary b441f0fd8f3d815ec69f4d4442b997e979e234bf7350ac2988ae59bdfae5268e Look up a draft by revision rather than a mutable node label.
    fn draft(&self, revision: i64) -> Option<&OrgChart> {
        self.events
            .iter()
            .find(|event| event.receipt.revision == revision)
            .and_then(|e| match &e.input.change {
                ChartChange::Draft { chart } => Some(chart),
                _ => None,
            })
    }
    // verus-boundary 95c69c1269d62a8907d5d1c7c904c305f7c2072383999a3791ef33a1861c6610 Select only the active publication and its original graph. A missing referenced draft is a storage fault.
    fn active(&self, at: i64) -> Result<Option<(i64, OrgChart)>> {
        let Some(v) = select(self.schedule(), at) else {
            return Ok(None);
        };
        Ok(Some((
            v.version,
            self.draft(v.draft).ok_or(LOST)?.clone().slice(at),
        )))
    }
    // verus-boundary 1db1d1815628383d1ef1d1b917b3c146bafec7e5857492740dcb8e5018b67bc1 Recover only identical commands, including actor and requested date. Never return a different writer's receipt.
    fn replay(&self, cmd: &ChartCommand) -> Result<Option<ChartReceipt>> {
        let Some(e) = self
            .events
            .iter()
            .find(|e| e.input.request_id == cmd.request_id)
        else {
            return Ok(None);
        };
        if &e.input != cmd {
            return Err(CHANGED);
        }
        Ok(Some(e.receipt.clone()))
    }
}

// verus-boundary bb1892e27878e895a425a8cde044ffb5936faa5e5fb55aaa21094cab0847b470 Select the live publication using the same time slice as read_chart. Downstream mappings receive local nodes and edges only.
pub(super) async fn current(app: &App, issuer: &str, org: &str) -> Result<(i64, OrgChart)> {
    let book = Book::load(
        &app.store.durable_collection("companyCharts"),
        &tenant(issuer, org),
    )
    .await?;
    let (version, mut chart) = book.active(identity::now() as i64)?.ok_or(CHANGED)?;
    chart.agreements.clear();
    Ok((version, chart))
}

#[derive(OpenApi)]
#[openapi(
    paths(read_chart, edit_chart),
    components(schemas(
        OrgChart,
        ChartNode,
        ChartRelation,
        ChartEdge,
        ChartAgreement,
        ChartChange,
        ChartCommand,
        ChartVersion,
        ChartReceipt,
        ChartView
    ))
)]
pub(crate) struct ChartApi;

// verus-boundary 5305ff4b04f0cda7a08c35a20a8ec4cd87f95e300b218cf870687afcade3ce78 Mount an independently bounded graph body. The smaller company and credential endpoints keep their existing limits.
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/companies/{organization}/chart",
            get(read_chart).put(edit_chart),
        )
        .layer(axum::extract::DefaultBodyLimit::max(128 * 1024))
}

/// Read the active organization chart at a Unix second and the current editing revision.
/// Requires a live company administrator. Proxies require matching personal account:read delegation.
#[utoipa::path(get,path="/api/v1/companies/{organization}/chart",operation_id="getCompanyChart",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path),("at"=Option<i64>,Query,description="Unix seconds, defaults to now")),
    responses((status=200,body=ChartView),(status=400,description="Invalid time"),(status=401,description="Sign in"),(status=403,description="Admin required"),(status=404,description="Unavailable"),(status=503,description="Unconfirmed snapshot")))]
// verus-boundary 5009028d26ff085eee614dc8ae5f133d24952985f8c1e1f8aacfbdd262c61ed8 Authorize against the requested company and emit only matching peer agreements. Organizational roles never enter access control.
async fn read_chart(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    Query(time): Query<Time>,
) -> Result<Json<ChartView>> {
    let (account, _, _) = bound(&app, &headers, &Method::GET, &org, CompanyAction::Manage).await?;
    let at = time.at.unwrap_or_else(|| identity::now() as i64);
    if !policy::interval(at, END) {
        return Err(BAD);
    }
    let collection = app.store.durable_collection("companyCharts");
    let book = Book::load(&collection, &tenant(&account.issuer, &org)).await?;
    let (version, active) = match book.active(at)? {
        None => (None, None),
        Some((revision, mut graph)) => {
            for a in std::mem::take(&mut graph.agreements) {
                if reciprocal(&collection, &account.issuer, &org, &a, at).await? {
                    graph.agreements.push(a);
                }
            }
            (Some(revision), Some(graph))
        }
    };
    let draft = book
        .events
        .iter()
        .rev()
        .find_map(|e| match &e.input.change {
            ChartChange::Draft { chart } => Some(chart.clone()),
            _ => None,
        });
    Ok(Json(ChartView {
        issuer: account.issuer,
        subject: account.subject,
        organization_id: org,
        at,
        revision: book.revision,
        version,
        active,
        draft,
        schedule: book.schedule().collect(),
    }))
}

/// Save a validated graph or publish its current draft. Use effectiveAt 0 for now or a future Unix second.
/// Requires a live company administrator. Proxies require matching personal account:read delegation.
#[utoipa::path(put,path="/api/v1/companies/{organization}/chart",operation_id="updateCompanyChart",
    security(("NyxIDProxy"=[]),("BrowserSession"=[])),params(("organization"=String,Path)),request_body=ChartCommand,
    responses((status=200,body=ChartReceipt),(status=400,description="Invalid command"),(status=401,description="Sign in"),(status=403,description="Admin required"),(status=404,description="Unavailable"),(status=409,description="Revision, time or identity conflict"),(status=413,description="Capacity"),(status=422,description="Invalid graph and path"),(status=503,description="Recover with the original command")))]
// verus-boundary 57d894221be0fc094babd76713fb754e7ea01f77f0a7316319cb4d9220044c8a Validate the current actor, graph and expected revision. Journal the command with its receipt using one majority CAS and recover ambiguous writes from the exact same key.
async fn edit_chart(
    State(app): State<App>,
    headers: HeaderMap,
    Path(org): Path<String>,
    payload: std::result::Result<Json<ChartCommand>, JsonRejection>,
) -> std::result::Result<Json<ChartReceipt>, Problem> {
    let (account, _, _) = bound(&app, &headers, &Method::PUT, &org, CompanyAction::Manage).await?;
    let Json(input) = payload.map_err(|_| BAD)?;
    if !company_policy::same_account(
        account.issuer == input.issuer,
        account.subject == input.subject,
    ) {
        return Err(ApiError(StatusCode::CONFLICT, "account_changed").into());
    }
    if !canonical_uuid(input.request_id.as_bytes()) {
        return Err(BAD.into());
    }
    let id = tenant(&account.issuer, &org);
    let c = app.store.durable_collection("companyCharts");
    let mut book = Book::load(&c, &id).await?;
    if let Some(receipt) = book.replay(&input)? {
        return Ok(Json(receipt));
    }
    let old = book.revision;
    if !policy::current(input.expected_revision, old) {
        return Err(CHANGED.into());
    }
    let now = identity::now() as i64;
    match &input.change {
        ChartChange::Draft { chart } => chart.validate(&org)?,
        ChartChange::Publish {
            draft,
            effective_at,
        } => {
            if !policy::publication(
                *draft == old,
                book.draft(*draft).is_some(),
                *effective_at,
                now,
            ) {
                return Err(CHANGED.into());
            }
        }
    }
    let receipt = ChartReceipt {
        revision: old + 1,
        request_id: input.request_id.clone(),
        recorded_at: now,
    };
    book.events.push(Event {
        input,
        receipt: receipt.clone(),
    });
    book.revision = receipt.revision;
    let mut row = bson::serialize_to_document(&book).map_err(|_| LOST)?;
    row.insert("_id", &id);
    if !policy::fits(bson::serialize_to_vec(&row).map_err(|_| LOST)?.len()) {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "chart_capacity").into());
    }
    let write = c
        .replace_one(doc! {"_id":&id,"revision":old}, row)
        .upsert(old == 0)
        .await;
    let conflict = match write {
        Ok(r) if r.modified_count == 1 || r.upserted_id.is_some() => return Ok(Json(receipt)),
        Ok(_) => true,
        Err(e) => store::duplicate_key(&e),
    };
    let saved = Book::load(&c, &id).await?;
    Ok(Json(
        saved
            .replay(&book.events.last().ok_or(LOST)?.input)?
            .ok_or(if conflict { CHANGED } else { LOST })?,
    ))
}

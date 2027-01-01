//! Guild 1.0.0 operations used by organization-owned employees. This client never receives an employee secret.
use super::*;
use crate::{key_policy as policy, launch_policy as launch};
use axum::http::Method;
use nyxid_client::Transport as _;
use serde::{de::DeserializeOwned, Deserialize};
use url::Url;

const UNAVAILABLE: ApiError = ApiError(StatusCode::SERVICE_UNAVAILABLE, "guild_unavailable");
const PERSON: ApiError = ApiError(StatusCode::FORBIDDEN, "guild_person_required");

// verus-boundary f92d10d81a0af926fd25c34f77a2e1bad3e9f7bdef3117f5ff6a607de2aed1fc Resolves only an operator-configured Guild origin through the host endpoint policy. No request supplies a destination.
pub(crate) fn origin(env: &Settings) -> std::result::Result<Option<Url>, Box<dyn Error>> {
    let Some(raw) = env.get("ORBIT_GUILD_ORIGIN") else {
        return Ok(None);
    };
    let url = identity::endpoint(raw, identity::LOCAL_CLUSTER)?;
    if url.path() != "/" {
        return Err("ORBIT_GUILD_ORIGIN must be an origin".into());
    }
    Ok(Some(url))
}

pub(crate) struct Guild<'a> {
    app: &'a App,
    account: &'a auth::CompanyAccount,
    base: &'a Url,
}

#[derive(Deserialize)]
struct Me {
    subject: String,
    person_present: bool,
    memberships: Vec<Membership>,
}
#[derive(Deserialize)]
struct Membership {
    workspace_id: String,
    role: String,
}
#[derive(Deserialize)]
struct Workspace {
    id: String,
    owner: Owner,
    state: String,
    stopped: Option<Value>,
    external_id: Option<String>,
    key_prefix: Option<String>,
}
#[derive(Deserialize)]
struct Owner {
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
}
#[derive(Deserialize)]
struct Places {
    subject: String,
    #[serde(default)]
    partial: bool,
    workspaces: Vec<Place>,
}
#[derive(Deserialize)]
struct Place {
    id: String,
    owner: Owner,
    state: String,
    external_id: Option<String>,
    role: String,
    entered: bool,
}

pub(crate) struct WorkspacePlan<'a> {
    pub org: &'a str,
    pub external: &'a str,
    pub prefix: &'a str,
    pub body: &'a str,
}
#[derive(Deserialize)]
struct KeyStatus {
    id: String,
    state: String,
    reason: Option<String>,
}
#[derive(Deserialize)]
struct Skill {
    name: String,
    version: Option<String>,
}
#[derive(Deserialize)]
struct Agent {
    #[serde(default)]
    skills: Vec<Skill>,
    active_runs: Option<u32>,
    revision: Option<i64>,
    id: String,
    owner: Owner,
    state: String,
    enabled: bool,
    removed: Option<Value>,
    // Guild omits empty lists for an authorized reader (guild-contract/runtime.rs).
    #[serde(default)]
    key_ids: Vec<String>,
    #[serde(default)]
    keys: Vec<KeyStatus>,
}

/// Only verify_agent produces this handle. Both key operations keep that verified path.
pub(crate) struct VerifiedAgent<'a> {
    guild: &'a Guild<'a>,
    path: String,
    agent: Agent,
    pub employed: bool,
}

impl<'a> Guild<'a> {
    // verus-boundary 1a1e0a0098ff406ba3bdc6d2dcaea2351b41456e3089f577023cf960f6cd16a0 Requires the current personal grant and configured origin without accepting a user-supplied token or target.
    pub(crate) fn personal(app: &'a App, account: &'a auth::CompanyAccount) -> Result<Self> {
        account.guild_grant()?;
        Ok(Self {
            app,
            account,
            base: app.guild_origin.as_ref().ok_or(UNAVAILABLE)?,
        })
    }

    // verus-boundary 03c53ba0243748d76c54777dee14d74a85441a00d3ac3c1b7e7407a9b8541b87 Sends only to the trusted resource server via the host's bounded transport, without redirects or write retries, and hides remote failure bodies.
    async fn request(
        &self,
        method: Method,
        path: &str,
        creation: Option<&WorkspacePlan<'_>>,
    ) -> Result<Vec<u8>> {
        self.transport(
            method,
            path,
            creation.map(|plan| (plan.external, plan.body.as_bytes(), None)),
        )
        .await
    }

    // verus-boundary 7f6b28044a5d1af2e9cac9649560fdb847d528e3262ef9dc6e436380639e5c55 Sends an explicit idempotent Guild write with the original request bytes. Patch requests must name a specific revision.
    pub(crate) async fn send_json(
        &self,
        method: Method,
        path: &str,
        key: &str,
        body: &[u8],
        revision: Option<i64>,
    ) -> Result<Vec<u8>> {
        if !matches!(
            (&method, revision),
            (&Method::POST, None)
                | (
                    &Method::POST | &Method::PATCH,
                    Some(1..=9_007_199_254_740_991)
                )
        ) {
            return Err(UNAVAILABLE);
        }
        self.transport(method, path, Some((key, body, revision)))
            .await
    }

    // verus-boundary 56248f3755b45a49d1fe0dfa672a56a74f20f966af1448ed83cc8f2eb4e9acc1 Preserves the verified origin and person. Encodes the idempotency key and quoted revision and never retries a write or exposes a provider body on failure.
    async fn transport(
        &self,
        method: Method,
        path: &str,
        write: Option<(&str, &[u8], Option<i64>)>,
    ) -> Result<Vec<u8>> {
        let url = self.base.join(path).map_err(|_| UNAVAILABLE)?;
        if url.origin() != self.base.origin() {
            return Err(UNAVAILABLE);
        }
        let mut authorization = axum::http::HeaderValue::try_from(format!(
            "Bearer {}",
            self.account.guild_grant()?.expose()
        ))
        .map_err(|_| PERSON)?;
        authorization.set_sensitive(true);
        let delete = method == Method::DELETE;
        let mut builder = axum::http::Request::builder()
            .method(method)
            .uri(url.as_str())
            .header("Authorization", authorization);
        let body = match write {
            Some((key, bytes, revision)) => {
                if let Some(n) = revision {
                    builder = builder.header("If-Match", format!(r#""{n}""#));
                }
                builder = builder
                    .header("Idempotency-Key", key)
                    .header("Content-Type", "application/json");
                bytes.to_vec()
            }
            None => Vec::new(),
        };
        let req = builder.body(body).map_err(|_| UNAVAILABLE)?;
        let response = identity::Transport(self.app.http.clone())
            .send(req, 1024 * 1024)
            .await
            .map_err(|_| UNAVAILABLE)?;
        match response.status() {
            StatusCode::CREATED if write.is_some_and(|w| w.2.is_none()) => Ok(response.into_body()),
            StatusCode::OK if !delete => Ok(response.into_body()),
            StatusCode::NO_CONTENT if delete => Ok(Vec::new()),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(PERSON),
            StatusCode::NOT_FOUND => Err(MISSING),
            StatusCode::BAD_REQUEST | StatusCode::CONFLICT | StatusCode::PRECONDITION_FAILED => {
                Err(ApiError(StatusCode::CONFLICT, "guild_rejected"))
            }
            _ => Err(UNAVAILABLE),
        }
    }

    // verus-boundary d37a9b8a7453a8d38c961d5fa57c621fc2c6a3ef4c2035f7b72f07325edd4a68 Decodes the required fields of a successful bounded Guild read, treating missing evidence as unavailable.
    pub(crate) async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let bytes = self.request(Method::GET, path, None).await?;
        serde_json::from_slice(&bytes).map_err(|_| UNAVAILABLE)
    }

    // verus-boundary 7417161ff17a5a0c70ba2f8123a608b5b31293573b7de610d791a29dc924151d Validates direct interactive identity and live NyxID organization admin independently of platform administrator privileges. Rejects partial or ambiguous negative evidence.
    pub(crate) async fn find_workspace(&self, plan: &WorkspacePlan<'_>) -> Result<Option<String>> {
        let me: Me = self.get("/v1/me").await?;
        if !me.person_present || me.subject != self.account.subject {
            return Err(PERSON);
        }
        let places: Places = self.get("/v1/me/workspaces").await?;
        if !launch::person(
            me.person_present,
            me.subject == self.account.subject,
            places.subject == self.account.subject,
            self.account.role(plan.org).await? == "admin",
        ) {
            return Err(PERSON);
        }
        let mut matches = places
            .workspaces
            .iter()
            .filter(|w| w.external_id.as_deref() == Some(plan.external));
        let Some(place) = matches.next() else {
            return if places.partial {
                Err(UNAVAILABLE)
            } else {
                Ok(None)
            };
        };
        if matches.next().is_some()
            || place.owner.kind != "organization"
            || place.owner.id.as_deref() != Some(plan.org)
            || place.state != "active"
            || !place.entered
            || !matches!(place.role.as_str(), "owner" | "admin")
        {
            return Err(UNAVAILABLE);
        }
        self.confirm_workspace(plan, &place.id).await.map(Some)
    }

    // verus-boundary ef1a98ace1fc0dc4fc9858f452f6f32cb1c12b994680b4a9087da5da92e7ab15 Reads the full workspace and applies workspace to the immutable ID, external ID, prefix, lifecycle and organization ownership.
    async fn confirm_workspace(&self, plan: &WorkspacePlan<'_>, id: &str) -> Result<String> {
        if !id
            .strip_prefix("wsp_")
            .is_some_and(|suffix| policy::guild_id(suffix.as_bytes()))
        {
            return Err(UNAVAILABLE);
        }
        let space: Workspace = self.get(&format!("/v1/workspaces/{id}")).await?;
        if !launch::workspace(
            space.owner.kind == "organization",
            space.owner.id.as_deref() == Some(plan.org),
            space.external_id.as_deref() == Some(plan.external),
            space.id == id,
            space.state == "active",
            space.stopped.is_some(),
            space.key_prefix.as_deref() == Some(plan.prefix),
        ) {
            return Err(UNAVAILABLE);
        }
        Ok(space.id)
    }

    // verus-boundary 22e5890f043ae73a0ff248451f581c7140a7ae95469acc118fb9b461c72ae9d4 Sends one creation using a durable intent and fixed idempotency key. Only returns a matching, independently read back workspace.
    pub(crate) async fn create_workspace(&self, plan: &WorkspacePlan<'_>) -> Result<String> {
        let bytes = self
            .request(Method::POST, "/v1/workspaces", Some(plan))
            .await?;
        let receipt: Workspace = serde_json::from_slice(&bytes).map_err(|_| UNAVAILABLE)?;
        if receipt.owner.kind != "organization"
            || receipt.owner.id.as_deref() != Some(plan.org)
            || receipt.external_id.as_deref() != Some(plan.external)
        {
            return Err(UNAVAILABLE);
        }
        match self.find_workspace(plan).await.map_err(|_| UNAVAILABLE)? {
            Some(id) if id == receipt.id => Ok(id),
            _ => Err(UNAVAILABLE),
        }
    }

    // verus-boundary 2fdeee688a0dd56ab826a001a7c12a450eb3d0190bd52b36bfa4e778e122ebad Checks the exact workspace identifier before interpolating it into a URL, then verifies the person and owner, including when a stopped workspace needs key removal.
    async fn managed_workspace(&self, org: &str, workspace: &str) -> Result<Workspace> {
        if !workspace
            .strip_prefix("wsp_")
            .is_some_and(|suffix| policy::guild_id(suffix.as_bytes()))
        {
            return Err(MISSING);
        }
        let me: Me = self.get("/v1/me").await?;
        let role = me
            .memberships
            .iter()
            .find(|m| m.workspace_id == workspace)
            .map(|m| m.role.as_str());
        if !policy::guild_person(
            me.subject == self.account.subject,
            me.person_present,
            role == Some("admin"),
            role == Some("owner"),
        ) {
            return Err(PERSON);
        }
        let root = format!("/v1/workspaces/{workspace}");
        let space: Workspace = self.get(&root).await?;
        if space.owner.id.as_deref() != Some(org)
            || space.owner.kind != "organization"
            || space.id != workspace
        {
            return Err(MISSING);
        }
        Ok(space)
    }

    // verus-boundary 069f19564732bfa56e62f535eda059749278c894f73fba0eec71fbed3f29237f Department and work operations require a live, unstopped organization workspace. Reuse the original company administrator account for the current request.
    pub(crate) async fn verify_workspace(&self, org: &str, workspace: &str) -> Result<()> {
        let space = self.managed_workspace(org, workspace).await?;
        if space.state != "active"
            || space.stopped.is_some()
            || self.account.role(org).await? != "admin"
        {
            return Err(DENIED);
        }
        Ok(())
    }

    // verus-boundary 78f3993bbcc52831cc849458f9d4986fe968823c4f8ce8bdce6bd7624274abb8 Checks the live Guild caller, workspace owner, employee identity and lifecycle. Keeps a verified handle even when only removal is appropriate.
    pub(crate) async fn verify_agent(
        &self,
        org: &str,
        workspace: &str,
        agent: &str,
    ) -> Result<VerifiedAgent<'_>> {
        if !employee_ids(workspace, agent) {
            return Err(MISSING);
        }
        let space = self.managed_workspace(org, workspace).await?;
        let root = format!("/v1/workspaces/{workspace}");
        let path = format!("{root}/agents/{agent}");
        let row: Agent = self.get(&path).await?;
        if !policy::guild_owner(
            space.id == workspace,
            space.owner.kind == "organization",
            space.owner.id.as_deref() == Some(org),
            row.id == agent,
            row.owner.kind == "workspace",
        ) {
            return Err(MISSING);
        }
        let employed = policy::employed(
            space.state == "active",
            space.stopped.is_some(),
            row.state == "active",
            row.enabled,
            row.removed.is_some(),
        );
        Ok(VerifiedAgent {
            guild: self,
            path,
            agent: row,
            employed,
        })
    }
}

// verus-boundary 251eda267d3f0898a6f7bd55e2ae043e741164882366f5188add5f34b1d76778 Separates the two Guild v1 type prefixes and checks their ULIDs with guild_id.
pub(crate) fn employee_ids(workspace: &str, agent: &str) -> bool {
    workspace
        .strip_prefix("wsp_")
        .is_some_and(|id| policy::guild_id(id.as_bytes()))
        && agent
            .strip_prefix("agt_")
            .is_some_and(|id| policy::guild_id(id.as_bytes()))
}

impl VerifiedAgent<'_> {
    // verus-boundary 81088d76e27b0fb326d9ddcbd366b7530eba1e369cd20ca5f62bcdbeaf28ebc0 Read the active execution count separately from the list of work directly assigned to this agent. A missing count is not evidence of no executions.
    pub(crate) fn active_runs(&self) -> Option<u32> {
        self.agent.active_runs
    }

    // verus-boundary eefc52bdf43db56e80578f9b56cf2f65680253c50bf0dab357be73eb21e1360f Send only the updateAgent switch-off body at the verified path and observed revision. A live agent read, not the transport response, confirms disablement.
    pub(crate) async fn stop_offers(&self, request: &str) -> Result<()> {
        let key = format!("orbit-stop-{}-{request}", self.agent.id);
        self.guild
            .send_json(
                Method::PATCH,
                &self.path,
                &key,
                br#"{"enabled":false}"#,
                Some(self.revision()?),
            )
            .await?;
        Ok(())
    }

    // verus-boundary 6c215147368dee8df4f41b1edd3807f6e551fddf7f32f351945800f7fd7209e8 Observe the worker's own disablement independently of workspace availability.
    pub(crate) fn disabled(&self) -> bool {
        !self.agent.enabled || self.agent.removed.is_some() || self.agent.state == "archived"
    }
    // verus-boundary fa492216f944e2c2cc926bf0afe9a64022db67d2b1bea2e79f96a3e2d872f80d Only report the count of residual Guild key references to the workspace administrator.
    pub(crate) fn key_count(&self) -> usize {
        self.agent.key_ids.len()
    }

    // verus-boundary 2619ddb710011bf56052820d35130b0a3ce295e51f5644f8b43f572a412c139f Return only a live Guild revision for the observed worker.
    pub(crate) fn revision(&self) -> Result<i64> {
        self.agent.revision.filter(|v| *v > 0).ok_or(UNAVAILABLE)
    }

    // verus-boundary 0011ee32b6adf06d1c5c0cff078e060e411accf7191b1cef8345cd31d980c46d Require an exact package name and pinned version in the current Guild skill references.
    pub(crate) fn has_skill(&self, name: &str, version: &str) -> bool {
        self.agent
            .skills
            .iter()
            .any(|s| s.name == name && s.version.as_deref() == Some(version))
    }

    // verus-boundary 2ddbe8173b16daf674294a3b84cfa170c6b47a424d3f8759997660829a4ba993 Reads whether Guild has already accepted a reference, independently of any successful sign-in.
    pub(crate) fn includes(&self, id: &str) -> bool {
        self.agent.key_ids.iter().any(|key| key == id)
    }

    // verus-boundary e9683c0c7488faa27154719ccddaef52b821f9d97bb84eb3beb138c9f32714c3 Applies first_identity to the exact key, requiring a unique works record and rejecting conflicting or missing evidence.
    pub(crate) fn verified(&self, id: &str) -> bool {
        let refs = self.agent.key_ids.iter().filter(|key| *key == id).count();
        let mut statuses = self.agent.keys.iter().filter(|entry| entry.id == id);
        let one = statuses.next();
        policy::first_identity(
            refs,
            usize::from(one.is_some()) + statuses.count(),
            one.is_some_and(|s| s.state == "works"),
            one.is_some_and(|s| s.reason.is_some()),
        )
    }

    // verus-boundary 9c78683568f1545ea4a00573bf894450cf891c067c38cc8fcd7dacf3ffbbdb83 Reads explicit Guild refusal, which must not be treated as a usable or untested reference.
    pub(crate) fn refused(&self, id: &str) -> bool {
        self.agent
            .keys
            .iter()
            .any(|key| key.id == id && key.state == "refused")
    }

    // verus-boundary 7be6c556e923b9d76c488ce08da2fa8116f667268ed84cc42d155febc93b3272 Issues Guild putAgentKey using only the canonical key ID in the path, with an empty request body. The caller must independently read back the resulting state.
    pub(crate) async fn put_agent_key(&self, id: &str) -> Result<()> {
        if !self.employed || !permissions::decision::service_account_bytes(id.as_bytes()) {
            return Err(DENIED);
        }
        self.guild
            .request(Method::PUT, &format!("{}/keys/{id}", self.path), None)
            .await?;
        Ok(())
    }

    // verus-boundary ce54b474d2cf1d28937d044c6551fcab95a4e0bae97ddbb51f4c43ef460d7be3 Issues removeAgentKey for the exact canonical key ID on the verified agent, including for a stopped workspace.
    pub(crate) async fn remove_agent_key(&self, id: &str) -> Result<()> {
        if !permissions::decision::service_account_bytes(id.as_bytes()) {
            return Err(DENIED);
        }
        self.guild
            .request(Method::DELETE, &format!("{}/keys/{id}", self.path), None)
            .await?;
        Ok(())
    }
}

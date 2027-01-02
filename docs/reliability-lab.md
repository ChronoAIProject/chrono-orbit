# Check recovery and capacity on a local cluster

**English** · [简体中文](reliability-lab.zh.md) · [Acceptance criteria](../spec/catalog.json)

## Use the local Codex API key in an existing isolated project

Use a dedicated local Docker engine with synthetic work only. Verify the private NyxBot service, owner and service address in the shared network first. Keep its port unpublished. Worker identity, tool grants and publication approval remain separate.

Under the original `APP_DEV_PORT_BASE`, put the six non-secret settings in `.chrono-harness/state/app-dev/$APP_DEV_PORT_BASE/nyxbot.json`. Substitute the verified local image ID, approved model and registered service settings. The exercised NyxAgent source revision was `8ff25cbdd82ead0607a8f9e9510cb9ebc4e961a8`. The HTTPS URL must match the named provider in the local Codex configuration exactly. This entry point supports double-quoted top-level `model_provider` and the corresponding `[model_providers.…]` section.

```json
{"image":"sha256:<64 hex digits>","model":"<approved model>","reasoningEffort":"high","baseUrl":"https://provider.example/","slug":"<registered slug>","port":8495}
```

Set `reasoningEffort` to a supported level of `low`, `medium` or `high`. For existing installations, add the current value first. Preserve the original receipts before stopping and restarting with a different policy. Readiness confirms the configured policy. Verify the accepted model and usage against the turn receipt.

```sh
mise run app-dev model-up
mise run app-dev model-check
```

On initial startup or after a stop or restart, `model-up` reads `OPENAI_API_KEY` once from `~/.codex/auth.json` and streams it into the container over stdin. A running service is checked in place. Keep the original ID if startup is uncertain. These commands verify configuration and readiness only. Verify actual model calls against the work item, employee, skill, response and independent review.

Sessions live in memory and end on restart. Reconcile pending requests by their original IDs. For key rotation or shutdown, collect outstanding receipts and run `mise run app-dev model-down` to stop and remove the verified container. Project `down` and `purge` also stop it first. Keep the key out of configuration, images, environment files, work items and logs.

## Reproduce a local Guild work item

In local Compose, the MongoDB 7 replica shared by Orbit and the identity service uses a 10 ms journal commit interval. Shorter batches reduce waiting during sequential authorization checks and may increase disk syncs. Each delivery read still checks the current identity, organization and workspace. Record the interval, concurrency and raw timings when comparing runs. Measure delivery reads separately from model calls.

The local web proxy spaces reads of deliveries, employee service grants and profiles across tabs using `APP_DEV_DELIVERY_INTERVAL_MS`. The first read starts immediately. Compose sets 700 ms to accommodate multiple live checks against the identity service's default 10 requests per second. A projected wait over three seconds returns 429. Disconnecting drops a queued read. In-flight requests can still complete. The page neither retries nor caches drafts. Measure click to complete response, including waiting time, and report all failures. Without this setting the proxy forwards immediately. Direct API clients and other operations retain their existing limits.

For local development, place a credential-free directory at `$APP_DEV_STATE/team/<organization UUID>.json`. See `Directory` in `web/src/team.ts`. Mount only that directory, outside public assets. Access requires a live company administrator matching the subject, issuer, organization and chart version. Match staff by ID. Display roles confer no dispatch authority. Service names describe only matching operation IDs from the same connection. Independent read receipts record the observed scope, time and expiry and require a matching roster and mapping revision. Model settings refer to an approved submission in the same workspace. Regenerate the directory after reviewing changes to the chart. Without a local directory the page uses verified rosters and employee records. Simple mode opens first. Detailed mode adds duties, timestamps and access status.

Use a dedicated local Docker context with seven free contiguous ports, loopback only. Use a Docker Compose version with optional env files, Buildx, openssl 3+, curl, jq, Git, tar, shasum, lsof and timeout. The [Compose manifest](../infra/local/compose.yaml) pins NyxID 0.81.0 and Guild 1.0.0. Guild needs linux/amd64 support, its own MongoDB 8 replica set and Valkey 8 with TLS. The isolated NyxID development proxy can reach services in its loopback namespace. Use synthetic accounts only.

Download the [official runner](https://github.com/ChronoAIProject/chrono-guild/releases/tag/v1.0.0), verify its archive against SHA256SUMS and extract it. Both binaries must report `1.0.0 e9af3b3cdb0a13f0f712f9ae825063ab39544f9d`. Use the same settings in two terminals. Replace the example context, base port and executable path.

```sh
umask 077
export DOCKER_CONTEXT=your-dedicated-local-engine APP_DEV_PORT_BASE=23200
export GUILD_RUNNER=/absolute/path/to/guild-runner
export APP_DEV_REVISION="$(git rev-parse HEAD)"
mise run app-dev check
mise run app-dev guild-up
mise run app-dev guild-connect
mise run app-dev guild-runner
```

Ports in order serve NyxID web, API A/B/C, Orbit web, NyxID backend and Guild. The optional full revision selects archived app inputs. Scripts run from the checkout. `check` covers two accounts, private discussion isolation, 120 reads with concurrency 12, and loss and recovery of B. `guild-up` creates local OAuth clients and a private service, checks directory confirmation, release, readiness and anonymous denial. `guild-connect` prepares a synthetic organization, workspace and stream runtime. The host runner owns its login and uses a deterministic local arithmetic program without a model. Reconcile pending identity requests before retrying. Guild may also [replay a denial](https://github.com/ChronoAIProject/chrono-guild/blob/v1.0.0/spec/http.md#repeat-a-request-safely).

In terminal two, run `mise run app-dev guild-order` after the runner reports connected. On its completion message, run `mise run app-dev guild-result`. Stop only this Runner with Ctrl-C or SIGTERM and wait for exit. Then run the following in terminal two.

```sh
export GUILD_ORDER=stopped
mise run app-dev guild-order
mise run app-dev guild-offline
mise run app-dev down
mise run app-dev check
mise run app-dev guild-up
mise run app-dev guild-connect
mise run app-dev guild-offline
```

The order must remain queued with no runs. Restart the original Runner. On completion use `mise run app-dev guild-result` again in terminal two. Each order must have exactly one submitted run and a queued → working → completed history with `ORBIT_LOCAL_SUM=42`. Usage remains unknown. Orders replay by name. This exercise does not establish production, Orbit workflow or Kubernetes acceptance.

Protect `.chrono-harness/state/app-dev/$APP_DEV_PORT_BASE`, including any disposable browser state from `mise run app-dev browser`. Keep original stdout, stderr, exit statuses and the three work receipts locally. Publish only redacted versions, status, timing and synthetic results. After all participants finish and the Runner exits, preserve redacted evidence. Use `mise run app-dev down` to keep data or `mise run app-dev purge` to remove this isolated project's containers, volumes and state. The creator retires the dedicated VM.

Template maintainers can interrupt a service under load, inspect the responses and read back writes after a restart, all on one candidate revision. This guide describes the procedure and acceptance criteria. See [roadmap #293](https://github.com/ChronoAIProject/chrono-app-template/issues/293) and the evidence index below for individual run results.

### Check lease expiry, stale submissions and event recovery

Choose a fresh `APP_DEV_PORT_BASE` with seven free ports and the verified Runner above. Use synthetic identities and an empty workspace. The exercise calls the [Guild worker API](https://github.com/ChronoAIProject/chrono-guild/blob/e9af3b3cdb0a13f0f712f9ae825063ab39544f9d/spec/workers.md) directly for two controlled agents. Leave the regular Runner stopped.

```sh
mise run app-dev identity
mise run app-dev guild-up
mise run app-dev guild-connect
mise run app-dev guild-recovery
```

1. Save the cursor after the first claim and the UTC time when renewals stop. The script waits once for the next offer for up to 100 seconds. After expiry, reassign at the current item revision. Once the replacement holds fence 2, a submission with fence 1 must return HTTP 409, `stale_fence` and `run_ended=true`.
2. Submit 42 and immediately repeat with the same `orbit-lease-submit-second` key and body. Compare both replies, the owner's read, the two holders, the single successful submission and its history. Both runs have unknown cost. Read from the saved cursor through expiry, reassignment, claim and submission. Check sequence numbers, times, runs and final revision.
3. Record the exit status. Keep `heartbeat-cut`, `checkpoint.json`, `refused.json`, `runs.json`, `history.json`, `recovered.json` and `reconciliation.json` in the printed directory. Share only redacted copies because the records contain identities. A subsequent invocation checks service health and saved evidence only. On missing evidence or a timeout, preserve the directory and the unresolved outcome. Investigate by original item and operation key. Never resend with another key.

On the dedicated cluster, follow the steps below through `lab-guild-connect`, then use `mise run app-dev lab-guild-recovery` on the empty workspace. It also compares the final item through both Guild pods. This exercise covers a lapse in renewals and reading from a cursor. Verify process crashes, rebuilding from a snapshot after event retention expires, primary elections, Orbit cross-service actions and billing separately.

### Exercise company operations on the isolated project

For a compatible web-only change, set a new full `APP_DEV_REVISION` and run `mise run app-dev web-only`. This recreates just Web while preserving API containers, identity and volumes. Record both revisions. A mixed deployment cannot establish single-release acceptance.

Fixed revisions verify the Web sources, guides and locale file visible to the running engine. Engines without shared host directories receive those three inputs from the commit on first use. Conflicting copies stop the launch. Temporary archives are removed on exit. Web keeps its read-only mounts.

**Protect running databases.** Before building on the same engine, `up` and `check` require at least 4 GiB available on the MongoDB data volume. A cold build once exhausted a shared disk with about 3.1 GiB free after the build. The check estimates space at one point in time. Concurrent writes can consume the remaining space.

For tight disks, set `APP_DEV_BUILD_CONTEXT` on the same command to a trusted local Docker context on a separate engine and disk with the same architecture. Only local Unix sockets are accepted. The company stays on its original engine. After compilation, the importer requires room for three copies of the uncompressed final archive. It removes the temporary archive on exit. A failed build never falls back to the running engine. After a disk-full error, stop the competing workload and verify the original engine, project and volume. Once space is available, recover through the same entry point and compare the company snapshot. Preserve volumes and other workspaces' images.

By default only Board proves a person is present. Before opting in on a fresh, dedicated installation, verify the [interactive client contract](https://github.com/ChronoAIProject/chrono-guild/blob/v1.0.0/spec/security.md#what-proves-that-a-person-is-there). Orbit must use the person's authorization code grant only on their current request, with a separate callback and S256 PKCE. Never retain or use a refresh credential, even if issued. Exclude offline, proxy and background use. Keep the default if any of this is unknown.

Set `ORBIT_GUILD_ORIGIN=http://localhost:8080` only in the project's protected `api.env` for its shared network namespace. Run `APP_DEV_GUILD_PEOPLE=orbit mise run app-dev guild-up` and `mise run app-dev up`. On first provisioning, the private service registers Board, Runner and the verified Orbit client. For an existing service the synthetic administrator must ensure all three are in its NyxID `developer_app_ids`. The entry point checks live client registration, callback, scopes, service URL and membership. Only Board and Orbit are marked for people. Repeat the opt-in on each Guild deployment. Sign in to Orbit independently and verify the Guild subject, `person_present` and organization owner. Proxy confirmation must be refused. Never copy a Board session. Retire this test project as above.

## Offline restore and reconciliation

Use a dedicated local Docker engine for [#80](https://github.com/ChronoAIProject/chrono-orbit/issues/80). The source and empty target run in succession with separate anonymous volumes and loopback networking only. The drill accepts no business URI, customer data or user-supplied database backup. It starts no Compose project, Kubernetes cluster or Runner.

Check the local context, recorded engine ID against `docker info --format '{{.ID}}'`, disk, memory and swap headroom. Preload the [Compose digests](../infra/local/compose.yaml) for MongoDB 8.0.26, Redis 8.6.2, Guild 1.0.0 and NyxID frontend 0.81.0. Only curl runs from the last image. The production Guild image needs amd64 support. Download the [official v1.0.0 Linux mock archive](https://github.com/ChronoAIProject/chrono-guild/releases/tag/v1.0.0) matching the Mongo image architecture. The entry point verifies its SHA-256. Allow 448 MiB for the database container and 384 MiB for the Guild command, plus room for Docker, volumes, the host and existing users. Avoid concurrent builds and fault injection.

```sh
unset APP_DEV_PORT_BASE APP_DEV_STATE DOCKER_HOST
export DOCKER_CONTEXT='dedicated-local-context'
export RESTORE_ENGINE='engine-id-from-task-registration'
export GUILD_MOCK_ARCHIVE='/absolute/path/to/guild-mock-v1.0.0-linux-arm64.tar.gz'
mise run app-dev restore-drill
```

```text
Synthetic organization workspace, agent and two tickets --> stop writes --> dump both databases
    | save later erasures, revocations, provider receipts and commits separately
    v
Restore into an empty container --> partial list or mismatch --> stay offline, never resend
    | complete erasures, verified keys, event gap and reconciled entries
    v
Rebuild summary and cold cache --> mixed readers, interrupt and resume backfill --> roll back
    | first incompatible write
    v
Refuse rollback, preserve the correction, verify and retire the exercise resources
```

Use `revision`, `inputs`, `versions`, `tools` and `dumps` in the printed directory. In `clock.json` the host Unix clock measures up to 300 seconds from the quiescent point to simulated loss and 3600 seconds from loss to offline verification. A small offline sample leaves continuous point-in-time coverage and time to live traffic unverified.

1. Follow [Guild's restore contract](https://github.com/ChronoAIProject/chrono-guild/blob/v1.0.0/docs/operations.md#restore-a-backup). Inspect `refused`, `stale.json`, `applied`, `keys`, `absent`, `redacted.json`, `recovered.json` and `gap.json`. The production image runs maintenance commands only on the restored target. Reject a truncated list before applying the complete list. Confirm removal of the erased person, survival of the other ticket and a sequence gap spanning the lost cursor. Verify the organization, agent and connection in `owner.json`, `author.json` and `link.json`. Sign-in uses Guild's official mock. The agent accepts no work. A real recovery also requires fencing old replicas, current erasures and external master keys, a fresh Valkey namespace, checks for later registrations and fresh snapshots for readers in the gap.
2. Only the first northern entry should appear in `frozen.json`. Match authorization references, assets, work items, business revisions, amounts and provider receipts. All difference lists in `differences.json` must be empty. The southern entry with the same key stays unchanged. `replay.json` must report zero changes. Confirm the view was absent in `missing-view.json`, then check `rebuilt.json` and `rebuilt.cache` by tenant. The ledger, permissions and provider records are synthetic. Both databases run on MongoDB 8. Orbit's MongoDB 7, NyxID, real finance and external provider consistency need separate evidence.
3. The JSON modification counts for `partial`, `resume`, `again` and `rollback` must be 1, 1, 0 and 2. The first migrator deliberately exits 75 after one committed batch. Compare both readers at the same business revisions. `irreversible.json` and `fixed.json` preserve revision 9 and its correction at 10. This exercises storage formats. Mixed releases need both application images. Under [NyxID's encryption contract](https://github.com/ChronoAIProject/NyxID/blob/e8d1253c3f46266a55b720b2ca1ba1793a129096/docs/site/shared/concepts/encryption.md), verify key compatibility on all readers before new writes. Check current revocations independently. Keep traffic off when authority, keys or differences remain unknown.
4. Require `exit` equal to 0 and an empty `remaining`. The tool removes temporary archives and anonymous volumes and keeps private diagnostics. After an interruption, verify `owner`, container IDs, network, volumes and active users before retiring only this run's resources. Remove private reports after acceptance and investigation. Share redacted summaries only.

## Calibrate timing and reconciliation across two companies

For [#79](https://github.com/ChronoAIProject/chrono-orbit/issues/79), first check that timing and reconciliation catch missing writes. The Kubernetes discussion client writes once at the start of each stage. To check the same keys repeatedly in separate company ledgers, this sample uses the Orbit budget API in a fresh Compose project. It takes no external URL, real data or existing sessions. Guild, workers and models stay off.

1. Verify ownership of the local engine and check CPU, RAM, disk, host swap and existing services. Reserve seven unused ports and a fresh project. Schedule separately from builds, deployments and fault drills. Obtain authorization to create synthetic users, organizations and OAuth clients in this disposable NyxID. An existing project, mismatched engine or revision without budget code is rejected.
2. Pin an application commit with company bindings and budgets. Run one profile per project. Save the printed report path and check `revision` (tool), `application` (app), `plan`, `inputs` and the container identities in `before`.

```sh
unset DOCKER_HOST APP_DEV_STATE
export DOCKER_CONTEXT='dedicated-local-context'
export CAPACITY_ENGINE='verified-engine-id'
export APP_DEV_PORT_BASE='first-of-seven-free-ports-in-decimal'
export APP_DEV_REVISION='full-application-commit'
export CAPACITY_PROFILE=unpaced
mise run app-dev capacity-sample
```

The default `unpaced` profile starts the next round immediately. NyxID 0.81.0 defaults to [10 global requests per second](https://github.com/ChronoAIProject/NyxID/blob/e8d1253c3f46266a55b720b2ca1ba1793a129096/backend/src/config.rs#L1519-L1523) with a [burst of 30](https://github.com/ChronoAIProject/NyxID/blob/e8d1253c3f46266a55b720b2ca1ba1793a129096/backend/src/config.rs#L1189-L1196). A business request can trigger multiple identity checks. If membership returns 429, keep the corresponding Orbit 503 and ledger. To check the full sequence at low volume, purge the first project and use `CAPACITY_PROFILE=paced` with fresh volumes. Each client waits two seconds between rounds. Report profiles separately. Never retry a failure or change the limits.

```text
Two synthetic admins -> separate orgs and same-name companies -> open ledgers -> cross-company GET 404
    | 50 closed-loop rounds each, same keys, amounts 1 and 2 in minor units
    v
Reserve via Web -> read the full ledger -> check company details
    | stop a failed client at the first error, without resending
    v
After 50 rounds replay the final write at API A and expect 409 for a changed amount at B
    | even if the replay or conflict check fails
    v
Reconcile each ledger against the planned sequence at API C
```

Each `*.samples` row holds client, round, operation, curl exit, HTTP status and seconds from a new connection through the last response byte, including forwarding and server-side authorization. Setup, local preparation, comparisons, pacing, replay and reconciliation are outside the request clock. No model or customer system is involved. Recompute `summary` using the nearest rank from `lab/load/src/report.rs`. Sort integer microseconds, select one-based rank ⌈n × p / 100⌉ and round up to milliseconds. Reads include ledger and company detail. Writes count original reservations. Keep failure timings and separate HTTP and transport counts. Check `clients.exit` and `audits.exit` for content errors and incomplete plans.

Check `*.replay` for true, `*.conflict` for 409 and `*.entries` for exact versions, keys, amounts and cumulative reservations. Each `*.audit` should show 51 unique entries including opening, with 50 and 100 held respectively. Compare `begin` and `end` (including pacing) with the three timestamped Docker resource snapshots `start`, `during` and `finish`. These cannot establish peaks, cost or sustained capacity. Exit 0 establishes completeness and reconciliation only. Investigate nonzero results using the original keys and private diagnostics. In the same context and port range, confirm exclusive ownership, project name, container IDs and volumes before running `mise run app-dev purge`. Verify removal. Share only sanitized evidence and retire it after review.

**Before scaling up**, complete #77 for cluster, quotas, network and dependencies. Pin the release and workload. Prepare at least 10 companies, 100 employees and 10,000 durable records. Run 50 concurrent clients at two reads per write for 30 minutes. Keep planned counts, arrival and completion times, backlog and failures by company and route, and per-container resource curves. Check reads and writes separately against p95 ≤ 500 ms, p99 ≤ 1,500 ms and unexpected errors < 0.1%. Separate model and external waits from full business elapsed times. Triple one tenant’s baseline, record the HPA timeline, verify continued completions for the others and drain backlog within 10 minutes of returning to baseline. Run a separate 24-hour shift-spanning soak. Reconcile every effect, record peaks and unit cost, and identify unknowns. Leave missing evidence open.

## First run

For everyday development, keep using `mise run app-dev`, `mise run app-dev check` and `mise run app-dev down`. The lab requires an explicit `lab-` action. Updating the template or starting the API does not create a lab cluster, provision test accounts or start traffic.

1. Use macOS on Apple Silicon with mise, the repository's Rust 1.97.0 toolchain, Colima, Docker with Buildx, OpenSSL 3, jq, curl and the system lockf, lsof and shasum utilities. The first downloads of tools, dependencies and images require network access.
2. Allow 70 GiB of free disk space and reserve loopback ports `26443` and `28443`. The reference host has 96 GiB of RAM. The default VM gets 16 virtual CPUs, 48 GiB of RAM and a 60 GiB disk. Leave capacity for the host load generator and record competing workloads.
3. Commit the candidate and run the following commands at the repository root. Images are built from the current Git commit. The scripts and host Rust client come from the worktree. Keep those inputs aligned for acceptance.

```sh
mise run app-dev lab-selftest
mise run app-dev lab-up
mise run app-dev lab-steady
```

Kubernetes can retain the previous `Ready` condition across a VM restart. `lab-up` and `lab-cluster` wait for two new lease updates per node during a single container start on the control plane and all three workers before checking readiness. If updates are missing after 180 seconds, preserve the cluster and inspect node networking and k3s logs.

`lab-selftest` uses offline command mocks to check target selection, identity material, network outcomes and storage receipts. `lab-up` starts the dedicated cluster, builds and imports optimized images, provisions storage, synthetic threads, identity, apps and autoscaling, checks two accounts and obtains a load session. `lab-steady` schedules 480 operations by default. In the printed results directory, check the `stage`, `discussion` and final `result` events. This first run covers one short workload.

When you finish the selected exercises, stop the dedicated Colima instance. Its data disk and identity material persist.

```sh
mise run app-dev lab-down
```

## Verify Guild in the lab

To launch a company from Orbit, use a candidate with company launch support and verify the interactive client conditions above. In a fresh lab set `export APP_DEV_GUILD_PEOPLE=orbit` before the first `lab-guild` below and keep that selection on redeploy. The only accepted callback is `https://app.test:28443/api/auth/nyxid/callback`. All three API replicas use Traefik and the lab CA to reach `https://guild.test:28443`. Compare the Orbit launch result and Guild workspace owner for the same organization and check that proxy confirmation is refused. Keep the default for Board-only dispatch. Preserve the installation if existing secret material differs.

Run `lab-up` as above on a fresh, dedicated installation. The lab uses a local bootstrap secret for NyxID 0.81.0 and stops on incomplete identity material. In both terminals set `GUILD_RUNNER` to the verified absolute path from the Compose exercise. Reserve loopback ports 25444 and 25445. Run these commands in terminal one.

```sh
mise run app-dev lab-guild
mise run app-dev lab-guild-connect
mise run app-dev lab-guild-runner
```

Deployment verifies three API and two Web replicas against the candidate and executes the pinned amd64 Guild release as UID 65532 on a worker. The lab namespace caps requests at 15 CPUs, 36 GiB memory and 40 GiB storage. Guild uses its own 2 GiB MongoDB 8 volume and TLS-only Valkey 8. Traefik routes `guild.test:28443` to two or three Guild pods. A proxy in each pod verifies the lab CA and NyxID hostname. Readiness checks the response body and release, keeping degraded HTTP 200 responses out of rotation. Connect and the foreground host Runner temporarily forward Guild and NyxID over loopback.

After the connected message run `mise run app-dev lab-guild-order` in terminal two. On completion run `mise run app-dev lab-guild-result`. It checks the single submission, result 42 and full item equality through a direct read from the NyxID pod to each Guild pod. For an offline exercise stop the Runner, export `GUILD_ORDER=stopped`, then use `lab-guild-order` and `lab-guild-offline`. Restart the same Runner and read the result on completion. Stop the Runner before `lab-down`.

Use `mise run app-dev lab-guild-check` for a separate read of images, readiness, 64 background shards, HPA, quota, anonymous 401 and allowed and refused connections. Protect the printed `guild-readback.*` directory, both terminal exit statuses and the item, run and history receipts under `guild/`. Share only redacted results. The single-node exercise covered two Guild replicas, loss of readiness on certificate failure and synthetic execution. Four-node coexistence, dispatch from an Orbit company, tenant isolation and production recovery still require separate evidence.

## Isolation and credentials

```text
Host Rust client -> 127.0.0.1:28443 -> Traefik
    |                                    |-- app.test -> Web / HAProxy -> API
    |                                    |                              |-- chrono_app / MongoDB
    |                                    |                              +-- Redis / single-use claims
    |                                    +-- nyxid.test -> lab NyxID -> nyxid database
    +-> schedule, replies, private thread read-back -> stage verdict
Lab kubeconfig -> 127.0.0.1:26443 -> one control plane and three workers
```

- Worktrees share `chrono-app/reliability/` in the Git common directory. The offline self-test takes no locks. The foreground Runner takes `runner.lock`. Guild checks, orders and readbacks take `run.lock` and can run alongside it. Other actions require both locks. Leave active runs in place on contention. Compose uses separate state. For a separate browser context use `APP_DEV_BROWSER_ACCOUNT=second mise run app-dev browser` to write `second-browser.json`.
- The [cluster entrypoint](../infra/local/lab/lab.sh) checks SHA-256 digests for k3d 5.9.0 and kubectl 1.35.0. It checks ownership, selects the dedicated Docker socket and verifies the `k3d-chrono-app-lab` context, namespace UID and `lab=chrono-app` label. Colima profile, cluster and namespace all use `chrono-app-lab`. The script leaves default Docker and Kubernetes contexts intact and mounts no host directories.
- HTTPS clients pin `app.test` and `nyxid.test` to loopback and trust only the lab CA. The lab API image uses `lab-ca`. Leave the system keychain and hosts file unchanged. Initial setup requires an empty lab identity database and no existing identity material. Provision both synthetic users only in the new isolated service. Never import credentials from another environment.
- The CA private key stays on the host under `identity/`. Site certificates last seven days. Rotate with `lab-identity`, then run `lab-identity-check` and `lab-session`. Renewal requires the same account and a new cookie. Keep `session.json`, private keys, account files, environment configuration, kubeconfig, database backups and unredacted logs out of console output and uploads.

## Choose exercises for a change

Append each action below to `mise run app-dev`. Run them one at a time. To resume an interrupted deployment, follow the first table in order from the affected step. Building alone leaves the running replicas unchanged.

| Action | What to check |
| --- | --- |
| `lab-cluster` | One control plane and three workers are ready, metrics are available and the namespace belongs to this lab. |
| `lab-build` | Build API and Web from a fixed commit, import into the lab and save the revision, image tags and configuration digests in `images.json`. |
| `lab-storage` | The three-member MongoDB replica set, Redis, Sentinel and writer routing are available. |
| `lab-seed` | Insert 10,000 synthetic public threads marked `labFixture=threads-v1` into `chrono_app.discussionThreads`. A complete set is reused. A partial import stops the step for diagnosis. The newest fixture is `Lab thread 10000` with ID `000000000000000000002710`. |
| `lab-identity` | Check existing keys or bootstrap a fresh identity, then deploy local NyxID, the apps, ingress and autoscaling controllers. |
| `lab-identity-check` | Reject the wrong CA and hostname. Verify that each ready API replica can read the first user's private thread and the second user gets 404. Deletion returns 204. The second user remains signed in after the first signs out. |
| `lab-session` | Issue a workload session for the second synthetic account. |

| Action | Workload and acceptance criteria |
| --- | --- |
| `lab-contracts` | Forward loopback ports to a temporary Pod with independent MongoDB and a standalone Redis primary. Check single-use claims, missing replica persistence acknowledgments, signatures, shared Summer clients, shipping label admission, recovery of a print receipt after interruption, an in-flight ACK failure, reader failure and reconciliation of 32 queued jobs. Each selected test must actually run. |
| `lab-storage-check` | Confirm a journaled majority write and unique index after a MongoDB election, then restore the backup into an empty instance and verify both. Redis must confirm local and at least one replica AOF flush within two seconds. Pause the old primary for 20 seconds, check the role change and verify that a duplicate claim fails. |
| `lab-steady` | 16 operations/s for 30 seconds. Check the operation mix and the write receipt. |
| `lab-step` | 32, 64 and 128 operations/s for 30 seconds each. Compare actual sends, good throughput and tail latency by stage. |
| `lab-spike` | 64, 256 and 64 operations/s for 20 seconds each. Check errors and missed arrivals during and after the peak. |
| `lab-soak` | 16 operations/s for 28,800 continuous seconds, or 460,800 scheduled operations. Capture resource usage and renew the same account's session every five minutes. |
| `lab-fault`, `lab-rollout` | 32 operations/s for 60 seconds. After the first healthy window, replace one API Pod or roll all API replicas. Verify that old UIDs leave and replacements become ready. |
| `lab-migration` | 32 operations/s for 60 seconds. Remove the derived `commentCount` only on the lab's 10,000 synthetic threads with empty comment arrays. After replacing one API Pod, the lab script restores the field from the array length and checks that all 10,000 counts are zero. Production API startup performs no such rewrite. |
| `lab-websocket` | 12 subscriptions for 120 seconds. Roll the API after all subscriptions are ready. Verify restart close code 1012, reconnection and a valid current connection count on each socket. Each connection has three reconnect attempts. The count is local to a replica and may change on reconnect. |
| `lab-network` | Use a temporary probe for 300 ms latency, connection reset, CPU throttling and combined latency with throttling. Check the injection result and responses or throttle counters. After each reversal, require three consecutive reads of the designated public thread, each under one second. |
| `lab-overload` | Send 16 concurrent reads to an isolated API with an eight-connection MongoDB pool. Verify health during the batch and the observed delay. Separately check the one-second client deadline under three seconds of backend delay and `503 database_unavailable` after disconnecting the storage proxy. Require three consecutive reads under one second each after recovery. |
| `lab-node` | 16 operations/s for 120 seconds. Restart only the dedicated worker that hosts both an API replica and the MongoDB primary. Check container identity and start time, storage roles, recovery and errors during the interruption. |
| `lab-scale` | 800 operations/s for 150 seconds. Target 60% of requested CPU, with 3–10 API replicas and 2–10 Web replicas. Record both replica counts. Verify more than three API replicas become ready and that the count returns to three after load ends. |

The four workload profiles accept `LAB_RPS` for the base rate (1–5000) and `LAB_SECONDS` for the duration of each stage (1–86400). Step uses multipliers of 1, 2 and 4. Spike uses 1, 4 and 1. Fault exercises have their own fixed parameters. The following command exercises only the first minute of the soak path.

```sh
LAB_RPS=16 LAB_SECONDS=60 mise run app-dev lab-soak
```

**Full endurance acceptance** requires clearing both overrides, keeping power, disk and the same account available, and completing the default eight hours continuously. Check every workload window, renewals, resource samples, final reconciliation and exit status. Report shortened, stitched or interrupted runs separately. The full roadmap also requires separate storage, contract, fault and scaling exercises.

## Run just the contract checks

For claims, signatures, shared clients and shipping recovery, start only the dedicated cluster. These steps use a temporary [storage Pod](../infra/local/lab/contracts.yaml) and need no site deployment, identity provisioning or load session.

```sh
mise run app-dev lab-selftest
mise run app-dev lab-cluster
mise run app-dev lab-contracts
mise run app-dev lab-down
```

The offline self-test simulates a wrong Git source, mismatched revision, timeout, failed test and empty filter. The cluster run exercises real loopback ports and storage.

Before creating the Pod, [lab-contracts](../infra/local/lab/contracts.sh) uses [Cargo metadata](../infra/local/lab/runtime.sh) with `--locked` on [the API manifest](../api/Cargo.toml). It matches the official `ChronoAIProject/chrono-app-runtime` Git URL and full `rev` against the lock and the revision in Cargo’s checkout. It then precompiles the API and the library’s `summer_jobs` example with their respective locks, outside the assertion expiry window. Check `prepare.log` for the version, commit and build output. A missing dependency, changed tracked source or mismatched revision stops the run. Restore the matching manifest and lock or access to that exact revision before retrying.

In the printed `results/contracts.*` directory, check `revision`, `worktree`, the five pairs of `.log` and `.exit` files (`mongo`, `redis`, `authenticated`, `clients`, `summer_jobs`) and the final `exit` after cleanup. Each command must exit zero and report one success with the exact test name, including `application_job_recovery` for shipping. An empty filter can leave the command’s `.exit` at zero while the run fails. Retain failed runs for diagnosis. The lab reuses `.chrono-harness/state/lab-load/cargo` for the shipping build. When removing evidence after review, leave the shared Cargo checkout intact.

In `summer_jobs.log`, follow shipment 42 from HTTP 202 through `Unknown` to `Completed` with its original print receipt. Expect `interrupted pending=1` followed by `shipment=42 labels=1 pending=0`. Check both `ack=failed` records, including `read_failure=true` while running, and the final `backlog=32 effects=32 pending=0`. The local Redis primary uses append-only persistence (AOF) without a replica. CI additionally supplies separate brokers for admission refusal and missing AOF.

## Check release evidence

Start [#81](https://github.com/ChronoAIProject/chrono-orbit/issues/81) with the [#98 candidate](https://github.com/ChronoAIProject/chrono-orbit/actions/runs/53077057496) and [dev landing](https://github.com/ChronoAIProject/chrono-orbit/actions/runs/53077980591). Checks succeeded on both. Both skipped publication and deployment. Production remains unverified. The steps follow the [skill assignments in #1](https://github.com/ChronoAIProject/chrono-orbit/issues/1#issuecomment-8266238795).

1. **verify · Both clients.** Match the UI action, declaration and NyxID discovery by method, path and operation ID. For the same subject, organization, resource and time, compare fields, errors, persisted effects and receipts under allowed, denied, expired and cross-company access. Sample 8b2478b shares the API and Web source trees with 6bba935. Discovery returned 72 of 78 declarations. The six absent operations cover organization permissions (read and write), proxy claim options, service account action grants (read and write) and discussion thread deletion. Inspect the security schemes in [catalog.rs](https://github.com/ChronoAIProject/chrono-orbit/blob/6bba9350553beb56f3dece901bbc66fe6e9cce85/api/src/catalog.rs#L180-L228). Preserve every requirement for personal authorization.
2. **verify · Implementation.** For a charter, trace `Governance.tsx` through `client.ts` or follow `getOrbitGovernance` and `commitOrbitGovernance` to [governance.rs](https://github.com/ChronoAIProject/chrono-orbit/blob/6bba9350553beb56f3dece901bbc66fe6e9cce85/api/src/blueprint/governance.rs#L452-L548). Check the calls and contracts for `charter_terms`, `resolution_ready` and `valid_edition` under `verify.blueprint`. Recompute the tally, check publication and read both sides of the effective time. A rejection must leave the version unchanged. For each function inspect raw proofs, failing counterexamples and actual calls. Separate mocked commands, real database tests and live identity and worker exercises.
3. **ship-change · Revisions.** Check first parent 1e9ff7b, second parent 9df0e4e, test merge f64879b and landing 6bba935. The latter two share tree `7f4b18d7338b68e9ee27ae5a1b6f7abc32aac9b8`. Compare both Actions archive digests, `check.json`, registrations on both sides, 43 changed paths, plans and outputs for all 34 operations. Check images, deployment, serving digests and business receipts separately. Keep #99 at 369c30c separate.
4. **interrogate · Negative controls first.** Evaluate the [original summary predicate](https://github.com/ChronoAIProject/chrono-orbit/blob/6bba9350553beb56f3dece901bbc66fe6e9cce85/.github/workflows/publish.yml#L162-L180) offline. Start with successful `select`, `files`, Web and API jobs, with only spec unselected and skipped. Fail the file check or skip the selected API job. Each makes `jq -e` exit 1. Restore the inputs and separately attach business evidence omitting #36, using a receipt from 1e9ff7b, recording expired authority or supplying only a screenshot. All four exit 0. Line 81 separately rejects a manual candidate that differs from the event commit. The summary leaves all four business gaps unchecked. Keep them open.
5. **ship-change · Custody.** The delivery team keeps redacted inputs, expectations, responses, independent reads, differences and checksums by revision under access control. Check the manifest before tracing operation IDs, functions and job ordinals. Both CI archives expire on 2027-04-01 UTC. Transfer evidence for unresolved issues before expiry. Remove local copies after acceptance, investigation and release of any hold. Keep credentials, private samples and raw environments out of public results.
6. **verify · Rollout and recovery.** On isolated replicas, have the old writer read the latest revision with new fields and make an unrelated change. Check that `market` and `settlements` survive or the write is rejected. Separately test stale revision rejection. The old [storage.rs](https://github.com/ChronoAIProject/chrono-orbit/blob/1e9ff7b7c061df0fedab2c4c49202414262aa88f/api/src/blueprint/storage.rs#L231-L283) replaces whole documents by revision and can discard unknown fields. Repeat for `improvements` and `reports` introduced by #99. Trace original ledger keys, grants, work, runs and external effects in both directions across recovery. Keep single-node replica, offline restore and short two-company samples distinct. Production traffic, the full fault matrix and sustained load at the required scale each need separate evidence.

## Read the evidence

Locate the Git common directory with `git rev-parse --path-format=absolute --git-common-dir`. Under `chrono-app/reliability/`, use the exact directory printed by the current command.

| Scope | Evidence and decision |
| --- | --- |
| [#294 Identity and storage](https://github.com/ChronoAIProject/chrono-app-template/issues/294) | Record identity check status codes and replica counts. `storage_*` holds backups, elections, AOF receipts, duplicate claims and cleanup. `results/contracts.*` contains per-test logs and exit codes. |
| [#295 Workload and reconciliation](https://github.com/ChronoAIProject/chrono-app-template/issues/295) | In `results/<profile>.*`, `revision`, `images.json` and `checksum` identify the build and client. Review `start`, `window`, `stage`, `discussion` and `result` in `results.jsonl` for each stage's plan, outcomes and read-back. Compare with `exit`. |
| [#296 Faults and recovery](https://github.com/ChronoAIProject/chrono-app-template/issues/296) | Align `trigger`, `observed`, `before`, `after`, `load.jsonl` and `timeline`. Network probes also save injection, individual responses, reversal and cleanup. For node restarts, inspect `listeners`, `restart`, `ingress.log`, `router.log`, `election.log` and `recovery.json`. |

The [load client](../infra/local/lab/load/src/main.rs) schedules arrivals against a monotonic clock. It allows 512 operations in flight and checks a 25 ms lateness budget before enqueue and again before sending. Only slot zero in each stage attempts to create a uniquely titled private thread. The mix includes app configuration, health, public threads, the designated fixture, the personal list, anonymous access denial and WebSocket first frames. After each stage, the same account pages through its threads and checks the matching detail for uniqueness, ID, content, ownership and visibility.

- `planned` counts scheduled operations, `sent` counts dispatches and `unsent` is the difference. `completed` counts responses. `good` also checks expected status and content, including the intentional 401. `unknown` means there was no conclusive response. Keep denominators with error rates.
- `good_rps` measures valid operations per second. P50, P95 and P99 use nearest rank across sent operations with durations rounded up to milliseconds. Completed windows are reported at ten-second boundaries within a stage. The stage total includes the final interval and all outstanding results.
- `first_error` gives the first observed route, category and status when available. `first_miss` includes the zero-based `slot` and in-flight count `pending`. `wake_lag_ns`, `prepare_ns`, `queue_ns` and `lag_ns` describe wake-up delay, preparation, queueing and total lateness at the decision. These intervals can overlap. Do not add them.
- Client exit 0 means the workload and applicable reconciliation succeeded, 1 indicates an observed failure and 2 indicates insufficient input or evidence. External commands retain their own errors. A missing final result, an untriggered fault or a short run leaves the corresponding acceptance item open.

## Recover and clean up

Before creating storage, `lab-storage` and `lab-up` check for the MongoDB StatefulSet, the three volume claims and the lab root ConfigMap. If any exists, startup looks for a primary in the existing replica set. All three processes can accept connections while the set has no primary. After an interrupted first start, a failed election or a disk error, preserve the volumes, configuration and keys. Check the original backups and replica set before restoring matching data. Do not delete claims or reinitialize old volumes. Only a first deployment with an unconfigured listener can send an initialization request, once.

1. **Preserve the first failure.** Check the revision, image inputs, running digests and replica readiness. Rebuild changed inputs and repeat deployment and identity checks in order. If the lock is held, a UID changed, certificates differ or identity files are missing, preserve the state and confirm ownership. Restore matching material from the original backup. Do not remove locks, replace recorded UIDs or install new keys over an existing database.
2. **Resolve uncertain writes first.** The client has a 22-second deadline for each request and a separate 22 seconds for read-back. If a reply is lost, look up the stage title under the original account. Never blindly retry a POST. One matching record without a successful receipt still leaves the write unconfirmed. Preserve incomplete imports or interrupted migrations and inspect the fixture marker and affected fields. `lab-seed` counts public fixtures and cannot verify restored derived fields. Once you have confirmed that the original 10,000 synthetic threads still have empty comment arrays, rerun `lab-migration`. It fills any missing counts before repeating the exercise. Compare `preflight`, `fixture`, `migration` and `restored`.
3. **Assess the outage and recovery separately.** The node exercise checks the three full windows ending at 90, 100 and 110 seconds. Each needs at least 144 sends, all valid, and the write must reconcile. Keep the overall exit code and interruption errors. All four nodes share a VM, kernel, memory and physical disk. Their resources cannot be added together. The results establish neither cross-region recovery nor a production throughput ceiling.
4. **Check resource release.** Confirm that the load client and port-forwarding processes exited. Check Pod UIDs for temporary probes, contract services and the restore target, and verify removal of the temporary storage database. Network probes have a 240-second lifetime and the Redis pause expires automatically. Check actual state after any interruption. `lab-down` stops the instance and retains data.
5. **Limit retention.** Share only redacted revisions, isolation identifiers, inputs, counts, fault timelines, recovery and cleanup results. Once acceptance and investigation are complete, verify ownership, locks and remaining users before clearing this run's temporary reports and backups. Load-created private threads remain in the lab database. To retire the lab, stop its dedicated instance and confirm that no worktree depends on it. Retire the associated disk and matching identity material together, keeping sanitized summaries and regression cases.

# 在本机验证应用恢复和容量

[English](reliability-lab.md) · **简体中文** · [产品验收标准](../spec/catalog.zh.md)

## 在已有的隔离环境中使用本机 Codex API Key

这一步只启动本机 NyxBot 的模型服务。只在本人的专用 Docker 引擎和合成工作区使用。先核对已登记的私有服务、端口、服务标识和允许使用模型的本人。服务地址为共享网络内的 `http://localhost:<port>`，不要向宿主发布这个端口。工单身份、业务服务权限和发帖授权各自独立。

在原 `APP_DEV_PORT_BASE` 对应的 `.chrono-harness/state/app-dev/$APP_DEV_PORT_BASE/nyxbot.json` 中只保存以下六项。将示例值换成当前受信配置。镜像使用已核对的本机 NyxAgent 镜像完整 ID，使用过的源码修订是 `8ff25cbdd82ead0607a8f9e9510cb9ebc4e961a8`。只支持 Codex 顶层 `model_provider` 和同名 `[model_providers.…]` 节中的双引号 HTTPS 地址。模型由本机指定，服务地址必须逐字相同。

```json
{"image":"sha256:<本机镜像的64位十六进制ID>","model":"<已核模型>","reasoningEffort":"high","baseUrl":"https://provider.example/","slug":"<已登记的服务标识>","port":8495}
```

`reasoningEffort` 选择模型支持的 `low`、`medium` 或 `high`。已有配置先补入当前实际值。策略变化时先保全运行回执，再按下述停机和启动流程切换。就绪只确认运行策略，模型接受的参数和本次用量须以调用原件另核。

```sh
mise run app-dev model-up
mise run app-dev model-check
```

`model-up` 在首次启动、停止后启动或容器重启后，从 `~/.codex/auth.json` 读取一次 `OPENAI_API_KEY`，通过标准输入送入容器内存。已运行的服务只核对原容器、策略与就绪状态。检查失败时保留原编号和错误，排查后沿用同一入口。检查不会调用模型、发工单或增加权限。实际执行还要核对原工单、经办者、技能、模型回执和独立复核。

服务会话在内存中。重启不会恢复对话。未知结果先按原请求号查证。需要换密钥或停机时，先收妥所有运行回执，再用 `mise run app-dev model-down` 停止并移除已核对的模型容器。项目的 `down` 和 `purge` 也会先停用它。不要把密钥写进上述配置、镜像、环境文件、工单或日志。

## 隔离 Compose 与正式 Guild 首单

本机 Compose 中，Orbit 与身份服务共用的 MongoDB 7 每 10 毫秒提交一批日志。较短的间隔减少连续核权的等待，也可能增加磁盘同步次数。读取交付内容仍逐次核对当前身份、组织和工作区。对照性能时记录本机日志间隔、并发数和原始耗时，分别统计读稿和模型调用。

本机网页按 `APP_DEV_DELIVERY_INTERVAL_MS` 间隔转交查稿、员工服务登记与员工档案的读取请求。首次立即转交，随后同一入口的所有标签页共用队列。按身份服务每秒 10 次的默认额度和一次查稿的多次实时核权，Compose 采用 700 毫秒。预计等待超过 3 秒时返回 429，取消后从队列移除。已发请求仍可能完成。页面不自动重试或缓存稿件。测量从点击到收完稿件的总时间，单列排队影响及所有失败。未设该值时不排队。直接 API 客户端和其他业务请求仍受各自原限额约束。

本机开发环境可在 `$APP_DEV_STATE/team/<组织 UUID>.json` 放无密分工档案，格式见 `web/src/team.ts` 的 `Directory`。只挂载该目录，文件不能放入网站静态资源。访问需要当前公司管理员本人、签发方、组织和图版匹配。部门与员工均用编号关联，岗位说明不授予派工权。服务字典只解释本次授权回执同一连接中的操作编号。独立的读取凭据只记录已核操作、核验时间与有效期，名单与映射版本也须一致。模型标签关联同工作区已核准的经办运行。修改组织图后须重新核对并生成新版本档案。缺少档案时使用可核对的部门名单和员工登记。页面默认显示简单模式，切到详细可查看职责、时间和权限状态。

开发者可在专用本机 Docker 引擎上复建两次。下例适用于 Apple Silicon、Linux 容器和可信的本地开发环境。需要 Docker Compose（支持可选 env_file）、Buildx、openssl 3 以上、jq、curl、lsof、shasum、timeout、Git 和 tar。镜像完整摘要见 [Compose](../infra/local/compose.yaml) 和 [API 构建文件](../infra/local/api.Dockerfile)。NyxID 0.81.0 和 Orbit 共用 MongoDB 7 的不同数据库，Orbit 另用 Redis。Guild 1.0.0 使用自己的 MongoDB 8.0.26 副本集、加密主密钥和只开放 TLS 的 Valkey 8.0.6。正式服务镜像只有 amd64，ARM 主机必须已具备兼容执行能力。Runner 在宿主运行。

```text
合成创办人 -> 本机 NyxID -> Board 会话 -> 组织工作区与私有 stream runtime
                                  |             |
                                  | 两项授权     v
                                  +-------> 官方 Runner -> 本地合成加法
                                                  |
                    工作历史及结果 <--- Guild <--- 提交
```

先按 [官方发行](https://github.com/ChronoAIProject/chrono-guild/releases/tag/v1.0.0) 取得对应平台的 Runner，核对其 SHA256SUMS 后解压。macos-arm64 包的 SHA-256 为 `9377095a4fb7d03d6cb48a4c9113d38e454aef6f61539affcd7763cd64cf953f`。服务和 Runner 版本必须同为 `1.0.0 e9af3b3cdb0a13f0f712f9ae825063ab39544f9d`。在仓库根目录、两个终端使用同一组环境变量。将示例换成专属引擎、七个连续空闲端口和受控程序的绝对路径。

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

端口依次为 NyxID 前端、API A/B/C、Orbit 网页、NyxID 后端、Guild，均只绑定 127.0.0.1。浏览器用 localhost。端口、项目或引擎冲突时停下，改用新的独立范围。项目名来自工作树状态路径的摘要。固定版本模式只取该 Git 提交的应用构建输入，部署脚本取当前工作树。日常开发可省略 APP_DEV_REVISION。仅隔离范围允许本机合成服务经 NyxID 代理访问同一网络命名空间的回环地址。切勿接入不受信任的用户、服务或共享凭据。

`check` 验证两人跨三个副本登录和退出，私有讨论拒绝错误前提并向第二人返回 404，并发 12 的 120 次读取全部成功且 p95 低于 1000 ms。它会停掉 B，验证 HTTP 和 WebSocket 后恢复。单做身份检查用 `mise run app-dev login`。需要网页联调时，`mise run app-dev browser` 写入仅供隔离浏览器上下文导入的 browser.json。关闭上下文后清除文件。不要在该上下文访问其他本机服务。

`guild-up` 首次在本机登记独立的内省、看板与 Runner 客户端和私有服务，等待本次启动的组织目录确认，检查版本、ready 与匿名 401。单查服务用 `mise run app-dev guild-check`。创建失败的 NyxID 请求保留 pending，先核实有无生效。Guild 的拒绝也会按原键重放，保留失败原件并核对[重放规则](https://github.com/ChronoAIProject/chrono-guild/blob/v1.0.0/spec/http.md#repeat-a-request-safely)。`guild-connect` 首次按合成管理员授权创建一个组织、工作区和连接。Runner 客户端自行持有和续签登录，过期或撤权时保留现场，核实原因后再授权。它只允许本地的只读合成加法程序使用流式消息协议，不运行外部模型。

在第二个终端等待第一终端报告 connected 后派工。每次只在收到 Runner 的 `the run ended` 完成消息后读结果。

```sh
mise run app-dev guild-order
mise run app-dev guild-result
```

在第一终端按 Ctrl-C 或给核实过身份的 Runner 发 SIGTERM，等待进程退出。第二终端执行以下步骤，确认无执行记录，再复建。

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

在第一终端用原命令启动 Runner。收到完成消息后在第二终端运行 `mise run app-dev guild-result`。两张单均须只执行一次，同一执行者的历史为 queued → working → completed，运行记录为 submitted，结果为 `ORBIT_LOCAL_SUM=42`。spend_source 未知时用量保持未知。重复订单名只回读原单。命令非零、信号或缺少回执均保留缺口。该路径验证正式 Guild 和合成任务，不证明 Orbit 业务编排、真实费用、生产或 Kubernetes 已验收。

本机材料位于 `.chrono-harness/state/app-dev/$APP_DEV_PORT_BASE`。保留受限访问的 stdout、stderr、退出码、版本、时间线和 guild 目录的三个回执（final、executions、trail）。公开仅摘录镜像摘要、状态、时延、合成结果和去标识化的变化。不要上传登录、环境文件、请求头、数据库、原始 Compose 配置或密钥。停机保留材料用 `mise run app-dev down`。所有参与者完成且 Runner 已退出后，先保全脱敏证据，再用 `mise run app-dev purge` 销毁该隔离项目的容器、卷和状态目录。专属虚拟机由创建者按归属回收。

模板维护者可以在同一候选版本上复现服务中断，检查请求实际得到了什么响应，以及重启后能否读回原来的写入。这里列的是实验步骤和判据。各次运行的结论见[路线图 #293](https://github.com/ChronoAIProject/chrono-app-template/issues/293) 及下方证据索引。

### 复验租约过期、旧提交拒绝和事件补读

为这次演练另选七个连续空闲端口，使用全新的 `APP_DEV_PORT_BASE` 和上面核验过的 Runner。只用合成身份和空工作区。这里由两个受控客户端身份直接调用 [Guild 工作接口](https://github.com/ChronoAIProject/chrono-guild/blob/e9af3b3cdb0a13f0f712f9ae825063ab39544f9d/spec/workers.md)，不要启动普通 Runner。

```sh
mise run app-dev identity
mise run app-dev guild-up
mise run app-dev guild-connect
mise run app-dev guild-recovery
```

1. 首位员工领工后保存游标和停止续租的 UTC 时间。脚本只等一次新的派工事件，最长 100 秒。确认首轮租约已过期，再按工单版本改派。第二位员工持有第 2 代租约时，第 1 代提交必须返回 HTTP 409、`stale_fence` 和 `run_ended=true`。
2. 第二位员工提交 42，立即用相同的 `orbit-lease-submit-second` 和相同请求体重放。核对两份响应、本人读回、两代持有者、唯一成功提交及历史。两次运行的费用均未知。按保存的游标补读过期、改派、领工和提交，核对事件序号、时间、运行和最终版本。
3. 记录命令退出码。保留输出目录内的 `heartbeat-cut`、`checkpoint.json`、`refused.json`、`runs.json`、`history.json`、`recovered.json` 和 `reconciliation.json`。目录含身份信息，对外只给脱敏副本。再次运行只检查服务与已存原件。缺件或超时要按原工单和操作键查证，保留未决状态，不删目录、不换键重发。

在专属实验集群上，先按下文执行到 `lab-guild-connect`，在空工作区执行 `mise run app-dev lab-guild-recovery`。它还会逐个从两个 Guild Pod 读回最终工单。这个演练覆盖客户端停止续租和按游标补读。进程崩溃、事件超出保留期后的快照重建、数据库切主、Orbit 跨服务动作和计费仍需分别验证。

### 在同一隔离项目联调公司

仅改网页且已核对后端兼容时，设置新的完整 `APP_DEV_REVISION` 后执行 `mise run app-dev web-only`。它只复建 Web，保留运行中的 API、身份服务和卷。记录两端实际版本，不能把混合版本计作同版验收。

固定版本在启动网页前核对运行引擎可见的网页、文档和语言文件。若引擎没有挂载宿主目录，首次启动从该提交传入这三项。已有文件不一致时停止，不覆盖旧目录。临时归档在退出时清除。运行中的网页仍使用原只读挂载。

**保护运行中的数据库**　`up` 和 `check` 在构建前读取当前 MongoDB 数据卷的可用空间。曾有一次冷构建在共享引擎上耗尽空间，退出后只余约 3.1 GiB。同盘编译至少留 4 GiB。这是启动前估算，其他写入仍会影响结果。

空间紧张时，给同一条命令设置 `APP_DEV_BUILD_CONTEXT`，值为另一台同架构、独立磁盘的本机 Docker 引擎的上下文名。仅接受可信本地 Unix 套接字。原引擎继续运行公司。编译结束后，运行端按未压缩成品包大小的三倍预检导入空间，再装载镜像。临时包退出时删除。构建失败不会回落到原引擎。若已有磁盘写满错误，先停止产生占用的操作，核对原引擎、项目和卷，在有空间后用原入口恢复并比对公司快照。不要清卷或清理其他工作区的镜像。

默认只有 Board 能向 Guild 证明本人在场。联调开办时只在新建的专属实例按[官方条件](https://github.com/ChronoAIProject/chrono-guild/blob/v1.0.0/spec/security.md#what-proves-that-a-person-is-there)追加 Orbit。先核对候选仅在用户当前请求中使用本人授权码登录，独立回调、PKCE S256、无自动续签、离线使用、代理代办或后台用令牌。即使提供方返回刷新凭据，应用也不得保存或使用它。未证实这些条件时保持默认。

只在该项目受控的 `api.env` 中配置 `ORBIT_GUILD_ORIGIN=http://localhost:8080`，这个地址位于项目网络命名空间内。执行 `APP_DEV_GUILD_PEOPLE=orbit mise run app-dev guild-up` 和 `mise run app-dev up`。首次创建私有服务时入口会登记 Board、Runner 和通过检查的 Orbit 网页客户端。已有服务不会自动追加客户端，需该实例合成管理员在 NyxID 核对并补齐 `developer_app_ids`。入口比对实时客户端、独立回调、授权范围、服务地址与登记，仅将 Board、Orbit 列作人员客户端。再次部署 Guild 时也要明确选择该模式。用网页独立登录，让 Orbit 核对 Guild 返回的主体、`person_present` 和组织归属。代理确认应被拒绝。不得复制 Board 会话。完成后按上文回收整个测试项目。

## 离线恢复与对账

值班人员可以在独占本地 Docker 引擎上复验 [#80](https://github.com/ChronoAIProject/chrono-orbit/issues/80)。源库和空目标库依次创建，都只开放各自容器内的回环地址。演练不接受业务库地址、外部备份或客户输入。每轮新建数据，无需启动 Compose、Kubernetes 或 Runner。

先确认本机上下文、引擎 ID、可用内存、交换空间及数据盘余量。用任务记录的 ID 与 `docker info --format '{{.ID}}'` 核对。预先缓存 [Compose 清单](../infra/local/compose.yaml) 中的 MongoDB 8.0.26、Redis 8.6.2、Guild 1.0.0 和 NyxID 前端 0.81.0 固定镜像。最后一个镜像只运行 curl。正式 Guild 镜像需要 amd64 支持。另从[官方发布](https://github.com/ChronoAIProject/chrono-guild/releases/tag/v1.0.0)取得与 Mongo 镜像架构相同的 Linux 工具包。入口核对归档 SHA-256。演练同时最多为数据库和 Guild 命令分配 448 和 384 MiB，另留出 Docker、匿名卷、宿主和在用服务余量。避免与构建或故障演练重叠。

```sh
unset APP_DEV_PORT_BASE APP_DEV_STATE DOCKER_HOST
export DOCKER_CONTEXT='专属本机上下文'
export RESTORE_ENGINE='任务登记的引擎ID'
export GUILD_MOCK_ARCHIVE='合成工具包绝对路径'
mise run app-dev restore-drill
```

```text
官方合成登录建组织工作区、员工及两张工单 ── 停写 ──> 两库同一静止点的归档和摘要
    | 另存擦除请求、授权撤销、按原键取得的模拟回执和提交记录
    v
新容器空库还原 ── 清单残缺 / 未核销差额 ──> 保持隔离，禁止放流与补发
    | 完整清单、密钥、事件缺口与逐笔对账通过
    v
重建视图和冷缓存 ──> 新旧读者并存、回填中断和续跑 ──> 回退并核对
    | 首次新格式写入
    v
拒绝旧格式回退，保留更正记录，核对后回收本轮资源
```

核对打印目录中的 `revision`、`inputs`、`versions`、`tools` 和 `dumps`。时间按宿主 Unix 秒计。静止点到模拟故障最多 300 秒，故障到离线核对完毕最多 3600 秒，见 `clock.json`。这是一次小样本离线计时。持续时间点恢复能力及真实业务放流时间仍需另测。

1. 按 [Guild 恢复合同](https://github.com/ChronoAIProject/chrono-guild/blob/v1.0.0/docs/operations.md#restore-a-backup)检查 `refused`、`stale.json`、`applied`、`keys`、`absent`、`redacted.json`、`recovered.json` 和 `gap.json`。正式镜像在空目标上只执行维护命令。先验证截断清单被拒，再应用完整清单。确认被擦除者消失、另一张工单保留、事件号跨过失去的游标。对照 `owner.json`、`author.json` 和 `link.json` 检查组织、员工和连接。合成登录由官方 mock 提供，员工不接工，未接真实 NyxID。真实恢复还要隔离旧副本，按工作区重核最新擦除记录、库外主密钥、Valkey 命名空间和备份后新增的运行端及连接。丢失区间的读者须取当前快照。
2. `frozen.json` 应仅列北公司第一笔。对齐授权引用、资产、工单、业务版本、金额与服务回执后，`differences.json` 的三种差异均为空。同键南公司保持不变，`replay.json` 修改数为零。`missing-view.json` 证明目标未继承派生视图，`rebuilt.json` 和 `rebuilt.cache` 记录逐公司重建。演练台账和服务回执是独立合成样本。两库都用 MongoDB 8，未证明 Orbit 的 MongoDB 7、真实财务和外部系统跨库一致性。
3. `partial`、`resume`、`again`、`rollback` 的 JSON 修改数应为 1、1、0、2。首批确认后迁移进程按计划退出 75。检查旧读者与兼容读者对同一业务版本的结果，`irreversible.json` 和 `fixed.json` 应保留第 9 版与第 10 版更正关系。此处是存储格式演练。实际混部须验证两个发布镜像。按 [NyxID 加密合同](https://github.com/ChronoAIProject/NyxID/blob/e8d1253c3f46266a55b720b2ca1ba1793a129096/docs/site/shared/concepts/encryption.md)先验证所有读者支持所用密钥，再启新写。禁止用备份授权替代实时撤权核验，身份、密钥或差额未知时继续隔离。
4. 仅采信 `exit` 为 0 且 `remaining` 为空的整轮结果。工具删除临时归档和本轮匿名卷，保留私有诊断记录。异常中断时核对 `owner`、容器 ID、网络和卷，确认本轮独占且无活动使用方后再回收。复盘和验收结束后清除本轮私有目录，仅交付脱敏摘要。

## 双公司容量校准

[#79](https://github.com/ChronoAIProject/chrono-orbit/issues/79) 的第一步是确认计时和对账能发现漏单。已有 Kubernetes 负载客户端只在每段开始时写一次私有讨论。这里需要反复跨副本核对两个组织各自账本中的同名业务键，故在全新 Compose 项目实测 Orbit 预算。此入口不接收外部 URL、客户数据或现成会话，不启动 Guild、执行器或模型。

1. 先核对专属引擎的身份、CPU、内存、磁盘和宿主交换空间。记录原服务占用。与构建、切换、故障演练错峰。预留空端口段和新的项目目录，确认获准在这个一次性本地 NyxID 创建两个合成用户、组织与客户端。已存在的项目、不同的引擎 ID 或缺少预算代码的提交会被拒绝。
2. 固定含预算和公司绑定的应用提交。每次只跑一组。保留打印的报告目录，核对 `revision`（工具）、`application`（应用）、`plan`、`inputs` 和 `before` 的摘要与运行实例。

```sh
unset DOCKER_HOST APP_DEV_STATE
export DOCKER_CONTEXT='专用本机上下文'
export CAPACITY_ENGINE='已核实的引擎 ID'
export APP_DEV_PORT_BASE='未占用的连续七个端口的首个十进制端口号'
export APP_DEV_REVISION='全长应用提交'
export CAPACITY_PROFILE=unpaced
mise run app-dev capacity-sample
```

默认 `unpaced` 连续发起新轮次。NyxID 0.81.0 的[全局限流默认值](https://github.com/ChronoAIProject/NyxID/blob/e8d1253c3f46266a55b720b2ca1ba1793a129096/backend/src/config.rs#L1519-L1523)是每秒 10 次、[突发上限 30 次](https://github.com/ChronoAIProject/NyxID/blob/e8d1253c3f46266a55b720b2ca1ba1793a129096/backend/src/config.rs#L1189-L1196)。一次业务请求会触发多次身份查询。若成员查询返回 429，保留同一请求的 Orbit 503 和原账本。需要核对低速完整序列时，清理本次项目后另起空卷，选择 `CAPACITY_PROFILE=paced`，每位客户端完成一轮后等两秒再发下一轮。两组结果分别报告，不重发失败请求，不改变限流配置。

```text
两名独立合成管理员 -- 各建一个组织、绑定同名公司、开账 --> 跨公司读应为 404
    | 两个客户端各闭环执行 50 轮，相同键名，分别每笔 1 和 2 个最小货币单位
    v
经 Web 入口预留 --> 回读账本全部原件 --> 核对公司详情
    | 某客户端失败时停止该客户端，保留首错，不再补发
    v
完成 50 轮的客户端在 API A 重放最后一笔，API B 同键异参拒绝 409
    | 无论两项检查是否成功
    v
API C 分别按原计划逐键对账
```

每行 `*.samples` 为客户端、轮次、路由、curl 退出码、HTTP 状态与端到端秒数。每次为新连接，从客户端发起到接收完响应，含入口转发及服务端鉴权。该时延不含初始化、构造和比对、轮间间隔、重放与最终核账。此样本没有模型和客户系统等待。按 `lab/load/src/report.rs` 的最近秩定义复算 `summary`。将秒数转换为整数微秒，排序后取从 1 开始的第 ⌈n × p / 100⌉ 项，向上取整为毫秒。读合并账本和公司详情，写只计原预留。HTTP 错误和传输失败分别记录，保留失败时延。先查 `clients.exit`、`audits.exit`，响应内容不符或计划不足时禁止单凭分位数判定。

核对 `*.replay` 为 true、`*.conflict` 为 409 和 `*.entries` 的连续版本、键、金额和累计预留，`*.audit` 应各有 51 条唯一记录（含开账），最终预留分别是 50 与 100。对照 `begin` 与 `end`，以及 `start`、`during`、`finish` 三份带时间的 Docker 资源快照。总窗口包括轮间间隔。快照不能证明峰值、单笔费用或长期承载能力。退出 0 只表示样本齐全且对账成功。非零退出需核对原始状态，不能忽略超标时延。缺回执时只查原键和该项目私有诊断目录。结束后在同一上下文和端口段核实独占、项目名、容器 ID 与卷，再执行 `mise run app-dev purge`，核实项目资源已消失。交接只留脱敏报告，复盘后删除。

**扩大规模前**先通过 #77 的集群、配额、网络及依赖验收。按同一发布和业务组合另建至少 10 家公司、100 名员工与 10000 份持久记录，固定 2 读 1 写，50 个并发客户端持续 30 分钟。按公司和路由分别保留计划数、到达与完成时刻、积压、失败和各容器资源曲线。读写各核对 p95 ≤ 500 ms、p99 ≤ 1500 ms、非预期失败率 < 0.1%。另记模型、外部等待和完整业务耗时。只把一个租户提高到其基线三倍，核对 HPA 时间线、其余租户持续有完成记录、恢复基线后 10 分钟内清空积压。再完成独立 24 小时跨班次实测，按每笔已确认效果核对漏单、重复、资源峰值、成本和未知项。任一项缺证保持开放。

## 第一次运行

日常开发继续用 `mise run app-dev`、`mise run app-dev check` 和 `mise run app-dev down`。只有显式选择 `lab-` 动作才会进入实验流程。模板更新和正常 API 启动不会创建实验集群、身份或负载。

1. 在 Apple Silicon 的 macOS 上准备 mise、仓库登记的 Rust 1.97.0、Colima、Docker 和 Buildx、OpenSSL 3、jq、curl，以及系统的 lockf、lsof 和 shasum。首次下载工具、依赖和镜像需要网络。
2. 确认有 70 GiB 可用空间，回环端口 `26443` 和 `28443` 空闲。参考主机有 96 GiB 内存。默认虚拟机分配 16 个虚拟 CPU、48 GiB 内存和 60 GiB 数据盘。预留宿主负载程序所需资源，记录同机竞争负载。
3. 在仓库根目录运行下列命令。先提交要验证的代码。构建从当前 Git 提交归档，实验脚本和宿主 Rust 客户端从工作树运行。正式验收时让两者一致。

```sh
mise run app-dev lab-selftest
mise run app-dev lab-up
mise run app-dev lab-steady
```

虚拟机重启时，Kubernetes 可能仍显示上次的 `Ready`。`lab-up` 和 `lab-cluster` 先等待控制节点及三个工作节点各自在同一次容器启动后收到两次租约更新，再检查就绪状态。若 180 秒内没有收齐更新，保留现场并查看节点网络和 k3s 日志。

`lab-selftest` 离线模拟外部命令，检查目标选择、身份材料、网络判据和存储回执。`lab-up` 启动独立集群，构建并导入优化镜像，准备存储、合成讨论、身份服务、应用和自动扩缩，检查两个账号并建立负载会话。`lab-steady` 默认计划 480 次操作。查看它打印的结果目录，核对 `stage`、`discussion` 和最终 `result`。到此只做了一轮短测。

完成所选实验后运行下列命令。它停止此 Colima 实例，保留数据盘和身份材料。

```sh
mise run app-dev lab-down
```

## 在实验集群验证 Guild

要从 Orbit 开办公司，使用包含开办功能的候选，在新实验环境按前述人员客户端条件核对本人登录。在首次执行下方 `lab-guild` 前设置 `export APP_DEV_GUILD_PEOPLE=orbit`，重部署时沿用同一选择。此时入口只接受 `https://app.test:28443/api/auth/nyxid/callback`。三个 API 副本通过集群 Traefik 访问 `https://guild.test:28443`，使用实验根证书。检查同一组织的 Orbit 开办结果、Guild 工作区归属及代理确认拒绝。若只验证 Board 派工就保持默认。已有集群的密钥材料不匹配时停止并保留现场。

从专属空环境执行上文的 `lab-up`，不要复用别人的集群或身份库。新环境使用 NyxID 0.81.0 的独立初始化凭据，旧材料不全时入口会停止。两个终端都设置前文核验过的 `GUILD_RUNNER` 绝对路径，留出 25444、25445 两个本机回环端口。第一终端运行以下命令。

```sh
mise run app-dev lab-guild
mise run app-dev lab-guild-connect
mise run app-dev lab-guild-runner
```

```text
本机 Board 会话 -> guild.test:28443 -> Traefik -> Guild 服务 -> 两个或三个 Pod
宿主 Runner -> 127.0.0.1:25444 -> 临时转发 -------------------> |  |  |
           -> 127.0.0.1:25445 -> 实验 NyxID <--- 校验证书的代理 -+  |  |
独立 MongoDB 8 副本集 <-----------------------------------------+  |
只开放 TLS 的 Valkey 8 <-------------------------------------------+
```

部署前核对同一候选的三个 API 和两个 Web 副本，在工作节点以 UID 65532 执行正式 Guild 版本检查。集群需要支持 amd64。实验命名空间限制请求总量为 15 CPU、36 GiB 内存和 40 GiB 存储。Guild 新增 2 GiB 持久卷。入口用实验 CA 校验主机名，Pod 内代理独立验证 NyxID 证书。就绪探针要求响应体为 ready 且版本正确，HTTP 200 的 degraded 不能接流量。只有 `lab-guild-connect` 和前台 Runner 会临时转发两个端口。

等到 Runner 报告 connected，在第二终端执行 `mise run app-dev lab-guild-order`。收到完成消息后执行 `mise run app-dev lab-guild-result`。它会核对首单唯一提交和结果 42，并从 NyxID Pod 逐个直读 Guild 副本，比对工单全字段。要演练离线，先退出 Runner，再以 `GUILD_ORDER=stopped` 依次执行 `lab-guild-order` 和 `lab-guild-offline`。重新启动原 Runner，完成后按同一变量读结果。再次停掉 Runner 后才能 `lab-down`。

`mise run app-dev lab-guild-check` 可单独回读镜像、就绪状态、64 个后台分片、HPA、配额、匿名 401、允许和拒绝的服务连接。保全打印出的 `guild-readback.*`、两终端退出码和 `guild/` 中的原始工单、运行与历史。目录含敏感材料，公开时仅留脱敏摘要。单节点实测过双 Guild 副本、证书失败摘流和合成执行。四节点同场、从 Orbit 公司业务发起、跨租户隔离及生产恢复仍需各自原件。

## 隔离边界和凭据

```text
宿主 Rust 客户端 -> 127.0.0.1:28443 -> Traefik
    |                                    |-- app.test -> Web / HAProxy -> API
    |                                    |                              |-- chrono_app / MongoDB
    |                                    |                              +-- Redis / 一次性领取
    |                                    +-- nyxid.test -> 实验 NyxID -> nyxid 库
    +-> 计划、响应、私有讨论回读 -> 每段判定
专用 kubeconfig -> 127.0.0.1:26443 -> 控制节点和三个工作节点
```

- 运行锁和状态位于 Git 公共目录下的 `chrono-app/reliability/`，同一仓库的工作树共享它。离线自检免锁。前台 Runner 独占 `runner.lock`，可与只占 `run.lock` 的 Guild 检查、派工和回读并行。其他操作占用两把锁。锁被占用时保留正在执行的任务。日常 Compose 使用独立状态。需要第二人的网页上下文时，用 `APP_DEV_BROWSER_ACCOUNT=second mise run app-dev browser` 生成独立的 `second-browser.json`。
- [集群入口](../infra/local/lab/lab.sh) 校验 k3d 5.9.0、kubectl 1.35.0 的 SHA-256，并核对状态目录归属、专用 Docker 套接字、上下文 `k3d-chrono-app-lab`、命名空间 UID 和 `lab=chrono-app` 标签。Colima 配置、集群和命名空间均名为 `chrono-app-lab`。不切换默认 Docker 或 Kubernetes 上下文，不挂载宿主目录。
- HTTPS 客户端将 `app.test` 和 `nyxid.test` 固定解析到回环地址，只信任实验 CA。API 实验镜像使用 `lab-ca`。无需修改系统钥匙串或 hosts。首次初始化要求实验身份库为空且没有旧材料。仅在新建的隔离服务中创建两个合成账号，禁止导入其他环境的凭据。
- CA 私钥保留在宿主的 `identity/`。站点证书有效期 7 天。运行 `lab-identity` 更换站点证书后，再运行 `lab-identity-check` 和 `lab-session`。会话更新要求同一账号和新 Cookie。不要打印或上传 `session.json`、私钥、账号文件、环境配置、kubeconfig、数据库备份或原始日志。

## 按变更选择实验

下表每个动作都接在 `mise run app-dev` 后面，逐个执行。恢复中断的部署时，按第一张表的顺序，从受影响的步骤继续。单独构建不会更新正在运行的副本。

| 动作 | 需要核对的结果 |
| --- | --- |
| `lab-cluster` | 一个控制节点和三个工作节点就绪，指标服务可用，命名空间归属正确。 |
| `lab-build` | 从固定提交构建 API 和 Web，导入专用集群，保存 `images.json` 中的提交、镜像标签和配置摘要。 |
| `lab-storage` | MongoDB 三成员副本集和 Redis、Sentinel 及写入路由可用。 |
| `lab-seed` | 在 `chrono_app.discussionThreads` 中准备 10,000 条带 `labFixture=threads-v1` 的合成公开讨论。已有完整样本时复用，部分导入时保留现场。最新记录为 `Lab thread 10000`，ID 为 `000000000000000000002710`。 |
| `lab-identity` | 核对已有密钥或初始化新身份，部署本地 NyxID、应用、入口和扩缩控制器。 |
| `lab-identity-check` | 错误 CA 和域名被拒。账号一创建私有讨论，各就绪 API 副本均能读回原结果，账号二收到 404。删除返回 204，账号一登出后账号二仍有效。 |
| `lab-session` | 为第二个合成账号生成负载会话。 |

| 动作 | 输入和验收点 |
| --- | --- |
| `lab-contracts` | 临时 Pod 内的独立 MongoDB 和无副本 Redis 通过回环端口转发供契约用例使用。逐项检查单次领取、缺少副本落盘确认、签名、Summer 客户端共享、发货标签受理、消费者中断、打印凭证恢复、在途 ACK 失败、阻塞读失败和 32 条积压的最终对账。每个筛选出的测试必须实际运行。 |
| `lab-storage-check` | 写入一笔带唯一索引的多数派日志确认记录。MongoDB 换主后回读，并把备份还原到空实例复核记录和索引。Redis 在 2 秒内确认本机和至少一个副本的 AOF 落盘，暂停旧主 20 秒后验证角色互换及同键重复领取被拒。 |
| `lab-steady` | 每秒 16 次，30 秒。检查完整业务组合和写入回执。 |
| `lab-step` | 每秒 32、64、128 次，各 30 秒。对照每段实发、有效吞吐与尾延迟。 |
| `lab-spike` | 每秒 64、256、64 次，各 20 秒。核对峰值和回落后的错误与漏发。 |
| `lab-soak` | 每秒 16 次，连续 28,800 秒，默认共 460,800 次。每 5 分钟采集资源并更新原账号会话。 |
| `lab-fault`、`lab-rollout` | 每秒 32 次，60 秒。首个正常窗口后分别替换一个 API Pod 或滚动全部 API，核对旧 UID 退出和新副本就绪。 |
| `lab-migration` | 每秒 32 次，60 秒。只在隔离库的 10,000 条合成空评论讨论上移除派生字段 `commentCount`。替换一个 API Pod 后，由实验脚本按评论数组长度回填，并确认全部恢复为 0。生产 API 启动时不执行此改写。 |
| `lab-websocket` | 12 个订阅，120 秒。所有订阅就绪后滚动 API。逐连接核对重启关闭码 1012、重新连接和有效的当前连接数快照。每条连接最多尝试重连 3 次。连接数属于当前副本，重连后可以变化。 |
| `lab-network` | 临时探针依次施加 300 毫秒延迟、连接重置、CPU 限流、限流与延迟组合。核对注入输出、响应或限流计数。每次撤销后连续三次各在 1 秒内读回指定公开记录。 |
| `lab-overload` | 隔离 API 的 MongoDB 池上限为 8。向该副本并发发送 16 个读请求，核对在途健康请求及延迟。再分别验证 3 秒后端延迟下的 1 秒客户端截止和断开存储代理后的 `503 database_unavailable`。恢复后连续三次各在 1 秒内回读。 |
| `lab-node` | 每秒 16 次，120 秒。只重启同时承载 API 和 MongoDB 主节点的专用工作节点。核对容器身份和启动时间、存储角色、业务恢复和中断期间错误。 |
| `lab-scale` | 每秒 800 次，150 秒。控制器目标为 CPU 请求量的 60%，API 3–10 个副本，Web 2–10 个副本。记录两者的副本变化，验证 API 就绪数超过 3，停止负载后恢复为 3。 |

四种负载支持 `LAB_RPS` 和 `LAB_SECONDS`。前者是每秒基础速率（1–5000），后者是每段秒数（1–86400）。阶梯按基础速率的 1、2、4 倍运行，尖峰按 1、4、1 倍运行。固定故障动作有各自的参数。以下命令只演练耐久路径的首分钟。

```sh
LAB_RPS=16 LAB_SECONDS=60 mise run app-dev lab-soak
```

**完整耐久验收**要清除这两个覆盖值，确保供电、磁盘和同一账号会话可持续使用，连续跑完默认 8 小时。检查每个负载窗口、会话更新、资源样本、最终对账和退出码。缩短、拼接或中断的运行单独记录。完整路线图还要求分别验证表中的存储、契约、故障和扩缩动作。

## 只验证契约

单独复验领取、签名、客户端共享和发货恢复时，只需启动专属集群。以下步骤使用[临时存储 Pod](../infra/local/lab/contracts.yaml)，无需部署站点、创建身份或建立负载会话。

```sh
mise run app-dev lab-selftest
mise run app-dev lab-cluster
mise run app-dev lab-contracts
mise run app-dev lab-down
```

离线自检模拟 Git 来源错误、检出版本不符、超时、测试失败和筛选为空。集群实验使用实际的回环端口与存储。

创建 Pod 前，[lab-contracts](../infra/local/lab/contracts.sh) 对 [API 清单](../api/Cargo.toml) 运行 [cargo metadata --locked](../infra/local/lab/runtime.sh)，核对官方仓 `ChronoAIProject/chrono-app-runtime` 的 Git 地址、完整 `rev`、锁文件和 Cargo 检出提交。API 和库仓的 `summer_jobs` 示例使用各自的锁文件预编译，编译时间不占用断言有效期。在 `prepare.log` 核对版本、提交和编译输出。遇到依赖缺失、已跟踪的源码被修改或版本不符时，实验会停止。恢复配套的清单和锁文件或重新取得指定提交后再试。

在命令打印的 `results/contracts.*` 目录核对 `revision`、`worktree`、`mongo`、`redis`、`authenticated`、`clients` 和 `summer_jobs` 五组 `.log` 与 `.exit`，以及清理后的总退出码 `exit`。每项命令都要退出 0，且指定名称的测试恰好成功一次。发货用例名为 `application_job_recovery`。筛选为空时命令的 `.exit` 可能为 0，整轮实验仍会失败。失败时保留现场。发货编译复用 `.chrono-harness/state/lab-load/cargo`。验收和复盘后清理实验记录时，保留 Cargo 共享的依赖源码。

在 `summer_jobs.log` 中沿发货单 42 的 HTTP 202 回执读到 `Unknown`，再核对恢复后的 `Completed` 和原打印凭据。中断时有 `interrupted pending=1`，接管后应有 `shipment=42 labels=1 pending=0`。检查两条 `ack=failed` 记录，运行中一条还应有 `read_failure=true`。最后核对 `backlog=32 effects=32 pending=0`。本地 Redis 主节点开启追加日志（AOF），没有副本。CI 另提供拒绝写入和未开启 AOF 的两个独立实例。

## 核对发布证据

[#81](https://github.com/ChronoAIProject/chrono-orbit/issues/81) 的复验起点是 [#98 候选](https://github.com/ChronoAIProject/chrono-orbit/actions/runs/53077057496) 与 [dev 落地](https://github.com/ChronoAIProject/chrono-orbit/actions/runs/53077980591)。两次检查成功，发布和部署均跳过。没有生产验收结论。以下顺序对应 [#1 技能登记](https://github.com/ChronoAIProject/chrono-orbit/issues/1#issuecomment-8266238795) 中的六项。

1. **verify · 双端。** 按方法、路径和操作 ID 对照网页动作、原始声明与 NyxID 实际发现结果。用同一主体、组织、资源和时间分别核对允许、拒绝、过期和跨公司时的字段、错误、落库效果和原键回执。8b2478b 的 API 和 Web 源码树与 6bba935 相同。该样本声明 78 项，发现 72 项。组织权限读写、代理声明选项、服务账号动作授权读写、删除讨论主题共六项未发现。按 [catalog.rs](https://github.com/ChronoAIProject/chrono-orbit/blob/6bba9350553beb56f3dece901bbc66fe6e9cce85/api/src/catalog.rs#L180-L228) 核实安全方案，不能据此放宽本人要求。
2. **verify · 实现。** 例如章程从网页 `Governance.tsx` 经 `client.ts` 或 `getOrbitGovernance`、`commitOrbitGovernance` 到 [governance.rs](https://github.com/ChronoAIProject/chrono-orbit/blob/6bba9350553beb56f3dece901bbc66fe6e9cce85/api/src/blueprint/governance.rs#L452-L548)。对照 `charter_terms`、`resolution_ready`、`valid_edition` 在 `verify.blueprint` 下的契约与调用。核对计票、发布时间、生效前后读回及拒绝时没有新增版本。逐函数看原始证明、错误实现的失败结果和实际调用。单列外部命令模拟、真实数据库与正式身份及执行器联调。
3. **ship-change · 版本。** 核对第一父 1e9ff7b、第二父 9df0e4e、临时合并 f64879b 与落地 6bba935。后两者树均为 `7f4b18d7338b68e9ee27ae5a1b6f7abc32aac9b8`。在两次 Actions 归档对照摘要、`check.json`、两端登记、43 个变更路径、计划及 34 个操作的结果和输出。另核镜像、部署、实际服务摘要和业务回执。#99 的 369c30c 单列。
4. **interrogate · 先验拒绝。** 离线复算[原汇总表达式](https://github.com/ChronoAIProject/chrono-orbit/blob/6bba9350553beb56f3dece901bbc66fe6e9cce85/.github/workflows/publish.yml#L162-L180)。对 `select`、`files`、Web、API 成功且仅 spec 未选并跳过的输入，分别将文件检查改成失败、API 改成跳过，`jq -e` 都退出 1。恢复输入后分别附上遗漏 #36、回执版本为 1e9ff7b、授权失效、只有截图的业务证据，四次都退出 0。第 81 行另拒绝手动候选与事件提交不符。汇总没有检查上述四类业务证据，任一缺口都应保留未验。
5. **ship-change · 保全。** 交付方按版本在受控目录保留脱敏输入、预期、响应、独立回读、差异和摘要清单。先校验清单，再沿操作 ID、函数与作业序号追到原件。两次 CI 归档于 2027-04-01 UTC 到期，有未决项时提前移交必要原件。验收与复盘完成且保全解除后清理。公仓不放身份、私有样本或原始环境。
6. **verify · 跨版本与恢复。** 用隔离副本让旧写者读取含新字段的最新版本，再写无关变更，核对 `market` 和 `settlements` 完整保留或写入被拒。另测陈旧版本被拒。旧 [storage.rs](https://github.com/ChronoAIProject/chrono-orbit/blob/1e9ff7b7c061df0fedab2c4c49202414262aa88f/api/src/blueprint/storage.rs#L231-L283) 按修订号替换整份文档，读新写旧可能抹掉未知字段。#99 增加的 `improvements` 和 `reports` 也需核对。保留故障前后原键账务、授权、工单、运行和外部效果的双向对账。单节点多副本、离线恢复及双公司短测各自只支持对应结论。生产放流、完整故障矩阵与规定规模的持续负载分别取证。

## 读懂结果

用 `git rev-parse --path-format=absolute --git-common-dir` 定位 Git 公共目录。进入其下的 `chrono-app/reliability/`，以命令打印的本次目录为准。

| 对应事项 | 原件与判据 |
| --- | --- |
| [#294 身份和存储](https://github.com/ChronoAIProject/chrono-app-template/issues/294) | 记录身份检查的状态码及副本数。`storage_*` 含备份、选主、AOF、重复领取和清理结果。`results/contracts.*` 含各测试的日志及退出码。 |
| [#295 负载与对账](https://github.com/ChronoAIProject/chrono-app-template/issues/295) | `results/<模式>.*` 中的 `revision`、`images.json`、`checksum` 标识构建和客户端。按 `results.jsonl` 的 `start`、`window`、`stage`、`discussion`、`result` 核对每段计划、执行和回读，再对照 `exit`。 |
| [#296 故障和恢复](https://github.com/ChronoAIProject/chrono-app-template/issues/296) | 对齐 `trigger`、`observed`、`before`、`after`、`load.jsonl` 和 `timeline`。网络探针另存注入、逐次响应、撤销与清理结果。节点演练还要检查 `listeners`、`restart`、`ingress.log`、`router.log`、`election.log` 和 `recovery.json`。 |

[负载客户端](../infra/local/lab/load/src/main.rs) 按单调时钟安排到达，最多 512 项在途，入队前和实际发送前都检查 25 毫秒迟到预算。每段仅第一个时隙尝试创建一条唯一标题的私有讨论。后续组合覆盖公开配置、健康、讨论列表、指定种子、个人列表、未登录访问被拒和 WebSocket 首帧。每段结束用同一账号翻页查找标题并读取详情，核对唯一记录、ID、内容、归属和可见性。

- `planned` 为计划量，`sent` 为实发量，`unsent` 为差额。`completed` 统计收到响应的操作，`good` 还要求状态和内容符合预期，包括规定的 401。`unknown` 表示未获得可判定响应。报告错误率时保留相应分母。
- `good_rps` 为每秒有效操作数。P50、P95、P99 对实发操作按毫秒向上取整后取最近秩。每 10 秒报告阶段内已完成的窗口，阶段汇总另计最后一段和所有在途结果。
- `first_error` 记录首个错误的路由、类别和可用状态码。`first_miss` 给出从 0 开始的 `slot` 和在途量 `pending`。`wake_lag_ns`、`prepare_ns`、`queue_ns`、`lag_ns` 分别记录唤醒迟到、准备耗时、排队和判定漏发时的总迟到。区间可能重叠，不能相加。
- 客户端退出 0 表示该次请求及适用对账成功，1 表示已观察到错误，2 表示输入或证据不足。外部命令保留自身错误。缺少末尾结果、故障未触发或短跑均不能替代完整验收。

## 失败后恢复和清理

恢复 MongoDB 时，`lab-storage` 和 `lab-up` 会在创建资源前检查 mongo 工作负载、三个数据卷声明和实验根证书的配置。只要其中一项已存在，就沿用原副本集查找主节点。三个进程都能接通也可能没有主节点。首次启动被中断、选主失败或卷报错时，保留原卷、配置和密钥，核对原始备份及副本集状态，再恢复配套数据。不要删除声明或重新初始化旧卷。只有首次创建且直接连接确认尚未配置时才发出一次初始化请求。

1. **保留首个失败。** 核对提交、镜像输入、运行中镜像摘要和副本就绪状态。若构建输入变了，重新构建并按顺序部署和验身份。遇到锁冲突、UID 变化、证书不匹配或身份材料缺失时保留现有状态，核实原归属并从配套备份恢复。不要删锁、改 UID 或用新密钥覆盖原库。
2. **先核对写入。** 客户端的请求及独立回读各有 22 秒期限。响应丢失时，按原账号和阶段标题回读，禁止盲目重发 POST。即使找到一条匹配记录，缺少成功回执仍属未确认。部分导入或回填中断时保留受影响记录，按合成标记和字段检查缺口。`lab-seed` 只核对公开样本数，无法证明派生字段已恢复。确认仍是原来的 10,000 条合成空评论记录后，重新运行 `lab-migration`。它会先补齐中断时缺失的计数，再执行整轮演练。对照 `preflight`、`fixture`、`migration` 和 `restored`。
3. **分开判断中断和恢复。** 节点演练检查结束于第 90、100、110 秒的三个完整窗口，每窗实发至少 144 次且全部有效，并要求写入回读一致。同时保留整轮退出码及中断期错误。四个节点共享一台虚拟机、内核、内存和物理磁盘，容量不能相加。这些数据不能证明跨机房容灾或线上吞吐上限。
4. **核对回收。** 确认负载客户端和转发进程退出。按 Pod UID 检查临时探针、契约和空库恢复实例是否清理，确认临时存储库已删除。网络探针有 240 秒生存上限，Redis 暂停会自动解除。中断后仍要核对实际状态。停止用 `lab-down`，不要把它当成数据擦除操作。
5. **控制留存。** 只共享脱敏的版本、隔离标识、输入、计数、故障时间线、恢复和清理结果。验收及复盘完成后，核对归属、锁和使用方，再清理本次临时报告和备份。负载生成的私有讨论会留在实验库。完整退役时先停止专用实例，确认所有工作树均不再依赖它，按同一实验的范围处理数据盘及匹配的身份材料，保留脱敏摘要和回归用例。

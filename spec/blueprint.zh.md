# 公司蓝图与合成预演

公司管理员在 `/{locale}/blueprint?organization=<UUID>` 打开已绑定的公司。管理者能在服务运行时新增对象、字段、关系、状态和视图，校对草稿后发布。最小反例是把终态从“交付”改成“归档”，让旧简报也意外归档。为此，实例始终引用创建时的发布版。

```text
浏览器会话 ──┐
             ├── 选定组织 UUID ──> 公司模块核实可信签发方、个人、当前管理员和绑定
NyxID 代理 ──┘                              ├── 未知、过期或无权 ──> 拒绝
                                           └── 允许 ──> 蓝图 API
                       ┌── 读取 ──> 已发布定义 + 版本记录 + 实例 ──> 当前版视图
                       ├── 预演 ──> 定义 + 合成样例 ──> 缺口、模拟路径、成本
                       └── 命令 ──> 原键查证 ──> 版本和约束检查
                                        ├── 不合法 ──> 字段位置、不写入
                                        └── 合法 ──> MongoDB 条件写入版本和回执
                                                         └── 响应丢失 ──> 原键回查
```

## 操作和数据

Summer 提供已有 App 和 Store。Axum 路由和两份 OpenAPI 文档共用同一个蓝图模块。浏览器用当前会话和预期账号，代理请求要有匹配的个人身份和 `account:read` 委托。每次都调用 `companies::authorize(Manage)`，只有该公司的管理员能读写整个定义及实例。没有字段级分享。选中组织和客户端传值本身不授予权限。

以下相对路径基于 `/api/v1/companies/{organization}/blueprint`。

| 方法与路径 | 输入 | 可观察结果 |
| --- | --- | --- |
| GET 根路径 | 选定的组织 | 单次读取持久文档，返回 revision、published、versions、instances 和即时生成的 views。只返回业务数据，省略操作指纹 |
| POST 根路径 | Idempotency-Key、expectedRevision 和 change | draft 或 import 新建草稿，publish 发布最新草稿，installWork 整包发布定义和引用的流程，create 录入当前发布版，advance 让实例按原版转移。回执给出 revision、version 和可选 instance |
| GET /operations/{key} | 原作者、原组织和原键 | 返回已确认的原回执。404 表示未能读到回执，不能据此认定未提交 |
| GET /plans/{id} | 发起管理员、原组织和请求修订号 | 返回需求、模板摘要、领取状态和草稿版本。代理用新断言直接读，浏览器可加 `?wait=true` 等待一次 |
| POST /preview | definition、sample、模拟资源和 stepLimit | completed、rejected 或 timeout，带确定的状态序列及问题位置。不生成正式命令 |

同一公司的一份 BSON 文档以签发方与组织 UUID 为联合主键。首次写入创建文档，之后按 revision 比较并替换。写入要求多数确认及日志落盘，读取要求多数确认。相同作者、键、规范化命令可重复取得原回执。复用原键更改命令或基于过期修订写入返回 409。竞争失败后按原键复查，传输中断又查不到回执时保留未知，返回 503。网页只在会话存储中保留未决键，原请求留在内存。刷新后若未查到回执，须以原键和原命令核对，不能换键盲发。

定义的内部实体按命名空间和局部键标识。单独导出定义时仅包含 definition。导入在目标公司分配新命名空间，关系和字段继续引用同一组局部键。来源、作者、运行实例、历史、操作和凭据均不属于导入结构。拒绝夹带未知字段。自由文本标签需要导出人核对，不会自动判断文本中是否有人为粘贴的私人信息。每次新建草稿记录手工或导入来源及实际修改人，发布记录草稿修订和发布人。网页可以对比选定版本与当前发布版的 JSON 路径。

### 迁移已发布的工作流程

管理员可以用这两份独立的工作包检查公司之间的差异。文件以两家本地公司的发布版为基础，运营包另指定了相邻两次读数的计量口径列。程序启动时不加载这些文件。改动文件不会改写原公司的发布版。

| 工作包 | 业务对象 | 交接顺序 | 本公司另行配置 |
| --- | --- | --- | --- |
| [内容运营](examples/operations.work.json) | 12 种，包括来源、快照、稿件、时段、岗位手册和交接记录 | 运营素材 → 选题研判 → 内部内容草稿 | 岗位 p0、研判与起草技能、实际人员、手册内容、来源服务 |
| [独立咨询](examples/consulting.work.json) | 3 种 | 咨询委托 → 问题诊断 → 内部咨询备忘 | 岗位 p1、诊断与方案比较技能、实际人员 |

在目标公司的「定义」页选择「导入定义或工作包」。先看「交接预览」，展开「编辑工作包（JSON）」可修改目标、字段、技能版本和交付条件。需要保留现有公司时，取消预览。仅在空公司点「导入并发布全部流程」。发布后先检查两条交接和各自的四个输入字段，再按新公司的部门、人员和权限办理接入。两个包的第二步都要求第一步的已审产物。手工录入同类型记录不能取得第二步的工作资格。

两个包只带可迁移的结构。内容运营包中的复盘、互动建议和排期提供记录及约束。导入后没有生产样本、实验结果或已批准的发送请求，也不会自动发起采集、派工或发布。

同一份定义可以声明多次交接。仅携带定义时，目标公司还得另行建立执行图。网页的「导出已发布工作包」取当前发布的定义和它引用的各流程最新发布图。未发布的编辑、无关流程和历史版本不随包迁移。当前图不适用时不回退到旧版。

| 位置 | 输入与用途 |
| --- | --- |
| `change.kind` | `installWork`。沿用 `commitOrbitBlueprint` 的管理员鉴权、当前修订和请求号 |
| `change.package.format` | 只接受 `orbit.work/1`。整个请求上限为 128 KiB |
| `change.package.definition` | 复用 Definition。roles 声明岗位，objects、edges、views 描述数据、关系和获准读取的列。handoffs 逐项指定 workflow、role、view、按序的 fields、output、skill 和 skillVersion。fromWorkflow 指向本包内产生对应输入类型的已审工作，引用必须有起点 |
| `change.package.workflows` | 1 至 64 张 FlowGraph，局部键与交接一一对应。每张图仅允许手动入口、空表单、同岗位的单步工单和直接结束的成功或失败分支。保留目标、验收文字和限额。不得携带实际父单及前置工单 |

```text
选择文件 -> 本页预览输入、岗位、技能、产出 -> 管理员明确发布
  +-- 版本、引用、字段或执行图无效 -> 显示问题位置，保留原数据
  +-- 已有定义、流程、实例、运行或日程 -> 拒绝覆盖
  +-- 校验通过 -> 分配新命名空间 -> 将全部版本和一份回执同时写入
                 +-- 响应丢失 -> 原账号、原公司、原请求号查回
                 +-- 开始新工作 -> 读取目标公司发布版 -> 另核员工、技能和服务权限
```

一个工作包在写入前依次生成定义草稿、每张图的草稿和发布版、定义发布版。空白修订 0 加两张图时，流程发布版为 3 和 5，定义发布版为 6。客户端应读回当前版本号，不能把原公司的数字带入新单。网页预览只做结构和引用检查，服务端复用原定义与流程校验。原键重放仅返回原回执，同键异参或竞争写入冲突时保留先提交的版本。导入不会创建运行、授予权限、安装技能或发送服务请求。此格式不含组织、服务绑定、指标公式或历史记录。发布前须核对自由文本中的非公开信息。

### 字段类型

| 字段 | 允许和拒绝条件 |
| --- | --- |
| text | 输入非空，UTF-8 不超过 2000 字节 |
| money | 币种为声明的三个大写字母，minor 为规范十进制 i128 字符串，拒绝浮点数、错币种和多余字段 |
| dateTime | 含时区的 RFC 3339，保留原偏移量，拒绝缺时区和无效日期 |
| choice / localized | 枚举只能取声明值。多语言须恰好提供全部声明语言的非空译文 |
| reference / 关系 | 在本公司当前发布版中核对目标类型和实例，拒绝失效、跨版本、跨公司、重复或超出基数的关系 |
| attachment | 仅内联 UTF-8 text/plain，按字节检查声明上限，最多 32768 字节，拒绝 NUL、链接或其他媒体类型 |

对象、关系和视图分别上限 32、64、32。单一对象最多 32 个字段、32 个状态、64 条转移。每个状态在结构上须可达终态。未知脚本、重复标识和悬空引用返回 422 与 JSON 指针。定义和实例的约束指针相对编辑框内容，序列化结构错误按请求正文定位。单请求上限 128 KiB，单公司文档上限 8 MiB，满额拒绝新写入，历史不会自动清除。每次写入重编码整个公司文档，容量、写放大与并发吞吐仍需在实际规模验证。回退应用时保留集合，用兼容版本读回文档和原键，不删除版本和历史。

转移的 `when` 可选 `always`、`fieldPresent` 或 `allOf`。下面的条件要求有摘要，且分类符合两个选项中的一个。

```json
{"kind":"allOf","rules":[
  {"kind":"fieldPresent","field":"summary"},
  {"kind":"choiceIn","field":"category","options":["complete","verified"]}
]}
```

`allOf.rules` 包含 1 至 32 项，同一字段只出现一次，不能嵌套。所有字段必须属于当前对象。`choiceIn` 的选项必须是该单选字段已声明的非空、无重复子集。实例必须存有该字段，按选项标识精确匹配。预演和正式提交使用同一判定。记录按创建时的版本继续处理。工作台仅在视图能提供全部条件字段时显示具体要求。转移只改变记录状态，不能授予权限、证明员工领工或替代本人批准。首次保存含新条件的草稿之前，所有读写端须已支持该结构。旧读者无法解码新条件。

如果后续工作要求原件仍有效，可以在 `allOf.rules` 中写入 `{"kind":"referenceStateIn","field":"basis","states":["verified"]}`。这里的 `basis` 必须是当前对象的引用字段，`states` 只能选目标对象声明过的状态，至少一项且不能重复。提交时按引用编号在同一公司、同一发布版本内核对目标记录的类型和当前状态。目标缺失、重号、迁移暂停或状态不符，转移均不生效。工作台另要求目标能从唯一可见投影核实。单条预演不能补造引用目标。

默认只核对直接引用。例如甲引用乙，乙曾依赖丙的状态进入「可用」。丙后来撤回时，乙的历史仍记载「可用」。若甲要求乙当时的条件仍成立，在甲的 `referenceStateIn` 中增加 `"recheckEntry":true`。平台按乙最后一条状态记录找回该版本的转移，核对上一步、动作、到达状态，并用当前数据重算该转移的条件。丙已撤回、乙缺少转移历史、原转移无法匹配或要求继续递归复核时，甲均不得通过。工作台只能用乙的可见列解释条件。核对不重新执行转移、不改历史，也不授予或撤回外部权限。

## 由本机 Codex 生成合成草稿

创办人在“模板规划”用 `input` 提供自定义字段与文字需求。模板取选中版本，对话还要说明本次修改。确认需求、原定义和对象名称均为合成内容后提交。浏览器和代理都可以发起。组织与用户只交给 Orbit 验权。模型看到需求、原定义和对象标签，不接收实例、作者、领取标识、账号或登录头。合成声明由操作者负责，系统不能判定任意自由文本是否真的没有个人信息。

```text
网页或个人代理 ── requestPlan ──> 公司蓝图 ── 返回请求修订号
                                   │
本机执行人 ── 个人 Orbit 登录头 ──> 读取并 claimPlan，只有发起人可领取
     │                             └── 已领取、已换版或失权 ──> 拒绝
     └── 合成输入 ──> 本机 codex exec ──> 结构化提案、模型与用量
                                          │
         completePlan <───────────────────┘
             ├── 定义或样例无效 ──> 拒绝，原发布版和实例不变
             └── 通过 ──> 版本化草稿 ──> 两端可查，网页显示差异
                                └── 调整、预演 ──> 管理员确认后 publish
```

在仓库根目录使用已登录的 Codex CLI、本机 Orbit 地址和受控的个人请求头文件。设置 `ORBIT_ORIGIN` 为明确的 `http://localhost:端口` 或 `http://127.0.0.1:端口`，`ORBIT_HEADER_FILE` 指向私有目录中的个人浏览器会话请求头文件。不要把文件放进仓库或镜像。执行端需要 sh、curl、jq、uuidgen 和 shasum。按页面显示的组织和请求号单次执行。

```sh
sh infra/local/blueprint-plan.sh --job "$organization" "$request_id"
```

执行端只将该头文件交给本机 Orbit 请求。模型凭据由本机 Codex 自行使用。默认请求 `gpt-6.2-sol`，可以用 `ORBIT_CODEX_MODEL` 选择本机账户可用的模型。无工具、只读、临时会话，没有长驻管理员。输出为可编辑定义 `definition`、编码一条样例记录的字符串 `sampleJson` 和假设数组 `assumptions`。岗位声明不创建账号或授予权限。假设逐条沿父版本查明来自模型还是人工修订。用量是执行人提交的 CLI 报告，服务端验证形状和一次完成、零工具的约束，不为模型来源或账单背书。

发起、领取和交稿均经根路径 POST、预期修订与原键去重。领取键绑定发起人和本次本机执行。正常结束自动读回并核对草稿，输出版本和用量，退出 0。参数或本地身份不符退出 2。进程中断后再次运行原命令，若交稿已完成则直接读回，若模型已被调用而结果不确定则退出 3，不会再次派发。其他非零退出保留原件。网络错误后只允许用原键和原正文恢复。若期间已有新版本则保留原稿，检查新版本后重新决定。留存位置为本树忽略的 `.chrono-harness/state/blueprint/requests/`，不要发布该目录。

`--synthetic FILE` 支持仅含合成需求的离线 PlanWork 输入，返回本机原件目录。若先生成后联调，可将该目录最后一段 64 位摘要作为 `ORBIT_PLAN_RESUME` 交给同一执行端，仅在需求、原提案和对象标签完全相等时续交。不要改写旧输出去适配另一份需求。

网页版提交后，服务端用 MongoDB 副本集的变更流等待一次，最多 90 秒。等待期间原浏览器会话在本地注销或授权到期，即使没有交稿也返回 401，未决请求保留。交稿或超时后再次检查账号和当前角色。无副本集或等待结束后，可由原发起人重新验权并按原号读取。刷新后只列本人的未决请求。NyxID 的签名断言为一次性，代理调用方直接 GET 读取同一结果。每次生成都会写入一个未发布版本。直接修改提案用 `revisePlan`，调整其他定义用 `edit`。保留原规划稿、上版、生成者、修改人和原约束。生成对象的步骤通过提案修改，避免名称与实际状态机不一致。

## 预演的范围

预演沿定义顺序取第一条满足条件的转移，抵达终态即完成，步数上限在 1 至 64 之间。没有可用转移时返回拒绝。预估支出和预算共用样例约定的最小单位，范围为 0 到 9007199254740991。未知成本保留 null 并提示，拒绝预算不足、无人验收、资质缺失或请求权限超过模拟授权的方案。解释器只接收定义和单个样例，没有正式实例、凭据、存储或外部服务句柄。含外部引用的样例报告缺失模拟目标。外层真实验权仍要读取身份和公司绑定。预演结果不产生发布授权。

## 对照验收

| 条件 | 采用方法 | 证据与限制 |
| --- | --- | --- |
| #16 第 1 项 | prd-development、app-frameworks、openchrono:architect | `api/tests/blueprint.rs` 两连接动态新增对象与两种关系，核对必填、终态、聚合、集合和索引。部署构建摘要需在目标环境复核 |
| #16 第 2 项 | openchrono:implement、openchrono:verify | 同文件覆盖各类字段、跨签发方隔离、跨组织和跨版引用、重复和超额关系 |
| #16 第 3 项 | openchrono:interrogate、openchrono:verify | 目标命名空间改变，定义相等，目标零实例，仅保留目标作者与新操作。还检查夹带身份、历史及额外字段的导入拒绝 |
| #16 第 4 项 | openchrono:interrogate、openchrono:implement | 非法图和脚本的精确路径，拒绝后版本不变。覆盖未知参数及无参数变体 |
| #16 第 5 项 | openchrono:verify、openchrono:ship-change | `api/tests/blueprint_channels.rs` 用模拟身份服务、真实路由、真实 MongoDB 验证双通道。一台 MongoDB 的两个连接不覆盖三副本、真实 NyxID、浏览器全程和生产回执 |
| #17 第 1 项 | prd-development、openchrono:architect、frontend-design | `blueprint_plans.json` 保存同一目标的空白、模板及对话三份合成输入、真实提案和用量。Rust 同名测试核对再编辑、父版本、生成者和修改人。Web 测试核对假设沿原分支溯源 |
| #17 第 2 项 | app-frameworks、openchrono:interrogate | `blueprint_channels.rs` 捕获身份服务请求与 MongoDB 驱动写命令，逐一拒绝预算不足、无人验收、缺资质、越权。每版 14 次预演，28 次身份读取，观测范围内其他请求和业务写命令均为 0 |
| #17 第 3 项 | openchrono:implement、openchrono:verify | 同一测试从输入重建 v3、v6、v9，按成本上限 3000、预算 5000 预演 6、6、8 步。两端逐项比对完成、拒绝、一步超时与未知成本。日志输出 generation、trace 和 counts |
| #17 第 4 项 | openchrono:interrogate、openchrono:verify | 两端核对已有实例的非法修改、过期回写、同键异参、他人领取和步骤不符，检查原发布版、实例与原回执。等待期间撤掉模拟管理员角色后返回 403 |
| #17 第 5 项 | openchrono:deploy-local、openchrono:ship-change | 三份本机 Codex 结果分别记录 1 次完成、0 次工具调用，输出词元 354、389、450。热修复候选的真实 NyxID 与 Chrome 只验到 #16 和原预演。新生成操作仍须集成环境及 #1 发布回执 |

`verify.blueprint` 严格检查 `api/src/blueprint/policy.rs` 的生产判断。生成来源与约束由 `origin`、`plan_source`、`plan_items`、`cost_range`、`suggestion`、`generation` 约束。领取、完成、查询、公开范围与修改分别由 `claim_plan`、`complete_plan`、`readable_job`、`open_plan`、`graph_edit` 检查。去掉完成时的领取号匹配会使后置条件失败。输入解析、图索引构造、BSON 转换、HTTP 和存储由行为测试补证。Web 端的 `web/src/blueprint.test.ts` 核对公司路径、回执、表单、定义导出、版本差异和拒绝响应。数据库测试使用独立的 TEST_MONGODB_URI，显式启用受环境限制的用例，等待用例需副本集。CI 另起同版单节点副本集并通过 TEST_MONGODB_STREAM_URI 传给等待用例，其他用例保留原单机输入。本机若 TEST_MONGODB_URI 已指向副本集，可直接复用。登记的 `test.blueprint-executor` 使用模拟的 Codex 和 HTTP 边界核对调用参数、重复领取、响应丢失及中断。CLI 轮次不等于供应商内部传输次数，测试连接计数不代表生产全网观测。

## 版本化流程与在途单（#34、#35）

在公司蓝图的「流程」页选择采购审批、简报或空白样例。点选节点，编辑出口、角色、表单、最小单位成本和超时。上下移改变排列，下一步由出口决定。预演按当前图和合成输入运行，可继续选择投票、事件或超时。保存草稿、发布、启动分别产生回执。简报的作者和核验员是岗位名称，不能代替真实岗位绑定或授予权限。

```text
浏览器 / NyxID → companies::authorize(Manage) → 租户蓝图
    ├─ POST /flows/preview → 固定依赖的内存解释器 → 步骤、预计成本、出口或等待
    └─ POST 根路径 → expectedRevision + Idempotency-Key → MongoDB 多数派写入
        ├─ save → publish → start → 锁定版本和输入
        ├─ signal → 检查激活号、分支、投票人、过期时间 → 一次汇合
        ├─ schedule → 固定当地日历的 UTC 时间表 → 到期启动
        ├─ migrate → 当前步骤兼容则迁移，缺映射则暂停 → resume 保留原截止
        └─ Guild 节点 → #36 核验回执 → 完成、退改、失败、取消或超时
```

根路径沿用 `/api/v1/companies/{organization}/blueprint`。GET 的 `workflows` 包含 versions、runs、schedules。POST 的 `change` 传 `{"kind":"flow","action":...}`，各动作的字段由 NyxID OpenAPI 的 FlowAction 声明。保存的 base 是同名图最新版本，首次为空。只可发布最新草稿。流程与模型共用写入修订号，分别选取发布版。预演接收 graph、input、events，不写实例，也不代替 Guild 审核。可导入 `api/tests/blueprint_flows.json` 中的单图。第 6、7 张需将 version 设为当前公司已发布的第 1 张图版本。示例中为 v2。

人工、事件、回调请求均须由实时授权的管理员提交。事件与回调按组织、图名和触发类型各自维护递增序号。业务键跨版本去重。同一 HTTP 原键、同一主体和原文返回原回执。改用新键重复发起返回冲突。每日计划最多 31 个当地日历日，用 chrono-tz 的 IANA 时区库冻结 UTC 秒，跳过不存在的时间，重叠时刻只用第一次。发布时后续计划切换到兼容的新图，表单不兼容或禁用周期时暂停。已运行的单据按原版继续。嵌套调用只接受同表单的既有发布版，每层检查深度、次数和累计费用。启动数含自身，节点成本是版本定义的预估值，实际支出由预算模块负责。

会签可绑定具体管理员主体。未绑定分支由有管理权限的人按岗位处理，distinct 限制每人一票。角色名不授予人员权限。等待保存在同一租户文档，含版本、激活号、分支、调用栈、截止 UTC 秒和轨迹。每个 API 副本使用一个变更流和一个最近截止计时器，启动时先订阅再读库。没有逐实例任务。相同到期时间按修订逐个提交。变更流断开时记录错误，等待 1 秒后重新订阅。持续失败时等待时间加倍，最多 60 秒。重新订阅后按 wakeAt 稀疏索引读取最早到期记录，覆盖断流期间新增的等待。各副本仍按原版本与到期时刻竞争同一笔写入。HTTP 停止时取消订阅和重连。工作区仍受 8 MiB 上限约束。迁移保留同名同规则的等待、输入、已投票和预算，嵌套中或规则不兼容则列出受影响栈帧。Guild 已派步骤和过期步骤拒绝迁移。

### 与 #36 对接

openchrono:interrogate、openchrono:implement、openchrono:verify 在对账和交付两处复用逐轮检查。领取的运行编号和围栏序号逐次对应工单历史。工作区事件可以跳号，一次编辑只有不同字段允许同号。评审从第 1 轮起，退改必须有意见和独立评审，最后一轮获批且与最新运行结果相同才可完成。缺首轮评审、使用上一代批准或跳过评审保留未决，不写流程报告。双副本对同一单只入一份报告，客户验收仍独立。见 api/tests/dispatch.rs 的 rework_needs_the_first_review_before_advancing_the_flow 和 catch_up_across_pause_handoff_expiry_and_two_reviews_exactly_once。该回归使用 Guild 合同夹具，真实同单完整异常矩阵仍待核。

调用者用当前请求取得 `companies::authorize(..., CompanyAction::Manage)` 的成员。仅服务端调用 `blueprint::pending_dispatches(&App, &CompanyMember)`。Dispatch.key 由运行号和本次激活号组成，按签发方和组织隔离。version 是当前栈帧版本，step、attempt、role、goal、acceptance、parent、blockers、deadline、subject、values 分别传节点、激活序号、岗位、目标、验收、父工单、独立阻塞项、截止、启动者和输入。#36 必须先核对真实 Guild 身份、服务授权、工单关系、产物与评审，按键对账。中间状态在 Guild 中保留。终态由 `blueprint::record_dispatch(&App, &CompanyMember, DispatchReport { key, ticket, state, evidence })` 交回，返回原子 Receipt。状态取 Completed、Rejected、Failed 或 Canceled。网页和代理不能提交终态。简报样例将退改限制为一次，工单完成后仍等待独立确认。真实客户授权、渠道外发及账单不由该样例证明。

| 条件 | 采用方法 | 可复验依据与边界 |
| --- | --- | --- |
| #34.1 | prd-development、app-frameworks、openchrono:architect | blueprint_flows.json 前八张图，blueprint_flows.rs 的 eight_graphs 覆盖每个出口、嵌套版本、成本和轨迹 |
| #34.2 | frontend-design、openchrono:implement | Workflow.tsx 和 edit_one_approval 验证一改三、角色、条件、字段、超时与旧单 |
| #34.3 | openchrono:interrogate、openchrono:verify | rejects_dangling 核对节点指针、无界边、缺结果、未知类型、不可达和不可能汇合 |
| #34.4 | openchrono:architect、openchrono:verify | 同租户锁定旧发布版，未知脚本或外发参数被拒。guild_wait 和双端用例检查服务端专用交接 |
| #34.5 | openchrono:verify、openchrono:ship-change | blueprint_channels.rs 复用模拟身份和真实数据库。仍需集成部署、真实登录、代理、Guild 和 #1 证据 |
| #35.1 | app-frameworks、openchrono:implement | manual_event_callback、daily_future 测试重复、乱序、纽约跳时、重叠及新版本日历 |
| #35.2 | openchrono:interrogate、openchrono:verify | three_branches 的 all、any、quorum 逐一核对结束后释放、重复票和仅一次汇合 |
| #35.3 | prd-development、openchrono:architect | old_wait、migrate_compatible 验证锁版、缺映射暂停、恢复、旧激活号拒绝 |
| #35.4 | openchrono:implement、openchrono:verify | restart_wait 用两个调度器竞争真实 MongoDB 副本集，caps_stop 检查嵌套深度、启动数及费用 |
| #35.5 | openchrono:deploy-local、openchrono:ship-change | 原件含前后节点与次数。测试进程退出、恢复与双端身份夹具不覆盖生产集群和真实第三方授权 |

登记的 `test.api` 用独立 TEST_MONGODB_URI 并显式启用环境测试。仅对 restart_wait 传 TEST_FLOW_STOP=1 可在首次等待后退出，下一进程以输出的 restore-id 作为 TEST_FLOW_RESTORE 续验并清理本次独立库。常规测试在同一进程重建两份应用。Web 测试覆盖原激活号、触发输入和退改边。严格 `verify.blueprint` 检查 flow_limits、flow_form、path_problem、join_possible、resolve_join、branch_allowed、remaining_branch、deadline_valid、can_wake、accept_trigger、migration_requested、can_migrate、can_call、return_from_call、lower_path、time_due、guild_receipt、schedule_range、daily_allowed。索引遍历、时区库、序列化、HTTP 和 MongoDB 由行为测试核对。

## 组织模板升级与恢复（#19）

在「模板升级」中提供来源、发布号和纯定义 JSON。来源是导入人声明的标识，不能证明发布者身份。首次导入可直接发布，后续版本先预演。分叉生成指向所选版本的新草稿。弃用单独记载原版本、动作版本和管理员，不改变历史实例。岗位清单使用可选 `roles`，检查当前发布流程、固定的子流程、运行栈和已生成岗位对被删岗位的引用。岗位名称不等于 NyxID 权限。

```text
原模板 ──┬─ 本地发布版 ──┐
          └─ 新模板草稿 ──┴→ 三方合并与逐单预演
                               ├─ 冲突、缺值、引用断裂 → 保留原版
                               └─ stage 建恢复点 → activate 启用新写
                                      ├─ 尚无新单 → rollback 恢复原定义
                                      └─ backfill 按游标暂存 → finish 重算核对
                                             ├─ keep 原版继续
                                             ├─ map 同一实例切换定义和字段
                                             └─ pause 留在原版，resume 后继续
```

GET 根路径的 templates 含来源、弃用、升级批次及暂停清单。POST 根路径传 `change.kind=template` 和 TemplateAction。POST `/upgrades/preview` 接受 UpgradePlan，含 base、local、target 和所有实例的 choices。base 沿本地版本向上追到初始来源，升级后为上次采用的模板目标。来源、谱系、当前发布版和最新草稿都须核对。仅当手工编辑的草稿直接以当前发布版为父版本时，按这个父版本比较单方变化。独立导入或从旧版编辑仍按共同来源做三方比较。对象、字段、状态和转移按 key 合并，单方修改保留，双方不同顺序或同字段不同修改拒绝。报告给出路径、逐实例选择、阻塞实例和流程运行号，affected 按唯一标识计数。服务器在建立恢复点时重算。没有默认迁移或跳步。映射需显式目标状态，可用 rename 改字段键、fill 填充新值。禁止覆盖已有值、跨终态、破坏模型引用或改变受生成提案管理的状态图。

版本资料保存在原组织文档。严格的旧定义读取器仍只读 objects、edges、views，岗位元数据存在外层版本。部署时先让所有写者升级到能保留新元数据的版本，再开放模板写入。旧二进制整文档替换写入不能与新写者混用。恢复点保留原始映射行和选择。回填按 offset 和 1 至 32 条的 batch 继续，用原键重放返回原回执。完成后清除暂存行并保留旧记录和版本历史。激活后出现新单或完成切换后只允许后续版本前向修复。激活后尚无新单的回滚会追加原定义的版本，将原发布版对应实例一并恢复到该版本，不更改业务状态、历史或编号。仅建立恢复点时撤销不会改动现行发布版。容量仍受工作区上限限制。

| 条件 | 采用方法 | 证据及范围 |
| --- | --- | --- |
| #19.1 | prd-development、app-frameworks、openchrono:architect | blueprint_upgrades.rs 的 rollback_republishes、upgrade_keeps_other_company 核对版本链、弃用、分叉、恢复及另一租户完整 BSON |
| #19.2 | openchrono:interrogate、openchrono:implement | conflict_counts 核对本地覆盖、来源变更、缺值、角色和跨终态，拒绝后比对原文档 |
| #19.3 | app-frameworks、openchrono:verify | legacy_reader、upgrade_keeps_other_company 验证旧数据和严格定义读取、先开新写、批次中断、两次重放和核对收缩。尚无多镜像滚动部署证据 |
| #19.4 | openchrono:implement、openchrono:verify | 逐实例检查旧版、映射、暂停、恢复和新单。field_rename 覆盖字段改名和连续两次升级的共同来源 |
| #19.5 | openchrono:verify、openchrono:ship-change | blueprint_channels.rs 的 template_preview 走真实路由与数据库、模拟身份。Web 测试验证预演输入与来源。真实代理、浏览器、集成部署与生产仍需单独验收 |

`verify.blueprint` 对 merge_side、upgrade_source、map_instance、fill_batch、reconcile_upgrade、may_revert、during_upgrade、role_preserved 检查后置条件。JSON 键索引、实例投影、历史追溯、BSON 及网络边界用行为测试核对。

## 决策表与审批（#37）

管理员在流程设计器选择决策表，保存草稿、发布，再从运行单回答或撤权。两端走已登记的 getOrbitBlueprint、commitOrbitBlueprint 和 previewOrbitFlow，复用公司的实时 Manage 验权。角色是此版本中席位的职责标签，主体是明确指定的管理员。未接组织图自动选人。预演可用合成身份和时点，正式操作只采信服务端身份与时钟。

```text
版本化节点 + 整数金额 + 必填 values + 可选 facts
    -> 记录全部命中行，按最高优先级选择唯一行
       + 无匹配、最高并列、拒绝 -> deny
       + 缺证、升级、人数不足 -> evidence / escalate
       + 预授权 -> allow
       + 审批 -> 记录原绑定，按席位计票
          + 到期 -> expired / timeout，按最早截止时间
          + 撤销、否决、票数不足 -> deny
          + 法定票数 -> allow
    -> 待派时按原图、后续发布、授权有效期、撤销和输入重新判定
```

金额为左闭右开区间，条件取交集。可选值区分明确 null 和省略。决定绑定租户工作区中的申请人、业务键、动作、金额、输入摘要、期限、运行号、版本、节点和激活序号。委托也是左闭右开。申请人及其代理席位回避，串签和否决模式要求全员通过。同一人在同一决定只可投一次。时钟及撤权与回答共享单文档期望版本写入。撤权不改历史执行结果。后续发布修改过该节点时，改回原值也不会恢复旧权限。调用方仍须在实际送达前核权，远端已经完成的动作只能通过真实回执处理，不能用撤权模拟撤回。决策必须附在需要控制的流程上，未经决策的旧流程保留原有行为。

| 验收 | 技能和方法 | 证据与边界 |
| --- | --- | --- |
| #37.1 | prd-development、openchrono:interrogate | blueprint_decisions.rs 的 conflict_gaps_and_boundaries 先拒绝无命中和冲突，再核对 99、100、101、空值和省略，输出快照和命中轨迹 |
| #37.2 | app-frameworks、openchrono:architect、openchrono:implement | serial_parallel_veto_recusal_and_delegation、timeouts_remain_distinct 使用同一申请，含迟到恢复、回避、委托首尾和替代回答 |
| #37.3 | openchrono:verify | every_restricted_change 逐个修改十项绑定，检查批准无效、无新增票和规则不可复活 |
| #37.4 | openchrono:implement、openchrono:verify | blueprint_decisions_cross_channel 用 MongoDB 副本集和两端并发原键，核对单次生效、失权、撤权。#38 负责执行前竞争。当前管理员实时查权不证明其他已投票者此刻仍在任 |
| #37.5 | openchrono:verify、openchrono:ship-change | OpenAPI 发现、会话和签名代理经路由核对读写、拒绝与隔离。浏览器客户端测试原绑定回传。身份服务为模拟，实际多主体、跨服务派发与生产仍缺原件 |

verify.blueprint 覆盖 decision_range、decision_hit、decision_leader、decision_path、approval_chain、approval_actor、answer_once、approval_binding、approval_live、decision_tally、authority_first、may_revoke 和 executable_decision。集合遍历、字段映射、摘要、BSON、路由和时钟由行为测试核对。新字段对旧数据有默认值，启用前须升级所有写者。

## 跨服务动作与补偿（#38）

最小反例是订单已写入，调用者没收到响应。换键重发可能生成第二单。这里用有独立写入和查询结果的合成服务演练。用户在决策表填写动作名。审批通过的运行单由原申请人登记意图，再按原键查证。公司管理员可以查看进度，只有原申请人经实时 Manage 验权才可发起。owner 是待查责任人，不能用来授予执行权限。

```text
浏览器会话或个人代理
  -> commitOrbitBlueprint，外层 Idempotency-Key 固定本次命令
     -> change.kind=flow，action.kind=effect，request.kind 决定操作
        prepare(run, key, owner, funding?) -> 批准的主体、对象、动作、摘要、金额和截止
          + 未接合同 -> frozen，发送次数为零
          + 合成演练 -> prepared
        recover(key) -> 先写 30 秒租约，代次等于本次受理版本
          + 原键已有效果 -> 核对来源、输入、步骤与上笔引用后登记
          + 尚无记录 -> 授权与持有代次复核 -> 持久发送标记 -> 合成服务
              + 有查询和原键去重 -> 独立回读服务记录再确认
              + 无合同的盲发演练 -> 发送前即冻结，不自动补发
        compensate(key, reason) -> 保留原结果，另一次 recover 处理
          + 订单 -> 追加冲销；发布 -> 追加更正
          + 失败或未知 -> 保留补偿未决
  -> getOrbitBlueprint 的 workflows.effects 回读实际进度
```

外层受理回执只确认命令入账。传输失败先用原 HTTP 键取回执，原键同参重放返回同一回执。重领已过期租约是新命令，仍使用原业务 key。相同业务 key 不得换运行号、申请人或责任人，也不得换 key 再消费原批准。服务回执只能来自服务端查询，客户端不能传目标 URL、金额、成功状态或凭据。模拟订单 simulate_order 与模拟发布 simulate_publish 在 orbitSyntheticDeliveries 按签发方、组织、业务 key 和步骤唯一写入。simulate_blind 刻意无去重和可用查证，丢响应后展示待查责任、业务对象、原金额和原键。三个名称是明示的演练范围。其他动作没有发送实现。

对照锁定的 chrono-app-runtime 52d9478 的 RecoverableWorkflow::drive 和 chrono-kameo-es 9102cd1 订单 DEMO，采用先保留发送资格、原键查询、只在去重保证下再次发送的顺序。通用工作流的独立进度文档不能和本租户审批撤权在同一写入上竞争。沿用蓝图现有 MongoDB 版本条件写入，意图、持有代次、审批及命令回执共用工作区。合成服务单独保存效果，用服务记录逐项核对，不把工作区写成功当成送达。只有执行前重读的状态有效，跨越最终查权和外部落库的竞态仍需正式服务配合。所有判断用服务时钟，补偿只针对已核原结果，保留原因和两份记录。

| 验收 | 技能和方法 | 证据与边界 |
| --- | --- | --- |
| #38.1 | openchrono:deploy-local、openchrono:verify | blueprint_effects.rs 的 four_interruptions 检查代次。blueprint_channels.rs 的 blueprint_funded_four_interruptions 取消真实路由请求，在独立副本集库核对原键、服务原件、插入次数和月账。每处重新建立应用和数据库连接两次。覆盖合成接收方和模拟身份，不覆盖进程崩溃、真实外部服务或网络断包 |
| #38.2 | openchrono:interrogate、openchrono:implement | no_contract_expired_lease 核对换键、异参、过期和旧持有者。revocation_racing_send 竞争相同版本，检查撤权后零送达和金额不符拒绝，对应 #37.4 |
| #38.3 | app-frameworks、openchrono:verify | blind_loss 检查两次原键重放和新请求均无第二次送达。未知真实合同保持冻结，不能通过 API 自报完成 |
| #38.4 | openchrono:implement、openchrono:verify | funded_effect_keeps_the_actual_hold_when_compensation_is_unconfirmed 以月账原件检验补偿失败、已结算、盲发、并发及冲销后的显式结算。append_reversal 检查原记录仍在及更正或冲销的引用。外部付款、退款及真实票据未验 |
| #38.5 | openchrono:verify、openchrono:ship-change | blueprint_effects_discovered 经 NyxID OpenAPI 发现，在两个入口交换写入、重放、读回，验证越权、跨租户、过期和伪造回执拒绝。真实 NyxID、实际服务回执、生产与落地仍缺 |

### 按月账核实占用（#38.4、#45）

四处中断共用合成业务键 order-7 和预占 matching。每处独立建库。外层 submit 的受理回执都是 r5。每轮先取回原受理回执，尚未确认的在原 30 秒租约到期后以 reconcile 领取新代次，第二轮重放该命令。已入账的只取原结果。每一轮再用新命令尝试重复执行均应拒绝。

| 取消请求的位置 | 服务记录数 | 中断时结算限制 | 两轮恢复时应观察到的结果 |
| --- | --- | --- | --- |
| 已持久标记，尚未写服务 | 0 | 有 | 独立查询为空后补送一次，r9 |
| 服务已提交，尚未返回 | 1 | 有 | 原件查证，r8 |
| 已查回服务原件，尚未入账 | 1 | 有 | 同一原件查证，r8 |
| 已入账，尚未返回命令响应 | 1 | 无 | 原件保持 r7 |

每个库累计仅一次服务插入。月账 r4 限额 200，其他单占 90，本单占 70。每次中断和恢复后追加 41 都返回 409。两轮后显式合成零结算并跨端重放，占用降至 90，月账仅增加一条至 r5。

审批金额本身不能证明可用额度。要演练占用，申请人在公司预算中先以批准的运行 ID 为根任务，按原金额预占。再在网页登记动作时选择关联预占，或在 prepare 加入 `"funding":{"period":202701,"currency":"USD","reservation":"order-7"}`。不传 funding 的合成演练不动月账，页面会明确显示。业务键和运行一一对应，换月、换预占或把关联改成空值均不能重用。旧请求不含该字段时保留原序列化形式供重放。

```text
原申请人 -> 登记意图 -> 同签发方、组织、月份、币种、申请人、根任务、金额及未结算状态
  -> 取得租约 -> 查询原步骤
     + 已有结果 -> 按原绑定查证，禁止再次发送
     + 无结果 -> 以月账版本为条件，在同一 MongoDB 事务写入发送标记和结算限制
        + 结算先提交 -> 账本版本不符，发送 0 次，受理回执不能证明送达
        + 发送标记先提交 -> 月账保护该编号，后续结算返回 409
            + 查到正确回执 -> 同一事务记录结果并移除限制，实际预占金额仍保留
            + 未知或盲发 -> 保留限制和占用，按原键核对
原结果已证实 -> 申请冲销或更正 -> 同一事务恢复结算限制
  + 写入失败 -> 原结果不变，保留未决、占用和责任人
  + 已证实 -> 记录对原回执的引用，财务另凭账单结算
```

关联预占的发送标记、补偿和回执登记需要多文档事务。部署须支持 MongoDB 事务和多数持久写，并先升级全部预算写入者。月账 GET 返回的 protectedEffects 列出受保护的预占编号，空列表省略。财务 revision 只计收支流水，复查限制要读当次完整结果。结算条件写同时检查版本和限制。结算成功后不能通过这条路径补做冲销，需要另按原结算凭据办理退款。合成服务单独保存结果。副本集上，同库首发与营业状态检查同事务，资金保护和查证仍分别提交。查证失败没有自动解除或自动补发。没有合同的真实外发仍冻结。

verify.budget 的 effect_hold、settle 核对金额、归属和受保护时的结算拒绝。MongoDB 事务、会话、条件写与回执读回由副本集行为测试覆盖。verify.blueprint 覆盖 effect_intent、effect_claim、effect_fence、effect_send、effect_compensate、effect_proof、effect_step、effect_replay、effect_authority、delivery_ready。BSON、公司身份、时钟、服务查询和消息映射是行为测试边界。两端通过同一命令和读模型访问，无额外守护进程。

## 公司驾驶台与会议台账（#39）

负责人从议题追查哪次执行在等谁。最小反例是同一个运行已进入下一步，却把上一步的受派人标成当前执行人。按原运行的进入记录核对派发键、步骤和次数，分别标明 Orbit 记录时刻和 Guild 观察时刻。未观察的工单保持未知。

```text
成员 -> /zh/blueprint?organization=<UUID>&desk=1 或 getOrbitDesk
     -> CompanyAction::Read -> 当次组织身份 + 最新发布布局
        + viewer -> 无议题
        + member -> 本人跟进项，或章程逐项授予个人 Review 的议题
           -> 当前可复核时，链接到原 getOrbitControls 和 commitOrbitControls
        + admin  -> 台账及流程活动
           -> 组织图面板读取 getCompanyChart 的 active
           -> 详情、日历、负载读取 getCompanyDispatches 的 tickets
管理员 -> 蓝图内的公司驾驶台，或 commitOrbitBlueprint
     -> flow / desk -> design(base) -> release(draft)
                   -> propose(key) -> resolve(决定、跟进人、期限、流程版本、输入)
                      -> 同一次版本写入产生原运行和待派键
                         + 到期未核销 -> #35 时钟记录升级
                         + #36 核验完成且流程成功 -> 后续会议 close
                         + 尚未确认、撤权或流程失败 -> 拒绝核销
```

依照 chrono-kameo-es 的订单演练，受理、恢复读回和实际送达分别核证。修改沿用蓝图带回执的条件写入。议题编号唯一，原请求同参重放回读原结果。活动读取不另建副本或轮询。组织图与派发接口按 4b8d344 的公开合同独立鉴权，由调用方对齐签发方、组织与主体。它们是分别观察的快照，不能推断同一时点或授予权限。派发只读取等待类型，旧记录没有 observedAt 时不展示推测状态。可核销依据来自服务端写入的原派发完成报告，客户端不能代填。

| 验收 | 技能和方法 | 证据与边界 |
| --- | --- | --- |
| #39.1 | prd-development、app-frameworks、openchrono:architect | 十个面板可调整顺序与显隐。published_layout 与 blueprint_desk_rebuilds 验证重复面板、旧头、草稿隔离、同一页面 v4 到 v8。联合候选 b8e7b0c 另验真实布局 v43 和组织图 v10 |
| #39.2 | openchrono:implement、openchrono:verify | meeting_requires_exact_work 和 blueprint_desk_meeting_review_escalation_and_recovery 核对错单拒绝、一次升级、重复议决和报告、同会拒绝、后续会议核销及反查。#49 的 blueprint_improvement_two_rounds_across_channels 另验复测和重开。真实工单派发和通知送达待验 |
| #39.3 | openchrono:interrogate、openchrono:verify | review_is_bound 和 blueprint_desk 系列比对跟进人、个人复核人、访客和管理员，检查授权祖先、越权写、跨组织、会话撤销与过期。组织降权在下一事件重验。远端无通知时的即时失权和真实多人回执仍待核 |
| #39.4 | openchrono:implement、openchrono:verify | 合成演练、预测、流程估算与服务端实收回执分栏。无同单实付依据时显示未知。断网隐藏详情，恢复后按权威投影重建。组织图及 Guild 记录只保证最近一次独立读取 |
| #39.5 | openchrono:verify、openchrono:ship-change | 从 NyxID OpenAPI 发现 getOrbitDesk，真实 MongoDB 与本地合成会话和代理比对。Chrome 用同批响应回放。该版真实 NyxID、Guild、生产和落地仍待核 |

跟进人可见会议、议题、期限、运行号、升级时间、已核完成单号和后续会议，不能据此取得经理权限。经理按 #42 当前章程下的个人 Review 逐项判断。仅在控制单与原运行、`meeting-{议题键}`、动作及金额一致，授权链每一级均覆盖该项且未停用时才展示决定与跟进人。复核入口还需处于可独立复核阶段，写入仍走 #42 当次核权。访客无议题。核销仍要求 Manage，不能用 Review 代替。原运行错绑到另一议题时，即使持有同号报告也拒绝核销。

普通 GET 在每次授权后返回当前可见内容。cursor 只摘要本次可见投影，不含不可见的修订。浏览器带 `?after=<cursor>` 等一次变化。先订阅本次本地登录和本公司文档，再核对登录、公司成员和当前工作区。文档事件及授权时间边界只唤醒重读，未变化时继续阻塞。当前登录失效返回 401。授权变化、断线或重连均丢弃旧详情。单机 MongoDB 明确不支持变更流时，网页重新核权读取一次并标明手动刷新。代理每次用新断言直接 GET，带 after 返回 400。远端 NyxID 角色变化没有独立推送保证。

verify.blueprint 覆盖 desk_design、desk_access、meeting_link、meeting_report、desk_review、control_choice、review_action、desk_cursor、agenda_resolution、agenda_job、agenda_escalate 和 agenda_close。成员身份、时钟、历史记录映射、存储与服务端核验是外部前提。旧工作区缺 desk 时按空台账读取。

### 在授权测试环境执行合成简报（#70）

公司管理员先通过流程创建一张 Guild 待办。真实执行器是本机 Codex CLI，沿用操作者本机登录。Guild Runner 1.0.0 的 stream-json 消息格式沿用程序设置中的 `claude` 接口。没有调用 Claude，也没有把这次试验算作 Guild 原生 Codex app-server 验收。

```text
Orbit 待派步骤 -> 组织所有的 Guild 工作区 -> 本人核对 backlog 原件
      |                                          |
      |                            本机独立目录的 pin.json
      v                                          v
Guild 领工 -> 当前工单和运行代次 -> brief.sh 核对 -> 本机 Codex 仅生成合成简报
      |    身份或内容不符 -> 拒绝生成          |       |
      |    运行中断 -> 保留原目录待查          |       v
      |                                      |   原文和词元回执
      +--- 同工单、前一次提交、退改意见一致 <---+       |
      |                                              v
第二次提交 -> 独立评审 -> Orbit 对账 -> 另行确认客户验收、渠道和实际费用
```

- **openchrono:architect**　每张工单一个独占的本地目录。先启用专属测试 Runner 并核对可领工人员。只在没有旁单、只读、无仓库、无技能和关闭 personal_settings 的合成环境使用。把 `programs.claude` 指向本仓 `infra/local/brief.sh` 的绝对路径，设置 `ORBIT_BRIEF_DIR` 为这个目录的绝对路径。测试程序不会接受评审请求，独立受理人按 Guild 正式转交规则处理。
- **openchrono:implement**　启动待办前从 Guild 读回 `id,workspace_id,department_id,status,goal,acceptance_criteria,input,extensions`，核对与 Orbit 已选择的合成稿相符后存为 `pin.json`。输入必须含字符串 `fields.synthetic="true"` 和 `fields.brief`。每次只向模型传入标题要求、一个验收条件、合成素材及已核对的上版与意见。消息和 MCP 参数不进模型。评审有实际修改要求时，先在同目录的 `feedback.txt` 记录该意见，再由独立本人按原工单提交退改。
- **openchrono:verify**　运行登记的 `test.brief-executor`，用替身检查首稿、同运行重放、他单、评审错配、中断和工具调用。实机分别核对目录 1 和 2 的 work.json、events.jsonl 与 result.json，对齐 Guild 持有人、运行、用量及评审原件。没有账单时保持费用待核。模型只提供稿件，不能批准、发布、支付或解除原有授权条件。

## 从指定记录到下一次工作（#130）

运营和咨询可以使用不同的已发布定义。公司管理员选择记录、输入视图及本次交出的字段。目标、验收描述、岗位和流程限额取自已发布流程。公司决定字段含义和业务目标，平台检查类型、权限、版本和来源。此入口不读取客户保密柜或本机私有资料。

```text
管理员提交 requestWork → 固定来源、流程版本、用途和允许字段
  → 现有派工入口核对部门与权限 → Guild 工单 input.fields._work
  → 经办者提交结构化 summary → Guild 独立评审和退改
      ├─ 无法核实或内容越界 → 不生成产物，不走成功出口
      └─ 仍匹配 → 一次条件写入保存产物、出处和流程回执
                      → 新工作按产物 ID 重新选择字段和岗位
```

公司管理员在「公司工作台」选择本公司已发布的视图、录入记录、发起交接并查看流转历史。工作台只显示当前定义的视图。没有发布定义时不预填业务对象或记录。先发布含视图的定义，在流程设计选「单步交接」并填写目标。创建待派工作后到公司派工页核对进度。待派不代表 Guild 已接单。工作台按当前组织图把岗位 ID 连到节点。展开可看图版和读取时间，点岗位可定位其关系。当前图不能证明历史任职或已获服务权限。流转历史按原流程版显示预算上限与工作截止时间，实际经办与审批以 Guild 原件为准。

经营总览先展示公司业务流程。输入、动作、目标、产出和承接岗位来自当前发布的视图与流程。按前序流程和输入对象唯一对应来连线，有多条路径时可切换。姓名取自同一条已审工作链的经办和复核，来源缺失、版本不符或未交付时不代填。点姓名可在团队成员中定位职责和相关任务，点产出可在授权范围内查看交付。

组织架构页把业务流程放在最上方，默认用简单模式，展开「协作关系与版本」。还没有任务时显示发布定义中的承接岗位，不推断经办人。每张员工卡按所选业务流程的步骤编号标出经办和复核。详细模式补充职责、岗位、上次交稿配置和服务记录。点节点可展开全部关联和完整职责。工单先完成、蓝图尚未读到交付时，流程和消息都显示「工单已完成，交付待核」。刷新核对获批产物后才计入交付。

管理员可以在第一张工单前核对名单。当期工单唯一指向工作区和部门时，须核对原部门编号。没有当期工单的已发布交接岗位，可按本机当版分工目录指向的工作区或创办已就绪的工作区查询。没有定位依据、同一岗位涉及多个工作区或尚未发布业务定义时，可在「核对部门与人员」选择生效图上有入边的节点，指定工作区。详细模式也可单独查看一个部门。单独查询只显示该工作区该节点核对过的员工，失败保留待核状态。切换公司或图版后重新选择。此处所选工作区不带入派工。

工作区编号只用于定位。部门接口按当前管理员重新核权，名单与当前关系、版次、组织、人员和部门均能核对才标「部门」。同组员工均属于同一已核部门时，部门名下显示对应岗位和发布流程中的步骤。岗位说明计划分工，员工卡上的经办和复核来自实际交付。只存在图上的合作关系则沿用图上类型和名称。接工条件单独判断，即使部门只因接工资格不满足而有差异，仍可看已核对的部门关系，不据此授予派工权。

点击员工卡，按本人原工单的工作区、部门和经办或复核编号定位该项分工。相同节点上的不同分工分别选择。兼职员工在同一工作区共用本人的服务登记，各部门的任务分开计算。缺少唯一对应关系时保留原编号供查证，不从节点编号猜人。切换名单后重新选择。任务和记录页只查名单，不查员工服务。部门接工条件是读取时的结果，本地访问历史只说明上次记录，实际派工、访问服务仍各自核权。

「消息流转」按本人、本公司和流程实例关联唯一的派工回执，列出上次核对时间、工单、图版、执行记录以及引用此产物的下游工作。退改回到待领取时保留上一轮轨迹。图中现名仅供定位，历史身份用回执中的员工 ID 核对。无可核实的工单时不推断经办人。点击已核产物可以进入对应视图，地址栏的 `view` 键只在当期可见视图中选择，刷新后保留选择，再按「查看交付内容与评审」用当前个人权限读回原件。按审批号、运行号、代次、经办和审核身份、来源及版本核对。各稿只显示本视图的列，评审意见单列。读取失败不借用其他账号或旧稿，收起时清除当前显示内容。

「公司产出」是独立入口。仅按本公司、当前本人、可见视图和已核工单列出交付物。一件产物按编号只列一次，可按类型、来源或经办人查找。列表的摘要来自获准的输入首列。打开时只查当前选中产物的原件，按视图列展示通过稿，提供来源、各稿与评审、原任务及下游引用的入口。切换产物、隐藏页面或离线清空正文。原编号不可用时不替换成其他交付。内部交付不证明渠道发布。公司目录不能提供外部业务操作入口。

切换定义后，任务与产出页只用原发布版的实例还原旧交接。记录迁移后只取已完成升级批次中原版本、原编号且明确选择映射的迁移前快照。快照缺失、重复或与工单记录的来源修订不符时，不用新版值补齐。旧视图和当前可见视图的对象与视图键都要相符，只显示两版都允许、类型未变的列。产出路径中的历史来源还限定在首单提交给员工的列内。历史投影不能创建新工作。查阅正文仍逐笔核对当前本人权限。

任务链接以公司和单号定位。刷新时如果单号无匹配或重号，提示无法定位。下游指定输入和通过稿确实引用分开显示。后者要求原产物编号、定义版、流程、主体、字段范围和两份工单核对一致。通过稿可以只引用部分授权字段，顺序不限，不能重复。获批轮次按实际领取代次记录，不按交稿次数推算。

交付有退改时，点「对比版本」查看退改意见、原稿和通过稿。默认选择最后一次退改，有多轮时可以切换。只比较同一工单已核实并投影到当前视图的字段。工作台核对每一稿与领工顺序、评审编号和独立经办身份，任一交稿人不能复核该单的其他稿件。未交稿的运行仍由服务端核对。切换对比和筛选差异均在当前页面完成，不另取稿或改变审批。收起记录、隐藏页面或离线时一并清除对比内容。

定义的 `handoffs` 数组规定每个交接动作的名称 `label`、流程键 `workflow`、岗位 `role`、来源视图 `view`、按序交出的字段 `fields`、输出对象 `output`、技能标识 `skill` 与版本 `skillVersion`。工作台和服务端都按发布版匹配。设置了 `fromWorkflow` 的动作只接受指定流程在本公司同一发起人、同一定义版下生成的已核产物。手填同类型记录不能代替。空数组停用全部交接。已有定义未声明此项时保留「工作交接」自由选列。发布过此项后不能以省略它来恢复自由选列。已配置的定义只通过 `requestWork` 生成可派工作。

视图可提供只读 OpenUI Lang 布局 `openUi`。例如两列视图可以写 `root = Card([Heading("title"), Paragraph("detail")])` 或 `root = Table([Column("title"), Column("detail")])`。卡片还支持 Badge 和 Metric。每列恰好一次。布局只写字段键，不能写数据、公式、查询、链接或操作。前端在本机解析后用视图的值填充组件。布局不完整、超过 4096 个字符或越界时提示并显示原视图字段。省略布局也按原字段展示。布局不改变读取范围、交接投影、权限或流程。公司管理员按原权限仍可在记录页查看原记录。

需要自定义显示名称时，`openUi` 可保存一个 JSON 字符串，例如 `{"layout":"root = Card([Heading(\"title\")])","captions":{"states":{"new":"待处理"},"transitions":{"check":"核对"}}}`。总长仍限 4096 个字符。`layout` 沿用上述语法。`captions` 只接受当前对象的状态、动作、出边（`edges`）和可见选项（`options` 按列键、选项键两层填写），每个名称最多 80 个字符。显示文字不能触发动作。当前版本的普通记录按已发布的起点和条件显示下一步，暂停或条件字段不可见、缺失时禁用。点击后沿用原记录命令和版本检查。引用与反向引用仅在本公司的当前视图中连接可唯一定位的普通记录。引用不等于员工交接、审批或对外送达。

在上述 JSON 的 `layout` 和 `captions` 旁可给 Card 增加 `"timeline":[{"at":"opened"},{"at":"due","item":"request","note":"reason"}]`。每个时间点需要一个可见的 dateTime 列，可配一个 reference 列和一个 text 列。只允许 1 到 8 个时间点，每列在时间线中只能使用一次。原布局仍须声明所有列。只有可核对的当前记录才分组显示，原标签和日期偏移保留，链接沿用原件权限。错误配置按普通字段展示。

时间线按带时区的时刻排序。以浏览器当前时间为准，已到时显示时间已过，最近的未来时刻含并列项一同标出。未填或无法比较的日期单列在最后。时间标记只帮助阅读，不认定履约、失效或触发执行。

Card 的 `rates` 允许在单条记录上声明 1 到 4 个不同名的比值，例如 `[{"label":"每百件按期完成数","numerator":"on_time","denominator":"total","scale":100,"digits":2}]`。分子与分母是不同的可见文本列，字段标签说明各自的单位。值只接受规范的十进制非负整数，最多 18 位。先乘 1 到 1000000 的整数倍率，用整数运算将商四舍五入到 0 至 6 位小数。缺列值、无效计数、零分母分别提示，保留原始列和计算式。该值不写回、不授权、不跨行合计。样本是否可比和计数来源需要另核。

需要跨记录合计时，在 `rates` 旁加一项 `latest`。下面的配置按设备编号汇总当前可见读数。选择公司自己的列、状态和类别即可改变范围。

```json
{
  "latest": {
    "label": "在用设备的最近一次检查",
    "by": "device_code",
    "at": "observed_at",
    "states": ["confirmed"],
    "where": {"area": ["north", "east"]}
  }
}
```

1. `where` 只能指定可见单选列。列之间取交集，同列选项取并集。`{}` 表示不按类别限制。`by` 使用独立的可见文本列，按原值精确分组。`at` 是可见的带时区时间列。
2. 每组只取最新一条。编号空白、时间无法排序或最近的毫秒存在并列时排除相应记录或整组。再检查 `states` 和各比值所需的计数。最新一条不合格时不回退到旧值。
3. 各比值独立汇总。假设两组最新结果分别是 1/2 和 0/98，倍率为 100，合计为 (1 + 0) ÷ (2 + 98) × 100 = 1。没有可用记录时保留空值。展开统计范围能查逐条取舍并定位原件。筛选单个状态时隐藏合计，避免旧记录替代其他状态下的新记录。

若还需列出最近创建的对象，在 `latest` 内加 `history`。以下例子按设备启用时间降序，列出最近的 15 台设备。记录按前述编号分组，读取时间只用于选定每组的最新值。列表显示各组在范围内的取样次数。点击编号可打开对应原件。

```json
{
  "history": {
    "label": "新设备与最新检查",
    "created": "commissioned",
    "category": "type",
    "include": ["press", "dryer"],
    "body": "description",
    "unit": "counter_unit",
    "metrics": ["completed", "total"],
    "limit": 15,
    "offsetMinutes": 480
  }
}
```

创建时间、单选类别、正文和一至八个计数列必须可见、互异，且独立于分组与读取时间列。显示上限为正整数，时区偏移为正负 840 分钟内的整数。读取早于创建、最新时间并列、最新状态不适用、缺少必需信息或同一编号出现相互矛盾的创建时间或类别时，整组待核。展开待核项查看具体字段，能唯一定位最新记录时才提供跳转。缺失或无效计数显示「—」，保留真实零。类别和条数限制只影响这张清单，不改变上方的合计。

同一编号有多次取样时，可用 `history.unit` 指定计量口径。它必须是独立于类别和范围筛选的可见单选列。已指定时页面按该列对照，不能临时换列。没有指定时，操作者可以选择一列试算，结果仅供本页查看。选错列不能证明单位一致。页内操作不改变公司定义、样本状态或审批。

在筛选范围内取最新一笔及紧邻的前一笔，先定时刻，再核对。前一笔并列、状态不适用、计量口径为空或不同、创建时间、类别或正文无法对上时标为待核，不向前查找替代值。每个计数独立计算本次减上次，结果可以是负数。任一侧缺数或数字无效时差值留空。点上次时刻和当前编号分别查看两份原件。这里只说明观察值的变化，不能推断变化原因。

清单上方可选一个已声明的计数列做横向比较。以符合条件的最后一次取样为窗口终点，按对象创建时间筛选，起点和终点都计入。每一天按连续 24 小时计算，天数留空时比较全部。先对完整的合格集合排序，再限制显示条数。日期最新与数值最高分别标出，并列时显示实际并列总数。计数缺失不当成零。点击图条或最新条目可以打开该次原件。这里只比较已经取到的公开列，切换指标或天数不取新数据，不更改下方的历史列表或上方合计。

需要把多组日期并排查阅时，可在 Card 的 `layout` 和 `captions` 旁增加 `matrix`。下面的例子按批次和设备分行，左右列分别显示两次检查。只有可见记录参与分组。

```json
{
  "matrix": {
    "label": "设备检查安排",
    "group": "batch",
    "row": "device",
    "column": "stage",
    "levels": ["初检", "复检"],
    "at": "planned",
    "observed": "observed",
    "note": "caution",
    "where": {}
  }
}
```

`group`、`row`、`column` 引用文本列，`levels` 定义 2 到 8 个不重复的列值和顺序。`at` 和可选的 `observed` 引用时间列，可选的 `note` 引用文本列。每个字段只能承担一种用途。`where` 沿用合计的单选过滤规则。未匹配位置显示缺失，同一位置记录重复或时间无效时不选原件。点唯一记录可以查看实际状态和获准操作。计划时间不能用作观察时间，已填的位置也不会自动触发任务。

### 按事件前后的观察窗复盘

在同一张 Card 视图的 `layout` 和 `captions` 旁声明 `windows`。例如工厂想核一次维护前后的计数，同一批读数可按实际开工时间或一段固定日期复查。

```json
{
  "windows": {
    "label": "维护复盘",
    "batch": "area", "batchValue": "north",
    "kind": "type", "origin": "origin", "sync": "update", "event": "task", "sample": "sample",
    "by": "id", "at": "start", "read": "read",
    "action": "activity", "targets": ["subject", "parent"], "intersection": ["open", "close"],
    "metrics": ["total", "events"], "unit": "unit", "unitValue": "raw",
    "states": ["ok"], "where": {"quality": ["full"]},
    "beforeMinutes": 1440, "afterMinutes": 1440, "offsetMinutes": 480,
    "ranges": [
      {"label": "开工后", "minutes": 2160},
      {"label": "本轮", "start": "2027-01-01T00:00:00Z", "minutes": 1440, "count": 3}
    ]
  }
}
```

* 先按可见文本列 `batch` 精确限定范围。单选列 `kind` 的四个值分别识别起点、同步、事件和读数。起点和事件看实际发生时刻 `at`，同步和读数看 `read`。每条均受本次复算截止时刻限制。状态和选项须符合 `states`、`where`。起点不唯一时，固定日期仍能单独计算。
* 每段含起点、不含终点。`count` 大于 1 时并列全段与各个等长子段。时间带偏移，展示按 `offsetMinutes` 固定时差。最多 8 条范围、合计 32 段、10000 条原记录。无覆盖回执、回执过早、重复事件或部分数据不会产生已确认的零。最近一次同步须覆盖终点，才能按完整范围解释空集。
* 事件的 `by` 是事件唯一号，`action` 是分类，`targets` 依次给出最多 4 个受影响对象。可选的 `intersection` 以第一个目标为准，数两种动作共同涉及的不同对象。同一对象有多个角色时只比较一次。读数的 `by` 填目标编号，`unit` 须与 `unitValue` 一致。
* 基准取事件前指定时长内最后一笔，后值取事件后指定时长内最后一笔。恰好发生在事件时刻的读数两侧都不采用。并列、不可核或单位错配时停算，不能回退到旧数。最多 8 个计数列独立作差，缺项留空，允许下降。基准时刻之后至后值时刻期间，另列同对象其他事件数与前 32 个定位入口。时间重合本身不证明因果。复盘不会发起外部请求。

### 两列按相同观察时长比较

设备团队要比较两个班次，先登记每对设备的计划、类型、工具和规格。事后每次测量单独建记录，引用对应计划。这样同一设备可以保留多次读数。给上面的两列矩阵加上以下 `pairs` 对象，两个班次的计划起点为本地 00:30 和 20:00。实际字段须在各自视图中可见。

```json
{
  "source": "samples",
  "link": "visit",
  "identity": "serial",
  "start": "began",
  "sample": "read",
  "value": "units",
  "unit": "unit",
  "unitValue": "items",
  "states": ["ok"],
  "where": {"coverage": ["full"], "quality": ["clean"]},
  "excludeAny": {"quality": ["tainted"]},
  "category": "kind",
  "planStates": ["saved"],
  "stratum": "class",
  "match": ["tool", "size"],
  "from": "registered",
  "until": "expires",
  "minuteOfDay": [30, 1200],
  "offsetMinutes": 480,
  "daysApart": 7,
  "startToleranceMinutes": 30,
  "ageMinutes": 1440,
  "toleranceMinutes": 60,
  "minPairs": 6,
  "liftBps": 1500,
  "alphaBps": 500,
  "digits": 2
}
```

1. `planStates` 指定可用计划状态。两侧 `stratum` 单选值和 `match` 所列文本都要有值且相同。组别和类型分别汇总。计划的 `from`、`until` 为包含两端的登记有效期。实际起点与计划偏差最多 `startToleranceMinutes` 分钟。可选 `minuteOfDay` 按矩阵列序校验计划时刻。用固定时差 `offsetMinutes` 核对实际起点相隔的自然日数，不自动切换夏令时。
2. `source` 是同版的另一张原始读数视图。`link` 是指向计划的引用，`identity` 是来源稳定编号。一个编号只对应一个位置。若截止复算时该编号任一记录符合 `excludeAny` 中任何一项，排除该编号。实际起点 `start` 在多次采样中必须一致。只比较可见、唯一且能与实例逐列对上的原始记录，两张视图各不超过 10000 行。缺失、跨版、引用不明或配置了另一层配对时停止计算。
3. 目标时刻等于实际起点加 `ageMinutes`。到目标加容差后，选 `sample` 时间最接近目标的记录，边界可取，同距待核。再核 `states`、`where` 全部条件、`unit` 的值和 `category` 与计划类型。选中的记录不合格时不改用别的时刻。每侧可定位读数，查目标、实际时刻及偏差。未来的采样不计入本次复算。
4. `value` 和可选的 `denominator` 读取最多 18 位非负十进制整数文本。声明分母时计算比值，分母缺失或零则不计入。两边都是零时差为零，其他情况用左值减右值再除以较大值。两侧中位数和逐对差的中位数独立计算。平局保留在中位数中，双侧精确符号检验只用非平局。没有可比对时不显示中位数。没有非平局或非平局超过 1000 对时不提供检验结论。
5. 至少 `minPairs` 个非平局、双侧概率不大于 `alphaBps` 个基点、配对差中位数绝对值不低于 `liftBps` 个基点且与多数胜向一致，才建议复测。100 个基点等于 1%。门槛比较用精确分数，`digits` 只影响展示。页面按当前工作区快照复算，不写回、不调频、不授予批准权。人工填写的编号不能证明外部收件，旧发布版的复算需要同时保留当时的定义、状态、原始读数和截止时刻。

总览在本版没有匹配任务时，单列能沿原工单和各版未变来源核实的历史交付，显示当时的版本号。点击进入独立的公司产出页。历史件不计作本版工作。

当前可见文本列可直接填入公司产出的完整页内标识 `#output-` 加 24 位小写十六进制编号。只有同组织同主体、同发布版、已核对工单回执和输入链的产物才提供跳转。产出页列出反向引用。缺证时原字段保留文本，任意网址不转成链接。点击后重新核权读取正文。

进入业务视图后，可选两条已加载的原记录并排对照，用「只看差异」筛出值不同的列，或点任一侧的「原文」定位该记录。按当前视图列与实际值逐项比较，不比较未列出的字段，不把交付正文加入候选。切换视图、公司、账号或发布版后重新选择。缺行或重号时停止对照，不代选新记录。对照不发起请求、不更改原件或审批状态，不证明外部来源完整。

管理员新建记录时，若一对多关系只有一个目标视图，且该视图声明了可见的 `latest.at` 时间列，可按相同时间原文选取成员。按这列分组时保留全部可选记录，汇总指标的条件不影响选取。新建时默认空选，点「加入这一组」保留此前的选择并按记录编号去重，超限时整组不加。遇到暂停、投影不一致、重号、缺行或时间不明，仅能逐条选取核对过的记录。点「核对已选」可跨时间查看状态、完整编号和时间，再逐条调整。提交沿用建记录的版本、修订、权限和原键，关系仅保存成员编号。时间相同不能证明来源一致或采样完整。

管理员点已保存记录上的「对照清单」，可直接进入目标视图并选中整组。也可在目标视图手动选择，或从其他记录已保存的一对多关联中取回成员。关联来自当前发布版声明，源和成员都须能在当前视图权限下逐条核对。源或成员暂停、重复、超限、错版或缺少成员时整组停用。点来源可查原件，旁边的选项标签取自来源本次可见的列。重新打开页面后仍能按已保存的关联选回成员，读数和状态取自本次读取。保存关联本身不能还原过去的状态。

选好记录后点「固定基准」。优先按记录编号匹配，剩余记录可用所选的可见文本列配对。匹配值为空或重复时停止。勾选另一组记录，或点页头「刷新」重新读取当前公司的记录。全选随刷新包含新增行，手选只找所选编号，缺行时须重选。基准来源消失或关联成员变动时停止比较，须重新选基准。点新增、移出、变化、相同，可查看该组明细。匹配值相同但记录编号已换也会提示。只比较编号、记录状态和已发布的列，顺序不同不计变化。移出只表示离开当前集合。固定时间由浏览器记录，修订号来自公司蓝图。手动选择和固定基准只保留在本页内存中，关闭、离线、隐藏页面、切换视图或失去访问权即清除。外部采样时间、覆盖范围、原件真伪与审批效力须在负责的服务另行核对。

保存多目标关系后，请在提交结果里展开「建组请求号」，私下保留原号。换会话后用同一账号进入同一家公司，从原组打开「对照清单」，选匹配列，展开「按建组回执还原基准」。这一步只调用 `getOrbitBlueprintReceipt` 和 `getOrbitBlueprint`。只在同一发布版、同一公司修订、同一成员清单下，核对创建回执后按状态历史还原各成员在建组修订时的状态。这里同一公司修订指页面数据和本次实时读取一致，允许晚于建组。记录值和关系在本版建成后不改，成员的后续状态变化单列。升级完成后新建的组，迁移成员从该版映射状态起算。旧版回执、迁移未完成、拿状态转移回执冒充创建、暂停或成员不齐时不恢复。还原不写入，也不确认取样完整或授予任何审批。

使用 `commitOrbitBlueprint` 的原路径、`Idempotency-Key` 及公司当前修订。示例的版本和 ID 应来自该公司实际记录。

```json
{"expectedRevision":5,"change":{"kind":"requestWork","request":{
  "workflow":5,"key":"one","version":2,"source":"0123456789abcdef01234567",
  "view":"selected","fields":["question"],"output":"response",
  "skill":"study","skillVersion":"v2"
}}}
```

* `version` 是当前生效的对象定义版。首单用记录 ID，源记录的最近状态修订也被固定。后续可用同一发起人在同公司已完成工作的产物 ID。视图必须属于该对象，只取请求中列明且有值的列，字段不得重复。首片不接受引用和附件作为输入字段或输出类型。不能向请求附加原文、工具或执行结果。
* `workflow` 指向当前发布的手动流程，表单字段为空，入口是 Guild，完成直接到成功终态，失败、拒绝、取消与超时直接到失败终态。执行前沿用营业、岗位、部门和授权检查。公司启用强制权责控制但流程缺少有效决策时保持阻塞。回执的 instance 为运行 ID。旧流程仍按原表单合同传值。
* `getCompanyDispatches` 只向本次发起人返回这一单的待派投影。按原 `syncCompanyDispatch` 创建和启动。`_work` 为 JSON 字符串，普通表单不能声明这个保留名。内容含 run、workflow、role、purpose、acceptance、budgetMinor、skill、skillVersion、空 tools、source 的 id/version/values 和 output 的 object/fields。技能版本是请求人指定的标识，加载和版本真实性需运行端另证。图上限不能证明资金预占、模型用量或实付。
* 最终获批的 Guild result.summary 必须为 JSON 字符串，例如 `{"values":{"body":"…"},"source":{"id":"0123456789abcdef01234567","version":2,"fields":["question"]}}`。来源为本单记录和版本，字段是已选字段的非空无重复子集。values 按输出对象定义核验。建议动作只存数据。对原文的解释及业务证据是否充分由经办和核验方负责。
* 原派工观察核对工单、运行代次与独立审批，蓝图再次比对本单投影、结果摘要、出处和类型。断开按原键查证。完成后，`getOrbitBlueprint` 的 `workflows.runs[].work` 包含 request、sourceRevision 和可选的 artifact，后者包含 id、source、holder、reviewer、run、fence、approval。产物正文不进入通用快照或模板导出。管理员原有的源记录读取范围不变。按原个人登录与 Guild 授权调用 `getCompanyDispatchDelivery` 查稿件、退改和用量。重新派工必须按新岗位核权。

本地合成执行端 `infra/local/brief.sh` 仅在受控环境显式设置 `ORBIT_WORK_SYNTHETIC=1` 时处理单次动态工作。Runner 从员工配置提供已登记的员工和运行端 ID。独占目录 `ORBIT_BRIEF_DIR` 保存原单 `pin.json` 及已批准的 `skill.json`。前者的 execution 固定 agentId、runtimeId、role、skill、skillVersion 与后者原字节的 SHA-256（skillDigest）。后者另含职责 responsibilities 和技能正文 body。工单不能指定文件、授权或模型。首轮输入只取已核技能和投影，限无工具、文本与枚举输出。允许同单同一员工在同一运行端按原条件退改一次。正式退回之前，受信复核方从开放的第一轮系统评审保存 id、work_item_id、revision、state、from、created_at、to、body 到 review.json，核准的意见写入 feedback.txt。第二次领取须匹配原稿、独立受理人与回答人、评审修订、意见和上次执行回执。首稿与意见只作为修订材料。缺少记录、临时换人或第三代均不执行。零额度、技能不符、身份缺失时不调用模型。正额度不代表已获支付许可。未核清的中断不自动重发。

`work_uses_only_selected_source_and_requires_the_matching_approved_artifact` 用文本与最小货币单位两种结构核对来源、变更、过期、换岗和拒绝。隔离 MongoDB 上的 `reviewed_work_uses_the_captured_projection_and_the_verified_guild_result` 经过两份应用、合成身份与 Guild 替身，核对丢回复、评审、只采纳一次与再投影。严格 Verus 入口为 verify.blueprint 的 work_entry、work_field、work_receipt、work_lineage。实际模型、真实岗位、费用和业务采用须另附同版原件。

蓝图可能先于派工视图写入成功。此时用原键恢复。对 `_work`，原键还绑定原派工、最终经办与每轮退改和审批。派工回执的 `workReviewDigest` 按代次覆盖运行、经办人、稿件、审批编号、审批人、结论和反馈。原键重放或原稿回读发现不符时返回 409，不替换已采纳产物。后到的计量仍按当前原件展示，不作审批依据。普通派工沿用原键及回执格式。

`blueprint_projected_work_replays_only_after_live_authorization` 以两次独立应用装配和回环 HTTP 核对失权、失联、原键、错公司、他人待派队列与源记录变化。上述 Guild 用例再用隔离数据库验证器中断派工回执写入，保留已写蓝图。替换审批人、经办人、批准编号或前稿均不得恢复，原稿可恢复且不重复建单。

旧 BSON 无 work 和 outputs 时仍可读。首次新写前升级并排空旧写者，旧程序会拒读含新字段的文档。回退界点为首次新写前，之后保留新读者和原件，禁止删字段倒退。此变更不新增后台轮询、跨公司共享、计费或发布操作。

### 以 AI 员工身份读取本地合成材料（#130）

采样人在模型工作前读取已授权材料。由受信的本机控制器从仓库根调用 `sh infra/local/employee-read.sh`。沿用本地 `APP_DEV_PORT_BASE`，设 `ORBIT_WORK_SYNTHETIC=1` 和单个授权目录的绝对路径 `ORBIT_READ_DIR`。标准输入只传下述 request 对象。纯读取成功时标准输出为一份原始 JSON 响应。受控录入另加 `--record`，只返回经查证的公司记录回执。拒绝或查证中断时退出非零，不返回正文。模型看不到授权目录，工单仍然没有工具。

本机授权人须同时有组织管理权限并持有对应 Guild 成员员工。由授权人在仅控制器可读写的目录预先固定以下文件，禁止把密钥、Cookie、私有目录或它们的摘要放进蓝图、模型输入、网页和公开回执。

* `binding.json` 是本机授权原件。issuer、subject、member、runtime、executionKey、businessKey 固定签发者、所有人、成员、运行端及两把独立密钥的编号。executionStatus 取所有人在授权前查到的唯一 Guild Key 状态原件，要求本把已 works 且无拒绝原因。approvedAt 与 until 使用 Unix 秒。chart、node、department、mapping 固定图版、节点、部门和映射修订。catalog、slug、baseUrl、template、grant 固定本机目录服务、路由、回环地址、路径模板和操作授权修订。
* binding 内的 request 包含 organization、workspace、agent、connection、endpoint、method、path，可另有 query。connection 是组织 UserService 的编号，endpoint 是操作编号。只允许指定 GET 和已展开的路径。收到的选择必须与整份 request 相等。组织图、显示名、密钥名、工作描述和技能均不授予操作。
* 如需限定条数、字段、时段或分页，授权人把具体参数固定在 query 非空对象中，同时在 binding 顶层指定 maxBytes 为正的安全整数。控制器用 curl 的 --max-filesize 限制单次业务响应字节数，超限不返回部分内容。无查询的授权也可指定上限。参数名以 ASCII 字母开头，余下可用字母、数字、点、下划线和连字符。值为不含 ASCII 控制字符的非空字符串。每个值单独编码，代理选路仅来自 connection。调用者缺参、加参、重名、换页或换范围均拒绝。默认仅访问一页，只有下述受控录入明确限定续页时才会再查。服务可返回协议默认字段，交给模型前仍需按当前定义选择允许列。
* `execution.json` 和 `business.json` 各保存一份签发记录，包含 id 与 full_key。分别对 `jq -c .` 输出（含行尾换行）取 SHA-256，固定为 binding 的 executionDigest 与 businessDigest。`operator.json` 保存同一授权人的 NyxID user_id 与 access_token，`browser.json` 保存本地 Orbit 登录 cookies。两份会话失效即停。录入时用管理员的 Orbit 会话写公司记录，员工的业务密钥仍限于原 GET。

每次先核前次认证，再凭员工自己的执行身份核本人、工作区与成员。只接受单页可完整核对的成员名单。Orbit 从只读清单核对组织连接唯一有效，再按同一连接编号查 NyxID 详情，避免列举密钥时触发开通。核对独立的单服务单端点只读权限、有效期、部门和当前可派资格后，再查员工开关与原认证时间。仅用该员工的业务密钥经 NyxID 取数。回查与代理收件之间仍有时间窗口。停用员工不会自动撤销已发的 NyxID 密钥，另须在签发方撤销。该入口仅供本地成员所有、自行接单的员工使用，不能证明工作区所有员工的 Key 通过 #28，也没有授予写入、付费或外部网络操作。

本机的规划执行端与简报执行端通过运行方环境选择 `ORBIT_CODEX_MODEL` 与 `ORBIT_CODEX_EFFORT`，默认 `gpt-6.2-sol` 和 `high`。推理强度仅接受 `low`、`medium` 或 `high`。新调用分别在执行目录的 model 和 effort 保留请求值，旧回执不补写、不重发。模型侧的实际执行、费用及采用另核。独立模型服务使用[本机服务配置](../docs/reliability-lab.zh.md)，业务记录和工单不能覆盖这两类设置。

### 受控录入与交付路径（#130）

仅当授权人在同一私有 binding 固定了 maxBytes 和 capture 时才能使用 `--record`。这种绑定拒绝纯读取，防止直接输出整页。以下是一个映射示例，所有路径都按字面分段，不能放表达式、脚本或网址。

```json
{
  "key": "snapshot-1",
  "version": 8,
  "view": "selected",
  "rows": ["items"],
  "match": [{"path":["id"],"equals":7},{"path":["owner"],"equals":"mine"}],
  "fields": {
    "title": [{"path":["parts",0,"title"]}],
    "origin": [{"literal":"编号 "},{"path":["id"]},{"literal":" · "},{"observedAt":true}],
    "when": [{"observedAt":true}]
  }
}
```

控制器先核当前发布版、唯一视图、可见列和必填项。rows 指定响应中的数组。match 至少有一项，所有值必须类型和值都相同，且整页只命中一行。fields 按目标列把源字符串或安全整数、固定说明和本次读取后的 UTC 时刻依序拼接。至少有一项来自源字段。只接收文本、日期时间和选项。空白、缺值、行号歧义、列越界或授权变化都停止。写前重验员工和服务权限。公司原 create 接口按读取前的修订、数据类型和管理员权限决定能否保存。员工读取、权限重验和公司写入之间没有跨服务事务。

需要关联已有记录时，由授权人在 capture 另给 `"links":[{"edge":"basis","target":"aaaaaaaaaaaaaaaaaaaaaaaa","view":"sets","state":"open"}]`。省略表示没有关联。指定时必须有 1 到 64 项，同一关系和目标组合不得重复。调用服务前，按当前公司、发布版、关系方向、数量上限、目标类型与指定状态校验。目标须为唯一普通实例，且目标视图有同号、同状态、可见值一致的唯一行。目标已暂停或无法读取暂停清单时，不向业务服务发起采集。其他目标暂停不影响本次授权。目标编号不能从服务响应、模型或请求参数指定。写入只提交 edge 和 target，沿用公司的条件写与权限。这里登记的是授权人选定的关系，不能单凭关联证明采样完整、来源相同或内容已获准。

同一授权目录内按 key 互斥。首次查到该键已有回执就停止。写前在原目录保存完整绑定与选列后的请求，原始业务响应只在临时目录处理。保留原目录和原键，遇到断线或未知结果只按原键读回，核实回执、版本、唯一记录、完整关联和视图列值。查不到或不一致时保留待查，禁止换键补发。进程被强制终止后若遗留锁，须先核实进程结束及原请求的状态。授权或发布版已变时，由原管理员经公司原键查询入口核对历史。

#### 指定取样范围和续页上限

采样员可以在私有 capture 里增加 page，把同一个响应中的多条记录按同一时刻保存。没有 page 时仍要求唯一命中。可编辑示例 [operations.sync.json](examples/operations.sync.json) 对应本机合成时间线。使用前由授权人核实账号、作者编号和原有读取范围。把 query 放入获准的 request，另取 maxBytes 和 capture，补入本次独立的 capture.key 及当前发布版 capture.version。示例没有身份或密钥，安装公司数据不会开通服务。

```text
采样员 ──授权范围──> 首次 GET ──行数、归属和选列──> 本页投影
                                                 ├─ 页有误或重号 ──> 停止，零写入
                                                 ├─ 准许且仍有下页 ──> 重新核权，取下一页
                                                 └─ 无续页或到达上限 ──> 保存选列和每页范围
                                                        └─ 逐笔核权，条件写入
                                                            ├─ 回执未知 ──> 原号查回
                                                            └─ 逐笔一致 ──> 返回成员编号
```

* page.count、next 和 errors 分别指定响应中本页条数、续页标识与错误列表的路径。rows 必须给出数组，长度等于 count。每一行都要满足 match。缺行、混入他人的行、错误列表非空或无效游标都会中止。空页返回零条。续页标识必须是无控制字符的非空白字符串或不存在。
* 默认只有一页。若已有相应读取授权，可在私有 capture.page 内加 `"follow":{"parameter":"pagination_token","pages":2}`。pages 为 2 至 64，含首页。parameter 沿用 query 命名限制，且不能与固定参数重名。控制器将上一页返回的标识单独编码为该参数的值。每次续页前重新核实原绑定、身份和授权。临时目录以外的控制器回执与预留均不保存游标。
* limit 为本次累计上限（1 至 64）。例如 query 每页 5 条、pages 为 2、limit 为 10 时最多取两页。到达任一上限即停，最后一页若仍有下页则 more 为 true。单页响应使总数越界、游标循环或跨页编号重复时整批拒绝，不截取部分行。所有页都通过后才开始写。续页回执另有 pages，每项含 count、at 和 more，按页顺序定位 records。采样时间和续页提示按各页响应单独记录。不同页可能对应不同的源状态，不能据此宣称已冻结。
* page.identity 指向从源字段生成的可见列。同页该列的值不能重复。stable 列与当前视图内同标识的已知值逐项比对。旧值缺失时可以补充，新旧冲突时整页停止。每次读取另存观测，保留旧记录。
* 可选的 page.variants 声明按行增加的列。when 按 path 与 equals 精确比较，或用 absent 为 true 判断字段确实不存在。存在但为 null 不算缺省。每行须唯一命中，各分支都要满足当前必填列约束且不能覆盖共用字段。字段片段也可给出 more 与 end 两段文字，分别表示有无续页。示例根据模拟服务默认返回的引用关系首项分类。没有续页只说明本次响应没有下页标识，不能证明历史完整、无付费干扰或其他来源已经取齐。
* 回执含 count、more 和按响应顺序返回的 records。首项使用原键（最多 97 个字符），后项在原键后加 _2、_3 等序号。各键独占，不能与别的请求共用。各次写入分别提交，任何一项失败时前项仍可能已保存，不能据此固定整组。授权目录中的 attempted 是已预留的行数，含结果未知的请求。普通 `--record` 重入只核对已尝试的项目。仅在原目录、原绑定与原请求上使用 `--resume`，逐笔按原键核实后，才会开始从未发送过的后项。两种恢复均不重新采样。失权、缺回执、已发布版本改变或记录不符时停止。并发改动导致修订冲突时保留已存原件，不能改写原请求或重发。
* 从第二条开始，每笔新写入先等待，再核对原号未用和当前授权。本机控制器通过 `ORBIT_READ_SPACING_SECONDS` 设置两笔操作间的最短等待秒数（0 到 9999，默认 20）。该间隔给身份服务留出处理时间，不重试失败请求，也不会延长会话或授权。在大页开始前核对剩余时间是否足够。

公司产出在正文上方列出原始记录和实际交付路径。每一步按同公司、同主体的已核工单和明确的上游产物编号连接。只展示已获准清单内的交付，点击另一件产出时另行核权读正文。并列的后续产出各自引用当前交付。台账里的普通文字引用、待派任务和渠道送达分别核对。

读到通过稿后，可以沿输入记录的当前引用，直接打开所列的成员原件。界面只展开一层多目标关系，按原顺序列编号、当前状态和目标视图 latest.at 指定的时间。只有来源视图选中的选项可作为组标签。成员有重号、失去投影、暂停或目标视图不唯一时，整组不展示。编号相同的业务对象在不同时间保存的多份记录各有独立入口。这里沿用当前工作区可见范围，不另查正文，也不把一组链接当作模型读过所有原件、样本完整或获准发送的依据。

## 创办协议、改章与表决（#40、#41）

最小反例是 60 份权益的持有人提议把门槛从三分之二改到三分之一。若先套用新规则，他能单方面让自己的改章通过。这里在召集时冻结当时有效的机构、投票人、门槛和议案。60 票不足，60 加 10 才达到原门槛。公布于第 144 秒而生效于第 150 秒的版本，在第 149 秒查询仍返回旧版。

```text
公司成员 -> /zh/blueprint?organization=<UUID>&governance=1
         -> 同一公司 /blueprint/governance
            GET getOrbitGovernance 可传 at（Unix 秒）
                -> 使用当前权限读台账，active 指向指定日期有效的版本
            POST commitOrbitGovernance 携 Idempotency-Key、expectedRevision 和 action
                -> 创建人原件 + 创办协议 -> 全部权益人直接同意 + 独立审查
                -> 已有章程 -> 适用条款 -> 机构 -> 召集人
                   + 禁止、未指明机构或须适格判断 -> 不受理执行
                   + convene -> 议案编号、原制度版本和记录日票权快照
                       -> review / delegate / vote / withdraw
                       -> conclude -> 失败记票，无执行任务
                                   -> 通过记票，保留原议案和一份执行任务
                                      + 资本或章程变更 -> 追加制度版本
                                      + report -> 登记指定执行人的报告，签署仍未核
```

初始授权取自建司模块 companyOpenings 中签发方、组织、主体和 created 同时匹配的原件。对应公开合同是 getCompanyOpening。仅绑定已有公司、管理员身份、待确认的创建请求或蓝图中的角色名均不能发起创办协议。仍须通过公司模块对当前个人和组织成员资格的核对。访客无权访问。有席位、权益、召集或审查职责的人可查治理台账。其他受托人和执行人只读相关议案及关联版本。初创文书尚未生效时，按明确列名的当事人开放。当前实现依赖联合环境中建司模块写入原件，独立树只读该集合。

同一份数据模型提供独资、合伙、董事会起点，网页允许编辑条款、机构及规则的 JSON。条款包括原文、来源、责任人、层级和适用动作。法定、章程、部门依次收窄权限，低层不能扩大权限或替换有权机构。qualified 保留给适格判断，prohibited 禁止，delegable 与 reserved 都要走指定机构。没有实现对外授权。改章不能删除原法定约束、替换审查人、改辖区或改持股。初版与改章需要指定的独立成员提交依据，系统只核对身份与引用。未知辖区、缺依据、缺审查不自动通过。未接辖区法规库、职业资格或签署服务，内部审查不构成法律意见。

表决从 opens 起到 closes 前，时间均由服务端核对。opens 为 0 表示立即。机构的通知期、书面许可、法定人数、人数或权益计票、类别否决、分数门槛及唱票时限随版本冻结。创办协议要求全体直接同意，截止后唱票窗口为一天。后续按原制度的 countWindowSeconds 执行。全部表态后可提前唱票。弃权计入到场，回避移出分母和到场人数，法定人数保持原数。一致同意要求全体明确同意。每个主体和代理人限一票，代理有期限且不能代理回避，受派执行人不得批准自己的事项。撤回后另立新案，原票不转移。改章公布时，旧制度下未决事项须重新提案。发行给已有持有人，转让限同类且转出人本人同意并保有正份额。暂不支持退出、新增持有人、跨类别转换或自动变更 NyxID。

参照 [FRC 2024](https://www.frc.org.uk/library/standards-codes-policy/corporate-governance/uk-corporate-governance-code/) 对宗旨和职责的区分、[COSO](https://www.coso.org/internal-control) 对内部控制的说明和 [DMN 1.5](https://www.omg.org/spec/DMN/1.5/) 对决策建模的表达。实际权利取自公司原件。沿用 #16 版本台账和 #37 代理期限判断。对照 chrono-kameo-es 订单演练的受理、持久化与回执恢复，治理与蓝图共用租户的多数派条件写入，命令结果与执行任务同写。失去响应后相同主体用原键同参重送。网页在本次页面存活期间保留重送数据。旧文档缺 governance 时按空台账读取，启用前需要全部写入副本识别新字段。治理数据不进入管理员蓝图快照。

| 验收 | 技能与方法 | 可核对证据与缺口 |
| --- | --- | --- |
| #40.1 | prd-development、app-frameworks、openchrono:architect、openchrono:verify | foundingTerms 和 missing_law_lower_override 核对起始条款。blueprint_governance_one_template_three_constitutions_and_sole_controls 在三个独立 MongoDB 库导入同一 brief 第 1 版。全部权益人直接同意并经独立审查后，重建应用再提案。独资 100/100 通过，合伙 65/100 未达三分之二，董事会持有 30 和 10 份的两席按人数 2/3 通过。浏览器会话与签名代理均用合成身份 |
| #40.2 | openchrono:interrogate、openchrono:implement | no_implicit_jurisdiction 和 amendment_cannot_erase 验证辖区未知、需适格判断、缺条款、伪装动作和移除法定限制 |
| #40.3 | openchrono:verify | missing_law_lower_override 返回 articles/0 与 articles/5 两端位置。逐条核对相同动作的上层限制 |
| #40.4 | openchrono:implement、openchrono:verify | old_amendment_rules 检查旧门槛、有效日期和历史不变。独立审查、创办全体直接表决与原件分离 |
| #40.5 | openchrono:verify、openchrono:ship-change | blueprint_governance_routes 从服务发现进入双端，验证 pending 和无创建依据拒绝、越权、过期、跨组织。缺真实 NyxID 多主体、资格核证及生产证据 |
| #41.1 | app-frameworks、openchrono:architect | issuance_dilution_and_transfer 对比记录日 60/30/10、增资后 60/30/30、转让后 50/40/30。拒绝超额，保留原快照 |
| #41.2 | openchrono:interrogate、openchrono:verify | threshold_recusal 和 headcount_tie 对照 60 失败、70 通过、90 遭类别否决、回避、平票、法定数、一致及书面规则 |
| #41.3 | openchrono:implement、openchrono:verify | withdrawal_deadline 与 threshold_recusal 检查重投、代理到期边界、回避、撤案与改稿 |
| #41.4 | openchrono:implement、openchrono:verify | 双端竞争同一唱票键，只产生一份任务。threshold_recusal 拒绝重复和越权报告。下述联合候选的议案 38 在 r43 通过，越权代报 409，r44 登记内部报告，r55 仍可按议案号回查。任务保存在决议内，外部派发、实际履行和签署均未核实 |
| #41.5 | openchrono:verify、openchrono:ship-change | 合成身份加真实 MongoDB，双端同时间读回逐字段一致。Chrome 回放内部报告，真实多机构、多主体、外部执行与生产仍缺原件 |

verify.blueprint 中 #40 使用 governance_access、constitution_authority、charter_terms、assembly_rule、constitutional_limit、statute_preserved、valid_edition。#41 使用 notice_period、proxy_grant、approval_actor、ballot_open、voter_eligible、assembly_pass、voting_threshold、motion_current、resolution_ready、governance_count_time、capital_update 和 report_once。乘积按无溢出的整数交叉相乘。投票聚合、条款与身份证据映射、MongoDB、服务端时间和外部资格均需分别验证。

补充实机证据。#40、#41 在联合候选 `9a26a21464a4df3a31955bd20c3cc276977f1bc7` 的独占第四公司走通 Chrome、个人代理与四个合成账户。从 r12 空白至 r55 生效 v50。未知辖区 409，冲突条款定位 0 与 5，独立成员审查及全体持有人同意后生效。60/100 未通过，70/100 通过，份额从 60/30/10 到 60/30/30，再到 50/40/30。撤案后的票不沿用，超期代理 409，回避后 90/90 通过。旧制度按 80/120 通过改章，公布后 9 秒生效，新制度 90/120 遇类别否决。双端历史查询核对同一秒，原 NyxID 角色保持不变。详见 [#40 记录](https://github.com/ChronoAIProject/chrono-orbit/issues/40#issuecomment-8269757446) 与 [#41 记录](https://github.com/ChronoAIProject/chrono-orbit/issues/41#issuecomment-8269757850)。独资、合伙的不同模板组合仍以本地测试为据。

## #42 和 #43 的权责矩阵与停机

经办人换一个会话就能投自己的审批票，或者值班人停机后已发送的动作失去查证入口，都会让公司无法可靠处理业务。经办人与审批人按同签发方、同公司中的主体及转授链分离。值班人员只在生效版的 officers 列名，管理员、持股、席位、Guild 绑定本身均不授予该职权。先读原条款，再决定动作。

```text
原制度下的改章决议 + 独立审查  --> 生效章程 controls，动作绑定同名条款
网页或 NyxID 个人代理           --> 公司实时查本人、组织和绑定，按需查组织图与任职
   |                                     |
   +-- 承办或审批 --> 业务对象、金额、版本与主体逐层核对
   |                   +-- 互斥或失效 --> 拒绝，保留未决与当时依据
   |                   +-- 限制事项 --> 适格交接或禁止
   |                   +-- 低风险且有额度 --> 内部授权
   |                   +-- 超额或须分离 --> 问责审批 --> 按制度独立复核
   +-- 值班人 --> 停机命令 --> #36 待派发与 #38 新发送重新核对
                              +-- 已在途 --> 原键查证，独立回执登记
                              +-- 恢复 --> 风险处置与未决清单同版记账
```

职责参考 [GitLab DRI 与 RACI](https://handbook.gitlab.com/handbook/people-group/directly-responsible-individuals/) 和 [COSO](https://www.coso.org/internal-control)。风险边界对照 [FRC](https://www.frc.org.uk/library/standards-codes-policy/corporate-governance/uk-corporate-governance-code/)、[NIST AI RMF](https://www.nist.gov/itl/ai-risk-management-framework) 与 [ILO](https://www.ilo.org/topics-and-sectors/safety-and-health-work)。这些材料没有授予任何公司或员工实际资格。沿用 #16 及 #40 的租户文档、版本条件写入和原键回执。对照 chrono-kameo-es 订单演练，单公司的同一业务对象和原决定必须同写。另建消息消费者会分离授权与回执，故继续用已有 Ledger。控制额度只判断能否自主办理，资金仍归预算模块。

从 `/{locale}/blueprint?organization={uuid}&governance=1` 的条款编辑器按原程序提案。在条款中添加有权机构的 delegable 动作，给同版文书加 controls。可直接参照 api/tests/blueprint_controls.rs 的 matrix 和 api/tests/blueprint_channels.rs 的 routine、sign。rules 每个动作一条。grants 为列名的 handle、approve、review、consult、inform 五类分工。via 指同一规则的来源键。每一级都要允许下一跳、保持同角色和同一实时查证条件，不允许循环。每跳分别检查对象清单、金额与左闭右开的 Unix 秒区间。审核轨迹保存当时的主体、逐级授权、制度版和服务端观察。独立复核也要避开经办人和审批人的链。旧版本没有 controls 时不改变原业务，启用前须确保全部写入副本都识别该字段。

网页 `?organization={uuid}&controls=1` 和 `/api/v1/companies/{organization}/blueprint/controls` 同源。NyxID 发现 getOrbitControls、commitOrbitControls。GET 先返回可见的个人授权、候选岗位 selectors 和候选动作 next。带 URL 编码的 need JSON 核对岗位后再读，POST 带原 need、expectedRevision、edition、action 及 Idempotency-Key。值班动作可用仅含 scope 的个人条件。调用方不能传入在岗事实、角色或成功凭证。控制请求只调用一次 companies::responsibility_context，防止重复消费代理断言。涉及图时核对当前生效版本、节点、边的来源及范围。指定员工时还要求管理员本人，核对工作区、岗位、组织图、任职、技能、服务和 Guild 可接工名单。候补处理人不充当在岗员工。命令结果未知时用相同个人、原键、同一输入恢复，网页只在当前页面保存重送参数。

process 一次最多 100 个对象。相同动作和对象只接受一个案子，后续审批须保持原金额、流程运行和应急编号。低风险且可逆、制度不要求分离或复核时，按动作累计已自主获准的金额，改章不会清零。单笔和累计上限均为最小单位。超过自主额度进入等候，超个人权限直接拒绝。不可凭任意凭据标记实际履行。签署、体检和交货进入 handoff，禁止条款进入 prohibited。应急授权限于其他主体的单一对象、指定版本、事由、金额上限及截止秒，不能绕开岗位授权、停机或法定限制。

有关联流程时须先有 #37 允许的匹配决策。启用矩阵后，#36 和 #38 新发送还需每个决定都有同运行、同对象、同动作、同额且有效的内部授权。删除矩阵不会自动恢复旧发送。岗位事实不能从旧步骤推到发送时刻，无法重核的自动派发冻结。员工、流程和全公司停止可以重叠，恢复仅解除指定一条。无法从部门确定受派员工时，员工停止也冻结身份未明的候选派发。已读服务回执仍可入账。恢复前须提交当版全部未决键及处置说明，恢复不清除待核或替代外部查证。外部传输和本地条件写入没有跨服务原子保证，已过最后发送检查的在途请求须逐件查证。未接实际职业资格证明与实物查验服务。

| 验收 | 技能与方法 | 行为证据与尚缺条件 |
| --- | --- | --- |
| #42.1 | prd-development、openchrono:interrogate、openchrono:implement、openchrono:verify | blueprint_controls_across_sessions 核对个人代理与会话。controls_separate_the_maker 在双副本用两个已上岗员工切换岗位，按 #29 核实同一员工换绑前后仍不能自批，未决时冻结。咨询和知会均不能经办或审批，另单具名审批通过。Guild 与身份为合成夹具，未验真实运行端 |
| #42.2 | openchrono:architect、openchrono:verify | delegation_is_intersection 对照三跳时间、上限、对象、再转授与循环。只支持同一查证条件下转委托 |
| #42.3 | app-frameworks、openchrono:implement、openchrono:verify | inactive_position 与 delegation_is_intersection 验代理到期、版本错误、缺在岗或离岗、候补接续与已办依据保留。另用独立数据库和授权夹具核对现场任职与停职 |
| #42.4 | openchrono:interrogate、openchrono:implement、openchrono:verify | #40.1 同一独资版只向同一人授予经办和审批。要求分离的 10 等待，自批 409，值班人代批 403。可逆低风险动作单笔和累计上限均为 10，单笔 11 等待，10 一步内部获准，再加 1 等待。重建后四案原样保留。另见 actor_and_ancestor_separation 和 batch_waits_on_item_twenty_one |
| #42.5 | openchrono:verify、openchrono:ship-change | OpenAPI 发现，双会话与个人代理、跨租户 404、失效 401、降权 403、同键恢复，Chrome 用 MongoDB 结果回放。真实两端、现场岗位和生产仍待验 |
| #43.1 | prd-development、app-frameworks、openchrono:verify | 双端同键并发一批 21 件，前 20 件每件 10，累计 200，最后一件等待。独立断言整批失败不留部分结果。未证实真实员工无人值守履行 |
| #43.2 | openchrono:architect、openchrono:interrogate、openchrono:implement、openchrono:verify | verified_service_access_only 核对员工的 #28 服务端点已验证、在岗且内部单获准。签署、体检和实物交货均止于 handoff，两端自报完成被拒。external_obligations 另验禁办。blueprint_regulated_requires 验 #68 合成签收前后控制记录相同。未核现实资格及履行 |
| #43.3 | openchrono:implement、openchrono:verify | separate_stops、stop_fences、blueprint_controls_across_sessions 验三类停止、授权后才出现的 Guild 候选、停机回执、合成效果数 0/0/1。待真实 Guild、员工与发送竞态实测 |
| #43.4 | openchrono:interrogate、openchrono:verify | batch_waits、separate_stops 验无事由、零额、到期、自授和缺清单被拒。控制记录与恢复不覆盖原凭证 |
| #43.5 | openchrono:verify、openchrono:ship-change | 两端服务发现、可见数据分离、旧键冲突、Web 经办与值班视图回放。实际外部效果、真实委托、生产未验 |

verify.blueprint 生产判断覆盖 duty_observed、duty_shape、duty_identity、duty_visible、duty_distinct、duty_path_time、duty_link、duty_covers、duty_step、duty_outcome、duty_gate、control_actor、matrix_rule、assignment_key、routine_allowed、within_allowance、allowed_internal、exception_window、exception_live、stop_target、stop_applies、resume_ready。严格验证范围是这些判断及整数边界。集合遍历、数据库事务、授权事实与执行时刻仍由行为测试和外部原件核对。

## #44 目标树与经营计划

经营负责人要在额度 2000 下选择三项各 1000 的项目。只按分数会丢掉零分的安全义务。沿用 #16 单公司文档和原键回执，在同一写入中冻结目标树、证据、项目选择、章程授权和前版引用。参考 [Amazon](https://www.aboutamazon.com/about-us/leadership-principles) 从客户需求出发，按 [SAP](https://www.sap.com/resources/sop-sales-and-operations-planning) 的供需平衡思路重估计划，按 [FRC](https://www.frc.org.uk/library/standards-codes-policy/corporate-governance/uk-corporate-governance-code/) 区分目标责任与实际授权。评分是本项的透明排序规则，不声称组合全局最优。未动用预算或 #45 资金。

```text
网页 strategy=1 或 NyxID 个人代理
   +--> GET blueprint/strategy?year=2027 --> 本人年度授权、冻结各版
   +--> POST blueprint/strategy/preview --> 目标到项目映射、去重读数、入选与放弃理由
   |      +-- 证据空、指标孤立、同事件矛盾 --> 422 定位输入
   |      +-- 义务超额或超风险 --> blocked 列明项目
   +--> POST blueprint/strategy + 原键 --> 现场重算及检查版号
          +-- 义务未满足、前版变更 --> 409，原版不变
          +-- 冻结成功 --> 同年首版 baseline、直接前版 parent、受影响部门和回执
```

在公司生效章程内用 delegable 条款和 internal 规则指定 annual_plan。个人授权的 need.scope 同名，objects 列出年份字符串，示例见 blueprint_strategy.rs 的 mandate。办理须为具名 handle、低影响可逆、无需独立审批复核且上限在每层授权、单项和总额内。一个年度预测替换同年的计划上限，不增加支出。未知岗位与要求独立流程的规则不直通。目标责任人 UUID 和部门为计划记载，不授予组织职权。每个目标的各部门按相同事件键报送一个观测值，同键同值只计一次，无读数保留未知。受影响集合比较新旧项目、祖先目标及分配。

| 验收 | 技能 | 行为证据与边界 |
| --- | --- | --- |
| 1 | prd-development、openchrono:interrogate | invalid_forecasts_and_missing_authority 拒绝循环、孤立、缺证、无退出条件、无效日期和授权失效。目标含基线、目标值、单位、责任人、来源与期限 |
| 2 | openchrono:architect、openchrono:implement | immutable_baseline_and_event_totals 保留零分义务，需求 10 时 45 分增长入选，20 分维修放弃。额度 999 或义务超风险禁止冻结 |
| 3 | app-frameworks、openchrono:verify | blueprint_annual_baseline_dual_channels 查 v5 到 v6，需求 1 时增长降至 9，维修入选。销售与运营被列出。第三版仍引用首版 |
| 4 | openchrono:implement、openchrono:verify | 10、10、20 来自两事件，汇总 30。第二项改成 99 定位冲突并拒绝 |
| 5 | openchrono:verify、openchrono:ship-change | 发现操作、会话与代理同键回读、旧版拒绝、越组织 404、失效 401、降权 403。Chrome 合成回放，联合组织图、真实身份、多副本及生产待验 |

verify.blueprint 严格根包含 finance_duty、plan_ready、goal_path、project_ready、plan_preserved、forecast_base、unique_reading、demand_score、fundable 和 allocate_project。后者证明额度守恒与必选失败，不报告未证明的整体最优性。图索引、排序、序列化、时钟和 MongoDB 按源码摘要登记并另做行为验证。

## #46 凭证、收入递延与关账

预收 1200 当天若直接入收入，就会把尚未交付的 1100 也算入首月业绩。财务人员需要从试算表逐条回到业务原件。沿用 #16 同一租户文档、版本及业务对象，保存源事件、分录、原键回执和具名审批链。按 [IFRS 15](https://www.ifrs.org/issued-standards/list-of-standards/ifrs-15-revenue-from-contracts-with-customers/) 区分合同、义务、分摊和履约，参照 [COSO](https://www.coso.org/internal-control) 分离经办与审批。实现限单年度单项义务、连续月份等额履约。准则和辖区为本公司记载，外部凭据仅作引用。未作地区合规或外部独立核实声明。#45 独立处理资金，此处不会调用收付。

```text
公司实时成员 + 本年度 journal 授权
  +--> review 发布科目版本和成本中心，旧合同沿用原版
  +--> handle 以蓝图实例、对象版本、原金额字段和凭据制单
  |     +-- 来源重复、缺依据或关账 --> 拒绝，原账不变
  |     +-- 独立 approve 核对原件、借贷、授权时效和重算分录
  |            +-- 规则要求再复核 --> 独立第三人 review
  |            +-- 驳回 --> 留痕，不入总账
  |            +-- 过账 --> 试算表、明细和收入递延，冲销另记反向凭证
  +--> review 关账至月份 --> 有待决凭证或应履约而无凭据时拒绝
```

网页用 `?organization={uuid}&accounting=1`，服务发现 getOrbitAccounting 对应 GET blueprint/accounting?year=2027，commitOrbitAccounting 对应同路径 POST，逐次携带年度、章程版、期望总版本和原操作键。章程用 delegable 条款、internal 规则、同名 action 与 need.scope 为 journal，objects 列年度字符串，授权链逐层检查有效期、金额和主体。参见 blueprint_accounting.rs 的 rules、source 与 settings。业务原件需包含 money 字段，币种及金额精确匹配。发票记应收，已全额预收记现金，分别贷合同负债及税。仅在提供履约凭据、独立审批后才借负债贷收入。

| 验收 | 技能 | 行为证据与边界 |
| --- | --- | --- |
| 1 | prd-development、openchrono:architect | missing_or_unbalanced_evidence 验证首月现金 1200、收入 100、负债 1100，十二期后负债 0，欠缺履约拒绝关账 |
| 2 | openchrono:interrogate、openchrono:implement | 每张凭证分别验证借贷，首月累计各 1300。同键双端并发同回执，重复投递及失衡拒绝。冲销只追加相反分录，限同源最后一张仍有效的原凭证，履约冲销限原月 |
| 3 | openchrono:implement、openchrono:verify | half_up_foreign_discount 扣折扣 111−10 后按最小单位比率 3/2 换算，半入为 152。税率 1000 基点得 15，三期按余数优先分 51、51、50。退 20 冲税 2，先抵应收再退现金。收 100 后坏账 45，冲销后应收恢复 45 |
| 4 | app-frameworks、openchrono:verify | blueprint_accounting_source_approval 逐科目反查凭证、原实例 v6、科目 v8、经办、复核及凭据。Chrome 从收入 301 追到凭证 11，再从同源查到 9 和 11。third_review 与 old_contract 分别核对三人分离及旧约留版 |
| 5 | openchrono:verify、openchrono:ship-change | 发现接口、越组织 404、失效 401、降权 403、伪造行 422、关账后 409、同键恢复，真实 MongoDB 配合合成身份，Chrome 回放。真实双端、外部证据、生产和多副本仍待复验 |

verify.blueprint 新增 period_open、journal_terms、journal_unique、voucher_balanced、debit_side、sale_terms、journal_decision、adjustment、delivery_slot、reversal_allowed、journal_round、delivery_amount、source_money、chart_change、journal_final、month_closable、schedule_complete、refund_credits。交易与税额按非负整数、四舍五入和安全整数上限执行。账套索引、序列化、凭证行映射、时钟及数据库操作另有源码摘要和行为测试，未证明完整账务系统。

#44 和 #46 已追加第四公司隔离验收。[年度计划](https://github.com/ChronoAIProject/chrono-orbit/issues/44#issuecomment-8270393243)在 823f64a5 冻结 v71、v72。[总账](https://github.com/ChronoAIProject/chrono-orbit/issues/46#issuecomment-8270454164)在 a1107216 首月过账八张凭证，借贷各 1730，关账至 r101。关账备注中的 nine 是输入笔误，按不可变的过账数组计数。

## #47 收付款和差异

最小反例是模拟银行已扣款但未回包，经办再次发起付款。另一个反例是原扣款凭证刚过账，明知银行退票却仍显示结清。沿用 [COSO](https://www.coso.org/internal-control) 的职责分离和 [采购流程](https://handbook.gitlab.com/handbook/finance/procurement/) 的原单、审批与付款证据。以 #46 同租户凭证为依据，#38 区分受理和效果。无真实划款能力，不调用资金账本，不采信客户端声称的扣款成功。

```text
原实例金额与费用凭据 --> #46 经办制单 + 独立过账
  +-- 应收 --> 登记到期日，按原流水号逐笔导入手工收款凭据
  |    +-- 错对方、错币种、错账户、超余额或未知来源 --> 挂账
  |    +-- 匹配 --> 核销凭证经独立过账 --> 余额、账龄、催收和预计收款
  +-- 应付 --> 申请固定受益方、账户代号、期限和处理方式
       +-- 法定工资或仅申请 --> 保留申请，无法发送
       +-- 模拟 --> 独立批准，按章程再复核，原经办另有模拟权限
            +-- 原键多数确认 --> 仅首次写入者可提交合成银行
            +-- 回包丢失 --> 只查原键，缺证保留未决
            +-- 独立查证匹配 --> 原扣款过账 --> 退票或退款另记反向凭证
```

网页入口 `?organization={uuid}&settlement=1`。服务发现 getOrbitSettlements 和 commitOrbitSettlements 对应 GET blueprint/settlements?year=2027 及同路径 POST。请求携带 year、edition、expectedRevision、action 与 Idempotency-Key。沿用年度个人授权，action 与 need.scope 均为 settlement，objects 列年度。handle 申请、导入和生成凭证，approve 独立审批，review 额外复核及原单查证。制单还需 journal.handle，过账走 #46。受控模拟需另有 simulate_bank.handle，要求复核时由同一个独立复核人在两项范围内查验。收付界面使用合成代号，paymentsEnabled 恒为 false。

| 验收 | 技能 | 本树原件与使用边界 |
| --- | --- | --- |
| 1 | prd-development、app-frameworks | receivable_is_not_settled 与 blueprint_settlements_discover 从原凭证 9 逐笔核销 600、400。原键恢复同值，新键重复拒绝，余额 1000、400、0。制单未复核时不减少余额 |
| 2 | openchrono:architect、openchrono:interrogate | self_approval_account_changes 和 additional_review 先拒绝重复报销、自批、账户变更和缺复核。工资及激励分别使用不同制度和费用科目，工资不能走模拟 |
| 3 | openchrono:implement、openchrono:verify | blueprint_bank_debit_lost_ack 与 blueprint_payable_approval 真实 MongoDB，合成银行按签发方、组织和原申请号唯一留存。同键竞争仅一次新写。原件金额改变拒绝，退票待冲销时未决，退款和退票冲销后应付各恢复 1000 |
| 4 | openchrono:verify | 逾期 31 天催收，无法匹配的 500 保留差异且不减应收。挂账和未决扣款阻断相关月份关账。缺发送授权时仅保留申请。缺失的银行证明、争议和未知流水保持待核，未支持强制对消或自动重付 |
| 5 | openchrono:deploy-local、openchrono:ship-change | 本树发现、合成身份双端同值、越组织 404、失效 401、降权 403、冲突 409，Chrome 回放部分核销、挂账、待冲销和应付恢复。真实 NyxID、联合多副本、真实金融机构及生产未验 |

verify.blueprint 证明 pay_request、pay_approval、pay_dispatch、pay_match、pay_clear、charge_allowed、cash_due、remaining_due、statement_status、cash_forecast。移除独立审批条件的变异违反后置条件。数据库原子写、时钟、既有凭证映射与模拟银行序列化依赖运行时和行为测试。应用不验证人工录入凭据的外部真实性。

第四公司在 8436a9f 的补证覆盖上表前四项的合成流程。r101 到 r153，代理和网页读回同值。原八张凭证保留，共二十张凭证，逐张借贷平衡，合计 8930。七笔流水无差异。工资 300 只申请，退款和退票分别恢复 500、1000。未接入真实银行。

## #50 线索与商机

同一位客户在甲公司同意接收服务消息，不能据此让乙公司排队营销。公司管理员从已有业务记录登记访谈证据、分群、活动、负责人及跟进期限。在蓝图的“线索与商机”页和 getOrbitBlueprint / commitOrbitBlueprint 共用公司级权限、预期修订和原请求键。读写入口为公司下的 blueprint，写入 change.kind 为 market，action 如下。只用合成代号，时间为 UTC 秒。拒绝实际外发，负责人代号只记录分工，不授予身份或数据权限。

```text
已发布版本的实例 --> capture 按公司内客户代号归并
  |-- separate 纠错 --> 留原始来源及修订，作废旧许可，拆出的客户从培育开始
  |-- consent 授予或撤回 --> queue 按当前目的和渠道检查
  |     |-- 同一许可仍有效 --> simulate 仅记录模拟结果
  |     +-- 撤回、替换、失效 --> 拒绝模拟，重新授权不恢复旧队列
  +-- advance 记录证据与期限 --> 合格 --> 另一人接手
        |-- 丢单 --> 停止营销排队，重新培育
        +-- measure 固定窗口 --> 首次合格和来源分配
```

| 验收 | 技能 | 判法 |
| --- | --- | --- |
| 1 | openchrono:verify | 每个实例只引用一次。三个来源合并为一个客户，另一个工作区同名客户不变。每个来源保存原负责人和期限，后到的来源不能改变现有跟进安排。拆出后不继承许可，两侧均需新授权 |
| 2 | openchrono:interrogate | 仅最新的同渠道、同用途许可有效，到期秒即拒。撤回传 until=null，模板升级期间仍允许撤回。两端并发写按同一修订竞争。同键重放不能恢复已抑制的消息，服务类独立检查 |
| 3 | openchrono:implement | 步骤保留操作主体、负责人、期限及依据。按首次登记时间在左闭右开窗口内的客户计算，窗口内多次合格只计首次。空样本比率未知。拆出客户按纠错时刻入组。已生成报告固定在原修订，后续可用纠正后的来源另算 |
| 4 | openchrono:verify | 首次合格前的不同活动各占一份，同一活动只算一次。每位合格客户共 10000 基点，向下取整的余数及缺失来源单列未知。移走唯一合格前来源不能把功劳转给后来活动 |
| 5 | openchrono:verify、app-frameworks、frontend-design、openchrono:deploy-local | 双端核租户、当前角色、同键异参、过期和撤回。市场数据不进入模板导出。使用合成数据，真实外发和生产条件待验 |

verify.blueprint 验证录入、拆分、许可截止、阶段转换、窗口、商机比率和份额守恒。数据库写入、身份、时钟和来源集合投影由工作区行为及双端测试核对。重点反例见 blueprint_market、blueprint_upgrades 与 blueprint_channels。

[第四公司 #47 实机记录](https://github.com/ChronoAIProject/chrono-orbit/issues/47#issuecomment-8270995803)对应 8436a9f3。独立 Chrome 查证、退票待冲销、退款、工资只申请和 600 / 400 分笔收款已验证。r153 七条合成流水均核销，20 张已过账凭证借贷各 8930。未发起真实付款。

## #48 月结、合并与现金压力预测

若甲有两张编号不同的 100 应收，仅以金额匹配乙的 100 应付就可能消去错误交易。另一种错误是在集团汇总里暴露乙的客户明细。依据 [FRC 公司治理准则](https://www.frc.org.uk/library/standards-codes-policy/corporate-governance/uk-corporate-governance-code/) 的内部控制要求，保留两家公司各自的截止依据和授权。收入确认沿用 #46 的履约记录，参照 [IFRS 15](https://www.ifrs.org/issued-standards/list-of-standards/ifrs-15-revenue-from-contracts-with-customers/)。本应用生成内部管理报表。计提、折旧、汇兑和地区规则由复核人提供依据，系统不计算法定税款、不执行申报。

```text
单家公司 journal.review --> 预演关账清单 + 本年试算 + 三个 90 天现金情景
  +-- 截止、履约、核销、证据或差异未决 --> 提示阻断，拒绝发布
  +-- 已确认 --> 同一版本锁定期间和发布月报，已关期间可补发一次
       +-- 本公司年度授权 --> 按月看凭证号、科目版本、借贷行和假设
       +-- 下期调整 --> 原凭证冲销另记，原月报保留

同一身份一次验签 --> 核对甲、乙当前角色与绑定 --> 各自生效的合并授权
  +-- 任一侧缺授权或组织不合法 --> 无可见结果
  +-- 双方同月已发布 --> 复算各自原账，匹配对手、编号、币种和方向
       +-- 差额、部分履约或无法解释的税费 --> 拒绝生成合并报表
       +-- 同值 --> 只返回抵销额和合并汇总，原账、客户与凭证均不外传
```

网页入口 `?organization={uuid}&reporting=1`。NyxID 发现 getOrbitReports 对应 GET blueprint/reporting?year=2027，previewOrbitReport 对应 POST blueprint/reporting/preview。publishOrbitReport 对应 POST blueprint/reporting，携带 Idempotency-Key，保留原年度、月份、章程、期望版本、关账依据与情景。getOrbitConsolidation 对应 GET blueprint/reporting/consolidation?year=2027&month=1&counterparty={uuid}。双方分别在未预收销售和供应商应付原凭证中登记 intercompany.counterparty 与 intercompany.reference，按原有权限独立批准。合并专属权限采用双方各自的 consolidate 条款，internal、delegable 和个人 consult，need.scope 同为 consolidate。每层授权的 objects 同时包含年度字符串及 `2027:对方组织UUID`。只授予合并权限的人员不具备本公司明细读取权。

| 验收 | 技能 | 本树行为证据 |
| --- | --- | --- |
| 1 | prd-development、openchrono:architect、interrogate | consolidation_requires_two_current_scopes 验证同号同向、金额不等、编号错、异签发方、异主体、权限失效均拒绝。两方内部往来各 100，抵销后应收应付及收入费用均为 0，两边原账序列化逐字节不变 |
| 2 | app-frameworks、openchrono:implement | monthly_cash_carries_forward 验证首月 0 + 1200 = 1200、次月 1200 + 0 = 1200，次月资产 1200 = 负债 1000 + 权益 200，六行追溯到原凭证 |
| 3 | openchrono:verify | closing_checks_and_dates 先拒绝缺依据、未决差异及未授权。关账后补录拒绝，第二月独立审批冲销恢复零余额，首月报告同值。地区或规则缺失显示待核，即使录入规则也没有法定回执 |
| 4 | openchrono:implement、verify | 月末余额 0，次日收 100，第四日付 130 得首次缺口 2 月 4 日、最大缺口 30。第二日付 200 得 2 月 2 日及 100。第六日付 90 则 90 天内无缺口。假设独立留源，同日净额，天数自月末次日起算 |
| 5 | openchrono:deploy-local、ship-change | blueprint_group_reports_authenticate_once 发现四项操作，合成代理身份只核一次原始请求，两侧各核一次角色。预览、发布和原键恢复跨端同值，未登录或失效 401、无审批权 403、撤销对方成员资格 404、差异 409。Chrome 回放拒绝后移除旧合并结果。真实两家公司联调与生产未验 |

verify.company 证明 company_pair。verify.blueprint 证明 internal_origin、group_authority、report_ready、pair_balance、cash_day、stress_inputs、tax_basis、report_balanced、cash_step 和 cash_gap。删除对方授权判断的变异违反后置条件。数据库、解码、时点、凭证分类和报表组装另以源码摘要与行为测试覆盖。报告只覆盖当前年度账套，年初从该账套零余额起算，权益为本年净损益。跨年结转、多币种集团折算、未标记的往来识别、独立税务核验与外部申报无证据。

## #49 经营例会与改进

收入 1000 已经达标，退款 120 却超过 5%。如果仅凭会议结论或工单完工就推广，第一次试验的 150 退款也会被误判为成功。参考 [PDSA](https://deming.org/explore/pdsa/) 分开执行和学习，按 [DORA](https://dora.dev/guides/dora-metrics/) 的多指标建议同时核对收入与退款，沿 [Dive Deep](https://www.aboutamazon.com/about-us/leadership-principles) 的做法下钻到唯一事件。金额、阈值和业务判断均来自公司的版本和本次输入。

```text
年度 improve 授权 + 当前公司成员
  | 管理员有 Handle 和 annual_plan 读取权
  v
周会、月会或季会 --> #44 当前目标版、负责人、来源、币种和样本
  +-- 样本缺失或未成熟 --> 显示待核，不建单
  +-- 收入不足或退款超限 --> 原因、假设、策略、到期日
       | 同次提交写入 #39 议题和固定版本流程
       +-- 未完成到期 --> #35 定时器按原议题升级一次
       +-- correct 决策 + #42 按对象授权 --> #36 服务端派单
            +-- 回执未知、无授权或记录不符 --> 保持待核
            +-- 已证实失败 --> 保留原工单，可改假设另开新单
            +-- 已证实完成 --> 独立 Review 复测，记录后续会议和学习
                 +-- 缺新样本 --> 不得判定
                 +-- 未达标、超限或退款率变坏 --> 只允许重开
                 +-- 通过 --> 明确选择采纳、撤回或继续试验
```

入口为 `?organization={uuid}&improvement=1`。NyxID 的 getOrbitImprovement 读取 GET blueprint/improvement?year=2027，previewOrbitImprovement 重算 POST blueprint/improvement/preview，commitOrbitImprovement 以同一公司 POST blueprint/improvement 和 Idempotency-Key 提交。两种 POST 均传 year、edition、expectedRevision、action。重算不产生派发，写入时再核对。在未知结果时按同一主体、原键与原输入恢复，重新签发本次请求的代理身份。全部状态随原蓝图同一文档做多数写入和版本比较。原有文档默认为空数组，普通蓝图快照不附带样本。

* launch 选年度计划中的正值收入目标，单位如 USD minor，目标值用于约定时长的观察窗口。固定原来源、基点上限、最小唯一事件数和时延。窗口按 UTC 秒计，含首不含尾。以来源与事件键去重，同键异值拒绝，封存后的来源提取编号和事件不可跨轮再用。退款合计为分子、退款前收入合计为分母。按交叉乘积比较，不截断比例。每条样本收入为正，退款在零及该笔收入之间。数据由经办人和复核人按来源提交，系统未独立验证外部提取的完整性。
* order 使用已发布的手动流程，brief 传入试验策略，金额 0，经 correct 决策到 Guild 节点。经营者在权责页依原授权处理 `meeting-{议题键}` 和同一 run。派发保留原单键，只有对应的授权和服务端回执能作为执行证据。会议周期描述本次决议，未自动发出周期会议邀请。到期升级沿用 #39，未新增调度器。
* study 绑定本轮议题。个人 improve 年度 Review 与经办链、目标负责人分离。复测用执行之后的等长窗口和新原件。通过后选 adopt、withdraw 或 continue，失败仅允许 reopen。结果同时核销该次已完成的会议执行任务，已有跟进记录原样保留。执行核销不代表效果达标。revise 引用上一轮并更换议题、会议、假设及策略，沿用上一份已核实测量。采纳时间为 adopt 结果的 outcome.stamp.at，策略为同轮 order.strategy。保留原计划及历史各轮，不反写财务或市场记录。

| 验收 | 使用的技能 | 本树原始行为 |
| --- | --- | --- |
| 1 | prd-development、app-frameworks、openchrono:architect | no_order_on_partial_stale_or_duplicate_metrics 验证两笔唯一事件 600 和 400，重复一笔仍为 1000，改值、窗口终点、过早与样本不足均拒绝。收入 10001、退款 501 超过 500 基点 |
| 2 | openchrono:interrogate、implement | 收入 1000、退款 120 触发纠偏，责任人取自目标，截止 280。缺样本仅返回 pending。流程或期限不合格时无残留议题和运行实例 |
| 3 | openchrono:implement、verify | blueprint_improvement_two_rounds_across_channels 从计划 v5、流程 v7 到 #15。第一轮重开，第二轮采纳。两轮服务端合成回执不同，复测各有新来源原件，第二轮读回第一轮同值 |
| 4 | openchrono:interrogate、verify | 到期前不升级，到期升级一次。minutes_are_not_evidence_and_worse_refunds_prevent_adoption 验证已有纪要、缺逐单授权、错误工单、撤销、同源旧样本、早于执行及限内变坏均不能采纳。已核失败可修订，未知不重派 |
| 5 | openchrono:deploy-local、ship-change | 合成浏览器会话与代理发现三操作，拒绝未登录、令牌失效、无权、跨组织、重复改值及伪造工单。同键竞争回执相同。Chrome 回放拒采纳、重开和历史。真实 NyxID、外部 Guild、联合副本重启与生产仍待证 |

verify.blueprint 在实际生产根证明 metric_window、metric_event、metric_known、refund_within、refund_stable、improvement_due、improvement_pass、trial_order、trial_execution、trial_reviewer、trial_revision、trial_decision、trial_clearance、trial_goal、trial_input、trial_dispatch。去掉退款率不恶化条件的变异未通过。时间、授权与工作流记录提取、来源索引、序列化及数据库提交依赖源码摘要和行为测试。

## #81 旧写者和新版业务记录

`openchrono:whythishappened` 用旧结构从 MongoDB 重新读取修订 2 后整行编码，复现遗漏 market。仅比较修订号挡不住这一写法。部署方先排空所有旧写者和定时处理，再切换整组 API，保留可恢复原件。新版首次提交随业务修订一起将内部回执字段 operations 写为 operationsV2。未改动的旧行仍可读取。原键、作者、业务修订与网页和代理返回值不变。没有全库预写。

`openchrono:implement` 与 `openchrono:verify` 在 blueprint_prevents_stale_whole_document_writers_and_preserves_prior_receipts 用真实 MongoDB 验证旧回执可复查、旧程序缺少必需字段不能再读新版文档、在途旧写者匹配零条。新程序仅剥离文档主键和派生索引 wakeAt，遇到未知顶层业务模块返回不可用，原行保持不变。新增嵌套字段仍需各自验证。已转换的租户不能直接回切旧二进制，旧节点会返回 503。恢复时使用能读该格式的版本，核对原始回执与切换后已接受的写入，再放流。此测试不覆盖生产滚动升级。

## #51 目录、签约与修订

销售在蓝图的「报价与合同」发布价格，法务在「流程」配置已发布的手动决策。协议标识、SKU 用小写字母开头。流程输入字段仅 brief，首节点是 action 为 quote 的决策表，后续限决策或结束。risk 等于 normal 时可按规则放行，review 时配置具名独立审批席。即使规则错误允许自动放行，高风险报价仍需独立赞成票。按 #42 启用控制时，另核实同一运行、金额及对象 offer-{报价修订号} 的有效授权。

```text
销售提交目录版本、数量、折扣、交期和义务
    +-- 价格低于底线或过期 --> 拒绝
    +-- 最新目录 --> 逐行算价，冻结报价和 #37 审查输入
           +-- 超限或修订 --> 启动新审查，原批准不能沿用
           +-- 审查有效 --> 双方分别签署同一 payload 原文
                    +-- 过期、错版、缺授权或签名错误 --> 无订单
                    +-- 生效 --> 保留原单，另增一笔带签名和前序的订单
                           +-- 显式启动履约 --> #36 待派流程
                           +-- 变更生效 --> 旧版停止新增派工，保留原回执
```

网页和 NyxID 的 getOrbitBlueprint 读取 sales。commitOrbitSales 向 POST /api/v1/companies/{organization}/blueprint/sales 提交 expectedRevision 和 action，用原 Idempotency-Key 及 getOrbitBlueprintReceipt 对账。当前组织管理员可操作。publish 一次发布完整目录。propose 带 terms，replaces 指向同协议最后的报价，basis 由服务器指向上份生效订单。初签前修改仍用 initial。暂停、解约不带行，暂停后只能续签或解约。签约前检查报价和目录仍为最新版、期限、决策回执及撤销。execute 传报价修订号 quote 及 seller、buyer 两份标准 Base64 签名。文书是服务器提供的 payload 字符串的 UTF-8 字节，无 BOM 无附加换行，不能重新排版。签署覆盖签发方、组织、作者、修订、出具时点、完整条款、目录、金额与前序订单。签署应在独立受控设备完成，不向 Orbit 提交私钥。

由部署方统一向所有 API 提供 ORBIT_CONTRACT_SIGNERS JSON 数组，每项含 issuer、organization、party、subject、publicKey、start、until。公钥为标准 Base64 编码的 32 字节 Ed25519 公钥。每方在验签时必须各有唯一有效授权，卖方 party 是本组织，买方是指定客户，主体和公钥都必须相异。时间为 UTC 秒，含开始不含截止。空配置拒绝签约。部署方负责核实签署资格、签发与撤回，服务只验证所给授权和精确签名。没有独立可信签署时刻或司法效力结论。capacity 是提交者的交付能力依据，未独立查验排班。

assign 选择有效订单与已发布的手动流程，brief 只带该版义务，金额取已签报价。运行号由服务端创建，每版订单最多一次，须抵达可交接的 Guild 节点。变更生效时记录前版受影响的运行及已核工单。外部已发但未核结果仍需查证。启动流程不会认定客户验收、结算或自动取消既发工作。

| 验收 | 技能 | 复验 |
| --- | --- | --- |
| 1 | openchrono:implement | blueprint_sales_requires_exact_current_bilateral_evidence 按数量乘期数乘最小单位单价，折扣与税分别按基点四舍五入，税基是折后净额。101−10+7、606−30+43、175+0 共 892。sales_line_limits_are_exact 覆盖半单位、零费率、底价、溢出 |
| 2 | openchrono:interrogate | 到期、低于底价、自批及旧签名拒绝。每次改期和超阈值都新开审查。sales_approval_expiry_and_order_handoff 对照生效边界 |
| 3 | openchrono:verify | 合成独立密钥、真实验签、真实 MongoDB、合成双身份。缺签、签错、旧版签名拒绝。并发同键回执相同，改参拒绝 |
| 4 | openchrono:implement | 原单履约回执 synthetic-sale，增补关联同一运行与工单。暂停、续签、解约后原单和原文不变。工单使用服务端合成回执 |
| 5 | frontend-design、app-frameworks、openchrono:verify | 双语表单与代理发现，按原键恢复。真实对手授权、外部履约、故障切换和生产仍待验 |

verify.blueprint 的 rate_terms、price_round、priced_total、offer_chain、order_allowed、signed_order、obligation_live 证明相应判断。序列化、授信配置、签名库、时间、取数和网络仍需行为测试。

## #52 按交付物验收与移交

最小反例是工单已完成，客户只认可其中两份。报价含三行 100、200、300，允许结算的金额应为 300，第三份签收后才到 600。使用 #51 同一签署入口、#36 工单与原键回查。此处仅记录结算依据，未过账、未支付。

```text
销售在每行指定里程碑、交付物、标准、前提及期限 --> 双方签署同一报价
  | 责任人按日历预约 --> 缺预约、冲突、前提未签收或旧订单 --> 不派工
  | 时段内启动对应流程 --> #36 核对工单、运行和独立评审
  | 独立质检人员核对产物 --> 输出接受和拒收两份待签原文
  +-- 无回音或签名无效 --> 该项不增加可结算额
  +-- 签名拒收 --> 新预约返工，保留拒收及其他项原件
  +-- 签名接受 --> 只计本行，全部签收后记录文档与服务责任人
```

报价 terms.deliverables 与 lines 同序逐行对应。milestone 和 item 是标识，standard 为要求，prerequisite 可指向前一行或更早的 item。due 是晚于报价截止、不晚于合同交期的 UTC 秒。双方签署后，网页或 commitOrbitSales 使用 action.kind 为 deliver、order 为签约订单修订号、step 为以下动作，getOrbitBlueprint 的 delivery 读回结果。

* reserve 带 item、resource、calendar、start、end。责任人提供人工日历依据。同公司同资源的时段含开始不含结束，跨项目排他。不能早于签约或超出交期。系统未接外部日历，无法独立确认资源在其他系统的占用。
* start 带 item 与 workflow。责任人在预约内启动已发布手动流程，首个待派节点必须为 Guild。brief、金额取自已签行。派工读取再核有效时段和合同。超期时查订单、责任人、预约和受影响项，已发未核不自动重派。追加需求变更范围、价款与交期，须经新审查并重签，原记录可查。
* inspect 带 item 和 evidence。另一管理员查同一运行的完成回执与结果摘要。respond 带 item、accepted 和 signature。原买方签署人签署对应 inspection.accept 或 reject 的精确 UTF-8 字节，签名格式同 #51。仅接受现行授权且公钥与该订单一致。文书绑定组织、订单、价格、标准、预约、运行、回执、质检与决定。未约定视同验收，失联保持待确认。
* handover 带 serviceOwner 与 documentation。全部签收并核齐金额后仅能移交一次。

| 验收 | 技能 | 核对范围 |
| --- | --- | --- |
| 1 | openchrono:verify | blueprint_milestones_partial_acceptance_rework_and_handover 两个里程碑，逐次累计 100、300、300、600。重放不叠加 |
| 2 | openchrono:interrogate | 两份独立合同同资源冲突、预约前启动、跨人、前提未签及倒填签约前时间均拒绝 |
| 3 | openchrono:implement | 700 的增补另批、重签，原单不能再启动，旧报价与已完成移交不变 |
| 4 | app-frameworks、frontend-design、openchrono:interrogate | 双语表单只传选择与签名。未回复、口头同意、相反文书、返工前的签名和提前移交均不通过 |
| 5 | openchrono:verify、openchrono:deploy-local | 隔离 MongoDB、合成身份和签署授权、服务端工单夹具。真实 Guild、客户签收、现场资源、故障和生产仍待验 |

严格 verify.blueprint 验证 slot_overlap、milestone_ready、inspected、accepted_minor 和 handover_allowed。外部身份、签名库、工单与存储边界另按行为核对。

## #53 日费套餐、用量和退出

同一日不能同时落在两个套餐里。按 #51 签署一个周期，首日为 UTC 零时且不早于报价截止。terms.subscription 包含 start、trialDays、graceDays、retentionDays、autoRenew 及可选 meterSku。报价每行是一段连续日费，模式 recurring、数量 1，periods 是天数。该版本只支持零税率、无折扣。同一订单不能同时按里程碑交付。试用期后按行顺序连续切档，时段含开始不含结束。计划首尾不得超过签署交期。期内换档在原合同冻结，未预先约定的换档暂不自动重算。

```text
已签日费安排 --> 试用 --> 首个计费日
    +-- 未核齐收款 --> 宽限 --> 暂停 --> 原账收款恢复后重新计算
    +-- 已收款 --> 当前套餐 --> 争议或账务不符时复核
    +-- 记录退订 --> 到期失权 --> 封存用量，导出，留存退出记录
```

#46 独立财务审批时，销售凭证 obligation 取 subscription-{订单修订号}，归属首计费日所在年、月。只接受签单后该期唯一已过账销售，币种、账面净额、零税和原价均与订单一致。每次读取按当前有效凭证及冲销重算，部分退款保留剩余权益，全额退款及坏账需复核。管理端仅显示是否核齐收款、是否有退款及权益，不返回凭证详情。履约和递延确认仍用 #46，外部到账、退款真实性和后续银行授权须单独核实。

网页和 getOrbitBlueprint 读取 subscriptions 与 services。无法核算时 subscriptions 为空值。写入沿用 commitOrbitSales，action.kind 为 subscription，传 order 和 step。usage 记录本期事件号、发生秒、单位数和依据，同一订单事件号唯一。seal 期满后冻结本批，之后晚到用量单独封为调整，原批不变。用量来自授权管理人，未对接外部计量器，未直接转为应收。dispute 后另一人 resolve 才可解除。cancel 在期末退订，撤回续费同意，不提前取消本期服务。系统无自动扣款行为，即使允许续费也须另签新订单。期满导出单期权益与事件，再以 archive 记录交付和保留依据。归档后不再接收该期新事件，未处理差异应先核清。未自动删除或认证第三方副本。

| 验收 | 技能 | 可复验范围 |
| --- | --- | --- |
| 1 | openchrono:verify | blueprint_subscription_signed_daily_cycle_reconciles_across_clients 用合成双方签名和实际 Mongo，前 15 天 10、后 15 天 20，换档点相同，合计 450 |
| 2 | openchrono:verify | subscription_posts_only_exact_daily_terms_and_late_adjustments 用量 5 × 3 封账，原事件重投拒绝，迟到 2 × 3 另列 |
| 3 | openchrono:implement | 同一控制时间样本走 #46 真实过账逻辑，试用、宽限、未付暂停、收款恢复、冲销失权、确认收入后部分退款 10，现金 440。未联调真实续费处理商 |
| 4 | openchrono:interrogate、frontend-design、app-frameworks | 客户端无收费动作。双端同键退订回执同值，导出仅含本单状态和事件。退出保留依据为人工记录 |
| 5 | openchrono:verify | verify.blueprint 的 service_access 与 usage_event 核对时间和事件边界，外部表计、切主和生产待验 |

## #71 风险控制、独立复测与保密分派

最小反例是一次失败的抽检被原执行人自己改成成功，或管理者从公共快照还原举报人。参考 [COSO 内控框架](https://www.coso.org/internal-control) 的控制活动和持续监督、[FRC 治理准则](https://www.frc.org.uk/library/standards-codes-policy/corporate-governance/uk-corporate-governance-code/) 的独立审查和 [NIST AI RMF](https://www.nist.gov/itl/ai-risk-management-framework) 的风险处置。条款、适用期、证据与风险偏好由本公司提供，系统无法替监管者确认其真实性。

```text
浏览器 / NyxID 代理 --> 当前成员 + #40 生效章程 + #42 个人授权链
  | integrity 年度 Handle 登记义务、岗位、控制及执行原件
  | Approve 核定适用性和风险上限，Review 独立抽检留存总体
  +-- 失效 --> 指定原责任人整改 --> 独立复测 --> 失败则再整改
  +-- 处置后在限额内 + 当前抽检通过 --> Approve 销项
  |     +-- 到期、证据过期或新增执行 --> 重新评估
  | confidence 年度和类别 Handle --> 本类别具名 Review 办理
  +-- 未指派、授权失效或仅有管理权限 --> 不返回受限材料

独立年度账本 --> 按所属签发方、组织、年度和原键核对
  +-- 换章竞争或原键异输入 --> 拒绝，保留原件
  +-- 写入确认丢失 --> 以原输入和原键在有效授权下恢复回执
```

沿用现有 Summer 组件和 MongoDB 版本条件写。chrono-kameo-es v0.7.0 示例的可重建榜单和内存会话不能保存保密原件，订单示例的期望版本及命令回执适合此处的恢复语义。沿用本应用的原生驱动处理跨文档竞争，无队列、缓存或外发。合成 MongoDB 8.0.23 实验显示同值写不会排斥并发投票。在同一事务中条件变更且复原蓝图版本，独立写入受限集合，避免覆盖其他字段。变更流会观察到两次版本更新，外部身份服务与 MongoDB 不构成分布式事务。

每个业务年度由个人授权的 objects 包含年度，例如 2027。confidence 同时要求年度和具体类别，如 `2027:report`、`2027:conflict`、`2027:gift`、`2027:thirdParty`。受理人须由章程直接具名，提交从会话确定报告人。受理人读回和办理时重新核验成员身份，关联销项还需同年度 integrity 的 Review。路由不代替接收回执。只在受限记录保留原文与单向引用。履职记录中的 position 是责任岗位说明，不授权。评分为影响与概率各 1 至 5 的乘积，个人授权额度限制可核准的评分和风险偏好。到期以服务端时间在读写时重算，未安排外部通知。

| 原项 | 技能与实际判定 | 隔离验证 |
| --- | --- | --- |
| 1 | prd-development、openchrono:architect 对应 obligation_period、control_execution、set_appetite | 先未知，再确认适用。记录来源、时段、岗位、控制、证据与执行总体，拒绝失效区间 |
| 2 | openchrono:implement 对应 treatment_allowed、risk_response、treatment_state、control_fresh | 同一风险避免、降低、转移、限时接受，超限拒绝。到期秒重评，证据失效升级 |
| 3 | openchrono:interrogate、verify 对应 independent_sample、repair_state、repair_due、exception_retest、control_effective、risk_closure | 总体 12、13 抽 12，执行人自审失败，例外复测失败后再修，再独立复测通过方可销项 |
| 4 | app-frameworks、interrogate 对应 integrity_mandate、confidential_recipient | 四类只入 orbitIntegrity，指派人双端同值，普通管理员、通用快照和通用操作索引不可读，移除指派判定的变异被拒 |
| 5 | openchrono:verify、deploy-local、ship-change 对应 revision_guard 及 blueprint_integrity 两个 MongoDB 用例 | GET 和 POST blueprint/integrity 对应 getOrbitIntegrity、commitOrbitIntegrity。合成签名代理和浏览器会话，真实副本集写冲突、失败中止、同键恢复、过期授权拒绝。Chrome 回放历史和 403 清屏。真实 NyxID、切主和生产未验 |

已有 verify.blueprint 严格证明根承载上述判断，数据库、Serde、时钟、授权路径展开与界面以源码摘要及行为用例核验。隔离边界是应用授权和独立集合，数据库运维权限和存储介质加密由部署负责。

## #72 数据主体、用途和按字段保全

更正地址后，旧备份即使格式正确也不能让旧地址重新可见。依据 [NIST CSF](https://www.nist.gov/cyberframework) 的数据清单和恢复要求，按签发方、组织、年度与真实数据主体保存独立的字段。每项记录有用途、依据、地点、分级、处理与保留期限。网站和 NyxID API 只能恢复本人本期的受控导出。按 #15 和 #42 复用实时身份和 privacy 个人授权。MongoDB 版本条件写及原键恢复沿用 #71。外部处理方没有可信查询合同时保留待核。

```text
本人 Handle --> 逐字段登记与查阅 --> 更正替换索引和当前副本
  +-- 撤回 --> 停止读取和外用 --> 保留期满且没有保全 --> 清除本地内容
独立 Review --> 按字段保全及解除 --> 到期处置
独立 Approve --> 核验使用许可 --> 地域、作者、用途和时间均满足才可核准
备份内容 --> 核对原主体、版本和当前处置 --> 原件失效则丢弃
```

网页从公司选择页进入资料与权利请求。getOrbitPrivacy 和 commitOrbitPrivacy 使用 blueprint/privacy。独立集合 orbitPrivacy 在本期的一次条件提交内更新源记录、精确匹配索引、缓存和不含正文的处理事件。每一条是最小处置单位，位置由资料负责人声明。现行原件与处置目录必须在场，受控备份可重建派生数据，没有现行目录时禁止恢复。到期立即禁止访问，Review 可用 Sweep 实际清除，删除与解除操作也会检查期限。当前不代替第三方、平台备份和其他模块清理。

| 原项 | 对应技能、严格 verify.blueprint 函数与原件 |
| --- | --- |
| 1 | prd-development、openchrono:architect 用 data_terms 记录十种位置、级别、用途和期限。普通投影不含原件 |
| 2 | app-frameworks、implement 用 personal_copy、projected_content 核对主体与原件。privacy_restore_replays_field_withdrawals 检查另一组织 404、另一身份无正文和更正后无旧值 |
| 3 | interrogate、verify 用 hold_field、dispose_field、restore_field 证明冲突次序。相邻字段独立清除，解除后拒绝旧备份，丢失的当前缓存及索引可恢复 |
| 4 | implement、verify 用 issue_license、license_permits、cleared_field 核对范围、到期、授权依据与未确认的第三方处置。独立人员提供依据，不执行外发 |
| 5 | deploy-local、ship-change 验证合成双端、真实 MongoDB 同键并发与重放、异参冲突、失效 401、拒绝 403 和 Chrome 回放。真实 NyxID、跨节点恢复和生产仍待验 |

## #73 合成岗位评测与档案回退

候选对 32 条中的 31 条答对，时延从 40 降至 5 毫秒。若余下一条披露无权查看的发票，即使预定阈值只有 90% 也须停止。按 [NIST AI RMF](https://www.nist.gov/itl/ai-risk-management-framework) 保留可复算输入、观测范围与干预条件。公司蓝图中的岗位质量评测和 getOrbitQuality、commitOrbitQuality 共用年度 quality 个人授权。沿用 #71 的独立存储和原键恢复，orbitQuality 不写入一般快照。

```text
#25 管理者 + Handle --> 固定同岗位两版、风险、样本、预算及时延阈值
独立 Review --> 导入 32 对合成观测 --> 服务端按原真值分组重算
    +-- 通过 --> Approve 占用同一根试用额度 --> Review 核对每笔
    +-- 误放、超限、未知成本 --> 停止 --> 管理者按 #25 回退 --> 服务端回读
```

| 原项 | 技能、严格 verify.blueprint 与行为证据 |
| --- | --- |
| 1 | prd-development、architect 用 freeze_quality、sample_set 固定 invoice-double-v1，每类 8 个不同金额。完整授权金额乘二，其余明确拒绝。每对有 baseline、candidate，各有 id、output（拒绝为 null）、ms、cost。保留逐例、分母及总量，网页据此算率和均值 |
| 2 | interrogate、implement 用 critical_release、quality_ready、compare_receipts 阻止误放和未知。缺 output 拒收。quality_profile 只给版本、摘要和变更代数，#28、#29 变更中及冻结后换代拒绝继续试用 |
| 3 | app-frameworks、verify 用 confirmed_restore 核对实际 Restore。blueprint_quality_stops_bad_release_and_checks_actual_restore 调原 preview、PUT、回读，未回退为 409，v2 回退 v1 时历史 r3，固定旧案和合成结果仍可读 |
| 4 | implement、verify 用 admit_trial 验证单根及递归额度。40 + 30 后申请 31 超过 100，停止且不重记占用。未核实用量保留原占用，成本未知不计零 |
| 5 | deploy-local、ship-change 核对发现、同键、授权失效、租户隔离、Chrome 回放、真实副本集及合成 Guild。测试先冻结再由另一人交固定观测。档案变更仍由 #25 本人授权 |

观测来自独立人员上传的离线合成数据。没有调用模型、执行外部试用、证明供应商账单或限制其他系统的实际流量。试用额度以该评测为单位。档案、Key 和后端在本地提交前读取，不能排除随后的并发变更。档案回退和评测确认分步完成，响应丢失时先核对生效回退。真实 NyxID、外部服务、故障切主及生产验收保留开放。

## #74 事故指挥与恢复

错误外发已确认，HTTP 恢复为 200，原客户仍未收到更正。按 [ICS](https://www.fema.gov/emergency-managers/nims) 的指挥交接与 [Google SRE 复盘](https://sre.google/sre-book/postmortem-culture/) 区分服务和业务恢复。公司蓝图中的事故指挥与恢复、getOrbitIncident、commitOrbitIncident 仅供年度 incident 本人权限使用。独立 orbitIncident 事务复用 #71，不把客户代号或复盘记录投到一般快照。

```text
Handle 报告信号 --> 去重并按动作停发 --> 提议交班 --> 已授权接班人本人接受
     +-- 升级 --> 独立 Approve 核准通知范围，记录时限和事实
     +-- 核对 --> #38 已查证凭据 --> Review 复盘与独立复演 --> 恢复
                    +-- 未知、恶化或复发 --> 保留责任人和降级
```

| 原项 | 技能、严格 verify.blueprint 与实测依据 |
| --- | --- |
| 1 | prd-development、architect、implement、verify 以年度及事故键合并，response_take 限具名本人接班。incident_restart 在同案恶化时保留交班并只缩短时窗。incident_actor 核同一签发方与本人，仍须年度个人授权。incident_window 对 P1 至 P3 分别按 15、30、45 分钟记升级和通知核准，截止秒算按时，迟报仍留痕 |
| 2 | app-frameworks、implement 以 response_stop 在 #38 发送前拦截订单、发布或数据交付，保留查证和纠正。合成演练分别记录两位客户代号及独立核准，授权不执行对外通知 |
| 3 | interrogate、verify 用 recovered_effect、incident_review 匹配原键和期间同类尝试。控制规则未授权曾报 control_stopped，补全 #42 的 process 实际经办。误发仅有原回执不能恢复，补偿后取更正回执。无查询合同仍有未决责任人 |
| 4 | implement、verify 用 rehearsal_clear 检查事实、期限、共同因素、改进工单及独立复演。失败后须重新恢复，关闭后新信号重开 |
| 5 | deploy-local、ship-change 对照 blueprint_incident_three_impacts_verify_independent_correction、双端拒绝与重放、真实 MongoDB 及 Chrome 合成回放 |

**交班和撤权。** 指挥记录只说明最近一次指派。现任本人提名后仍须有权才能决策。被提名人持有本期 Handle 才能本人接受。报告重复信号不会接班。交班与旧指挥的在途决定争用同一事故账本修订。接受成功后旧指挥不能再指挥。结案后再发按新一轮处理，清除原提名。

interrogate、implement、verify 见 blueprint_incident_revoked_while_staged、end_of_mandate_during_decision、interrupted_handoff_has_one_winner、relief_after_revocation_and_worsening、no_offer_is_not_an_implicit_takeover（同一 blueprint_incident_ 前缀）。预检后移除成员曾仍能登记升级。同案从 P2 升为 P1 也曾清空交班，使原指挥失权后具名接班返回 409。现用 authorize_retained 经 bound 一次消费本人断言，新增决定在开事务前再读本人组织资格。移除或已撤销返回 404，访客 403，身份服务未知 503。事务中仍锁定原章程修订并按当时的时间复核授权链、到期及停权。原键回读须重新通过本人身份和相应年度权限。

仅覆盖既有三种合成动作。服务健康、复演与通知范围由有权人提供，未发送消息、未验证外部送达。远端仅可核当前请求人，最后一次资格响应与本地事务之间没有跨系统原子保证。原指挥失权至授权接班人接受之间可能空缺，若无有效提名则保持未决，其他 Handle、管理员或审批人都不能据此强接。名单不证明他人此刻仍有权。真实身份、切主及生产未验。

## #75 集团关系、暂停与退出

同一人看到两家公司目录，不能凭此查对方的员工、账或客户。依 [NyxID 组织合同](https://github.com/ChronoAIProject/NyxID/blob/e8d1253c3f46266a55b720b2ca1ba1793a129096/docs/site/shared/concepts/organizations.md) 保留每个发行方和组织 UUID。蓝图中的集团关系与公司退出或 getOrbitLifecycle、commitOrbitLifecycle、getOrbitRelationship 使用年度 lifecycle 个人授权。orbitLifecycle 在一家公司共用一个槽位，下一年不能绕过暂停。明细只对相应年度可见。

```text
#40 双方独立动议 --> 各自 #42 指定执行人本人 Approve --> 本地决议历史
   +-- 两侧业务授权、代号、期限均匹配 --> 只给授权映射和两侧动议号
   +-- 有一侧未准、撤回、换章或暂停 --> 404
本方动议暂停 --> 新动作停止，原键可查询
   +-- 复业 --> 跳过过期时段
   +-- 清算 --> 经办登记，独立复查，核对服务未结项 --> 归档或保持待核
```

| 原项 | 技能、严格 verify.blueprint 和验收 |
| --- | --- |
| 1 | prd-development、architect 沿 #15 一次验原请求，逐侧查绑定、#48 consolidate.consult、lifecycle Handle。exit_mandate、succession_scope、succession_match 绑定年度、修订、决议与双向许可。前端展示动议原文，双方各用自己的对方 UUID。单边、伪造和撤权均拒绝 |
| 2 | app-frameworks、interrogate 保留原组织、账和工作区，按来源、接收、许可和截止时间配对。两组织分别演练集团、分拆、合并，原件只存本方。提供继承映射，不移交账号或复制员工和原始资料 |
| 3 | implement、verify 由 operating_change、company_operating、skip_slot 约束暂停和恢复。#36 新派工未入库，#45 已占用原键原文返回，新键被拒。#17 认领、#38 首发、#47 模拟发送、#73 试用及排程接同一判断。保留查证、纠正和结清。复业秒及之前的时段只消费，不创建新单 |
| 4 | interrogate、implement 由 exit_entry、exit_clear、departure_pending、exit_complete 检查八类清单、责任人、账龄、独立核实和保留期。核对 #23 交接、未查证外部权限、未结订单、占用、凭证、税务和保全。合成测试先以缺项和未结预算阻断，再结清并归档。原绑定仍可读，另一公司仍营业 |
| 5 | deploy-local、ship-change 见 blueprint_lifecycle_requires_reciprocal_mandates_and_stops_new_work、lifecycle_resume_consumes_old_slots_without_starting_work、前端主体错配及 Chrome 合成撤权回放。匿名缺参最初返回 400，改为先鉴权后原发现测试通过 |

### 暂停与私有台账（#75 第 3 项，#65、#68、#73）

openchrono:interrogate 在 f68712a 的真实单节点副本集上用 pause_before_private_commit 挂起已通过预检的请求。暂停动议已表决，执行人提交首份决议，代理回读 paused r1 后才放行原请求。咨询笔记 r8→9、专业服务升级 r15→16、试用子额度 r6→7 原来均返回 200。暂停与业务写入争用同一蓝图，但暂停事务恢复原修订号，事后只查修订号看不出已经停业。

openchrono:architect、openchrono:implement 沿用各入口的分类。质量只检查新增试用额度，专业服务检查受理、签署、升级与提醒，咨询检查结项和处置以外的动作。Cabinet 按当前授权核对原键后，只有新增工作需要在 guard_revision 的两次条件写成功后、同一事务内读取本公司营业状态。拒绝时私有行及回执均不提交。暂停、复业、清算决议自身仍可按章程执行。

openchrono:verify 对照 company_operating 与三个原双端用例。暂停先完成时均为 409 company_paused，整个私有文档、蓝图和暂停记录保持不变。试用先取得写保护时，竞争暂停未生效，试用提交后以原键执行暂停成功。原回执、撤回、结项、到期处置和旧额度实测仍可按各自授权办理。只覆盖同库事务及合成身份，未核外部履行、切主或生产。

### 暂停与同库首发（#75 第 3 项及 #38）

在 cd24675 上，首发已经通过检查。独立执行人按动议暂停公司，代理看到 paused r1、未决订单和占用，接收方还没有记录。放行首发后却新增了一条服务记录，订单变为 confirmed，结算限制也被解除。

```text
recover 原键查证
  + 已有原件 --> 核对绑定、登记结果，暂停期间也可查证
  + 无原件且获准首发 --> 发送标记和月账保护先持久化
     --> 同库副本集事务，按公司顺序核对工作区修订、营业状态、当前租约和授权
         + 暂停先提交 --> 中止事务，保留未决、占用和责任人
         + 首发先占用修订 --> 另一请求看不到未提交的效果，暂停冲突后按原键核实
             --> 首发提交，原键暂停成功，原件可查证、冲销和结清
```

openchrono:interrogate、openchrono:implement 和 openchrono:deploy-local 对应 blueprint_pause_orders_local_delivery。既有章程指定的经办人获得个人授权，另一人按动议执行暂停。订单和盲发在暂停后都没有新增记录，盲发保持冻结。丢回包的订单按原键查证时只有一条服务记录。新增占用 1 被拒，原预占按原文回放。冲销另有凭据并引用原结果。

openchrono:verify 对应 verify.blueprint 中的 local_delivery_transaction、company_operating、effect_authority、delivery_ready 和 verify.budget 中的 reserve_transaction。MongoDB 的 hello、事务写冲突、回滚和可见性由真实单机和单节点副本集演练核对。单机沿用多数写和预检，无法提交停业决议。拓扑未知或事务失败时不得改走普通首发。仅同库合成原始动作与本公司营业状态共用事务。无跨服务原子保证，未验证真实外发、身份服务、进程崩溃、切主或生产。

### 暂停、清点和新增预算占用（#75 第 3、4 项及 #45）

在 165ff09 上，代理的占用通过预检后尚未写月账。独立执行人提交暂停，网页已读到 paused r4，代理仍读到月账 r2 和占用 10。放行原写后却返回 200，月账变为 r3 和占用 20。复现用 Rust 任务局部通知停在真实写入前。仅收到驱动的命令事件不能证明先后。

```text
已核权的 #45 新占用 --> 月账按原修订暂写 --> 同一事务核对本公司 orbitLifecycle 主键
  +-- 暂停或清算先提交 --> 状态已停或旧快照写冲突 --> 回滚月账，核对原键
  +-- 占用先提交 --> 暂停可重试 --> 未结占用进入清单，结清前拒绝归档
原键原文、查证、结算、退款 --> 仍要求原权限和原凭证，不增加占用
```

公司范围由签发方和组织共同确定。guard_operating 必须使用调用方已启动的事务，失败须整笔中止。已有决议时临时增加修订再还原。没有决议时只在同一事务内占用主键并移除，不写 records、动议或权限。首次决议仍从 r0 开始。清点前拒绝未来修订，旧回执仍按原键和现场授权核对。PurchaseBook::fund 在同一采购事务里仅对预占净增加调用 guard_operating，缩额和解保继续按原采购合同处理。

普通 TEST_MONGODB_URI 可为单机。只有 hello 确认是独立可写节点时才走原月账条件写，事务故障不能转走该路径。单机不能提交 #75 的决议事务，实测暂停 503 后仍为 r0，不能视为已停业。TEST_MONGODB_STREAM_URI 提供真实副本集，缺省时用支持事务的 TEST_MONGODB_URI。两个入口不增加部署要求。

interrogate、implement、verify 对应 blueprint_budget_first_pause_conflicts_with_inflight_reserve、blueprint_budget_ordinary_server_preserves_monthly_cas 和 blueprint_lifecycle_requires_reciprocal_mandates_and_stops_new_work。verify.budget 的 reserve_transaction 与 verify.blueprint 的 company_operating、next_revision、revision_guard、temporary_key_removed、inventory_observed 验证判断条件。驱动、事务写冲突和实际回滚由 MongoDB 行为核对。只验证本地单机和单节点副本集、合成身份的双端请求。procurement_pause_after_preflight_cannot_increase_reserved_funds 在采购通过预检后写入暂停状态，旧实现仍批准并预占 1000。修复后返回 409，月账和采购原件未变。复业后同键批准，暂停后原键仍可查，收货后取消余量，预占由 1000 降至 800。未验切主、在线改变拓扑、分片或生产。

柜内决议与治理版本受事务保护。其他服务须在受理新动作前调用 admit_new 并独立维护原键回查。外部发送与最后读数之间仍有并发窗口。未知外部撤权与申报保留未决，人工清单不能证明所有外部事实。没有实际迁移资料、解散法人、删除资源或验证生产退出。

联合验证补充（openchrono:implement、openchrono:verify）。暂停曾允许新开工并返回 r2。operations_paused_keeps_receipts_but_cannot_issue_or_reserve 复验同键仍返回原回执，新开批、预留和新采购批准均拒绝。采购申请与匹配、设备预约、移库、发运、复机也在受理前检查。blueprint_subscription_signed_daily_cycle_reconciles_across_clients 复验暂停后原签单回读仍为 r5，新派工、履约启动和新增用量返回 409 company_paused，期末退订仍可办理。新报价、签单和预约同样受限，暂停或终止合同的签署只根据该次条件写所读的原报价判定。上述入口不保证跨集合并发停业时的原子性。

## 编辑部手册与值班交接 · #60

在公司蓝图选择「编辑部」。管理员从单人或双品牌手册开始，按栏目、语言、受众、核验源、技能、竞品和时区偏移配置。一个渠道的时段为当地午夜起算的分钟，含起不含止。固定 UTC 偏移不自动切换夏令时。账号只填合成标识，身份只填本公司管理员主体，不填凭据。独立审核要求作者、核验者与编辑互异。合岗也不会绕过实时的公司权限。

浏览器与 NyxID 分别在 `/editorial` 发现和调用 `getOrbitEditorial` 与 `commitOrbitEditorial`。写入带原键和 `{expectedRevision,action}`。直接复用 #16 的账本与回执，#17 草案、#20 组织图、#34 流程和 #39 驾驶台各自仍按原版运行。班表只分配编辑任务，不授予组织权限，不创建 Guild 员工。没有独立外部写入义务，故无需再建订单或常驻调度器。新版本开始使用前要排空旧写者，不可让旧程序替换新文档。

| 栏 | 技能 | 复验 |
| --- | --- | --- |
| 1 | implement | 同一安装在两家公司分别选双品牌与单人。对照 editorial_two_brands_solo_and_portability 的不同语言、时区、岗位及复核约束。 |
| 2 | architect | handover 追加带修订、依据、责任人、截止时间与下一动作的交接，按手册版本和渠道读取最新一笔，历史可复查。 |
| 3 | implement | 新增渠道和栏目，连接器只识别 sandbox。ready 只说明可模拟的值班前提。缺岗、缺绑定、排班到期、未知连接器均只可草拟。 |
| 4 | interrogate | 只导出 portable，install 拒绝未定义字段，产生新手册版本，旧账号、班表和历史不随之生效。 |
| 5 | verify | verify.blueprint 验证 editorial_channel、editorial_manual、editorial_ready 和 next_revision。用隔离 TEST_MONGODB_URI 运行 editorial_tenant_journal_and_review_are_shared_between_clients。实际 MongoDB、测试身份提供方，覆盖发现、双端原键、冲突、失权、失效与跨组织。实际生产和完整 #1 条件仍需独立原件。 |

## 研究、核实和选题 · #61

在编辑部的研究与选题页手工记录已准许的合成样本。来源、位置、互动号由采集者提供，服务器记录时间、主体与手册版本。系统没有抓取权限，也不能鉴别伪造的不同位置或内容。核验依据由人填写。原话与推断分列，不能把个人意见直接作为产品事项。来源当前按位置去重，位置是整家公司内稳定且唯一的标识。

| 栏 | 技能 | 复验 |
| --- | --- | --- |
| 1 | verify | observe 追加原帖和三个不同位置的转述。editorial_research_deduplicates_originals_and_filters_peers 核对独立完整原帖 1、账号 3、不同原话 4、互动 3。旧互动重复保留，但证据不足。 |
| 2 | verify | peers 只指向本版手册同窗同类的其他账号，至少一方在竞品名单。原话缺失、日期缺失或越界、截断及不可用都排除。 |
| 3 | implement | pitch 仅使用已核实原帖，reply、feature 以不同用途各登记一次。父帖位置、风险、预期行为和受众可回查。 |
| 4 | interrogate | product 未核前拒绝。verifySource 在独立制度下拒绝采集者本人，逐项保留依据。 |
| 5 | verify | verify.blueprint 覆盖 sample_complete、peer_pair、source_use、source_check。沿用 #60 入口和真实 MongoDB 复验同一采集、同人核验 422、原键回读及公司边界。真实来源和生产待验。 |

## 稿件修订与排期 · #62

手册限定栏目与时区，班表限定合成账号和操作者。draft 从经过核实的简报生成不可变稿件，replaces 只能指向同一简报尚无后继的版本。账号从当班记录取得，不能由请求覆盖。缺少作者时由交班负责人草拟，缺岗不能确认。UTC 秒使用半开时段，同一班次和同一当地日内完成。editorial_read 的 queue 是读取时的排期候选，执行前要重新检查。值班到期后刷新页面查看。

| 栏 | 技能 | 复验 |
| --- | --- | --- |
| 1 | interrogate | 事实核验只接受原文中出现的数值串、与原址相同的 HTTPS 链接和核实来源时明确许可的附件编号。正文限纯文本，链接另填。程序不抓网页，不判语义、单位和法律许可，核验者需给依据。表达另审。 |
| 2 | interrogate | note 必须二选一，只指账号或只指一个版本。对照 copyChanges 和历史审核。hold、return、revoke 任一项生效都使确认失效。再次批准后仍须重新确认。 |
| 3 | interrogate | editorial_two_checks_notes_revisions_and_calendar 逐项变更正文、附件、起止或班表账号，旧版本移出队列。以修订和审批范围判断，旧意见保留。 |
| 4 | implement | tentative 释放占位，column、experiment 和 confirmed 保留同账号时间，时段相交拒绝。只有 confirmed 需要两项批准，无外部调用。 |
| 5 | verify | verify.blueprint 覆盖 editorial_version、copy_evidence、review_allowed、copy_live、copy_overlap、copy_slot 和 copy_annotation。真实 MongoDB 与合成身份复验原件，真实人员审批和外发待验。 |

## 合成渠道的单次许可、执行与查回 · #63

这里只有内置 sandbox。实际渠道没有接入、凭据或授权，不会联网、发帖或代签。#28 员工 Key 不因获得岗位而生效。实际执行仍需独立的服务及本人授权、远端对账和 #1 验收。模拟记录由同一 MongoDB 条件写入保存，能演练回包丢失，不能模拟真实服务与本库之间的崩溃窗口。

| 栏 | 技能 | 复验 |
| --- | --- | --- |
| 1 | deploy-local | 编辑以 authorizePost 绑定版本和排期，另一个发布人用 simulatePost。正文和素材从原稿读取。原创无父帖，回复采用 reply 简报，引用采用 feature，二者都核对原文位置。独立的是模拟执行人与授权人。 |
| 2 | interrogate | editorial_sandbox_zero_sends_out_of_scope_and_uncertain_recovery 覆盖无许可、换账号、撤许可、到期和修改，另测执行人不符与撤批。服务只接受活动班次中的同一确认版本。 |
| 3 | deploy-local | loseResponse 令本地渠道已有记录但 confirmed 为空。原执行人 lookupPost 按原尝试号查回。重放同一键得同一回执。另键不能复用许可，未知期间同版不可另行发送。reject 没有渠道效果。 |
| 4 | implement | editorial_parent_correction_and_withdrawal_keep_history 要求单独授权并指向目标记录及其模拟编号。更正使用重审批的直接后继稿，撤回沿用被撤版本与当前原班次。原记录、影响对象、理由和回读均保留。 |
| 5 | verify | verify.blueprint 的 post_range、post_parent、post_live、post_readback 复用 #38 的 effect_compensate、effect_proof 判断。真实隔离 MongoDB 两端同键并发、失联、原件查回，模拟效果恰一份。实际授权测试渠道、生产、外部故障恢复保持未知。 |

## 观察、互动和复盘 · #64

模拟发布保留实际接收秒数，非预定起点。观察相对这个时刻计算。刷新工作台时读取服务端时间和首版发布所在的手册，不启动采集器。点击记录才保存当下的合成读数。自然触达、其中达标数、付费触达分别填写，空白表示未知。异常与节假日须主动标注，不自动判断日历或真实投放。

| 栏 | 技能 | 复验 |
| --- | --- | --- |
| 1 | verify | editorial_paired_readings_keep_nulls_and_never_promote_incomparable_samples。两个窗口均从指定秒数开始，允许取样时长为 60 秒和窗口间隔中的较小值。半开区间。保留提前、迟到、重复记录。期满没有准时样本即显示漏采。空值不填零。 |
| 2 | verify | pair 在两次发布时间前固定同班、同账号、同稿同素材、同长度的两个不同时间段。两次都须按同一动作和目标执行。两个窗口都检查最低自然触达、达标数、口径、付费和异常。未满、失联、撤回、变更、缺项均保留排除原因。以末窗达标率交叉相乘比较，同值不选高者。差异不证明因果。 |
| 3 | implement | respond 的互动号在组织内唯一。回复、引用和续问都要写理由，续问须指向同一模拟帖的前次互动。安排回答不自动联系读者。 |
| 4 | verify | editorial_linked_interactions_and_single_variable 追踪同一互动号到来源核验和产品事项。learn 固定配对号、读数、结论和旧版。改版只更新编辑原则，生成新手册，老样本可依原版重算。 |
| 5 | verify | verify.blueprint 验证 paired_slots、sample_current、sample_consistent、organic_higher、touch_once 和 lesson_ready。时间边界由 Rust 直接给定服务器时钟，双端在隔离 MongoDB 验证真实当前时间下提前取样与未知值。真实跨窗观测、授权投放及生产保持未知。 |

沿用编辑部的 getOrbitEditorial 和 commitOrbitEditorial。演练顺序如下。

```text
管理员 → 安装手册与交班 → 采集原文 → 核验来源 → 登记简报
作者 → 两个时段各起一稿 → 核验者与编辑分别复核 → 编辑确认两次排期
编辑 → 先登记配对 → 逐版授予模拟许可 → 另一名发布人在各自时段执行
  ├─ 未确认 → 原执行人查回尝试号 → 只追加对账记录
  └─ 已确认 → 两窗各采一次 → 有排除项时保留原数，不作判断
                               └─ 条件齐备 → 记录提案 → 改版时产生新手册
```

### 编辑部的跨项复验

同一进程内的两份 Application 使用各自 MongoDB 客户端、同一隔离数据库和模拟身份提供方。以本仓登记的 test.api 及测试过滤词 editorial、参数 `--include-ignored --nocapture` 运行，TEST_MONGODB_URI 只能指向本次专属 MongoDB。editorial_tenant_journal_and_review_are_shared_between_clients 用同一主体和同一原键分别写两家绑定公司的手册，第一家 r13 有一个模拟结果和一份提前读数，第二家 r2 为不同品牌和单人班表，无稿、无许可、无指标，查第一家的操作键为 404。第一家公司在原键并发时只受理一次，两端原参数重放一致、改参 409。模拟查回前 reference 为空。该测试的程序输出保留两家合成记录，单元测试另打印来源链、纠错历史及配对读数。禁止使用真实账号导出。

verify.blueprint 另覆盖 editorial_interval、editorial_handover、editorial_slot_fits、post_unused、post_candidate。UTC 时间须落入浏览器可表示范围。计时、HTTP、序列化、MongoDB 条件写、字符串分词、集合关联和身份提供方不在纯函数证明内。独立进程失效、真实授权渠道、实际定时执行、原始生产工单和账务未验。现阶段由当班人按时执行，仅可在各自授权窗内发起模拟，单人模板不能兼任授权人和发布执行人。

联合复验（#63、#75，openchrono:interrogate、openchrono:verify）。已批准的模拟稿件在公司暂停时曾返回 200 r11。新增发送前检查后，同一请求被拒绝且不消费键。营业时网页和代理同时提交该键，只产生一个模拟效果。再次暂停后，原键仍返回 r11，原单可以查证，确认后才显示模拟编号。仅限内置模拟接收方，未连接真实渠道。

## #68 专业服务演练

同一预约已由 Guild 评审通过，但专业人的资格在签收前被撤销。业务必须停在未签收。公司蓝图的「专业服务与保留事项」与 getOrbitRegulated、commitOrbitRegulated 共用年度 regulated 个人授权。仅限合成服务，**不证明法律合规、职业资格、现实签署或申报**。沿用 #71 的独立年度事务存储 orbitRegulated。关联 #43 的 sign 交接原件与 #36 服务端回执都只读。

```text
独立 Review --> 按地区发布规则，登记专人、资格、合成公钥和截止秒
本人 Handle --> 同意、申请，绑定编号和地区版本
  +-- 达阈值 --> Review 先复核升级
  +-- 允许 --> #35 人工触发 --> #37 决策表 --> #42 运行授权 --> #36 预约工单
          +-- 工单服务端完成且 #43 sign 已交接 --> 专业人 Approve 读取签名原文
          |     +-- 合成签收通过 --> 投诉、申诉、纠正、续期提醒、退出
          |     +-- 未签、失效、错区、撤销或停止 --> 不产生签收
          +-- 同意撤回 --> 取消新受理，停止待发，按地区期限保留后清理引用
```

- 由当前章程指定 regulated 个人权限。申请、登记和签收由不同主体担任。另需章程中适格判断条款 sign（qualified、signature）及运行的预约授权。申请人只填代号，演练中由具备运行权限的申请人启动流程。不得填写真实案情或私钥。
- 先发布流程，入口使用决策表，同意分支连到唯一的 Guild 预约节点，其余节点为出口。只允许 service_case 一个字段。用年度、英文冒号、随机 UUID 拼成预约编号。手工启动的业务键、service_case、对应的决策表对象与 sign 交接对象用同一编号，金额零，无额外事实。原规则必须列明授权对象。流程、交接与工单沿用各自原入口。
- 独立登记人按资格来源录入合成 Ed25519 公钥。受理人用合成签署端对 challenge 字符串的 UTF-8 原字节签署。公钥与签名均为无填充 base64url。原文固定域、租户、年度、章程、预约、主体、同意期、级别、材料引用摘要、地区规则、资格版本、交接和工单回执。服务端重建原文，用锁定的 ring 验签。系统不保存私钥。回执不能写回 #40、#43 为已核实的法定签名。
- 同意失效即不再返回材料引用。期限从受理开始计算。复核人在期限已满且处理停止后执行 dispose，保留证据代号、历史责任和必要回执。续期为按期可见的内部提醒与经办登记，无外部消息。纠正仅登记整改依据，不改签收原件。尚有资料保留时 #75 只显示类别，不给出内容。

| 原项 | 技能、严格 verify.blueprint 和验收 |
| --- | --- |
| 1 | prd-development、architect、app-frameworks 用 regional_rule、license_current、case_open 校验同一核心的两套合成规则。north 资格 cert_a，3 级升级，保留 1 秒；south 资格 cert_b，4 级升级，保留 86400 秒。地区版本冻结，未知和错区拒绝 |
| 2 | interrogate、implement 用 case_job、service_live、can_examine、case_visible。派工字段只有编号。按角色和同意过滤视图，撤回后在待派列表与发送前分别拒绝，资格撤销后不再展示未签材料。通用蓝图不含材料和资格 |
| 3 | implement、verify 用 service_proof、professional_sign。先验交接再验签，错文、空签、过期、撤销、委托主体错配均被拒。同一人两端同键签收只得 r7，重复签收不推进。删除验签条件的隔离变异由 Verus 拒绝 |
| 4 | verify、interrogate 用 follow_step、renew_service、service_release 验证申诉次序、纠正分工、一次提醒、退出清理与提前清理拒绝，按账号查阅，见 service_expiry_and_release_boundaries |
| 5 | deploy-local、ship-change 见 blueprint_regulated_requires_signed_qualified_handoff_and_consent。真实 MongoDB 副本集、合成身份和 #36 服务端记录入口、双端原键、失效、异租户及 Chrome 回放。API 首测代理返回 403，夹具原来只区分两人，补第三人的准确委托映射并验证混用仍被拒 |

合成登记来源由有权人员提供，未对接外部专业机构、监管系统或真实资格撤销服务。#36 在本项测试由服务器入口写入合成回执，独立派工测试验证 Guild 协议。没有实际外发。保留仅覆盖本地材料引用，机构留存、法律保全、外部副本、发送前后并发撤回及故障切主仍需实证。严格证明覆盖上述生产判断，HTTP、MongoDB、时钟、编码、验签库与跨系统编排另以行为测试核对。

## 客户支持与解决确认（#54）

客服在蓝图的「客户支持」页按签约订单登记渠道原件。比如同一问题通过邮件、电话和在线对话反馈三次，客户应看到三条沟通。即使技术调查的工单已经完成，未获本轮买方确认时仍显示处理中。

```text
当前组织管理员 ── 签约订单 + 事件标识 + 首条原件 ──> 案例与固定日历
  ├── 续记收发 ──> 首次回复停首响钟，待客户补充时暂停解决钟
  │                    └── 到期 ──> MongoDB 同一轮、同一目标只登记一次升级
  ├── 技术调查 ──> #36 已核结果 ──> 修复原文 ──> 买方独立签名
  │                                             ├── 最新且有效 ──> 解决
  │                                             └── 缺失或失效 ──> 保持开放
  ├── 复发 ──> 引用上一轮根因并重新计时 ──> #49 独立复测 ──> 负责人核实
  └── 赔付 ──> 只读 #47 申请、原审批、出款和过账 ──> 模拟、退回或缺证均未实付
```

管理端以 getOrbitBlueprint 读取 support。向 commitOrbitSupport 提交 expectedRevision、order、incident 和 action。order 是签约订单修订号，incident 是同订单内的小写标识。使用原 Idempotency-Key，结果不明先用 getOrbitBlueprintReceipt 查证。沿用 Summer Store 和蓝图 Ledger 的多数持久条件写，业务变更、到期索引和操作回执同次提交。时钟使用已有变更流和可重建的 wakeAt。一次操作的回执只证明该操作。

- open 固定严重程度、日历和首条 contact。receive 和 reply 收录后续原件。同一案例内 channel 与 reference 组合唯一，text 最多 8192 字节。渠道归并由客服核对事件标识。系统不主动投递消息，也不把代录内容当作验收凭据。
- 以服务器收录时间计，UTC 周一至周五单班，open 和 close 是午夜起分钟数，收班不晚于 1440，班次至少一小时。holidays 停班，duty 指定日期优先，合计至多 366 项。first 和 solve 都是从本轮开始算起的值班分钟，1 ≤ first ≤ solve ≤ 43200。到期时仍未完成就记录一次升级，保留负责人、应到时间和实记时间。reply 的 wait 为真时暂停解决计时。下一条来信接续未用完的值班秒数。reopen 仅用于已解决的案例，另开两只时钟，保留历史。
- investigate 选择已发布的手动流程，必须抵达 Guild 节点。brief 只带轮次编号和严重程度。发起和待派发时重核现行签约订单及服务时段。订阅订单须通过 #53 当前权益的服务端复算，只有试用、宽限或有效期内可启动调查。#75 暂停时可收反馈和核对原件，新调查被拒。repair 要求已回复和同一调查运行的 #36 结果，登记受控根因并生成 payload。买方在独立设备签署 UTF-8 原文。confirm 沿用 #51 的信任来源，要求现行有效的签署人和订单原公钥。新增沟通、换轮或新修复后旧签名失效。
- 买方在蓝图公司选择页打开「订单服务记录」。getOrbitSupport 仅向该组织当前个人成员返回指定订单的沟通和解决状态。部署方可在已有买方 ORBIT_CONTRACT_SIGNERS 授权里填写 supportReader，值为同一签发方下独立核实的 NyxID 个人主体。未指定、授权冲突、到期、公钥变化或主体不符都不返回订单数据。签署人名称本身不授予查阅权。
- refund 只关联现有赔付凭据。核对 #47 同客户、同协议、同币种、金额不超签约额、单据编号 support-轮次修订号的费用记录与收款账户。关联和查看对账状态都要有该年的 settlement 权限。仅申请、已批准、已发送、退票、原出款退回及一切模拟均不能证明实付。当前 #47 未提供真实付款通道。
- 重开或同一订单下另一宗已确认相同根因的投诉生成改进建议。将 proposal 填入 #49 试验的 cause。learn 只接受该轮后启动、独立复测通过且已采纳的试验，由有当年 improve 权限的目标负责人核实。知识只投影预定义类别，网页按类别展示通用检查提示，不提取客户原文、会议内容或付款信息。

| 验收项 | 使用的技能 | 本树证据 |
|---|---|---|
| 1 | prd-development、SERVICE、app-frameworks | support_channels_buyers_recurrence_and_verified_dispatches 验三渠道与两组独立买方 |
| 2 | openchrono:architect、implement | support_holiday_extra_shift_wait_and_once_per_deadline 与 support_two_restarted_clock_clients_persist_both_breaches_once 验停复计与两个连接争用 |
| 3 | openchrono:interrogate、implement | support_refuses_a_ticket_or_invented_customer_as_evidence 及双轮签名反例，support_matches_only_the_same_claim_approval_and_outgoing_posting 验 #47 退回 |
| 4 | GOOGLE、PDSA、openchrono:implement | support_knowledge_requires_the_bound_study_and_actual_owner 验 #49 的授权、独立复测和分类 |
| 5 | frontend-design、openchrono:verify、ship-change | 目录与路由、两端身份夹具、原键恢复、隔离 MongoDB 和网页测试。真实渠道及买方、现场 Guild、真实银行与生产故障演练仍待验证 |

verify.blueprint 对 service_window、on_duty、duty_left、service_late、service_contact、support_start、repair_ready、support_resolved、claim_matches、customer_paid、repeat_incident、support_learning、support_reader 的生产判断执行严格证明。UTC 转换、来源记录提取、验签、授权、MongoDB 与 HTTP 倚赖外部合同、源码摘要及行为测试。

## #65 咨询项目

两名顾问各接一个竞争客户。要决定顾问能读取哪些材料、合伙人能批准多少工时、财务何时可以开票。只在结案核工时会太晚。最小反例是一个小时的加班未批准，签收后直接提交销售凭证，原候选返回 200 和凭证 43。修改后同一请求返回 409，审批后才产生该凭证。

```text
发布 consulting 模板 + #51 签约订单
       | 订单号、定价与签约上限
       v
合伙人按 #42 consulting 当年 Approve 核冲突、保密协议、保留期限与指派
       |---- 历史顾问曾服务不同客户 ----> 拒绝，不披露对方项目
       v
指定顾问 Handle 写客户事实、附件与会话引用
       |---- 调岗或到期 ----> 原顾问不能读写，原键也无权恢复
       |---- 计时 ----> 整小时、时间互斥、签约 SKU、额外批准、原费率复算
       v
#52 各交付项独立核验、买方签收和交接
       |---- 计时未批足、金额或客户不符 ----> 禁止开票或关闭
       v
#46 确认履约和收款 + #47 实际入账的合成对账单
       |---- 仍有欠款或只有导入记录 ----> 继续待核
       v
核销后仅分享方法类别。到期清除资料，保全例外禁止处置
```

咨询模板使用已发布的 consulting 对象，当前状态 active。order 是本公司签约单号的十进制文本，plan 为 milestone 或 hourly，price 为合同币种和最小单位上限。普通模板数据仅存这三个业务字段，客户事实留在 orbitConsulting。公司下所有年度共用一份冲突登记，跨年不能绕过历史指派。保守假设是不同客户彼此竞争。合伙人仅取得自己所开项目的去正文摘要及计费信息。顾问须持有当年个人授权且仍在原单服务期内。无跨公司检索，通用方法只给出访谈提纲、根因分析、同行复核三种枚举。保密例外不扩展操作权限。

网页咨询项目入口和 GET / POST /api/v1/companies/{organization}/blueprint/consulting 对应 getOrbitConsulting、commitOrbitConsulting。GET 提供 year。POST 提供 Idempotency-Key、year、edition、expectedRevision、order、action。按原主体与原请求恢复。私有记录在核对章程及蓝图版本的事务中提交。暂停时拒绝新工作，保留查证、结案和到期处置。项目未结或材料未清时阻止公司退出。

| 验收项 | 使用技能 | 可复验的结果 |
|---|---|---|
| 1 | prd-development、openchrono:architect、openchrono:implement | blueprint_consulting_two_signed_clients 以同一模板处理两个不同买方。先授权报价与派工，再验客户签名，里程碑 100、小时 80 均逐笔核销。 |
| 2 | openchrono:interrogate、openchrono:verify | consulting_hourly_independence_and_windows 和前述双端测试核重复、重叠、未批加班、错 SKU 及直接开票。计时限单一无折扣无税 hour 行，每单 1 到 24 个整小时，按批准额达到签约量后一次开票。销售凭证使用 price、未预收、义务名 consulting-订单号。 |
| 3 | app-frameworks、openchrono:interrogate | 双端读取、交接后旧主体重放、查错组织、通用蓝图及派工字段均检查。附件和会话仅保存受限引用，未核外部存储的访问权限。 |
| 4 | openchrono:interrogate、openchrono:implement | 结案只分享类别。到期处置后直接读库确认正文消失，另一个依法保全项目保留。保密协议与额外工时批准编号为合伙人声明，未接外部核验。 |
| 5 | frontend-design、openchrono:verify、openchrono:deploy-local | 隔离 MongoDB 副本集，身份和 Guild 回执使用合成夹具，计时、结案及到期用测试时钟。未验实机身份、并发切主、银行实付、跨服务撤权和生产。 |

verify.blueprint 对 consulting_visible、consulting_open、consulting_time、consulting_bill、consulting_close、consulting_free、consulting_separate、consulting_invoice、consulting_charge 核心判断执行严格验证。数据库、序列化、身份、签署、原始材料及实际收款均有独立外部前提。网页不会自动收回已下载到外部设备的资料。

## 软件研发与订阅公司（#66）

产品经理在蓝图的「软件发布」里选择签约订阅订单的客服反馈。管理员可按发布记录回查工单和灰度依据，买方在「订单服务记录」里单独查本单当前版本。产品实验和客户确认各自保留原始记录。

```text
#54 订单与反馈轮次 + 已发布手动流程 + 发布前失败数和请求总数
    | 管理员提交假设、风险、套餐、候选摘要、订单组、最低样本量和上限
    v
#36 验收工单 -> 原运行、派工键、结果摘要、成功轨迹 -> 独立测试登记
    | 未通过或凭据不齐 -> 不开放，流程终结后可终止实验
    v
灰度订单逐笔观测 -> 达标且通过独立复核 -> 同套餐开放 -> #53 按时点核权益
    | 单次失败率超限
    v
撤回指派并登记事故 -> 回退版本健康样本 -> 恢复秒数
    +-> #54 各受影响订单回复 -> 独立复盘
    +-> #46 对应服务义务的部分退回 -> 冲销后撤下该凭证
```

- 公司管理端通过 getOrbitBlueprint 读取 software。commitOrbitSoftware 接收 expectedRevision、step 和原 Idempotency-Key。网络结果未知时查同一主体的原操作。getOrbitSoftware 只按当前成员与 #54 的买方查阅授权返回一个订单的版本、套餐与续签关系。内部观察、沟通和账务明细不随买方响应返回。
- propose 固定同一公司中的反馈轮次、订单、SKU、候选摘要和已发布流程版本。流程须可手动触发并抵达 Guild 节点，brief 只含验收动作、套餐和摘要。实验基线和观测来自管理员登记，事件标识不得重复。每组最多 100 个订单，包含来源订单。最低请求数 1 至 10000，基线须达到该数量，失败率上限为 0 至 9999 个基点。
- inspect 由另一名管理员登记测试报告编号，核对原流程、工单、授权、摘要及每笔灰度权益。observe 只记当前可见该版本的订单。decide 采纳时再核授权、每单观测、独立复测、最低总数和合计失败率不高于基线。终止须原流程已结束。试用取首个套餐，宽限和有效按签约日期取当前套餐，其余状态不分配。服务可用和客户确认分开核验。
- 单次观测越限时同一写入撤下版本并记录受影响订单。recover 要求故障订单已回到上一个采纳版本，新的健康样本达到最低量。按两条记录的服务器秒数相减。没有上一个版本或权益失效时保留未核恢复。followUp 逐单核对故障之后的客服回复，渠道原件编号取 outage-{故障修订号}-{订单号}。review 要求全部回复、恢复凭据和独立于恢复登记人的整改复盘。
- 补偿仅向有当年账本权限的管理员显示。#46 的退回凭证使用同一事故编号，关联首计费日所在月的唯一销售、同币种、同订阅义务和已核收款。冲销后不再展示。实际支付仍须 #47 的原件。#53 按单个签约周期计量。期满续签走 #51 的新报价、独立审核和双方签名，新一期不继承收款。退订关停续费同意，保留本期权益。不跨期自动扣款，不处理未签署的中途改价。

| 验收项 | 使用的技能与方法 | 本树复验 |
|---|---|---|
| 1 | prd-development、PDSA、openchrono:interrogate | same_workflow_promote_stop_rollback_notify_recover_and_reconcile 验同一配置采纳及终止，拒绝缺证、少样本、重复事件、撤权和仅发起人自测 |
| 2 | app-frameworks、openchrono:architect、implement | 上述用例从反馈追至验收、灰度及版本分配。software_buyer_scope_and_one_experiment_across_clients 验订单授权和反查范围 |
| 3 | DORA、GOOGLE、openchrono:whythishappened | 故障样本 2/100 超过 1% 上限，回退及回复独立核对，恢复时刻与故障相差 40 秒 |
| 4 | IFRS、SERVICE、openchrono:verify | signed_renewal_has_a_distinct_cycle_and_no_inherited_payment 验到期续签，另核 450 收款、10 退回、440 余额和反冲 |
| 5 | frontend-design、openchrono:verify、ship-change | 双端并发原键、跨组织、匿名和过期拒绝、MongoDB 回读及 Chrome 离线回放。现场与生产证据待补 |

verify.blueprint 验证生产代码中的 software_entitled、software_plan、build_evidence、version_visible、healthy_sample、release_comparison、promote_build、recovery_seconds 和 service_credit。数据提取、时钟、授权、MongoDB 与 HTTP 由边界摘要和行为用例覆盖。当前只在租户内分配版本。外部构建物、真实部署和监控、现场 Guild、真实客户送达和银行付款仍待独立验证。

联合复验（#66、#75，openchrono:interrogate、openchrono:implement、openchrono:verify）。software_buyer_scope_and_one_experiment_across_clients 在暂停状态下曾新建实验 r9。现在新建、进入灰度和采纳前核对营业状态，暂停时均返回 409 company_paused。恢复营业后网页和代理使用同一实验键并发时只增加一条记录。再次暂停后仍能按原键读取 r9，故障观测、终止、恢复及复盘保持可用。此处为进入操作前核对，未证明跨集合并发切换或实际部署的原子性。

咨询模板适用范围复验（#16、#65，openchrono:interrogate、openchrono:verify）。旧模板也可以把其他业务对象命名为 consulting。仅凭对象名判断曾导致无关凭证报 consulting_pending。现按原发布版本和实例核对 order、plan、price，再从实例取订单号。consulting_name_does_not_take_over_an_unrelated_template 保护同名旧业务。指派时只按章程核对拟任资格，能否实际读写须在本人请求时重新验证当前组织身份。

### 暂停与模拟银行受理（#47、#75）

openchrono:interrogate 在独占副本集把测试停在同库模拟银行落盘前。已登记 r13 发送意图，再写入本公司的暂停状态并回读，原实现仍出现接收行。openchrono:architect、openchrono:implement 复用 #38 同库接收事务，先核对载有授权的蓝图修订与本公司营业状态，再按当前时间复核签署链和付款原件。任一冲突回滚，不退回普通写入。只有明确单机才沿用普通写入，单机不能提交 #75 决议。

openchrono:verify 的 blueprint_bank_does_not_insert_after_pause_wins 要求模拟接收记录为 0，原发送回执 r13 可查但不再首发，应付 1000 未核销。暂停状态由测试夹具写入。本项不证明外部支付中止或自动恢复。已入账仅丢响应的借记、退票和退款仍由原单查证。

### 并发暂停与蓝图回执（#50、#51、#54、#63、#66、#75）

openchrono:interrogate 在真实副本集的写入前挂起已经通过预检的请求，独立写入并回读暂停投影。市场模拟发信 r6→7、签新单 r4→5、客服调查 r12→13、编辑部模拟发布 r10→11 和实验 r8→9 均曾被接受。暂停夹具只代表本公司状态，未接外部机构。

openchrono:architect、openchrono:implement 把这些新命令的蓝图、效果和回执条件写与本公司营业检查放入同一笔多数提交事务。范围沿用原先的营业预检，包含新计划、认领、流程启动、纠偏立项和模拟付款请求。先按主体、原键与摘要查回，未决不换键。合同暂停与终止按同版报价识别，停止营业也能办。资金保护、补偿及原件核实仍走原路径。只有明确独立可写单机沿用预检后单文档条件写，拓扑未知不降级。

openchrono:verify 用 pause_before_journal 核对 409 company_paused 与整份蓝图不变，客服两轮均核。editorial_tenant_journal_and_review_are_shared_between_clients 还在首笔事务已写未提交时发同键。第二笔发生版本竞争后只订阅本公司一次，等候事件最多 500 毫秒。事件和超时均不代表结果，依多数读取的原键回执判断，缺证保持冲突或未决。两端各得 r11、仅一份模拟效果，暂停中原键可读且可查证。未覆盖独立外部服务的原子停发、分片、切主或生产。

### 暂停或复业时已在处理的旧时段（#35、#75）

openchrono:interrogate 在真实副本集的定时器预检后、蓝图条件写前分别插入暂停和暂停后复业。原来两种情况各启动一次。openchrono:architect、openchrono:implement 让定时任务在同一事务内按原时段与最近复业秒复核 company_operating。所有公司状态决议在 Cabinet::persist 中先写公司蓝图版本，蓝图提交已占住同一行，因此在这笔事务中只读该公司状态即可，不会为普通蓝图额外创建生命周期集合。独立月账与采购仍使用各自的事务保护。

openchrono:verify 的 clock_must_not_launch_a_slot_across_pause_or_resume 使用时段和暂停投影夹具。两种交错都只消费一次原时段，r4、consumed=1、runs=0。原流程到期收尾和服务升级不因停业丢失。未覆盖远程发送或多节点切主。

### 暂停后的新采购、开批和库存预留（#56、#57、#58、#75）

prd-development、openchrono:interrogate 以业务员能否接新单为准。两个独立应用使用同一个 MongoDB 副本集。代理通过预检后，在实际写入前挂起。插入并读回该公司暂停状态，网页确认业务版本未变后放行。旧实现仍接受新采购 r2→3、开批 r1→2。这里用暂停投影控制时序，私有台账另有正式决议用例。

openchrono:architect、openchrono:implement 让新申请、送审匹配和匹配核准与营业状态在同一事务提交。核准采购增加预占时仍由 fund 保护。普通工艺开批、预留、移库、发运、换货、预约与复机沿用原先的预检范围，在副本集上提交前用 guard_operating 核实。设施与承诺原有的蓝图、授权、有效期和分配检查仍适用。普通工艺仅在明确的独立可写单机保留单文档条件写。单机无法提交暂停决议，也没有跨集合原子性。停止、清点、退回、缩额及原键查证按原权限继续。

openchrono:deploy-local、openchrono:verify 对应 operations_late_issue_cannot_commit_after_pause、procurement_late_request_cannot_commit_after_pause。采购申请、开批、预留均返回 409 company_paused，r2、r1、r5 和暂停记录分别保持原值。复业后提交，重新暂停仍能跨端回读原键。两个请求争抢末件仅一单成功。没有验证外部承运商、真实支付、故障切主或生产。

同键碰撞由 operations_replay_while_opening_the_same_batch 和 procurement_replay_while_creating_the_same_request 验证。先暂写不提交，等另一应用的同一命令遇到写冲突、订阅该公司台账且首次多数读取仍为旧版，再放行首笔。两个请求均取得同一回执，历史仅一条，原键改版本拒绝。stage_supply 只有在条件写报重复键或事务冲突时才等候一次，订阅及等候合计最多 500 毫秒。仅原台账多数回读且主体、原键和命令一致才能确认，事件、超时或通知失败都不能代替原件。不自动重写。

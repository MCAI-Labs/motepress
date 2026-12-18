# Architecture · 共享 Rust 核心与三种运行方式

[English README](../../README.md) · [中文入口](../../README.zh-CN.md) · [路线图](../../ROADMAP.md)

## Local preview · v0.1+

The CLI imports a local document into a versioned, portable article. A renderer takes an article and a built-in theme and returns HTML. Only the CLI chooses output paths. Content processing has no access to platform credentials or publishing functions.

```mermaid
flowchart LR
    MD["Markdown + local images"] --> Load["content · load"]
    Load --> Model["core · Article v1"]
    Model -->|import| JSON["articles / ID.json"]
    JSON -->|read by ID| Model
    Model --> Body["content · body_html"]
    Body --> Render["render · HTML document"]
    Theme["theme · bundled TOML"] --> Render
    Render -->|validate| Check["report"]
    Render -->|preview| File["offline HTML"]
```

| Cargo package | 责任与依赖 |
| --- | --- |
| [motepress](../../apps/cli/) | 输入参数、工作目录、原子写入和错误退出。组合下列四个库 |
| [motepress-core](../../crates/core/) | Article、Metadata、编号和模型约束。无平台依赖 |
| [motepress-content](../../crates/content/) | 依赖 core。解析 YAML、Markdown 和图片，将内容转换为安全模式下的 HTML 片段 |
| [motepress-theme](../../crates/theme/) | 将五套 TOML 样式打包进可执行文件，不在线加载 CSS |
| [motepress-render](../../crates/render/) | 依赖 core、content、theme。组装标题、封面、正文和署名，输出有内容安全策略的 HTML |

### Snapshot contract

快照包含 `schema = 1`、`meta`、`markdown`、`assets`。键为原稿中的相对图片路径，值为内嵌图片。相同路径只保存一次。读取快照不再访问原稿路径，格式版本或编号不匹配时拒绝渲染。当前按整篇文章在内存中处理，图片多时快照和预览会增大。

输入为可信本地文件。路径规范化后图片必须位于原稿目录内，禁止父目录穿越、外部图片和原始 HTML。主题为编译时信任的仓库代码。快照没有加密。工作目录只划分文件位置，不提供多租户权限隔离。生成的 HTML 内嵌图片，不能直接作为微信公众号接口请求体。

### Failure boundaries

导入在素材检查和正文转换成功后写临时文件，再持久化到目标路径。默认拒绝已有快照，显式替换才会刷新。校验不写入。默认预览按编号和主题重建，自定义文件禁止覆盖。Markdown 与图片原件始终由作者维护。

## Planned runtimes · 方案 D

| 运行方式 | 入口与存储 | 权限边界 |
| --- | --- | --- |
| 本地 CLI，后续 Tauri | 本机文档与 JSON，后续可增加 SQLite 索引 | 操作系统用户。凭据将引用系统钥匙串 |
| 自部署 | Axum API + Web，PostgreSQL、文件或 S3，Docker 部署 | 团队成员、角色、品牌和渠道授权 |
| 托管 SaaS | 同一应用服务层，租户感知的任务与对象存储 | 每次读写都校验租户、成员以及目标渠道，加入审计和配额 |

新增服务前先把 CLI 的导入、读取与写入编排提取为应用服务，核心模型保持无网络依赖。通过 ArticleStore、AssetStore、CredentialStore、DraftAdapter、PublishAdapter 等接口替换基础设施。初期用模块化单体和数据库任务表，只有部署确实需要时再引入独立队列。

### 运营主体、账号和内容

- Tenant 是隔离边界，Organization 标记运营方。Workspace 代表独立品牌。Identity 是作者，Account 是已授权的平台账号，Channel 指定具体目的地。作者署名不能代替账号授权。
- ContentRevision 保存不可变稿件版本。Variant 引用版本、渠道、主题版本和输出摘要。Publication 保存写入状态和远端凭据引用以外的业务标识。用户上传文件和渲染结果使用独立对象前缀。
- 例如同一团队可以维护沐宸AI和另一个品牌。即使作者均为皮哥，也不得跨品牌复用令牌、图片素材 ID 或草稿。未来数据库唯一约束、缓存键、对象前缀和任务都必须包含租户及工作空间标识。
- 同一内容可生成公众号图文、技术网站教程和短帖。每个变体独立校验、审批和记录，不用渠道特定字段覆盖原稿。

### 草稿写入与发布分离

v0.2 由 [adapters/wechat](../../adapters/wechat) 实现单账号流程，CLI 默认离线，详见[微信指南](../platforms/wechat.md)。流程为本地预检 → 核实账号及权限 → 上传并记录素材 → 创建草稿 → 回读核对。工作空间按 AppID 哈希隔离，文件锁串行写入，正文、元数据与图片摘要标识本地回执。跨机器操作仍需人工协调。超时标记为待核对，先查远端再决定是否重试。校验标题、作者、图片顺序、封面和正文摘要，平台可能清洗样式，仍需手机预览。

未来发布应持有独立权限和限定具体版本的审批记录，修改稿件将使审批失效。撤销授权后停止未执行的任务。日志不记录凭据、带令牌的 URL、正文或图片。v0.2.1 增加凭回执修改留言权限。先备份并复查远端文章，原稿变化即停止，更新后回读。

### Local scheduling · v0.4.3

The CLI owns the workspace lock and local plan lifecycle. The WeChat adapter computes a digest from the rendered text. A versioned JSON file transfers metadata to the active-tab extension. [Scheduling](../platforms/wechat-schedule.md) uses the platform’s visible controls. No CLI timer, background extension, remote submission or automatic cancellation is installed. The homepage readback is a separate observation and does not infer delivery.

### Local releases · v0.6.5

The [channel CLI](../platforms/channels.md) loads one portable Article, reuses the WeChat Plan renderer, and derives two public variants from the same Markdown. The optional public supplement never flows into a WeChat draft. Repository and site configuration stay outside the portable snapshot. A per-article lock guards staging and promotion. SHA-256 indexes select immutable directories per channel. A single local HEAD switches all three together after review. A dry run computes the same indexes in memory. The read-only publication checker lives under a separate workspace path and does not consume channel releases.

## Studio · v0.7.0

[Studio](../../apps/studio/README.md) is a separate Axum binary. Each page load projects CLI files into a Leptos server-rendered view. Browser code handles local filtering, date navigation and dialogs. There is no separate database, credential lookup, scheduler, or API client. The CLI remains the writer. Media routes use an article ID and asset index. Preview documents run in a sandbox without scripts. Only open trusted local workspaces on a single-user machine. Loopback access does not authenticate other local processes.

### Live readback · v0.7.1

The server uses the verification workspace for schedules, jobs and reports. A separate optional library supplies content only. Visible tabs request a fresh projection every 15 seconds, with one request in flight per tab. The optional macOS reader examines visible rows on existing WeChat home tabs through AppleScript. It never clicks, navigates, reads cookies, starts checks or sends messages. The browser receives a status label, never the raw account page. This is a view of the open tab, which can lag the platform.

### Isolated authoring · v0.7.2–0.7.8

The default router stays read-only. An explicit private desk adds an editor and a same-origin JSON endpoint. The server locks the desk, checks the previous revision and commits immutable JSON records after their content-addressed assets. Restore appends a revision. The browser sends a complete draft on save. Only use trusted single-user machines.

The editor calls the sibling CLI with fixed subcommands and an isolated Markdown bundle. Channel dry runs and activations use the CLI release digest. Local plans are verified in a temporary directory before extension handoff. Only an explicit private configuration enables the existing receipted draft sync flow. No service submits a schedule or starts a verification job. See the [Studio guide](../../apps/studio/README.md).

### Native Desktop

[Desktop](../../apps/desktop/README.md) and Web Studio share the read-only Rust projection in `crates/catalog`. The Slint window renders local Markdown blocks and embedded assets. Its only editable documents are independent Markdown copies. No HTTP listener, WeChat client or scheduler is required.

Desktop 0.8.0 reads an optional local JSON profile. One background reader loads the catalog at a time, every five seconds. The UI thread applies complete snapshots by article ID and retains the editor buffer on refresh. A failed refresh marks the last snapshot stale. The reader never starts verification jobs.

Desktop 0.8.1–0.8.3 stores local authoring data under a single-writer lock. Copies reference the source ID for images. The calendar retains the scheduled title. Slint handles inline editing, while the five offline editions use motepress-render and the WeChat simulation uses the local layout plan. The macOS package opens these files with a separate nonpersistent WebKit viewer. The editor has no publishing operation.

Desktop 0.8.4–0.8.6 keeps content-addressed images and immutable version records in the private drafts directory. Restores verify the snapshot and its imported assets before replacing the local copy. The optional desktop WeChat client binds a confirmation to the article ID, rendered plan and remote revision. It checks local schedules on review and confirmation. Desktop updates require fingerprinted receipts. CLI and Web Studio retain legacy receipt support. UI exercises use an in-memory API and disposable receipts.

Desktop 0.8.7–0.8.9 bundles the sibling Rust CLI. Desktop passes an isolated HOME and a temporary input bundle to local planning and rendering commands. It rechecks the schedule and hashes the proposed task pair before export. Handoffs live under the copy directory, outside live scheduling and verification roots. Channel switches use the CLI review digest, version inventory and rollback mechanism. Dashboard counts reflect local records only. Settings do not install agents or change scheduler intervals.

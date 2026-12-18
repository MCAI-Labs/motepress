# Roadmap · 开发路线

Each milestone has an acceptance test. The v0.2 adapter passed offline contract tests and a single-account draft creation and readback check. Future stages depend on platform permissions and user needs.

| 版本 | 目标 | 验收条件 |
| --- | --- | --- |
| 0.1.0 ✅ | Local CLI · 本地排版 | 同一稿件五种预览，源文件移走后仍能用快照重建，离线图片与异常测试通过 |
| 0.2.0 ✅ | WeChat drafts · 公众号草稿 | 单账号安全凭据引用、授权核验、素材上传、回读与超时去重。已用授权账号验证建稿和回读，超时恢复在本地模拟验证，发布不在范围内 |
| 0.2.1 ✅ | Draft review · 草稿检查 | 四栏目匹配、来源提示、原创核对、清单生成与单篇留言修改。已在原草稿回读验证留言权限 |
| 0.2.2 ✅ | Paper Letter · 顶部署名 | 作者和品牌匹配时加载本机头像，微信与本地预览共用署名组件 |
| 0.3.0 | Draft updates · 原稿更新 | 核对回执、差异、备份、并发修改与回读，保留已有媒体 |
| 0.3.1 | Preferences · 账号偏好 | 品牌、作者、账号校验，文章编号优先于栏目映射 |
| 0.3.2 | Chrome helper · 浏览器助手 | 仅当前标签页，校验标题与本地任务，不常驻 |
| 0.3.3 | Editorial assistance · 选填辅助 | [原创、转载、来源和合集](docs/platforms/wechat-sync.md)，协议和最终保存由作者确认 |
| 0.3.4 | Mobile preview · 手机排版预览 | 三种宽度和明暗外观，离线预览不改变草稿 |
| 0.3.5 | Batch sync · 批量同步 | [原稿核验、失败恢复与报告](docs/platforms/wechat-batch.md)，超时后不重复写入 |
| 0.3.6 | Link verification · 微信正文链接 | 独立核验链接目标和文字，按网址去重补充可复制地址 |
| 0.4.0 | [本地排期](docs/platforms/wechat-schedule.md) | 北京时间、版本预检、冲突拒绝 |
| 0.4.1 | Chrome 辅助定时 | 核对原稿与日期，辅助填写时间，不提交 |
| 0.4.2 | 通知与额度 | 全员、分组开关、额度检查，分组名称由作者复核 |
| 0.4.3 | 预约回查与撤销辅助 | 识别首页预约、定位取消入口，本地归档不影响微信 |
| 0.4.4 | 微信编辑器兼容 | 双标题一致性、分日额度和新旧定时控件回归 |
| 0.5.0–0.5.4 | [发布后验收](docs/platforms/wechat-verify.md) | 只读发表证据、送达待核实状态、模拟截图和重试 |
| 0.6.0 | [统一渠道配置](docs/platforms/channels.md) | 校验身份、来源、目录及公开版逐行变体 |
| 0.6.1 | GitHub 教程 | 双语摘要、图片、教程附录与实验文件 |
| 0.6.2 | Zola 输出 | TOML 元数据、站点图片和固定版本源码链接 |
| 0.6.3 | 互链 | 微信原文指向网站，网站与教程互链，发表后可补微信链接 |
| 0.6.4 | 差异检查 | 对比当前版本或本地镜像，报告增加、修改和移除 |
| 0.6.5 | 本地增量与回滚 | 复用未变渠道，冲突和失效审核摘要停止切换 |
| 0.7.1 | Studio 只读监控 | 自动刷新验收与预约信息，独立读取稿件库和已打开的微信首页 |
| 0.7.0 | [Studio](apps/studio/README.md) | Axum + Leptos 本机只读工作台，展示排期、文章、验收、素材与三渠道版本 |
| 0.7.2 | 创作室 | 新建、Markdown 编辑和独立目录自动保存 |
| 0.7.3 | 实时预览 | 五套主题、三种目标宽度和深色模拟 |
| 0.7.4 | 图片 | 上传、封面、插图和可选压缩 |
| 0.7.5 | 草稿与历史 | 比较、版本恢复与可选微信原稿同步 |
| 0.7.6 | 排期 | 冲突检查、扩展任务和本人扫码交接 |
| 0.7.7 | 渠道管理 | 微信、GitHub、Zola 本地差异审核与版本切换 |
| 0.7.8 | 工作空间 | 偏好设置、启动锁和页面异常提醒 |
| 0.7.9 | [Desktop 原型](apps/desktop/README.md) | Slint 独立窗口、深蓝橙色导航、封面列表、排期与验收、Markdown 双栏编辑、深浅色模式 |
| 0.8.0 | [Desktop 正式版](apps/desktop/README.md) | 工作区配置、后台刷新、异常提示和 macOS 应用图标 |
| 后续 | AI assistance | 显式授权外发，差异预览和原稿恢复 |
| 0.9 | 运营分析 | 独立展示阅读、发送和送达口径 |
| 0.10 | MCP | 只读、草稿、发布分权 |
| 0.11 | 更多渠道 | 授权明确后按平台适配 |
| 0.12 | 自部署与协作 | 团队权限、审批、备份及迁移回归 |
| 1.0 | Shared core · 三种运行方式 | 本地、自部署、托管版共用内容测试，完成租户隔离、配额和审计验收 |

See [architecture](docs/architecture/README.md) and [channel plans](docs/platforms/README.md).

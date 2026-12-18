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
| 待排期 | Adapters · 多平台导出 | GitHub、Zola 先支持目录导出，再按资质接入其他社媒 |
| 0.5 | AI assistance · 创作辅助 | 由作者选择模型，外发内容显式授权，原稿可恢复，生成内容有差异预览 |
| 0.6 | Self-hosted · 自部署 | Axum、Web 和 Docker 示例，团队角色、备份恢复及迁移测试 |
| 0.7 | MCP · Agent 工具 | 只读、草稿、发布分权，默认不提供正式发布工具 |
| 0.8 | Workflow · 审批与调度 | 重复任务、网络中断、版本变更和授权过期均可回归 |
| 0.9 | Desktop · 桌面端 | Tauri 复用 Rust 核心，CLI 与桌面版输出一致 |
| 1.0 | Shared core · 三种运行方式 | 本地、自部署、托管版共用内容测试，完成租户隔离、配额和审计验收 |

See [architecture](docs/architecture/README.md) and [channel plans](docs/platforms/README.md).

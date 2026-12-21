# MotePress

[English](README.md) · [架构设计](docs/architecture/README.md) · [开发路线](ROADMAP.md) · [沐宸AI 技术网站](https://www.mcai-labs.com/)

**一份 Markdown，五种离线读法。** MotePress 是沐宸AI 用 Rust 开发的本地排版工具。把文章和图片保存在自己的目录里，切换主题就能用同一篇原稿对照不同的排版效果。

![同一篇 Rust 教程的五种实际排版](docs/images/themes.png)

微信原创稿已在标题下显示作者时，运行 `cargo run --locked -- draft examples/paper-letter.md --native-author --avatar examples/diamond.png`。正文顶栏保留头像、品牌和期号，强调字跟随正文配色。[查看合成示例 HTML](docs/previews/paper-letter.html)。

使用三篇离线测试稿运行 `python3 tools/verify/desktop_restart.py EXE WORKSPACE LIBRARY`，检查 10 次独立进程启动和 100 次标签切换。每次使用新目录，只传递导航状态。

用 `motepress-desktop --profile desktop.json --sandbox` 打开临时测试窗口，或将 `--sandbox` 改成 `--read-only` 查看只读快照。两种模式均不启用账号操作、后台控制或最近工作区记录。

**v0.8.92** 桌面端侧栏的工作台、内容管理和发布管理均可用鼠标或键盘折叠，收起当前分组时保留页面和位置提示。桌面端支持重启恢复标签和选区、固定与拖动标签、正则查找和选区替换、行操作、可折叠大纲、代码逐行定位与表格自动增高。 创作室支持选区排版、行号、Markdown 行着色与手机预览双向滚动。 新增历史原报与重算导出、自选日期环比、单篇转化和数据质量检查。离线导出示例 `motepress-desktop --drafts COPIES --export-report 2026-01-01 7 rebuilt`。 支持单篇趋势、按发表天数对比、栏目均值、报告覆盖率和变化提醒。 [桌面工作区](apps/desktop/README.md) · 微信官方统计、SQLite、历史快照保留、阅读与粉丝分析、日报与滚动周月报。macOS 首次运行 `motepress-desktop --collect-daily --workspace ROOT --drafts COPIES --stats-account ALIAS --stats-days 7`，ALIAS 仅为钥匙串账号别名。 首页显示官方统计日期和指标，支持账号权限检测、数据库诊断和同步时限量补采。 任务中心展示后台服务和验收状态。新版代理在登录及每半小时检查是否需要补采。验收通过并确认迁移后才会停用旧采集。

**v0.8.22** [独立桌面工作区](apps/desktop/README.md) · 直接读取本地文章库，可调自动保存延时，支持工作区异常提醒与可选 macOS 系统通知。Web Studio 保留源码并进入维护模式。

**v0.8.21** [后台运营日报](apps/desktop/README.md) · macOS 登录后可独立采集已发布文章阅读量，退出桌面端仍更新日报。

**v0.8.20** [运营日报](apps/desktop/README.md) · 查看阅读量历史和分篇趋势，按北京时间生成本地 Markdown 日报，标注采样来源与首末变化。

**v0.8.19** [今日概览](apps/desktop/README.md) · 自动汇总已发布文章的复验结果，可选只读同步微信首页阅读和群发通知，支持 `motepress verify metrics <ID>`。

**v0.8.18** [macOS 桌面版](apps/desktop/README.md) · 增加 Chrome 自动化用途说明，核验签名权限，为系统授权单独预留等待时间。

**v0.8.13～v0.8.17** [验收与日历](docs/platforms/wechat-verify.md) · 在发布日历按篇核对预约和环境，必要时刷新匹配账号的首页。可为新交接包单独注册本机验收，异常时显示原因。不会代为提交或取消微信预约。

**v0.8.10～v0.8.12** [发布后验收](docs/platforms/wechat-verify.md) · 逐篇识别微信发表记录，核验动态原文链接，分列已通知、失败、阅读和实际送达，桌面端可独立复验已结束任务。

**v0.8.9** [桌面创作室](apps/desktop/README.md) · 今日概览、文章检索、新建与复制、Markdown 编辑、五套模板和 HTML 导出。macOS 应用内含系统 WebView 手机排版与微信模拟窗口。 支持共享素材、封面设置、版本比较与恢复及微信草稿离线演练。在线同步需单独配置并确认。 分组工作台支持排期与验收交接、三渠道本地版本比较与回退、工作区检查和偏好保存。导出交接包不会提交预约或启用自动任务。

**v0.8.0** [桌面正式版](apps/desktop/README.md) · 连接本地工作区，每 5 秒读取排期和验收状态，读取异常时保留上次数据。macOS 应用支持独立图标，编辑副本与 Web Studio 分开存放。

**v0.7.9** [Desktop 桌面原型](apps/desktop/README.md) · 在独立的 Rust + Slint 窗口查看封面、发布日历和本地验收记录，边写 Markdown 边预览，支持深浅色切换。编辑只保存到本地副本，Web Studio 保留。

**v0.7.8** [Studio 创作室](apps/studio/README.md) · 通过 `--desk` 在独立目录编辑副本、恢复版本、管理素材、预览五套模板、核对排期并同步三渠道本地版本。微信原草稿更新需要单独配置与确认。

**v0.7.1** [Studio 只读监控](apps/studio/README.md) · 用 `--workspace` 指向真实验收目录，按需用 `--library` 指定独立稿件库。macOS 可选 `--chrome-home` 读取微信首页可见预约。前台每 15 秒更新。

**v0.7.0** [MotePress Studio](apps/studio/README.md) · 运行 `cargo run --locked -p motepress-studio -- --workspace .motepress`，在本机只读查看今日排期、文章预览、验收报告和渠道版本。

**v0.6.5** [三渠道本地同步](docs/platforms/channels.md) · 运行 `cargo run --locked -- build WX-001 --config examples/WX-001.channels.json --all` 生成微信预览、GitHub 教程和 Zola 页面。支持文件差异检查、按渠道增量切换与回滚。全程离线。

**v0.5.4** [微信发布后验收](docs/platforms/wechat-verify.md) · 已有排期后运行 `motepress verify schedule WX-001 --article examples/paper-letter.md --after 5m`。由本机调度器调用 `verify due`，分别核对发表记录、群发送达和手机模拟排版。

**v0.4.3** [微信定时发表助手](docs/platforms/wechat-schedule.md) · 本地排期、检查稿件版本、辅助填写时间与通知开关、核对已有预约。正式提交和取消微信预约由本人完成。

**v0.3.6** [微信正文链接核验](docs/platforms/wechat-batch.md#links) 分别统计保留的链接、仅可复制的地址、缺失和额外的链接。外部网址会自动补充为可复制文本。

**v0.3.5** [批量核验与原稿同步](docs/platforms/wechat-batch.md) · 运行 `cargo run --locked -- batch examples/wechat-batch.json` 离线生成手机预览和 Markdown、JSON 报告。支持按失败项重查，写入只执行一次。

**v0.3.4** 运行 `cargo run --locked -- draft examples/wechat.md --mobile`，打开 `.motepress/previews` 中的 `*.mobile.html`，可离线切换 360、390、430 像素和浅色、深色。最终效果请在微信客户端确认。

**v0.3.3** 新增[原稿同步、账号偏好和 Chrome 草稿助手](docs/platforms/wechat-sync.md)。运行 `cargo run --locked -- draft examples/wechat.md --preferences examples/wechat-preferences.json --handoff --creation-source ai` 离线生成任务。助手在微信编辑器内辅助选填，协议与保存由本人确认。

**v0.2.2** 支持[本机作者配置](docs/platforms/wechat.md#paper-letter)。「纸上来信」默认将 48 像素圆形头像放在正文顶部，右侧显示署名和简介。[查看示例](docs/images/paper-letter.png)。

**v0.2.1** 新增[公众号草稿检查](docs/platforms/wechat.md)。运行 `cargo run --locked -- draft examples/wechat.md --creation-source ai --comments all` 离线生成「纸上来信」预览和发表前清单。`--save` 用于新稿，`--review` 凭回执只读核验，另加 `--apply-comments` 才会修改原稿留言权限。不发布、不群发。

## 五分钟试用

准备 Git 和当前稳定版 Rust 工具链。首次构建需要下载依赖。

```sh
git clone https://github.com/MCAI-Labs/motepress.git
cd motepress
cargo build --locked
cargo run --locked -- themes
cargo run --locked -- validate examples/first-frame.md
cargo run --locked -- import examples/first-frame.md
cargo run --locked -- preview RS-DEMO --theme paper-letter
```

在浏览器打开 `.motepress/previews/RS-DEMO-paper-letter.html`，就能阅读「纸上来信」版[示例教程](examples/first-frame.md)。只想临时看看排版时，也能直接转换源文件。

```sh
cargo run --locked -- preview examples/first-frame.md --theme terminal-night -o demo.html
```

执行 `cargo install --locked --path apps/cli` 可在本机安装命令行工具。运行 `motepress --help` 查看全部参数。

| 主题 | 参数 | 适用内容 |
| --- | --- | --- |
| 蓝橙实验室 | `blue-lab`，默认 | 技术实战、品牌主刊 |
| 纸上来信 | `paper-letter` | 暖色纸张、宋体长文、研发故事 |
| 终端夜读 | `terminal-night` | 源码讲解、调试记录 |
| 青瓷留白 | `jade-minimal` | 入门课程、知识拆解 |
| 漫画分镜 | `comic-story` | 趣味科普、互动问答 |

## 自己写一篇

文章顶部可以添加 YAML，字段包括 `id`、`title`、`author`、`language`、`tags`、`cover`。省略时从首行一级标题读取文章标题，文件名去掉扩展名作为编号。编号允许 1 到 80 个字母、汉字、数字、连字符或下划线。也可以用 `import 稿件.md --id AI-001 --author 皮哥` 指定编号和作者。

- 支持表格、任务列表、引用、围栏代码块等。链接使用完整的 HTTP(S) 地址、邮件地址或页内锚点。正文不接受裸 HTML。
- 图片放在原稿所在目录或子目录，每张不超过 10 MiB，支持 JPEG、PNG、GIF 和 WebP。导入检查文件头，图片显示效果请打开预览核对。封面和正文图片全部内嵌，远程图片会被拒绝。分享前确认所有素材都可以外发。
- `validate` 只校验。`import` 创建 `.motepress/articles/<编号>.json`。修改原稿后，重新导入时加 `--replace` 才会更新已有快照。按编号预览读取快照，传入以 `.md` 或 `.markdown` 结尾的路径则直接读取源文件。
- 默认输出的预览可重复生成。使用 `-o 文件名.html` 时目标文件必须不存在。可用 `--workspace ./private-notes` 切换本地目录，自定义目录请自行加入忽略规则。仅打开可信的本地稿件与快照。

## 参与开发

[工作区与架构](docs/architecture/README.md) · [渠道能力](docs/platforms/README.md) · [贡献说明](CONTRIBUTING.md)

代码、主题定义和示例代码按 [Apache-2.0](LICENSE) 授权。原创文档与教程文字按 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) 授权，转载或修改请遵守[署名说明](NOTICE.md)。

### 纸上来信 · 单一实验入口

当原文页已汇总教程、源码和实验时，在正文末尾、`[[signature]]` 之前单独写一段 `[[tutorial]]`，并用 `--source` 或批次的 `source` 指定该 HTTPS 页面。微信稿会显示一次「配套实验」提示。请移除手写的重复入口。正文中其他外链仍保留可复制地址。[合成预览](docs/previews/tutorial.html)

任务中心显示组件差异。[macOS 离线维护](apps/desktop/README.md#macos-离线组件维护)支持签名检查、指定摘要安装和回滚。

创作室支持配对跳转、选区转代码块和跨会话版本对比。文章库支持正文检索、逻辑文件夹和批量收藏。

素材按 Markdown 图片引用统计。模板参数可按文稿保存并复制 JSON。微信草稿支持稿件预检、首处文字差异和从本机备份取文。

渠道页可将本地版本与远端 main 比较，确认后仅新建审阅分支。支持独立 Zola 预览及按 SHA 查询 CI 和部署。

已核验的公众号配置可切换。支持自愿开启的每日快照、离线迁移和锁定摘要的本地更新。

桌面候选版增加受限缩略图缓存、长文回归和跨平台配置路径。可用 [macOS 包验收脚本](apps/desktop/macos/verify-package.sh) 做隔离验证。

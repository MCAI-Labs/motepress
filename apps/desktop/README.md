# MotePress Desktop · v0.8.21

Rust + Slint 桌面正式版。使用系统窗口和软件渲染，日常编辑不启动 HTTP 服务或浏览器。Web Studio 仍可单独运行。

## macOS 自动化与签名

默认使用本机临时签名。若有合适的代码签名证书，可设置 MOTEPRESS_SIGN_IDENTITY 指定签名身份，打包脚本不会申请证书或提交公证。更换签名身份或重新构建临时签名应用后，系统可能再次请求授权。可运行 `bash apps/desktop/macos/check-signature.sh /path/to/MotePress.app` 检查签名、用途说明和各程序的 Apple Events 权限。

首次在发布日历点击「环境预检」时，请核对系统弹窗中的应用和目标浏览器。授权后在同一行点击「核对预约」。若被拒绝，请检查系统设置的「隐私与安全性 → 自动化」以及 Chrome 对 Apple 事件执行 JavaScript 的设置。终端、桌面和后台进程须分别验证。

## 运营日报

从「今日概览」或左侧导航打开，按北京时间切换日期。启用 `sync_published` 后，桌面端导入与已发布文章、排期和链接匹配的验收记录。应用运行期间，已登录的 Chrome 每 15 分钟提供一次微信首页读数。蓝柱来自验收报告，橙柱来自首页。每篇独立缩放，按采样顺序排列。

累计阅读合计取各篇当天最后一次读数之和。变化按每篇当天末次减首次计算，可能为负，不能据此推算全天新增。单次采样显示「待比较」，采集失败不补零。通知人数不能证明终端送达。

有数据的日期自动生成 `<drafts>/analytics/YYYY-MM-DD.md`，历史保存在同目录的 `history.json`。升级时沿用同一草稿目录或迁移整个 analytics 目录。旧版未保存的首页读数无法恢复。日报只在本机更新，不发送消息，默认不注册后台任务。

### 关闭窗口后采集（可选，macOS）

退出旧版，将应用和专用副本目录放在用户的 Application Support 下。沿用旧副本时一并迁移 analytics 和 rechecks。在同级 desktop.json 里指定同一 workspace 和 drafts，设置 `"sync_published": true` 和 `"background_daily": true`。此时界面只读后台历史，读取文件的时间戳以刷新图表。启用配置本身不会安装代理。

以下命令从仓库根目录执行。APP 指向打包好的 MotePress.app，WORKSPACE 指向验收根目录，DRAFTS 是已创建的独立副本目录。首次安装请勿覆盖已有代理。

```sh
exe="$APP/Contents/MacOS/motepress-desktop"
plist="$HOME/Library/LaunchAgents/org.mcai-labs.motepress.analytics.plist"
(umask 077 && set -C && python3 tools/verify/analytics_agent.py "$exe" "$WORKSPACE" "$DRAFTS" > "$plist") &&
  launchctl bootstrap "gui/$(id -u)" "$plist"
launchctl print "gui/$(id -u)/org.mcai-labs.motepress.analytics"
```

登录加载时及每小时 00、15、30、45 分独立执行一次 `--collect-daily`。需保持用户登录、Mac 唤醒、Chrome 已授权且目标公众号首页打开。无需运行桌面窗口。休眠或离线期间缺失的数据不补算。只查询有匹配任务和公开页证据的已发布文章。距待验收时间前后 3 分钟以内暂停发起查询。同一刻钟成功的文章跳过，失败不覆盖原值，下一轮再试。进程锁防止并发写入。日报随采样更新，不发送到外部。

停用时先执行 `launchctl bootout "gui/$(id -u)/org.mcai-labs.motepress.analytics"`，将该 plist 移出 LaunchAgents，再将 background_daily 改为 false 并重启应用。历史文件和验收代理无需改动。

## 已发布文章

「今日概览」随本地刷新读取已结束任务的报告和 drafts/rechecks 中更新的匹配复验。点击文章行可查看自动验收记录。右侧为验收结论和时间，左侧标明统计来源及时间，均为北京时间。群发通知人数不能证明实际送达。

macOS 可在 desktop.json 顶层设置 `"sync_published": true`，重启后生效。默认关闭。启用后应用启动时及每轮完成 15 分钟后，通过同包 CLI 读取已登录的目标微信首页。可能刷新超过一分钟的后台首页，不打开文章、不发消息、不写入任务。未配置独立采集时，关闭应用即停止。快照与隔离 UI 验证不联网同步。

仅处理已核对公开页且有匹配 Chrome 任务的文章。使用 `motepress --workspace <目录> verify metrics <编号>` 可单独检查已结束任务，输出公开链接摘要和统计数值。桌面端比对链接摘要，保留本次会话上次成功的数据，失败时显示提示。重启后以本地报告为起点。未在首页展示的旧文章可能无法刷新。复验结论仅随新报告更新，定期同步不重复运行公开页检查。

## 预约与验收

- 在「发布日历」选定排期，点「环境预检」或「核对预约」。显示本次核对时间和结果。默认仅刷新本地记录。
- 新稿在「排期交接」确认公开原文地址、作者、时间和受众，再导出。本人在微信完成预约后，保持目标公众号首页打开，点击「注册验收」两次。应用复核环境与预约后，通过 macOS 自带的 /usr/bin/python3 和 launchctl 注册当前交接包的独立任务。需要本机使用东八区，首次触发须在未来一年内。旧交接包若未启用 Chrome 首页检查，无法直接注册。
- 「任务状态」查看加载情况与执行次数。报告在 drafts/handoffs/文章编号/verification/文章编号/latest.md。确认「移除验收」仅卸载本工作台为这个交接包创建的触发器，保留本地数据。原共享任务和微信预约独立管理。
- 注册后请保持应用和副本目录的位置不变。日历触发器每年同月同日匹配，程序会跳过已完成任务并拒绝过期任务。验收结束后可移除触发器。macOS 可能单独询问后台进程的 Chrome 权限。前台预检通过后仍需确认后台运行结果。

## 发布后复验

macOS 打包需要 npm，脚本按锁文件安装 playwright-core 并禁用安装脚本。复验需要本机 Node.js、Chrome、已授权的 Apple Events JavaScript 和已登录目标账号的公众号首页。打开「自动验收」，选择已结束的 Chrome 首页任务进行单篇复验。公开页使用隔离浏览器，访问可能计入阅读。报告写入当前副本目录的 rechecks 子目录，保留原任务历史。详见[验收说明](../../docs/platforms/wechat-verify.md)。

## 桌面创作

1. 从「今日概览」查看未来五条排期与全部待验收数量。「文章库」可搜索编号和标题，按栏目、状态、本地渠道记录筛选。微信排期和本地三渠道版本都不表示已发布。
2. 点击「新建文章」并输入唯一编号，或在创作室复制当前稿。编号固定。副本复用原始素材，复制时清除原文链接且不继承排期。不要删除源稿件库。已排期文章的日历仍显示原始标题。
3. 展开「稿件信息」编辑标题、品牌、作者、栏目、摘要和 HTTPS 原文地址。正文区提供 Markdown 插入、撤销、重做和键盘快捷键。统计按非空白字符和每分钟 400 字估算。链接检查只校验语法与协议，不发起请求。
4. 从「模板中心」选择蓝橙实验室、纸上来信、终端夜读、青瓷留白或漫画分镜。原生实时预览用于写作，实际排版请点击「手机预览」。可切换 360、390、430 像素与浅色、深色。HTML 文件保存在副本目录的 exports 下，含稿件和图片，请妥善保管。
5. 「微信模拟」复用本地微信渲染器，固定采用纸上来信和原生作者署名，需要作者与封面。可在配置中增加 avatar 字段，值为本地 JPEG 头像绝对路径。新建无封面文章可用五套普通模板。微信客户端最终展示仍需实机确认。
6. macOS 应用包含独立 WebKit 预览程序，禁止主动链接跳转。直接用 Cargo 启动时可导出 HTML。工作空间页可选择其他配置文件，最近五个配置路径保存在本机。每个副本目录同时只允许一个桌面写入进程。

## 保存与恢复

副本正文和元数据保存在同一份 JSON 中。原有同名 Markdown 副本会在首次载入时读取，后续保存 JSON，不修改旧文件。重启时优先使用 JSON。检测到外部改动后保留磁盘版本，将本次内容另存为 recovery-*.backup，手动对比后再恢复。请使用专用副本目录，不与 Web Studio 的创作目录混用。

## 素材与历史

进入文章后，在「素材与封面」拖入 PNG、JPEG 或 WebP，macOS 应用还支持文件选择和剪贴板。单图最多 10 MiB、3200 万像素。导入前可选择压缩为白底 JPEG，长边最多 1920 像素。原文件保持不变。导入素材按内容去重，当前副本目录中的其他文章也能选用。选中图片后设为封面或插入正文末尾。

普通编辑每 30 秒最多自动保留一次修改前的版本。封面、素材列表或模板变化会单独留档。「版本历史」比较正文、元数据、封面、素材和主题。选定版本后点恢复，再次确认。恢复前保留当前稿。迁移时同时备份完整副本目录和原稿库，快照引用的图片依赖这两处。

## 微信草稿

默认仅本地演练，使用内存中的模拟接口和临时回执。在线模式可在受信任的本机配置文件中加入以下 wechat 对象，替换为钥匙串账号别名、该账号下另一篇已知草稿的准确标题和已存在的独立回执目录绝对路径。不要填写任何密钥。

```json
{ "wechat": { "account": "demo", "witness": "用于核对账号的另一篇草稿", "receipts": "/absolute/private/receipts" } }
```

选用纸上来信。先预览并读取草稿，选择核对新建或比较原草稿。核对目标和变更后单独确认。已排期、排期异常或副本冲突时禁止写入。更新要求标题唯一且有匹配的封面与配图指纹回执，旧回执缺少指纹或素材已变化时停止。在线操作失败时先回读核对，避免重复提交。排期保护依赖当前工作区记录，不能识别仅在微信后台创建的排期。原创、创作来源和合集仍由微信编辑器处理。验收模式忽略在线配置。

## 排期交接与本地版本

从「文章库」选稿，打开「微信公众号 → 排期交接」。使用北京时间输入未来时间。默认不通知，开启通知时为全部关注用户。预检会核对稿件、封面、已有排期与本地交接包。确认后在副本目录 handoffs/文章编号 下生成 schedules 和 verification，验收时间为计划发布后 5 分钟。请在微信扩展中核对排期 JSON，扫码由本人完成。导出不会注册自动任务、提交微信预约或变更原任务。已导出的同编号包不能重复写入。

GitHub 和 Zola 共用本地三渠道版本。填写英文编号、组织、仓库、教程相对路径、40 位来源提交号、带末尾斜杠的 HTTPS 站点根地址及中英文摘要。正文图片需独占一行。比较会保存本地配置，确认后才在 exports/文章编号/channels 下切换版本。可查看 README 或站点稿，比较上一版后确认回退。版本包含微信预览，无远程部署或微信写入。生成的站点路径采用站点根地址、仓库名和小写渠道编号，请自行核对站点路由。

「系统设置」可保存深浅色、手机预览宽度、手机配色和 5 秒或 30 秒刷新间隔。检查工作区会校验排期、稿件、副本冲突和配套 CLI。刷新仅影响窗口。顶部连接状态仅指本地工作区。版本历史从创作室进入。

## 试用

在 Ubuntu 上请先安装 `libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libxi-dev libxcursor-dev libxrandr-dev libwayland-dev libx11-dev fonts-noto-cjk`，无显示器测试还需要 `xvfb xauth`。

在仓库根目录运行以下命令。示例排期只写入新建的临时工作区。

```sh
demo=$(mktemp -d)
cargo run --locked -- --workspace "$demo" import examples/paper-letter.md
cargo run --locked -- --workspace "$demo" schedule plan examples/paper-letter.md --at '2099-01-06 20:00'
cargo run --locked -- --workspace "$demo" verify schedule WX-001 --article examples/paper-letter.md --after 5m
cargo run --locked -p motepress-desktop -- --workspace "$demo"
```

- 深蓝导航栏左下角切换浅色和深色。发布日历按北京时间排列，橙点表示当日有排期。用箭头翻月，点日期查看当日文章。
- 点击带本地正文的封面或侧栏条目，左侧编辑 Markdown，右侧实时预览标题、段落、引用、代码和随稿图片。链接显示文字，外部图片显示占位符。预览不模拟微信排版。
- 自动验收页展示下次检查或最近报告时间、次数和送达信息。每 5 秒在后台读取一次，也可以点「刷新状态」。读取错误时显示过期提示，保留上次成功读取的记录，恢复后自动重试。此窗口不会查询微信预约、启动验收、群发或修改任务。
- 用 `--workspace` 指定排期与验收根目录，默认 `.motepress`。用 `--library` 指定含 articles 的稿件库，默认同工作区。启动时载入正文与素材，刷新状态时保留编辑内容。更新素材后需重启。
- 每次编辑原子替换稿件库下 `desktop-drafts/<id>.json`，重新打开时优先恢复该副本。可以用 `--drafts` 指向专用目录。每个稿件库使用单独的副本目录，同一时间只打开一个写入窗口。编辑副本不回写导入的 JSON。
- macOS 应用包优先读取同目录的 desktop.json。省略配置时使用同目录的 library 文件夹。

## 隔离验证

```sh
cargo build --locked -p motepress
cargo run --locked -p motepress-desktop -- --workspace "$demo" --verify-ui "$demo/window-check"
```

输出目录必须尚不存在。命令打开真实窗口，切换日历与深浅色，逐篇向编辑器发送模拟中文按键并核对预览和文件，结束后自动退出。仅在新目录保存测试副本、HTML 和窗口截图。仅用于包含本地正文的测试库，截图和副本含文章内容，请勿提交。Linux CI 使用 Xvfb 和示例文章。

## macOS 本地打包与工作区

安装 Rust stable、Xcode 命令行工具及 Python 3 后，在仓库根目录运行以下命令。目标目录中不能已有同名应用。

```sh
apps/desktop/macos/package.sh "$HOME/Applications/MotePress"
```

脚本把 SVG 转为十种规格的 ICNS，生成当前架构的本地签名应用，不包含个人数据。未做 Apple 公证。将下列配置保存为应用旁的 `desktop.json`，替换成自己的绝对路径。命令行使用 `--profile /path/to/desktop.json`，也可单独使用目录参数。

```json
{
  "workspace": "/path/to/schedule-root",
  "library": "/path/to/library",
  "drafts": "/path/to/desktop-copies"
}
```

工作区包含 schedules 和 verification，稿件库包含 articles。编辑副本保存在 drafts 指定的专用目录。刷新只更新列表、日历和验收信息，已打开的文章保留本地编辑内容。应用退出后刷新停止，已有独立验收任务不受影响。

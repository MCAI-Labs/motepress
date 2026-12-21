# 微信发布后验收 · v0.5.4

## 从本地排期创建验收任务

在仓库根目录用示例文章试跑。命令只生成本地文件，未到期不查询网络。

```sh
cargo build --locked
target/debug/motepress schedule plan examples/paper-letter.md --at "2099-01-06 20:00"
target/debug/motepress verify schedule WX-001 --article examples/paper-letter.md --after 5m
target/debug/motepress verify list
target/debug/motepress verify due
```

已有排期直接运行第二条。创建真实验收任务时附加 `--account` 和 macOS 钥匙串账号别名。可选 `--chrome-home` 只读已打开的微信首页，`--source-origin https://example.org` 允许访问与原文地址完全匹配的 HTTPS 站点。请只指定自己信任的公开站点。提供 `--article` 会校验标题、作者、品牌、正文指纹和图数，并记录链接摘要。没有链接基线时结果保留为待核实。

下列可选 YAML 放在文章头部。仅显式执行 `verify schedule --article` 时读取。正文无法指定访问账号、网页域名或触发远端操作。

```yaml
verify:
  enabled: true
  after: 5m
  retry: 3
  interval: 5m
  mobile: true
  dark_mode: true
```

`verify due` 每次只扫描一次。默认在计划时间之后 5、10、15、20 分钟各有一次机会。已完成、尚未到点的任务直接跳过。跨进程锁防止同时检查，任务持久化到 `.motepress/verification/<ID>/job.json`。计划归档、内容变化或迟到超过一天时停止并提示。手动运行 `verify run WX-001` 不消耗自动重试次数。也可用 `--url` 提供微信公开文章短链接。请勿使用编辑器、预览、登录或带临时凭据的地址。

## 核验依据

- 官方接口读取最近 20 条发表记录。仅接受同时满足单篇、同标题、更新时间与计划相差一小时以内的唯一公开链接。更新时间仅作筛选。无记录、权限不足、链接不唯一都不能证明发表失败。
- Chrome 扩展用原排期文件在首页点「只读查看首页发表记录」。本机可选读取使用相同逻辑，要求 macOS 与 Chrome 允许自动化和 Apple 事件执行 JavaScript。扩展不切换标签页。新版 CLI 按账号校验后可对过期首页刷新一次，不刷新编辑器。只有明确的发表日期和时间才用于自动比对。多个页面记录冲突时不采信。
- 送达与失败只取首页同一条记录的明确计数，阅读量、群发开关不作换算。也可把可信来源核实后的统计写进任务目录的 `delivery.json`，提供 `id`、`url`、`observed_at`（Unix 秒）、`delivered`、`failed`，要求时间及文章地址一致。外部统计优先，此文件由操作者负责核实。缺失计数显示待核实。
- 公开页使用独立 Chrome 上下文，限制请求域名和方法，不复用登录状态。比对账号、标题、去空白正文、图片数量和加载情况、正文链接摘要。遇到动态「阅读原文」时，在隔离页面触发入口，拦截外部导航并核对目标地址。对已批准地址单独发起无登录态 GET，不跟随重定向。打开公开页可能影响平台浏览统计。
- 360、390、430 CSS 像素下分别模拟浅色和深色，检查横向溢出、图片加载、强调文字对比度。截图供人工对照，媒体查询模拟无法代替微信客户端实机、头像身份和图片像素一致性检查。
- `verify report WX-001` 显示最新 Markdown。每次检查保留独立目录、JSON、Markdown 和可用截图。需复核时生成 `attention.md` 并输出 REVIEW 到标准错误。失败不会触发推送或重发。报告只存本地，注意保管和清理。

## macOS 定时执行

安装 Chrome、Node 和 Python 3。把可信构建的 motepress、tools/verify 下的 audit.mjs 和两个 npm 清单放在专用私有目录，在该目录运行 `npm ci --ignore-scripts --no-audit --no-fund`。用该目录作为 `--workspace` 注册排期和验收。

```sh
python3 tools/verify/launch_agent.py "$BASE" org.example.motepress.verify "$(command -v node)" > "$BASE/verify.plist"
plutil -lint "$BASE/verify.plist"
```

脚本只生成配置。核对路径、用户和触发时间后，按需放入当前用户 LaunchAgents 并用 launchctl bootstrap 加载。使用北京时间，需保持登录、唤醒和钥匙串可用。更换任务后重新生成日历。launchd 日历不包含年份，验收器通过任务完成状态和时效限制过期执行。最后一篇结束后可用 `launchctl bootout gui/$(id -u)/org.example.motepress.verify` 卸载本地调度，保留报告。任务配置、系统已加载和首次真实验收成功须分别确认。

## 已结束任务的单篇复验

仅适用于已结束的 Chrome 首页任务。保留原计划、尝试记录和定时任务。使用独立、已存在的输出目录，例如在桌面草稿副本目录下执行：

```sh
mkdir -p ./rechecks
motepress --workspace "$WORKSPACE" verify recheck WX-001 --output ./rechecks
```

首页逐条匹配账号、标题与北京时间，剔除原创标签并解析星期等相对日期。记录不足或有歧义时需要人工核实。已通知人数、失败数、阅读数和实际送达分别记录。全员通知有正数且失败为零可作为通知成功的依据，无法证明每台设备实际收到消息。未提供送达数据时保留未知状态。

查看 `rechecks/WX-001/latest.md` 和分次报告。桌面端按原计划匹配较新的复验结果。手机排版检查使用 Chrome 模拟视口，仍需微信实机确认客户端特有行为。

## 环境、预约与异常

```sh
motepress --workspace "$WORKSPACE" verify doctor WX-001
motepress --workspace "$WORKSPACE" verify calendar WX-001
```

预检使用随应用打包或与可执行文件同目录的 audit.mjs、Node、Playwright 和隔离 Chrome，读取已登录 Chrome 的目标首页。预约检查只比对账号、唯一标题、日期、时间、通知状态和可见范围。范围未知时不通过。主页快照超过一分钟时按需刷新一次。发表检查在未找到记录且页面早于预计发表时，或全员通知人数缺失且页面已旧时尝试刷新。首次读取 Chrome 窗口时最多等待 60 秒，便于用户处理系统授权。后续每次页面读取等待 8 秒，整个脚本最多约 80 秒。

首页未就绪、通知统计延迟和暂时的页面异常留到下一个已配置时间再试。确认发表时间不同、通知失败、正文或图数不符时停止自动重试，保留 attention.md 和报告。请检查实际原因，不要据此补发。提示只写入本地报告、桌面与标准错误，不发送外部通知。

桌面交接包的独立触发器仅运行 verify handoff-due，校验文章编号和排期摘要，不扫描其他文章。只对已确认可公开访问的原文地址启用，详见[桌面说明](../../apps/desktop/README.md)。

### 只查官方发表记录

先在统计工作区绑定正确的公众号。桌面发布日历在计划时间之后显示「核对发表」。有现成钥匙串配置时，也可运行 `motepress --workspace ROOT verify publication WX-001 --account ALIAS`。命令只读调用发表记录接口，无需启动 Chrome，也不会创建或推进本地验收任务。只有唯一匹配项才返回公开地址。接口未返回匹配项时，需检查接口权限、记录是否可查及文章身份。发表记录的更新时间不能确认实际群发时间。手机排版、通知及送达仍各自需要证据。

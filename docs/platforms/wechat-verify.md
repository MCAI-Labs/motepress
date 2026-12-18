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
- Chrome 扩展用原排期文件在首页点「只读查看首页发表记录」。本机可选读取使用相同逻辑，要求 macOS 与 Chrome 允许自动化和 Apple 事件执行 JavaScript。助手不刷新、不切换标签页，无法保证已打开的首页内容最新。只有明确的发表日期和时间才用于自动比对。多个页面记录冲突时不采信。
- 送达与失败只取首页同一条记录的明确计数，阅读量、群发开关不作换算。也可把可信来源核实后的统计写进任务目录的 `delivery.json`，提供 `id`、`url`、`observed_at`（Unix 秒）、`delivered`、`failed`，要求时间及文章地址一致。外部统计优先，此文件由操作者负责核实。缺失计数显示待核实。
- 公开页使用独立 Chrome 上下文，限制请求域名和方法，不复用登录状态。比对账号、标题、去空白正文、图片数量和加载情况、正文链接摘要。检查原文锚点及批准域名的直接访问，动态链接或重定向留给人工复核。打开公开页可能影响平台浏览统计。
- 360、390、430 CSS 像素下分别模拟浅色和深色，检查横向溢出、图片加载、强调文字对比度。截图供人工对照，媒体查询模拟无法代替微信客户端实机、头像身份和图片像素一致性检查。
- `verify report WX-001` 显示最新 Markdown。每次检查保留独立目录、JSON、Markdown 和可用截图。需复核时生成 `attention.md` 并输出 REVIEW 到标准错误。失败不会触发推送或重发。报告只存本地，注意保管和清理。

## macOS 定时执行

安装 Chrome、Node 和 Python 3。把可信构建的 motepress、tools/verify 下的 audit.mjs 和两个 npm 清单放在专用私有目录，在该目录运行 `npm ci --ignore-scripts --no-audit --no-fund`。用该目录作为 `--workspace` 注册排期和验收。

```sh
python3 tools/verify/launch_agent.py "$BASE" org.example.motepress.verify "$(command -v node)" > "$BASE/verify.plist"
plutil -lint "$BASE/verify.plist"
```

脚本只生成配置。核对路径、用户和触发时间后，按需放入当前用户 LaunchAgents 并用 launchctl bootstrap 加载。使用北京时间，需保持登录、唤醒和钥匙串可用。更换任务后重新生成日历。launchd 日历不包含年份，验收器通过任务完成状态和时效限制过期执行。最后一篇结束后可用 `launchctl bootout gui/$(id -u)/org.example.motepress.verify` 卸载本地调度，保留报告。任务配置、系统已加载和首次真实验收成功须分别确认。

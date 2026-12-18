# MotePress Studio · v0.7.1

Read-only local dashboard for an existing MotePress workspace. Open the printed loopback URL. Stop with Ctrl+C. Times use UTC+8.

## 真实工作空间

在 macOS 上可同时指定验收目录与另一份本地稿件库。这里的路径仅为示例。

```sh
cargo run --locked -p motepress-studio -- --workspace ./verification-workspace --library ./editorial-workspace --chrome-home --port 0
```

- 排期、任务、检查次数、下次检查时间和报告只从 `--workspace` 下的 `schedules` 和 `verification` 读取。文章、图片、模板预览和渠道导出来自 `--library`，省略时使用同一工作空间。两个目录通过文章编号对应。
- `--chrome-home` 默认关闭。启用时通过 macOS 自动化读取已打开的 Google Chrome 微信公众号后台首页。需允许当前终端控制 Chrome 且 Chrome 允许来自 Apple 事件的 JavaScript。只在可信环境使用。未读取到页面时，文件监控仍可使用。
- 工作台不会打开或刷新微信页面。请在微信首页按需刷新并展开「显示全部」。页面可能过期，特别是跨天后的「今天」「明天」。相同账号、唯一标题、时间和通知匹配后显示已预约。受众范围来自计划。首页未显示、重复、时间或通知不符均不能作为取消依据。
- 可见标签页每 15 秒重新读取，返回前台或点击刷新会立即读取。时间戳为工作台读取时间。失败时保留上次画面并提示。任务状态来自本机任务文件及报告，不探测调度器是否正在运行。关闭 Studio 不会停止验收。

## 隔离示例

从仓库根目录运行以下命令，用示例稿创建独立工作空间。已有工作空间可直接运行最后一条，替换目录即可。

```sh
desk=$(mktemp -d)
cargo run --locked -- --workspace "$desk" import examples/paper-letter.md
cargo run --locked -- --workspace "$desk" schedule plan examples/paper-letter.md --at '2099-01-06 20:00'
cargo run --locked -- --workspace "$desk" verify schedule WX-001 --article examples/paper-letter.md --after 5m
cargo run --locked -- --workspace "$desk" draft examples/paper-letter.md --theme paper-letter --mobile
cargo run --locked -p motepress-studio -- --workspace "$desk" --port 0
```

打开终端打印的本机地址。默认端口为 7310，指定 0 可自动分配空闲端口。按 Ctrl+C 退出。仅在可信的个人电脑上打开自己的工作空间，避免端口转发。

- 今日概览展示接下来五篇排期和当天验收。发布日历可按日期筛选，所有时间均为北京时间。刷新页面重新读取本机文件。
- 文章库可按标题、编号或状态查找。素材库读取导入稿件的图片。「纸上来信」优先展示已生成的手机预览，改稿后需要重新生成。其他主题使用本地渲染，效果以微信客户端为准。
- 验收中心读取本地任务及最近的检查报告。计划时间已过且缺少公开页证据时显示「待核实」。送达人数只取自报告。
- 渠道状态核对微信、GitHub 和 Zola 的本地导出文件摘要。未同步表示工作空间没有相应版本记录。线上状态需另行核验。

工作台没有发布、修改排期、执行验收或上传入口。访问页面不会启动后台任务。浏览器测试使用示例稿和临时目录，比较访问前后的文件摘要。

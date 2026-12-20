# MotePress Studio · v0.7.8

Web Studio is in maintenance mode. [MotePress Desktop](../desktop/README.md) works without this server. Keep your library and private editor copies when retiring a local installation.

The local dashboard remains read-only by default. Use a separate private desk to edit copies. No direct publishing, mass sending or schedule changes. The browser never receives credentials.

## 创作室

在仓库根目录构建两个同版本的程序。示例只使用合成稿件，不需要微信账号。

```sh
cargo build --locked -p motepress -p motepress-studio
demo=$(mktemp -d)
target/debug/motepress --workspace "$demo/input" import examples/paper-letter.md
apps/studio/start.sh "$demo/input" "$demo/desk" --port 0
```

打开终端打印的本机地址，点击右上角「创作室」。关闭前先确认「已保存」，在终端按 Ctrl+C 停止。再次使用同一组目录可继续编辑。启动脚本按需创建独立目录，可用环境变量 `MOTEPRESS_BIN_DIR` 指向包含两个程序的目录。直接运行二进制时，先建空目录再传入 `--desk`。省略该选项时不会注册编辑路由。

| 版本 | 操作和边界 |
| --- | --- |
| 0.7.2 | 新建或从稿件库打开。编号固定，Markdown 自动保存为本地版本。多窗口出现冲突时可在设置中导出 JSON 再重新打开。 |
| 0.7.3 | 五套模板使用本地渲染器。360、390、430 为目标宽度，空间不足会缩小。深色模式为模拟。 |
| 0.7.4 | 上传 JPEG、PNG、WebP，选择封面或插入独占一行的图片。可选最长边 1920 像素的 JPEG 压缩，透明区域变白。单张输入不超过 10 MiB。请求体上限 48 MiB，包含 Base64。 |
| 0.7.5 | 历史页比较版本并追加恢复记录。微信专用预览固定使用纸上来信与原生作者署名。离线草稿输出到 `exports/编号/`。在线更新需要另行启用。 |
| 0.7.6 | 填写北京时间、通知意向，生成并复核计划。已排期、时间冲突或无法核对时不提供交接文件。下载的任务由扩展读取，微信后台仍需本人核对并扫码。 |
| 0.7.7 | 填写英文渠道编号、组织、仓库、教程目录、源码提交号、站点根地址和双语摘要。核对文件差异后激活本地版本。 |
| 0.7.8 | 设置页保存自动保存延时、压缩、预览宽度和提醒偏好。前台每 30 秒检查本地异常。每个创作目录只允许一个服务进程。 |

## 原草稿更新

默认禁用。仅限已有回执、已在本机配置钥匙串的账号，参阅[微信接口说明](../../docs/platforms/wechat.md)。用 `--wechat-config /absolute/path/to/private.json` 指定独立的私有配置文件，包含 `account`（钥匙串别名）、`witness`（同账号另一篇已知草稿的准确标题）、`receipts`（原回执工作空间绝对路径）。不要填写 AppSecret、令牌或 Cookie。回执目录必须独立于输入与创作目录。

先核对原文链接，选择「回读并比较原草稿」。CLI 在回执目录生成私有预览及差异文件。检查字段差异后才可单独确认写入。沿用原有图片，正文、图片或回执不匹配时停止。应用前重新检查版本，备份并回读。写入结果不明时先回微信核实，程序不自动重试写入。此入口不能更新本地已排期稿件。工作台无法据此识别其他设备上未登记的计划。

## 本地版本与隐私

历史版本和去重素材存放于创作目录的 `drafts/编号/`。三渠道产物位于 `exports/编号/channels/渠道编号/`，由 `HEAD.json` 指向当前版本。网页生成基本教程和站点文件，不会继承外部配置中的附录、额外源码或逐行替换。需要这些字段时继续使用[完整 CLI 配置](../../docs/platforms/channels.md)。切换本地版本不会修改线上仓库、网站或微信。导出中包含私人素材，请先检查再决定哪些文件可公开。

仅在可信的单用户主机运行，不要共享端口。编辑请求检查来源与专用请求头，本机进程仍可访问服务。仅使用可信目录与同版本的 CLI。设置页提醒依赖打开的浏览器，不注册系统通知或后台进程。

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

只读模式没有发布、修改排期、执行验收或上传入口。访问页面不会启动后台任务。浏览器测试使用示例稿和临时目录，比较访问前后的文件摘要。

# MotePress Desktop · v0.8.3

Rust + Slint 桌面正式版。使用系统窗口和软件渲染，不启动 HTTP 服务或浏览器。Web Studio 仍可单独运行。

## 桌面创作

1. 从「今日概览」查看未来五条排期与今天待执行的验收。「文章库」可搜索编号和标题，按栏目、状态、本地渠道记录筛选。微信排期和本地三渠道版本都不表示已发布。
2. 点击「新建文章」并输入唯一编号，或在创作室复制当前稿。编号固定。副本复用原始素材，复制时清除原文链接且不继承排期。不要删除源稿件库。已排期文章的日历仍显示原始标题。
3. 展开「稿件信息」编辑标题、品牌、作者、栏目、摘要和 HTTPS 原文地址。正文区提供 Markdown 插入、撤销、重做和键盘快捷键。统计按非空白字符和每分钟 400 字估算。链接检查只校验语法与协议，不发起请求。
4. 从「模板中心」选择蓝橙实验室、纸上来信、终端夜读、青瓷留白或漫画分镜。原生实时预览用于写作，实际排版请点击「手机预览」。可切换 360、390、430 像素与浅色、深色。HTML 文件保存在副本目录的 exports 下，含稿件和图片，请妥善保管。
5. 「微信模拟」复用本地微信渲染器，固定采用纸上来信和原生作者署名，需要作者与封面。可在配置中增加 avatar 字段，值为本地 JPEG 头像绝对路径。新建无封面文章可用五套普通模板。微信客户端最终展示仍需实机确认。
6. macOS 应用包含独立 WebKit 预览程序，禁止主动链接跳转。直接用 Cargo 启动时可导出 HTML。工作空间页可选择其他配置文件，最近五个配置路径保存在本机。每个副本目录同时只允许一个桌面写入进程。

## 保存与恢复

副本正文和元数据保存在同一份 JSON 中。原有同名 Markdown 副本会在首次载入时读取，后续保存 JSON，不修改旧文件。重启时优先使用 JSON。检测到外部改动后保留磁盘版本，将本次内容另存为 recovery-*.backup，手动对比后再恢复。请使用专用副本目录，不与 Web Studio 的创作目录混用。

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

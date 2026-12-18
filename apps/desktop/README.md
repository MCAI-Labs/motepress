# MotePress Desktop · v0.8.0

Rust + Slint 桌面正式版。使用系统窗口和软件渲染，不启动 HTTP 服务或浏览器。Web Studio 仍可单独运行。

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
- 每次编辑原子替换稿件库下 `desktop-drafts/<id>.md`，重新打开时优先恢复该副本。可以用 `--drafts` 指向专用目录。每个稿件库使用单独的副本目录，同一时间只打开一个写入窗口。编辑副本不回写导入的 JSON。
- macOS 应用包优先读取同目录的 desktop.json。省略配置时使用同目录的 library 文件夹。

## 隔离验证

```sh
cargo run --locked -p motepress-desktop -- --workspace "$demo" --verify-ui "$demo/window-check"
```

输出目录必须尚不存在。命令打开真实窗口，切换日历与深浅色，逐篇向编辑器发送模拟中文按键并核对预览和文件，结束后自动退出。仅在新目录保存副本与窗口截图。仅用于包含本地正文的测试库，截图和副本含文章内容，请勿提交。Linux CI 使用 Xvfb 和示例文章。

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

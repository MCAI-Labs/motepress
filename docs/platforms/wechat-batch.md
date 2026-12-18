# 手机预览与批量核验 · Mobile preview and batch sync

## Offline first

```sh
cargo run --locked -- draft examples/wechat.md --mobile
cargo run --locked -- batch examples/wechat-batch.json
```

Open the self-contained `*.mobile.html` under `.motepress/previews`. Select 360, 390 or 430 CSS pixels and either color scheme. The view shrinks to fit narrower screens. The controls stay outside the draft payload. The preview uses local assets and simulated colors. Check actual rendering in WeChat.

复制[示例清单](../../examples/wechat-batch.json)到私有目录。每批只对应一个公众号、品牌和作者，使用「纸上来信」。`input` 和 `workspace` 相对于清单所在目录，分别指向 Markdown 和保存原稿时的回执工作空间。文章编号须与稿件一致，不能重复。`witness` 填同一账号下另一篇已知草稿的完整标题。可按篇设置 `source`、`digest`，缺省沿用原稿。批次的 `comments` 可省略或填 `all`、`fans`、`off`。头像沿用[本机资料](wechat.md#paper-letter)。

## Official API · 原稿核对和更新

Use the [Keychain setup](wechat.md) and the workspace that contains the original receipt. Keep manifests, reports, backups and previews private. The global `--workspace` sets the output folder. It does not change item receipt paths.

```sh
motepress batch batch.json --check --account demo
```

核对 `reports/batch-*.md` 摘要和同名 JSON。每篇完成后刷新 JSON，`complete` 表示选中的项目都已执行，另看 `failed` 及每行状态。检查原回执旁的私有 `*.diff.json` 和预览，确认没有覆盖后台手动修改。后续检查可能刷新对比文件。

| Status | Meaning |
| --- | --- |
| offline | Local preview only |
| current | Checked fields match |
| markup_or_spacing | Text after removing whitespace and image sequence match, but HTML differs. Review formatting, links and significant code spaces manually. No batch write |
| review | Differences found. Review the original and proposed values before applying |
| updated | Update followed by successful readback |
| failed | Other items continue. Check the stage and terminal diagnostic |

以下命令会写入报告中所有 `review` 项。用实际的核验报告路径替换示例；只想更新部分文章时请先缩小清单，重新核验。关闭其他编辑器后操作。

```sh
motepress batch batch.json --check --account demo --apply .motepress/reports/batch-EXAMPLE.json
```

Only existing single-article drafts with matching receipts, unique titles, original covers and matching image order are eligible. No creation or new media uploads. Local image replacements are not synced. Each revision binds the account, remote draft and proposed payload. Stale revisions cannot write. Metadata-only changes keep the editor HTML when normalized text matches. Updates back up the original, read again before writing, and verify by reading back. No server-side transaction spans articles. Verify originality, source declaration, collections and visual styling separately with the [Chrome helper](wechat-sync.md).

## Recovery · 失败恢复

```sh
motepress batch batch.json --check --account demo --retry-failed .motepress/reports/batch-EXAMPLE.json --retries 2
```

`--retry-failed` 只筛选失败编号，不重放写入。离线重跑可省略 `--check --account demo`。进程中断时尚未记录的项目请重新执行完整只读检查。任何失败使进程返回非零。模板检查通过不等于微信已保存。

Only transient list/get failures (network, HTTP 408 or 5xx, WeChat busy) get bounded exponential backoff, starting at 400 ms, with 0–3 retries per request, default 2. Authentication, quota and validation failures are not retried automatically. An uncertain transient update triggers readback, never another write. If verification fails, inspect the original draft and backup before preparing a new review. There are no publishing or mass messaging operations.

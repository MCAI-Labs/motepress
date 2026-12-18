# WeChat drafts · 微信公众号草稿

## Offline preview · 离线预览

```sh
cargo run --locked -- draft examples/wechat.md --platform wechat --theme paper-letter
```

Open `.motepress/previews/WX-DEMO-paper-letter-wechat.html`. No credentials or network are used by the preview command. The preview shows the cover and title separately from the article body. Inspect the actual WeChat draft on a phone before any subsequent editorial decision.

参考 [示例](../../examples/wechat.md) 填写 YAML，封面和正文使用稿件目录内的 JPEG 或 PNG。正文大图自动尝试转成小于 1 MB 的 JPEG，原件保持不变。可填写品牌 `brand`，用 `--author` 覆盖署名，`--digest` 设置摘要，`--source` 设置 HTTPS 原文地址，`--avatar` 指定本地头像，「纸上来信」默认在正文顶部显示。单独一段 `[[signature]]` 可将后文放在署名区之后。「纸上来信」有独立的章节与引语排版，其他主题在微信中共用简化布局。

## Save one draft · 保存一篇草稿

Live access requires macOS Keychain and a WeChat Official Account with API permissions and an allowed outbound IP. Use a unique local alias per account. Run these once in Terminal, entering AppID first and AppSecret second at the hidden prompts. Keep `-w` last. Never put values in command arguments, logs or source files.

```sh
/usr/bin/security add-generic-password -a demo -s motepress.wechat.appid -w
/usr/bin/security add-generic-password -a demo -s motepress.wechat.secret -w
```

将 demo 替换为自己的本地别名。确认两项都来自目标公众号。下例会真实上传图片、添加永久封面素材并新建草稿。请换成已授权的稿件和该账号另一篇独有的草稿标题。空草稿箱需先在后台手动建一篇用于核对。标题只能辅助核对，无法证明公众号身份。

```sh
cargo run --locked -- draft article.md --theme paper-letter \
  --save --account demo --expect-draft '另一篇已知草稿的准确标题'
```

The client gets a [stable token](https://developers.weixin.qq.com/doc/subscription/api/base/api_getstableaccesstoken.html) in memory, checks the draft list, uploads body images and cover, then [creates](https://developers.weixin.qq.com/doc/subscription/api/draftbox/draftmanage/api_draft_add.html) and [reads back](https://developers.weixin.qq.com/doc/subscription/api/draftbox/draftmanage/api_getdraft.html) one article. There is no publish or broadcast operation.

同名草稿会阻止新建。请保管好本地工作空间，避免多台设备同时写入。上传回执和草稿 ID 保存在工作空间的 wechat 目录，未加密。创建请求超时后，保留回执并用相同参数重跑，程序只核对唯一同名草稿，不能确定结果就停止。上传中断可能留下素材。回读核对标题、作者、封面 ID、填写的摘要与原文地址、去空白的正文和图片顺序，无法确认微信是否保留全部样式。回读失败时先检查后台，勿直接删除回执重建。

## v0.2.1 · Editorial checklist and existing drafts

```sh
cargo run --locked -- draft examples/wechat.md --creation-source ai --comments all --collection '示例合集'
```

Each run regenerates the preview and adjacent `*.checklist.md`. Copy it before ticking items by hand. Collection and creation source are local editorial preferences only. Select them in WeChat and have the author decide whether to claim originality. The CLI never makes declarations on your behalf.

- 编号采用前缀、短横线和数字。AI、RS、ER、OS 分别匹配「AI 编程实战」「Rust 从零到实战」「嵌入式 Rust」「开源项目手记」。其他编号提示待选择，`--collection` 可覆盖建议。
- `--creation-source ai|human|unknown` 控制清单中的创作来源提示，默认待确认。微信[新增](https://developers.weixin.qq.com/doc/subscription/api/draftbox/draftmanage/api_draft_add.html)和[更新](https://developers.weixin.qq.com/doc/subscription/api/draftbox/draftmanage/api_draft_update.html)文档未列出合集、创作来源或原创声明的写入字段。请在后台核对。
- `--comments all|fans|off` 分别允许所有人、仅关注者留言或关闭留言。新建时配合 `--save`，未指定则不传。微信返回 88000 表示账号没有留言权限。

To inspect a single existing article, reuse the original workspace, manuscript, assets, theme, author, digest and source URL. Keep the v0.2 receipt. The other known title is still required. For a draft created with the minimal example above:

```sh
cargo run --locked -- draft article.md --theme paper-letter --review \
  --account demo --expect-draft '另一篇已知草稿的准确标题' --comments all
```

只读核验会报告当前权限与目标的差异。需要实际修改时，在上述命令末尾加 `--apply-comments`。不会补建草稿、上传图片或自动重发。相同权限直接返回。更新接口需要重交文章，程序使用远端正文和封面，在原回执目录保存私有的 `before-comments-*.json`，写前再次检查文章，写后回读。请关闭其他编辑窗口以免并发覆盖，微信没有提供本流程可用的条件写入机制。若超时，移除 `--apply-comments` 先只读检查。备份含正文和临时链接，请勿公开。如需恢复，请对照备份在微信后台手动核对并恢复。

## Paper Letter

Use `--native-author` when WeChat displays the author below the title. The draft keeps its native author field. The inline header shows the brand, issue and optional portrait and bio. A handwritten closing stays in the article. Originality declarations remain in the WeChat editor. The preview simulates a dark palette locally. In WeChat the emphasis inherits the surrounding text color so the reader controls contrast.

```sh
cargo run --locked -- draft examples/paper-letter.md --native-author --avatar examples/diamond.png
```

微信原创声明会填入原生作者，选择 `--native-author` 可将正文顶栏改为品牌和期号。保留文末落款。没有品牌时使用模板名称。该参数仅用于「纸上来信」草稿，不会代为声明原创。普通稿默认仍采用下方配置。

已有稿件请先备份，在原编辑器内应用新排版。回读时使用与新版一致的参数。若找不到当前排版的回执，`--review` 会尝试同一稿件的 v0.2.2 回执，仍需逐项匹配远端标题、署名、正文、图片和已配置的摘要及链接。回读不验证具体样式，请检查微信预览。不要使用 `--save` 更新旧稿。

In v0.2.2, place a square JPEG at `~/.config/motepress/avatar.jpg` and this profile at `~/.config/motepress/paper-letter.json`. Use your own details. Both `author` and `brand` must match the article exactly and be nonempty. Only the paper-letter theme loads the default portrait. A draft's explicit `--avatar` takes precedence. Standalone previews embed the photo, so review them before sharing. With a portrait the native WeChat author field is blank to avoid duplication. Keep these files private.

```json
{"author":"示例作者","brand":"示例编辑部","bio":"技术随笔 · Coding notes"}
```

配置文件与头像放在本机用户目录，示例中的 author 和 brand 对应稿件 YAML。简介最多 80 个字符。运行 `motepress draft examples/wechat.md` 或 `motepress preview examples/wechat.md --theme paper-letter` 查看[示例效果](../images/paper-letter.png)。带头像时保留正文署名，微信原生作者字段留空，避免标题下重复显示。无头像时保留原生作者。没有匹配配置和显式头像时沿用文字署名。改名或移走配置文件可停用默认头像。旧稿不会因本机设置变更自动更新。署名内容或图片变化会改变草稿回执标识，操作旧稿前请保留当时的配置和对应版本。

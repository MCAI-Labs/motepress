# WeChat drafts · 微信公众号草稿

## Offline preview · 离线预览

```sh
cargo run --locked -- draft examples/wechat.md --platform wechat --theme paper-letter
```

Open `.motepress/previews/WX-DEMO-paper-letter-wechat.html`. No credentials or network are used by the preview command. The preview shows the cover and title separately from the article body. Inspect the actual WeChat draft on a phone before any subsequent editorial decision.

参考 [示例](../../examples/wechat.md) 填写 YAML，封面和正文使用稿件目录内的 JPEG 或 PNG。正文大图自动尝试转成小于 1 MB 的 JPEG，原件保持不变。可填写品牌 `brand`，用 `--author` 覆盖署名，`--digest` 设置摘要，`--source` 设置 HTTPS 原文地址，`--avatar` 添加本地署名头像。单独一段 `[[signature]]` 可将后文放在署名区之后。「纸上来信」有独立的章节与引语排版，其他主题在微信中共用简化布局。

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

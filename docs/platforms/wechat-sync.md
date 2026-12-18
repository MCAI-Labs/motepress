# 原稿同步与 Chrome 助手 · WeChat draft sync

## 本机准备 · Offline

```sh
cargo run --locked -- draft examples/wechat.md \
  --preferences examples/wechat-preferences.json \
  --handoff --creation-source ai --original --allow-reprint
```

查看 `.motepress/previews/WX-DEMO-paper-letter-wechat.task.json`。文件只含版本、编号、品牌、标题、作者、合集、来源和两项声明意向。标题可能尚未公开，请保存在私有目录。每次核对当前稿件的创作方式，按实际授权选择两个声明参数。二者都不代表已同意协议。

Copy [the profile](../../examples/wechat-preferences.json) outside the repository. Account aliases must match the explicit live account. Author and brand must match the manuscript. Collection precedence is CLI override, exact ID, configured prefix, then built-in series. CLI comment options override profile defaults. Use a separate workspace per account. No credentials or live modes belong in this file.

## 核对原稿 · Official draft API

先按[接入说明](wechat.md)配置钥匙串，使用保存原稿时的工作空间。以下命令只读远端，会在本机创建对比文件。

```sh
motepress draft article.md --preferences profile.json --sync-check \
  --account demo --expect-draft '另一篇已知草稿标题'
```

先核对预览、私有目录中的 `*.diff.json`、作者与留言目标。对比文件包含未加工的 HTML 文本，避免直接作为网页运行。确认后用完全相同的命令追加 `--apply-revision` 和本次输出的摘要值。摘要绑定账号、原稿 ID、当前内容与目标内容。处理署名重复时优先只删除头像栏重复的作者前缀。未填写的摘要、原文链接及未指定的留言权限沿用远端值。更新会复用原图与封面，图片位置按原稿回执对应，不会上传替换素材。修改本地图片或顺序后请勿使用此模式。

Close other editors first. A matching confirmed receipt, unique title and different witness title are required. The adapter writes and checks a private `before-sync-*.json` backup, reads again, calls [draft/update](https://developers.weixin.qq.com/doc/subscription/api/draftbox/draftmanage/api_draft_update.html) once, and verifies text, image sequence and metadata. WeChat may rewrite markup. A changed HTML string alone can produce a new comparison. There is no server-side conditional write. After an ambiguous result run the read-only command and inspect the editor before deciding whether to retry. Recover manually from the backup. Keep workspace files private and out of version control.

## 微信后台 · Chrome

1. 在 Chrome 扩展管理页开启开发者模式，加载已解压的 `extensions/wechat`。修改代码后刷新扩展。
2. 打开正确公众号的单篇原草稿，点扩展图标，选择对应任务文件。人工核对账号和标题。无法识别账号或标题时助手会停止。
3. 先核对现有设置。对未设置项，打开对应弹窗，再点助手中的选填按钮。遇到控件无法唯一识别时手动处理。已有非空作者不会自动覆盖。来源为 human 或 unknown 时不自动选择来源。
4. 本人核对作者、原创资格、协议、快捷转载范围、创作来源和合集，在微信中确认弹窗。点击「保存为草稿」，重新打开检查。正文接口更新后也需复核这些后台设置。

The popup uses activeTab and scripting on explicit invocation. No background process, cookie access, private requests, auto-acceptance, publish or broadcast. The assistant reads visible controls, not persisted server state. Close it before switching drafts. A saved API draft does not prove the editorial settings persisted.

## Tests

Run `node --test tests/chrome/task.test.mjs`. For an isolated Chromium smoke test, copy `tests/chrome/editor.mjs` to a temporary directory with Playwright and Chromium installed and invoke that script from the repository root. Its editor page is intercepted locally. It never logs into an account.

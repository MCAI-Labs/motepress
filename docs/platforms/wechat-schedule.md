# 微信定时发表助手 · Chrome 扩展 v0.4.4

## 1. 本地计划

使用单篇「纸上来信」稿件或已导入的 ID。下列时间只用于离线演示，实际日期范围、群发额度与权限以微信界面为准。

```sh
cargo run --locked -- schedule plan examples/paper-letter.md --at "2099-01-06 20:00" --platform wechat --native-author --notify --audience all
cargo run --locked -- schedule list
cargo run --locked -- schedule check examples/paper-letter.md
```

- 时间统一为北京时间，按分钟填写。默认不通知。全员用 `--notify --audience all`，分组用 `--notify --audience "group:测试组"`。包含 `[[tutorial]]` 的稿件还要指定 `--source` 和公开 HTTPS 地址。
- 同工作空间不允许重复 ID、同品牌同标题或同品牌同分钟的计划。计划文件在 `.motepress/schedules/<ID>.schedule.json`，包含作者、标题、账号名、公开原文地址、受众、时间和摘要指纹。仅使用本机生成的文件，勿上传私有计划或带凭据的链接。
- 提交前再运行 check。原文、配图、头像或本地资料变更时重新核对。扩展按去空白正文和图片数量比较，不能代替代码空格、图片内容、作者和封面的人工核对。需要核对实际配图顺序时另用[只读批次](wechat-batch.md)。
- local only 表示尚未通过本工具核实远端。计划过期不等于已经发表。CLI 不会后台运行或定时联网。

## 2. 微信后台

1. 在 Chrome 扩展管理页加载或重新加载本仓库 extensions/wechat。现有草稿任务与排期任务分别使用 schema 1 和 2。
2. 刷新微信公众平台首页，有「显示全部」时先展开预约列表，选择排期文件，使用「只读核对」。遇到同名预约先查清，不能仅凭首页未展示就重复提交。跨设备操作需要人工协调。
3. 在单篇原稿编辑器手动打开发表设置。确认账号、文章和受众，点击辅助填写。助手开启定时并检查日期，日期不符时在微信选择日期后再运行。助手辅助设置时分、群发与分组开关。分组名称须人工选择并核实。额度、选择器或正文无法确认时停止，检查已改变的开关再继续。
4. 人工确认最终界面，包括时间、受众、通知次数和原创信息。正式提交和扫码均由本人操作。发生超时不要重试提交，先刷新首页核对预约时间和通知状态。首页不能证明具体分组、正文版本或实际送达。
5. 要取消已确认的预约，在首页选对应任务并点「标出取消入口」。助手仅定位唯一匹配的入口。请本人按微信提示操作并核实取消结果。若入口不唯一、超时或列表未加载，先核查微信记录。

扩展兼容单标题和双标题编辑器。所有可见标题都必须与计划一致，正文必须唯一。若今天没有通知次数，可先开启定时，在微信选择目标日期，等该日额度更新后再点辅助填写。日期下拉列表里出现目标日期不代表已经选中。填写过程中如标题、正文、图数或时间控件发生变化，重新核对后再继续。升级扩展无需重建已有预约。

## 3. 本地归档

```sh
cargo run --locked -- schedule cancel WX-001 --local-only
```

只归档本地任务，微信已有预约继续有效。归档不会撤销已复制的任务文件。需要重建时先核对远端，归档后再用原稿创建计划。

## 4. Offline verification

Run `cargo test --workspace --locked` and `node --test tests/chrome/*.test.mjs`. CI also runs the browser fixture. To reproduce it locally, install playwright-core 1.56.1 in an isolated checkout with Chrome available and run `node tests/chrome/schedule-browser.mjs`. The synthetic editor intercepts navigation and counts publish and cancel clicks. No live account is required.

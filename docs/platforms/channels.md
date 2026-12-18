# 三渠道本地同步 · v0.6.5

用一份原稿和一份渠道配置生成微信预览、GitHub 教程目录与 Zola 页面。五条命令不连接远端，不更新公众号草稿、验收任务、Git 仓库或 Pages。默认在当前目录读取 `<ID>.channels.json`，可显式指定配置文件。

## 试跑合成样例

```sh
cargo build --locked
mp=target/debug/motepress
cfg=examples/WX-001.channels.json
"$mp" build WX-001 --config "$cfg" --all
"$mp" diff WX-001 --config "$cfg"
"$mp" sync WX-001 --config "$cfg" --dry-run
"$mp" status WX-001
```

`build` 输出三个独立目录，不切换生效版本。首次执行 `status` 显示第 0 代。确认预览文件和增删清单后，复制 dry run 最后一行的摘要，保持 ID、工作空间和配置不变。

```sh
"$mp" sync WX-001 --config "$cfg" --apply "$REVIEW_DIGEST"
"$mp" status WX-001
```

更新原稿后再次预览和确认。至少两次不同的本地版本生效后可回退一步。再次回退可恢复切换前的版本。

```sh
"$mp" rollback WX-001 --dry-run
"$mp" rollback WX-001 --apply "$ROLLBACK_DIGEST"
```

## 文件与链接

从 [WX-001 配置](../../examples/WX-001.channels.json) 开始。配置中的源文件路径都相对配置目录，Markdown 图片相对稿件。为跨平台路径兼容使用 ASCII 文章编号。公众号、教程和站点共用稿件标题、作者、品牌、正文和图片。

- `article` 指定原稿。微信复用纸上来信、可选的本机头像和 `native_author`。私有输出包括预览、手机模拟页和 article.json，原文地址为 `site + repo + "/" + 小写编号 + "/"`。不要把微信目录提交到公开仓库。
- GitHub 目录为 `repo/lesson/`，标题含编号，正文保留双语摘要和图片说明。封面编号 0，配图从 1 开始。使用独立行的 Markdown 图片。现有沐宸AI 网站生成器要求课时目录以小写编号开头，图片为数字命名的 JPEG。通用输出保留图片原格式。
- `owner`、`repo`、`lesson` 生成 GitHub main 分支目录入口。`site` 为以斜线结尾的 HTTPS 根地址。`revision` 填教程仓库的 40 位源码提交号，勿将示例值用于真实站点。
- Zola 导出为 `content/<repo>/<slug>.md` 和 `static/media/<slug>/`，供已有站点模板使用。内容包含摘要、编号、来源与版本。普通行内相对文件链接指向指定 GitHub 快照。围栏代码中的示例保持原样。使用明确的行内链接，复杂嵌套、引用式链接和 HTML 地址请人工复核。
- `wechat_url` 只填已发表的微信公开链接。缺省时不会猜测地址。填写后 GitHub 和网站同时增加微信入口。GitHub 提供网站入口，网站提供 GitHub 入口。
- 公开渠道可选 `series`、`cover_alt`、`tutorial`（附加的课程 Markdown）和 `files`（如 cases.rs 和 verify.sh）。仅使用审核过的公开文件，工具不会执行附带脚本。附录中外部引用和许可须自行核对。
- `public_lines` 是原句整行到公开版整行的映射，例如将上篇标题换为带链接的同名文字。只对正文中的唯一普通行生效。原文变化或匹配不唯一时停止。微信稿件不会被该映射覆盖。

## 增量、冲突与恢复

`diff` 默认对比当前本地版本。也可以用 `diff WX-001 --config "$cfg" --against ./mirror` 对比独立镜像。镜像的 github、wechat、zola 子目录分别放对应导出文件，切勿指向含有无关资料的整个工作目录。`+`、`~`、`-` 分别表示新增、变化、目标不再包含。对比只读取文件，不自动删除镜像内容。

`.motepress/channels/<ID>/HEAD.json` 记录当前和上一代的文件摘要。相同渠道复用已校验目录，变化渠道生成新目录。激活前核对整套摘要并原子替换 HEAD。中断时旧 HEAD 继续有效，重试会复用完整产物。不要手改产物。发现人工改动、未知文件、链接或损坏时先在目录外保留现场，恢复原始产物后再同步。工作空间应由当前用户独占。

沐宸AI 现有网站通过 GitHub 教程生成 content。实际采用此链路时，先在独立教程副本审阅 GitHub 输出，用站点构建验证它。直接 Zola 输出适合独立预览或另一套站点。不要在同一条部署链路中同时写两份页面。

# Channel capabilities · 渠道能力

Only local HTML is implemented in v0.1. Remote operations require an adapter, a verified account and explicit scope. The following are design targets, not statements of API availability.

| 渠道 | 首选输出 | 第一个验收目标 |
| --- | --- | --- |
| 本地浏览器 | 单文件 HTML | 断网可阅读，切换五种风格 |
| 微信公众号 | 内联样式与微信素材 | 官方 API 新建草稿并回读，不发布 |
| GitHub、Zola | Markdown 和相对素材 | 输出目录可构建，默认不推送 |
| 知乎、掘金、CSDN、头条号 | 平台文章 | 核对格式与转载链接，优先人工导入 |
| 小红书、X、LinkedIn | 卡片、简介或短帖 | 导出草稿，核对长度和署名 |
| Medium、DEV Community | 英文长文 | 保留原文出处与许可 |
| 视频号、抖音、B 站、YouTube | 口播稿、分镜、字幕 | 导出创作材料，视频上传另行评估 |

能力按账号分别声明为预览、导出、上传、建草稿、读草稿、发布、定时和统计。缺少某项能力时明确返回不支持。每个平台接入前复核官方条款、资质、费用、配额及可用接口，不采用抓取登录态的方式替代授权。

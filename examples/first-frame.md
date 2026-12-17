---
id: RS-DEMO
title: 一帧画面有多大？
author: MCAI Labs
language: zh-CN
tags: [Rust, RGB565]
---

一块 64 × 8 的小屏幕有 **512 个像素**。用 RGB565 存储时，每个像素占两个字节。

## 算一帧

```rust
let bytes = 64_usize * 8 * 2;
assert_eq!(bytes, 1024);
```

> 这里只计算紧密排列的像素，行对齐、驱动开销和额外缓冲区另计。

## 多一列呢？

| 宽度 | 高度 | 单帧字节 |
| ---: | ---: | ---: |
| 64 | 8 | 1024 |
| 65 | 8 | 1040 |

在 [在线实验室](https://www.mcai-labs.com/labs/#rs-001) 调整宽度，观察结果。

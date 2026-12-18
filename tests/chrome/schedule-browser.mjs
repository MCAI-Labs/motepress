import { chromium } from "playwright-core";
import assert from "node:assert/strict";

import { createHash } from "node:crypto";
import { inspectSchedule } from "../../extensions/wechat/schedule.mjs";
// All navigation is intercepted. No account, publisher API or real message.
const task = {
  brand: "测试号",
  title: "样例",
  at: "2099-12-20 20:00",
  images: 1,
  audience: "all",
  text_hash: createHash("sha256").update("模拟正文").digest("hex"),
};
const browser = await chromium.launch({ channel: "chrome", headless: true });
try {
  const p = await browser.newPage();
  const row = (label, inner = "") =>
    '<div class="weui-desktop-form__control-group"><label class="weui-desktop-form__label">' +
    label +
    '</label><input type="checkbox" class="weui-desktop-switch__input">' +
    inner +
    "</div>";
  const html =
    '<span class="appmsg_account_name">测试号</span><input id="title" value="样例"><div class="ProseMirror" contenteditable="true">模拟正文<img alt="测试" style="width:20px;height:20px"></div><div>' +
    row("群发通知") +
    '<span id="quota">今天还有1次通知次数</span></div>' +
    row("分组通知") +
    row(
      "定时发表",
      '<div>2099年12月20日</div><input class="weui-desktop-form__input" value="17:15"><ul class="weui-desktop-picker__time__hour"><li>20</li></ul><ul class="weui-desktop-picker__time__minute"><li>00</li></ul>',
    ) +
    "<button>发表</button><button>取消发表</button>";
  await p.route("**/*", (r) => r.fulfill({ body: html, contentType: "text/html; charset=utf-8" }));
  await p.goto("https://mp.weixin.qq.com/cgi-bin/appmsg");
  await p.evaluate(() => {
    window.sent = 0;
    for (let b of document.querySelectorAll("button")) b.onclick = () => window.sent++;
    const time = document.querySelector(".weui-desktop-form__input");
    const [h, m] = document.querySelectorAll("li");
    h.onclick = () => (time.value = "20:15");
    m.onclick = () => (time.value = time.value.slice(0, 3) + "00");
  });
  const run = (mode, patch = {}) =>
    p.evaluate(
      "(" + inspectSchedule.toString() + ")(" + JSON.stringify({ ...task, ...patch }) + ",'" + mode + "')",
    );
  assert.match(await run("read"), /不匹配/);
  assert.equal(await p.locator(":checked").count(), 0);
  assert.match(await run("fill", { title: "错误" }), /未识别/);
  assert.match(await run("fill", { text_hash: "b".repeat(64) }), /正文不一致/);
  await p.locator("#quota").evaluate((e) => (e.textContent = "今天还有0次通知次数"));
  assert.match(await run("fill"), /额度不足/);
  assert.equal(await p.locator(":checked").count(), 0);
  await p.locator("#quota").evaluate((e) => (e.textContent = "今天还有1次通知次数"));
  assert.match(await run("fill", { at: "2099-12-21 20:00" }), /选择日期/);
  assert.equal(await p.locator(":checked").count(), 1);
  assert.match(await run("fill"), /全部关注用户/);
  assert.match(await run("read"), /时间和通知设置匹配/);
  assert.match(await run("fill", { audience: "group:测试组" }), /测试组/);
  assert.equal(await p.locator(":checked").count(), 3);
  assert.match(await run("fill", { audience: "none" }), /不通知/);
  assert.equal(await p.evaluate(() => window.sent), 0);
  await p.goto("https://mp.weixin.qq.com/cgi-bin/home");
  await p.setContent(`<div class="acount_box-nickname">测试号</div><ul class="weui-desktop-timer__list"><li>
    <a class="weui-desktop-mass-appmsg__title">样例</a>
    <em class="weui-desktop-mass__time">2099年12月20日 20:00</em>
    <span class="weui-desktop-mass__status_text">已开启群发通知</span>
    <div class="weui-desktop-timer__cancel_pop"><a href="#">取消发表</a></div>
    </li></ul>`);
  await p.evaluate(() => {
    window.cancelled = false;
    document.querySelector(".weui-desktop-timer__cancel_pop a").onclick = () => (window.cancelled = true);
  });
  assert.match(await run("read"), /^已预约/);
  assert.match(await run("locate"), /尚未取消/);
  assert.equal(await p.evaluate(() => window.cancelled), false);
  console.log("Chrome fixture passed");
} finally {
  await browser.close();
}

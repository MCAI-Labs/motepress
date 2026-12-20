import { inspectPublication, inspectHome } from "../../extensions/wechat/publication.mjs";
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
    '<span id="quota">2099年12月20日还有1次通知次数</span></div>' +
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
  await p.locator("#quota").evaluate((e) => (e.textContent = "2099年12月20日还有1次通知次数"));
  assert.match(await run("fill", { at: "2099-12-21 20:00" }), /选择日期/);
  assert.equal(await p.locator(":checked").count(), 1);
  assert.match(await run("fill"), /全部关注用户/);
  assert.match(await run("read"), /时间和通知设置匹配/);
  assert.match(await run("fill", { audience: "group:测试组" }), /测试组/);
  assert.equal(await p.locator(":checked").count(), 3);
  assert.match(await run("fill", { audience: "none" }), /不通知/);
  assert.equal(await p.evaluate(() => window.sent), 0);
  // New editor: two title fields, sibling date picker and a hidden stale time.
  await p.evaluate(() => {
    const body = document.querySelector(".ProseMirror");
    const wrapper = document.createElement("div");
    wrapper.className = "rich_media_content";
    body.replaceWith(wrapper);
    wrapper.append(body);
    wrapper.insertAdjacentHTML("beforebegin",
      '<div id="js_title" class="ProseMirror" contenteditable="true">样例</div>');
    const input = document.querySelector(".weui-desktop-form__input");
    const control = input.parentElement;
    const timer = document.createElement("div");
    timer.className = "mass-send__td-setting";
    control.replaceWith(timer);
    timer.append(control, ...Array.from(control.children).slice(2));
    timer.querySelector("div + div").outerHTML =
      '<span class="weui-desktop-form__dropdown__value">今天</span><ul><li>2099年12月20日</li></ul>';
    timer.insertAdjacentHTML("beforeend", '<input hidden class="weui-desktop-form__input" value="18:00">');
    input.value = "17:15";
    for (const box of document.querySelectorAll("input[type=checkbox]")) box.checked = false;
    document.querySelector("#quota").textContent = "今天没有通知次数";
  });
  const mirror = p.locator("#js_title");
  await mirror.fill("另一篇");
  assert.match(await run("fill"), /未识别/);
  await mirror.fill("样例");
  await p.evaluate(() => {
    const wrapper = document.querySelector(".rich_media_content");
    wrapper.after(wrapper.cloneNode(true));
  });
  assert.match(await run("fill"), /未识别/);
  await p.locator(".rich_media_content").last().evaluate((e) => e.remove());
  assert.equal(await p.locator(":checked").count(), 0);
  assert.match(await run("fill"), /选择日期/);
  assert.equal(await p.locator(":checked").count(), 1);
  await p.locator(".weui-desktop-form__dropdown__value").evaluate((e) => (e.textContent = "2099年12月20日"));
  await p.locator("#quota").evaluate((e) => (e.textContent = "今天还有1次通知次数"));
  assert.match(await run("fill"), /额度不足/);
  await p.locator("#quota").evaluate((e) => (e.textContent = "2099年12月20日还有1次通知次数"));
  await p.locator(".weui-desktop-picker__time__hour li").evaluate((e) => {
    e.addEventListener("click", () => (document.querySelector("#js_title").innerText = "换稿"), { once: true });
  });
  assert.match(await run("fill"), /不可选/);
  assert.equal(await p.locator(".weui-desktop-form__input:visible").inputValue(), "20:15");
  await mirror.fill("样例");
  assert.match(await run("fill"), /全部关注用户/);
  assert.match(await run("read"), /时间和通知设置匹配/);
  assert.equal(await p.locator(".weui-desktop-form__input:visible").inputValue(), "20:00");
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
  const home=(t,age=0,mode="calendar")=>p.evaluate("(()=>{"+inspectPublication.toString()+";return ("+inspectHome.toString()+")("+JSON.stringify(t)+",'"+mode+"',performance.timeOrigin+"+age+")})()");
  assert.equal(await home(task,0,"preflight"),"ready");
  assert.equal(await home({...task,brand:"其他"}),"foreign");
  assert.equal(await home(task,65000),"stale");
  assert.equal(await home(task,0,"published"),"stale");
  assert.equal(await home(task),"unknown");
  await p.locator("li").evaluate(e=>e.insertAdjacentHTML("beforeend",'<span hidden class="js_status">通知范围 全部用户</span>'));
  assert.equal(await home(task),"all");
  assert.equal(await home({...task,audience:"none"}),"scope");
  assert.equal(await home({...task,at:"2099-12-20 21:00"}),"time");
  assert.equal(await home({...task,title:"另一个"}),"missing");
  assert.match(await run("locate"), /尚未取消/);
  assert.equal(await p.evaluate(() => window.cancelled), false);
  await p.evaluate(() => {
    const row = document.querySelector(".weui-desktop-timer__list li");
    for (const title of ["另一篇", "第三篇"]) {
      const copy = row.cloneNode(true);
      copy.querySelector("a").textContent = title;
      row.before(copy);
    }
  });
  assert.match(await run("read"), /^已预约/);
  await p.evaluate(() => {
    const row = document.querySelector(".weui-desktop-timer__list li:last-child");
    row.after(row.cloneNode(true));
  });
  assert.match(await run("locate"), /同名预约/);
  assert.equal(await p.evaluate(() => window.cancelled), false);
  assert.equal(await home(task),"ambiguous");
  const inspect = () => p.evaluate("(" + inspectPublication.toString() + ")(" + JSON.stringify(task) + ",true)");
  assert.match(await inspect(), /没有唯一/);
  await p.setContent(`<span class="appmsg_account_name">测试号</span><ul><li>
    <a class="weui-desktop-mass-appmsg__title" href="https://mp.weixin.qq.com/s/mock">样例</a>
    <span class="weui-desktop-mass__time">2099年12月20日 20:01</span>
    <div>送达 8人 失败 0人</div></li></ul>`);
  assert.deepEqual(JSON.parse(await inspect()),{url:"https://mp.weixin.qq.com/s/mock",at:"2099-12-20 20:01",delivered:8,failed:0,reading:null,notified:null,all:false});
  await p.locator("li div").evaluate(e=>e.innerText="阅读 9人");
  assert.equal(JSON.parse(await inspect()).delivered,null);
  const friday={...task,at:"2026-12-18 20:00"};
  await p.clock.setFixedTime(new Date("2026-12-20T12:00:00Z"));
  await p.setContent(`<span class="acount_box-nickname">测试号</span><ul class="weui-desktop-mass">
    <div class="publish_hover_content"><a class="weui-desktop-mass-appmsg__title" href="https://mp.weixin.qq.com/s/mock"><span>样例</span><span class="weui-desktop-key-tag">原创</span></a>
    <span class="weui-desktop-mass__time">星期五 20:00</span>
    <div class="js_status">已发表 <span hidden>已通知3人 失败0人 通知范围全部用户</span></div>
    <div class="appmsg-view">7</div></div>
    <div class="publish_hover_content"><a class="weui-desktop-mass-appmsg__title" href="https://mp.weixin.qq.com/s/other">其他</a>已通知10人</div></ul>`);
  const check=at=>p.evaluate("("+inspectPublication.toString()+")("+JSON.stringify({...friday,at})+",true)");
  assert.deepEqual(JSON.parse(await check(friday.at)),{url:"https://mp.weixin.qq.com/s/mock",at:friday.at,delivered:null,failed:0,notified:3,reading:7,all:true});
  assert.equal(await home(friday,65000,"metrics"),"stale");
  assert.equal(await home({...friday,brand:"其他"},0,"metrics"),"foreign");
  assert.equal(await home(friday,0,"metrics"),await check(friday.at));
  assert.equal(await check("2026-12-11 20:00"),"");
  console.log("Chrome fixture passed");
} finally {
  await browser.close();
}

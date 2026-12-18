import test from "node:test";
import assert from "node:assert/strict";
import { validateSchedule, inspectSchedule } from "../../extensions/wechat/schedule.mjs";

const task = {
  schema: 2,
  id: "EX-1",
  title: "示例",
  author: "示例作者",
  brand: "测试编辑部",
  source: "https://example.org/",
  at: "2099-12-20 20:00",
  audience: "none",
  native_author: true,
  revision: "0".repeat(64),
  text_hash: "a".repeat(64),
  images: 1,
};

test("schedule handoff rejects ambiguous or invalid values", () => {
  for (const audience of ["none", "all", "group:读者"]) validateSchedule({ ...task, audience });
  for (const bad of [
    { schema: 1 },
    { at: "2099-02-29 12:00" },
    { at: "invalid" },
    { audience: "group:" },
    { text_hash: "" },
    { extra: true },
    { images: -1 },
    { brand: "" },
    { source: "http://example.org/" },
    { native_author: 0 },
  ]) {
    assert.throws(() => validateSchedule({ ...task, ...bad }));
  }
});

test("home readback checks title, time, notifications and ambiguity without clicking", async (t) => {
  const element = (innerText, children = {}) => ({
    innerText,
    querySelectorAll: (s) => children[s] || [],
    checkVisibility: () => true,
    getClientRects: () => [{}],
    click() {
      assert.fail("unexpected click");
    },
  });
  const rows = [];
  globalThis.document = element("", {
    ".appmsg_account_name,.acount_box-nickname,.account_nickname,.weui-desktop-account__nickname,.weui-desktop_name":
      [element(task.brand)],
    ".weui-desktop-timer__list > li": rows,
  });
  globalThis.location = new URL("https://mp.weixin.qq.com/cgi-bin/home");
  t.after(() => {
    delete globalThis.document;
    delete globalThis.location;
  });
  const time = element("2099年12月20日 20:00");
  const row = element("", {
    ".weui-desktop-mass-appmsg__title": [element(task.title)],
    ".weui-desktop-mass__time": [time],
    ".weui-desktop-mass__status_text": [element("已开启群发通知")],
  });
  assert.match(await inspectSchedule(task), /未找到/);
  rows.push(row);
  assert.match(await inspectSchedule({ ...task, brand: "错误" }), /账号不匹配/);
  assert.match(await inspectSchedule(task), /通知状态不匹配/);
  const all = { ...task, audience: "all" };
  assert.match(await inspectSchedule(all), /^已预约/);
  time.innerText = "2099年12月20日 19:00";
  assert.match(await inspectSchedule(all), /时间或篇数不同/);
  rows.push(row);
  assert.match(await inspectSchedule(all), /同名预约/);
});

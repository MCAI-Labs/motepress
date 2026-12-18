import { inspectPublication } from "./publication.mjs";
const published = document.querySelector("#published");
import { validate, mount } from "./helper.mjs";
import { validateSchedule, inspectSchedule } from "./schedule.mjs";
const file = document.querySelector("[type=file]");
const consent = document.querySelector("[type=checkbox]");
const button = document.querySelector("button");
const details = document.querySelector("#details");
const planning = document.querySelector("#planning");
const output = document.querySelector("output");
const fill = document.querySelector("#fill");
const locate = document.querySelector("#locate");
const dedup = document.querySelector("#dedup");
let task;
const refresh = () => {
  button.disabled = !(task && consent.checked);
  locate.disabled = button.disabled || task?.schema !== 2;
  published.disabled = locate.disabled;
  fill.disabled = locate.disabled || !dedup.checked;
};
file.onchange = async () => {
  dedup.checked = consent.checked = false;
  button.disabled = true;
  task = null;
  output.textContent = "";
  planning.hidden = true;
  button.textContent = "在当前编辑器打开助手";
  refresh();
  try {
    const selected = file.files[0];
    if (!selected || selected.size > 8192) throw Error();
    const raw = JSON.parse(await selected.text());
    const parsed = raw.schema === 2 ? validateSchedule(raw) : validate(raw);
    if (selected !== file.files[0]) return;
    task = parsed;
    if (task.schema === 2) {
      planning.hidden = false;
      button.textContent = "只读核对预约或当前设置";
      details.textContent = [
        task.brand,
        task.title,
        task.author,
        task.at + " 北京时间",
        task.audience === "all"
          ? "通知全部关注用户"
          : task.audience === "none"
            ? "不通知"
            : "通知分组 " + task.audience.slice(6),
        task.source,
        "本地稿件 " + task.revision.slice(0, 12),
      ].join("\n");
      return;
    }
    details.textContent = [
      task.brand,
      task.id,
      task.title,
      task.author,
      task.collection,
      task.original ? "核对原创声明" : "",
      task.allow_reprint ? "允许快捷转载" : "",
      task.creation_source === "ai" ? "含AI生成内容" : "人工核对来源",
    ]
      .filter(Boolean)
      .join("\n");
  } catch {
    details.textContent = "任务文件无效，请重新生成。";
  }
};
dedup.onchange = consent.onchange = refresh;
button.onclick = () => run("read");
fill.onclick = () => run("fill");
published.onclick = () => run("published");
locate.onclick = () => run("locate");

async function run(mode) {
  if (!task || !consent.checked || (mode === "fill" && !dedup.checked)) return;
  const selected = task;
  dedup.disabled =
    file.disabled =
    consent.disabled =
    button.disabled =
    fill.disabled =
    published.disabled =
    locate.disabled =
      true;
  output.textContent = "";
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    const url = new URL(tab.url);
    const scheduling = selected.schema === 2;
    if (
      url.origin !== "https://mp.weixin.qq.com" ||
      !(url.pathname === "/cgi-bin/appmsg" || (scheduling && url.pathname === "/cgi-bin/home"))
    )
      throw Error();
    if (
      (mode === "fill" && url.pathname !== "/cgi-bin/appmsg") ||
      (["locate", "published"].includes(mode) && url.pathname !== "/cgi-bin/home")
    )
      throw Error();
    const [result] = await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      func: mode === "published" ? inspectPublication : scheduling ? inspectSchedule : mount,
      args: scheduling ? [selected, mode] : [selected],
    });
    output.textContent = result.result || "未识别当前页面，请核对。";
  } catch {
    output.textContent = "请核对微信后台所在页面与任务，检查当前设置。";
  } finally {
    dedup.checked = false;
    dedup.disabled = file.disabled = consent.disabled = false;
    refresh();
  }
}

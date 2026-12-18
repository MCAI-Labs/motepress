import {validate, mount} from "./helper.mjs";
const file = document.querySelector("[type=file]");
const consent = document.querySelector("[type=checkbox]");
const button = document.querySelector("button");
const details = document.querySelector("#details");
let task;
file.onchange = async () => {
  consent.checked = false;
  button.disabled = true;
  task = null;
  try {
    const selected = file.files[0];
    if (!selected || selected.size > 8192) throw Error();
    const parsed = validate(JSON.parse(await selected.text()));
    if (selected !== file.files[0]) return;
    task = parsed;
    details.textContent = [task.brand, task.id, task.title, task.author, task.collection,
      task.original ? "核对原创声明" : "", task.allow_reprint ? "允许快捷转载" : "",
      task.creation_source === "ai" ? "含AI生成内容" : "人工核对来源"].filter(Boolean).join("\n");
  } catch { details.textContent = "任务文件无效，请重新生成。"; }
};
consent.onchange = () => { button.disabled = !(task && consent.checked); };
button.onclick = async () => {
  if (!task || !consent.checked) return;
  const output = document.querySelector("output");
  try {
    const [tab] = await chrome.tabs.query({active:true,currentWindow:true});
    const url = new URL(tab.url);
    if (url.origin !== "https://mp.weixin.qq.com" || url.pathname !== "/cgi-bin/appmsg") throw Error();
    const [result] = await chrome.scripting.executeScript({target:{tabId:tab.id},func:mount,args:[task]});
    output.textContent = result.result || "未加载，检查草稿。";
  } catch { output.textContent = "请在微信公众平台的原草稿编辑器中打开。"; }
};

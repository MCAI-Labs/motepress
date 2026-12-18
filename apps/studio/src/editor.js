"use strict";
const $ = (id) => document.getElementById(id);
const tabs = [...document.querySelectorAll("[data-tab]")];
const fields = ["owner", "repo", "lesson", "revision", "site", "summary", "english"];
let info,
  current = "",
  version = 0,
  assets = {},
  base = {},
  dirty = false,
  fresh = false;
let saving,
  timer,
  previewTimer,
  previewSeq = 0,
  generation = 0,
  dark = false;
function notice(msg = "") {
  $("error").textContent = msg;
  $("error").hidden = !msg;
}
function fail(e) {
  notice(e.message || "操作未完成");
}
function handle(fn) {
  return (...args) =>
    Promise.resolve()
      .then(() => fn(...args))
      .catch(fail);
}
async function api(op, args = {}) {
  const res = await fetch("/edit", {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-MotePress": "editor" },
    body: JSON.stringify({ ...args, op }),
  });
  if (!res.ok)
    throw Error(
      res.status === 409
        ? await res.text()
        : res.status === 413
          ? "图片总量过大，请先压缩"
          : "读取失败，请检查本机服务",
    );
  return res.json();
}
const id = () => $("id").value.trim();
function article() {
  return {
    schema: 1,
    meta: { ...base, id: id(), title: $("title").value, author: $("author").value, brand: $("brand").value },
    markdown: $("body").value,
    assets,
  };
}
function documentData() {
  return {
    article: article(),
    source: $("source").value,
    at: $("at").value.replace("T", " "),
    notify: $("notify").checked,
    slug: $("slug").value,
    channels: Object.fromEntries(fields.map((k) => [k, $(k).value])),
  };
}
function tab(key) {
  for (const b of tabs) {
    const selected = b.dataset.tab === key;
    $(b.dataset.tab).hidden = !selected;
    b.setAttribute("aria-pressed", String(selected));
  }
  $("report").hidden = true;
  if (key === "schedule") status().catch(fail);
}
for (const b of tabs) b.onclick = () => tab(b.dataset.tab);
function menu() {
  const ids = [...new Set([...info.library, ...info.drafts])];
  $("library").replaceChildren(
    new Option("新稿", ""),
    ...ids.map((k) => new Option(k + (info.drafts.includes(k) ? " · 副本" : ""), k)),
  );
  $("library").value = current;
  const opts = [];
  for (let n = version - 1; n > 0; n--) opts.push(new Option("版本 " + n, n));
  if (info.library.includes(current)) opts.push(new Option("原稿", 0));
  $("history").replaceChildren(...opts);
  $("compare").disabled = $("restore").disabled = !opts.length;
}
async function status() {
  info = await api("list");
  $("desk").textContent = "创作目录 · " + info.name + "　原稿与预约保持只读";
  $("remote").textContent = info.remote
    ? "已配置原草稿回执。确认后将写入真实微信草稿。"
    : "本次启动未连接微信写入凭据，仅使用离线草稿。";
  document.querySelector('[data-op="wechat"]').disabled = !info.remote;
  $("agenda").textContent =
    info.agenda.map((p) => p.at + " · " + p.title).join("\n") || "尚未填写。此列表不代表已向微信预约。";
  const alerts = [...info.alerts];
  if (info.invalid) alerts.push(info.invalid + " 条无效记录");
  $("health").textContent = alerts.length ? "需复核 · " + alerts.join("、") : "本地服务正常，暂无需复核任务";
  if (alerts.length && $("alerts").checked) notice($("health").textContent);
}
function display(doc, n, isNew = false) {
  clearTimeout(timer);
  generation++;
  const a = doc.article;
  base = { ...a.meta };
  assets = { ...a.assets };
  version = n;
  fresh = isNew;
  current = isNew ? "" : base.id;
  for (const k of ["id", "author", "brand", "title"]) $(k).value = base[k] || "";
  $("id").disabled = !isNew;
  $("body").value = a.markdown;
  $("body").setSelectionRange(0, 0);
  $("body").scrollTop = 0;
  $("source").value = doc.source || "";
  $("notify").checked = !!doc.notify;
  $("at").value = (doc.at || "").replace(" ", "T");
  $("slug").value = doc.slug || (/^[a-z0-9_-]+$/i.test(current) ? current : "");
  for (const k of fields) $(k).value = doc.channels?.[k] || "";
  dirty = false;
  $("saveState").textContent = isNew ? "新稿" : n ? "版本 " + n : "原稿 · 编辑后保存副本";
  $("diff").textContent = "";
  menu();
  gallery();
  tab("write");
  queuePreview();
}
function create() {
  display(
    { article: { meta: { brand: $("brand").value, author: $("author").value }, assets: {}, markdown: "" } },
    0,
    true,
  );
  $("id").focus();
}
async function openArticle(key) {
  if (dirty || saving) await save();
  if (!key) {
    create();
    return;
  }
  const seq = generation;
  const result = await api("open", { id: key });
  if (seq !== generation) return;
  display(result.doc, result.version);
}
$("library").onchange = handle(async () => {
  const key = $("library").value;
  $("library").value = current;
  await openArticle(key);
});
$("new").onclick = handle(() => openArticle(""));
async function save() {
  clearTimeout(timer);
  if (saving) {
    await saving;
    return save();
  }
  if (!dirty) return;
  if (!/^[\p{L}\p{N}_-]{1,80}$/u.test(id()))
    throw Error("请填写唯一的文章编号，使用文字、数字、短横线或下划线");
  const seq = generation,
    key = id();
  if (fresh && !$("slug").value && /^[a-z0-9_-]+$/i.test(key)) $("slug").value = key;
  $("id").disabled = true;
  $("saveState").textContent = "保存中…";
  saving = api("save", { id: key, version, doc: documentData(), fresh })
    .then((r) => {
      version = r.version;
      current = key;
      fresh = false;
      if (!info.drafts.includes(key)) info.drafts.push(key);
      dirty = generation !== seq;
      $("saveState").textContent = dirty ? "有新改动" : "已保存 · 版本 " + version;
      menu();
      notice();
    })
    .catch((e) => {
      $("id").disabled = !fresh;
      $("saveState").textContent = "未保存";
      throw e;
    })
    .finally(() => {
      saving = null;
    });
  await saving;
  if (dirty) await save();
}
$("save").onclick = handle(save);
window.addEventListener("beforeunload", (e) => {
  if (dirty || saving) {
    e.preventDefault();
    e.returnValue = true;
  }
});
function changed() {
  generation++;
  dirty = true;
  $("saveState").textContent = "尚未保存";
  $("report").hidden = true;
  clearTimeout(timer);
  timer = setTimeout(handle(save), Number($("delay").value));
  queuePreview();
}
for (const k of ["id", "title", "author", "brand", "body", "at", "notify", "source", "slug", ...fields])
  $(k).oninput = changed;
function queuePreview() {
  $("count").textContent = $("body").value.length + " 字符";
  clearTimeout(previewTimer);
  const seq = ++previewSeq;
  previewTimer = setTimeout(async () => {
    try {
      const result = await api("preview", { article: article(), theme: $("theme").value });
      if (seq === previewSeq) showPreview(result.html, "本地模拟预览");
    } catch (e) {
      if (seq === previewSeq) $("previewState").textContent = "预览未更新 · " + e.message;
    }
  }, 350);
}
let latest = "",
  kind = "";
function showPreview(html, label) {
  latest = html;
  kind = label;
  const night =
    "<style>html{filter:invert(.91) hue-rotate(180deg);background:white}img{filter:invert(1) hue-rotate(180deg)}</style>";
  const frame = document.querySelector("iframe");
  if (html.includes('id="night"')) {
    frame.srcdoc = html
      .replace("</style>", "nav,aside{display:none}main{width:100%!important;margin:0}</style>")
      .replace('id="night"', dark ? 'id="night" checked' : 'id="night"');
  } else frame.srcdoc = dark ? html.replace("</head>", night + "</head>") : html;
  $("previewState").textContent = label + (dark ? " · 深色模拟" : "") + " · 以微信实机为准";
}
$("theme").onchange = queuePreview;
$("width").onchange = () => ($("phone").style.width = $("width").value + "px");
$("dark").onclick = () => {
  dark = !dark;
  $("dark").setAttribute("aria-pressed", String(dark));
  showPreview(latest, kind);
};
function insert(left, right = "") {
  const body = $("body"),
    start = body.selectionStart,
    end = body.selectionEnd;
  body.setRangeText(left + body.value.slice(start, end) + right, start, end, "end");
  body.focus();
  changed();
}
for (const b of document.querySelectorAll("[data-mark]"))
  b.onclick = () => insert(b.dataset.mark, b.dataset.end);
$("insert").onclick = () => tab("media");
function button(text, fn) {
  const b = document.createElement("button");
  b.textContent = text;
  b.onclick = handle(fn);
  return b;
}
function gallery() {
  $("gallery").replaceChildren();
  for (const [name, uri] of Object.entries(assets)) {
    const figure = document.createElement("figure"),
      img = new Image(),
      caption = document.createElement("figcaption");
    img.src = uri;
    img.alt = name;
    caption.textContent = name + " · " + Math.round((uri.length * 0.75) / 1024) + " KB";
    figure.append(
      img,
      caption,
      button(base.cover === name ? "✓ 封面" : "设为封面", () => {
        base.cover = name;
        changed();
        gallery();
      }),
      button("插入", () => {
        tab("write");
        insert("\n\n![配图](" + name + ")\n\n");
      }),
      button("移除", () => {
        if ($("body").value.includes(name)) throw Error("正文仍在使用此图，请先移除引用");
        if (base.cover === name) base.cover = null;
        delete assets[name];
        changed();
        gallery();
      }),
    );
    $("gallery").append(figure);
  }
}
async function upload(file) {
  if (!["image/jpeg", "image/png", "image/webp"].includes(file.type) || file.size > 10 * 1024 * 1024)
    throw Error("仅支持 10 MB 以内的 JPEG、PNG 或 WebP");
  const key = current,
    docAssets = assets;
  const bitmap = await createImageBitmap(file);
  const output = document.createElement("canvas");
  const ratio = Math.min(1, 1920 / Math.max(bitmap.width, bitmap.height));
  output.width = Math.max(1, Math.round(bitmap.width * ratio));
  output.height = Math.max(1, Math.round(bitmap.height * ratio));
  const ctx = output.getContext("2d");
  ctx.fillStyle = "white";
  ctx.fillRect(0, 0, output.width, output.height);
  ctx.drawImage(bitmap, 0, 0, output.width, output.height);
  bitmap.close();
  const data = await new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = reject;
    reader.readAsDataURL(file);
  });
  const jpeg = output.toDataURL("image/jpeg", 0.84);
  const uri = $("compress").checked && (ratio < 1 || jpeg.length < data.length) ? jpeg : data;
  if (Object.values(assets).reduce((sum, img) => sum + img.length, uri.length) > 46 * 1024 * 1024)
    throw Error("图片总量超过创作室限制，请先压缩");
  if (key !== current || docAssets !== assets) throw Error("稿件已切换，请重新上传");
  const name =
    "img-" + crypto.randomUUID().slice(0, 12) + "." + uri.split(";")[0].split("/")[1].replace("jpeg", "jpg");
  assets[name] = uri;
  if (!base.cover) base.cover = name;
  gallery();
  changed();
}
$("upload").onchange = handle(async () => {
  const files = [...$("upload").files];
  $("upload").value = "";
  for (const f of files) await upload(f);
});
function diff(old, now) {
  const lines = (d) =>
    [
      d.article.meta.title,
      d.article.meta.author,
      d.article.meta.brand,
      d.article.meta.cover,
      d.source,
      d.at,
      !!d.notify,
      ...Object.keys(d.article.assets),
      d.slug,
      ...fields.map((k) => d.channels?.[k]),
      ...d.article.markdown.split("\n"),
    ].map((x) => String(x ?? ""));
  const a = lines(old),
    b = lines(now);
  let first = 0;
  while (first < Math.min(a.length, b.length) && a[first] === b[first]) first++;
  let endA = a.length,
    endB = b.length;
  while (endA > first && endB > first && a[endA - 1] === b[endB - 1]) {
    endA--;
    endB--;
  }
  return (
    [...a.slice(first, endA).map((l) => "− " + l), ...b.slice(first, endB).map((l) => "+ " + l)].join("\n") ||
    "没有变化"
  );
}
async function compare(restore) {
  const v = Number($("history").value);
  await save();
  const seq = generation;
  const old = await api("open", { id: current, version: v });
  if (seq !== generation || old.version !== version) throw Error("内容已改变，请重新比较");
  $("diff").textContent = diff(old.doc, documentData());
  if (restore && confirm("恢复所选版本并另存为新版本？")) {
    display(old.doc, version);
    changed();
    await save();
  }
}
$("compare").onclick = handle(() => compare(false));
$("restore").onclick = handle(() => compare(true));
function download(name, value) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([JSON.stringify(value, null, 2)], { type: "application/json" }));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}
$("export").onclick = () => download((id() || "article") + ".json", documentData());
let operating = false;
async function action(op, approval = "") {
  if (operating) return;
  operating = true;
  try {
    await save();
    if (!current) throw Error("请先保存文章");
    if (
      approval &&
      !confirm(
        op === "wechat" ? "确认将本次差异写入微信原草稿？不会发布或群发。" : "确认切换本地三渠道版本？",
      )
    )
      return;
    const seq = generation;
    $("report").hidden = false;
    $("message").textContent = "正在核对…";
    $("apply").hidden = $("download").hidden = true;
    const r = await api(op, { id: current, version, approval });
    if (seq !== generation) throw Error("内容已变化，请重新检查操作结果");
    $("message").textContent = [r.message, r.folder].filter(Boolean).join("\n");
    if (r.html) {
      clearTimeout(previewTimer);
      previewSeq++;
      showPreview(r.html, "微信专用离线草稿");
    }
    if (r.approval) {
      $("apply").hidden = false;
      $("apply").textContent = op === "wechat" ? "确认更新微信原草稿" : "切换本地版本";
      $("apply").onclick = handle(() => action(op, r.approval));
    }
    if (r.plan) {
      $("download").hidden = false;
      $("download").onclick = () => download(current + ".schedule.json", r.plan);
    }
    notice();
  } catch (e) {
    $("message").textContent = "操作未完成";
    throw e;
  } finally {
    operating = false;
  }
}
for (const b of document.querySelectorAll("[data-op]")) b.onclick = handle(() => action(b.dataset.op));
$("preferences").onclick = handle(async () => {
  const settings = {
    width: $("width").value,
    alerts: $("alerts").checked,
    delay: $("delay").value,
    compress: $("compress").checked,
  };
  await api("settings", { settings });
  $("savedPrefs").textContent = "已保存";
});
async function init() {
  tab("write");
  await status();
  menu();
  const settings = info.settings;
  for (const k of ["width", "delay"]) if (settings[k]) $(k).value = settings[k];
  for (const k of ["alerts", "compress"]) if (typeof settings[k] === "boolean") $(k).checked = settings[k];
  $("width").onchange();
  const key = info.drafts[0] || info.library[0];
  if (key) await openArticle(key);
  else create();
  setInterval(
    handle(async () => {
      if ($("alerts").checked && !document.hidden) await status();
    }),
    30000,
  );
}
init().catch(fail);

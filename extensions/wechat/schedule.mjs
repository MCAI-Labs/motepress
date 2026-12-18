// No background process or network calls. Inject only into the current tab.
export function validateSchedule(t) {
  const fields = [
    "id",
    "brand",
    "title",
    "author",
    "at",
    "audience",
    "source",
    "native_author",
    "revision",
    "text_hash",
    "images",
    "schema",
  ];
  const clean = (v) =>
    typeof v === "string" && v.trim() === v && v.length && v.length <= 256 && !/[\p{Cc}\p{Cf}]/u.test(v);
  const digest = (v) => typeof v === "string" && /^[a-f0-9]{64}$/.test(v);
  if (
    t?.schema !== 2 ||
    Object.keys(t).length !== fields.length ||
    !fields.every((k) => Object.hasOwn(t, k)) ||
    ![t.id, t.brand, t.title, t.author, t.audience, t.at].every(clean) ||
    (!["none", "all"].includes(t.audience) &&
      !(t.audience.startsWith("group:") && clean(t.audience.slice(6)))) ||
    typeof t.native_author !== "boolean" ||
    !Number.isSafeInteger(t.images) ||
    t.images < 0 ||
    !digest(t.revision) ||
    !digest(t.text_hash) ||
    typeof t.source !== "string" ||
    !/^\d{4}-\d\d-\d\d \d\d:\d\d$/.test(t.at) ||
    new Date(t.at.replace(" ", "T") + "Z").toISOString().slice(0, 16).replace("T", " ") !== t.at
  )
    throw Error("Invalid schedule");
  if (t.source) {
    const url = new URL(t.source);
    if (url.protocol !== "https:" || url.username || url.password) throw Error("Invalid source");
  }
  return t;
}

// Standalone for chrome.scripting.executeScript. Never press publish, cancel or confirm.
export async function inspectSchedule(task, mode = "read") {
  const clean = (s) => (s || "").replace(/\s+/g, " ").trim();
  const visible = (e) =>
    e.getClientRects().length && e.checkVisibility({ visibilityProperty: true, opacityProperty: true });
  const list = (sel, root = document) => Array.from(root.querySelectorAll(sel)).filter(visible);
  const one = (xs) => (xs.length === 1 ? xs[0] : null);
  const text = (e) => clean(e?.value || e?.innerText);
  const date = (d) => new Date(d + 8 * 3600000).toISOString().slice(0, 10);
  const when = Date.parse(task.at.replace(" ", "T") + "+08:00");
  const names = list(
    ".appmsg_account_name,.acount_box-nickname,.account_nickname,.weui-desktop-account__nickname,.weui-desktop_name",
  );
  if (
    location.origin !== "https://mp.weixin.qq.com" ||
    !names.length ||
    names.some((e) => text(e) !== clean(task.brand))
  )
    return "账号不匹配，停止。";
  const [day, clock] = task.at.split(" ");
  const days = [day, day.replace("-", "年").replace("-", "月") + "日"];
  if (day.slice(0, 4) === date(Date.now()).slice(0, 4)) days.push(day.slice(5).replace("-", "月") + "日");
  for (const value of [...days]) {
    const short = value.replace(/(^|年|月)0(?=\d[月日])/g, "$1");
    if (short !== value) days.push(short);
  }
  if (day === date(Date.now())) days.push("今天");
  if (day === date(Date.now() + 86400000)) days.push("明天");
  if (location.pathname === "/cgi-bin/home") {
    const rows = list(".weui-desktop-timer__list > li").filter((row) =>
      list(".weui-desktop-mass-appmsg__title", row).some((a) => text(a) === clean(task.title)),
    );
    const row = one(rows);
    if (!row)
      return rows.length
        ? "存在同名预约，请勿重复提交。"
        : "未找到此标题的预约。请刷新首页并核对发表记录，不能据此判定已取消。";
    const time = text(one(list(".weui-desktop-mass__time", row)));
    const status = text(one(list(".weui-desktop-mass__status_text", row)));
    if (
      list(".weui-desktop-mass-appmsg__title", row).length !== 1 ||
      !days.some((d) => time === d + " " + clock)
    )
      return "同名预约的日期、时间或篇数不同，请勿重复提交。";
    if (status !== (task.audience === "none" ? "未开启群发通知" : "已开启群发通知"))
      return "预约时间匹配，通知状态不匹配或未知。";
    if (mode === "locate") {
      const link = one(list(".weui-desktop-timer__cancel_pop a", row).filter((a) => text(a) === "取消发表"));
      if (!link) return "未找到唯一取消入口。";
      link.scrollIntoView({ block: "center" });
      link.animate([{ outline: "3px solid #b34b24" }, { outline: "3px solid transparent" }], 4000);
      return "已标出取消入口，尚未取消。请核对后自行操作并在后台确认。";
    }
    return "已预约 · " + time + " · " + status + "。首页不核验受众和正文版本，请勿重复提交。";
  }
  if (location.pathname !== "/cgi-bin/appmsg" || mode === "locate") return "请打开公众号首页或原稿编辑器。";
  if (!(when > Date.now())) return "计划已过期。";
  // New editors mirror the title and use ProseMirror for both title and body.
  const titles = () =>
    list(
      '#title,#js_title,input[placeholder*="标题"],textarea[placeholder*="标题"],[contenteditable=true][data-placeholder*="标题"]',
    );
  const originalTitles = titles();
  const bodyEditor = () => {
    const scoped = list(".rich_media_content > .ProseMirror[contenteditable=true]");
    if (scoped.length) return one(scoped);
    return one(
      list(".ProseMirror[contenteditable=true],#js_editor [contenteditable=true],#js_content[contenteditable=true]")
        .filter((e) => !originalTitles.some((t) => t.contains(e) || e.contains(t))),
    );
  };
  const body = bodyEditor();
  const sameArticle = () => {
    const fields = titles();
    return (
      fields.length > 0 &&
      fields.length === originalTitles.length &&
      fields.every((e, i) => e === originalTitles[i] && text(e) === clean(task.title)) &&
      body && bodyEditor() === body && list("img", body).length === task.images
    );
  };
  if (!sameArticle())
    return "未识别唯一稿件或图数不符，请回查原稿。";
  const content = () => body.textContent.replace(/\s+/g, "");
  const before = content();
  const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(before));
  if (Array.from(new Uint8Array(bytes), (b) => b.toString(16).padStart(2, "0")).join("") !== task.text_hash)
    return "正文不一致，请重新预检。";
  const group = task.audience.startsWith("group:");
  const control = (label) =>
    one(
      list(".weui-desktop-form__control-group").filter(
        (e) => text(one(list("label.weui-desktop-form__label", e))) === label,
      ),
    );
  const toggle = (label) =>
    one(
      list(
        "input.weui-desktop-switch__input[type=checkbox]",
        control(label) || document.createElement("div"),
      ),
    );
  const timerControl = control("定时发表");
  const timer = timerControl?.closest(".mass-send__td-setting") || timerControl;
  const notify = toggle("群发通知"),
    timed = toggle("定时发表");
  if (!timer || !timed || !notify) return "正文与图数匹配。请手动打开发表设置，再核对排期。";
  const wants = task.audience !== "none";
  const dayMatches = () => {
    const selected = list(".weui-desktop-form__dropdown__value", timer);
    if (selected.length) return days.includes(text(one(selected)));
    return days.some((d) => text(timer).split(" ").includes(d));
  };
  const quota = () => {
    const label = text(control("群发通知")?.parentElement);
    const match = label.match(/(今天|明天|(?:\d{4}年)?\d{1,2}月\d{1,2}日)?\s*还有\s*(\d+)\s*次通知/);
    if (!match || (match[1] && !days.includes(match[1]))) return 0;
    return Number(match[2]);
  };
  const current = () =>
    sameArticle() &&
    content() === before &&
    names.every((e) => e.isConnected && text(e) === clean(task.brand)) &&
    timer.isConnected &&
    toggle("定时发表") === timed &&
    toggle("群发通知") === notify &&
    when > Date.now();
  const set = async (input, value) => {
    if (!current() || !input?.isConnected || input.disabled) return false;
    if (input.checked !== value) {
      input.click();
      await new Promise((r) => setTimeout(r, 120));
    }
    return input.checked === value && current();
  };
  // Today's quota can be exhausted while a future day is still available.
  const noQuota = "通知额度不足或未知，请人工核对。";
  if (wants && dayMatches() && !quota()) return noQuota;
  if (mode === "fill") {
    if (!(await set(timed, true))) return "定时开关未就绪。";
    if (!dayMatches()) return "已开启定时，请在微信选择日期 " + day + " 后重新填写。";
    if (wants && !quota()) return noQuota;
    if (!(await set(notify, wants))) return "通知开关未就绪，请核对设置。";
    if (!dayMatches() || (wants && !quota())) return "请重新核对日期和通知额度。";
    if (wants && !(await set(toggle("分组通知"), group))) return "请核对分组开关。";
  }
  if (
    !current() ||
    !timed.checked ||
    notify.checked !== wants ||
    (wants && toggle("分组通知")?.checked !== group)
  )
    return "定时、通知或分组开关不匹配。";
  const timeField = () => one(list("input.weui-desktop-form__input", timer));
  const time = timeField();
  if (!time || !dayMatches()) return "请在微信选择日期 " + day + " 后重新核对。";
  const ready = () => current() && dayMatches() && timeField() === time && (!wants || quota() > 0);
  if (!ready()) return "请重新核对稿件、日期和通知额度。";
  if (mode === "fill" && time.value !== clock) {
    time.focus();
    if (!ready()) return "请重新核对日期和通知额度。";
    time.click();
    for (const [part, v] of [
      ["hour", clock.slice(0, 2)],
      ["minute", clock.slice(3)],
    ]) {
      await new Promise((r) => setTimeout(r, 150));
      const option = one(
        list(".weui-desktop-picker__time__" + part + " li", timer).filter((e) => text(e) === v),
      );
      if (!ready() || !option || option.className.includes("disabled"))
        return "时间不可选，请检查微信允许的时段。";
      option.click();
    }
    await new Promise((r) => setTimeout(r, 150));
    time.blur();
  }
  if (!ready() || time.value !== clock) return "请手动核对日期时间。";
  if (!timed.checked || notify.checked !== wants || (wants && toggle("分组通知")?.checked !== group))
    return "开关状态有变化，请重新核对。";
  if (group) {
    const name = task.audience.slice(6);
    const scope = control("分组通知");
    const selected =
      scope &&
      list("select,.weui-desktop-dropdown__toggle,[aria-selected=true]", scope).filter(
        (e) => clean(e.selectedOptions?.[0]?.textContent || text(e)) === name,
      );
    return selected?.length === 1
      ? "时间与分组「" + name + "」匹配，未提交。"
      : "时间已核对，请手动选择并复核分组「" + name + "」。未提交。";
  }
  return (
    "时间和通知设置匹配 · " +
    (wants ? "全部关注用户，剩余 " + quota() + " 次" : "不通知") +
    "。请核对作者、封面和原文，未提交。"
  );
}

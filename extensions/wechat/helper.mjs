export function validate(t) {
  const keys = ["id","brand","author","title","collection"];
  const valid = x => typeof x === "string" && x.trim() && x.length <= 180 && !/[\p{Cc}\p{Cf}]/u.test(x);
  if (t?.schema !== 1 || Object.keys(t).length !== 9 || !keys.every(k => valid(t[k])) ||
      typeof t.original !== "boolean" || typeof t.allow_reprint !== "boolean" ||
      (t.allow_reprint && !t.original) || !["ai","human","unknown"].includes(t.creation_source) ||
      /发布|发表|群发|删除|发送|确认|确定|同意|保存/.test(t.collection)) throw Error("Invalid task");
  return t;
}

// Standalone function injected in Chrome's isolated world only after a popup click.
export function mount(task) {
  const clean = s => (s || "").replace(/\s+/g," ").trim();
  const visible = el => el.getClientRects().length && el.checkVisibility({visibilityProperty:true,opacityProperty:true});
  const all = (selector, root=document) => Array.from(root.querySelectorAll(selector)).filter(visible);
  const text = e => clean(e.value || e.innerText);
  const unique = a => a.length === 1 ? a[0] : null;
  const exact = (root,selector,label) => unique(all(selector,root).filter(e=>text(e)===clean(label)));
  const context = () => {
    if (location.origin !== "https://mp.weixin.qq.com" || location.pathname !== "/cgi-bin/appmsg") return false;
    const fields = all('#title, #js_title, input[placeholder*="标题"], textarea[placeholder*="标题"], [contenteditable=true][data-placeholder*="标题"]');
    const primary = all("#title");
    const title = primary.length ? unique(primary) : unique(fields);
    const brands = all(".appmsg_account_name,.acount_box-nickname,.account_nickname,.weui-desktop-account__nickname");
    return title && text(title) === clean(task.title) && fields.every(e=>text(e)===clean(task.title)) && brands.length > 0
      && brands.every(e=>text(e)===clean(task.brand))
      && !!exact(document,"button,a","保存为草稿");
  };
  if (!context()) return "未识别唯一原稿、账号或保存按钮，已停止。";
  const key = "motepress-assistant";
  if (document.getElementById(key)) return "助手已打开，切换稿件请先关闭。";
  const host = document.createElement("aside");
  host.id = key;
  host.style.cssText = "position:fixed;top:60px;right:12px;width:246px;z-index:2147483647";
  const root = host.attachShadow({mode:"closed"});
  const add = (tag,label) => {
    const e = document.createElement(tag);
    e.textContent = label;
    root.append(e);
    return e;
  };
  add("style",":host{background:#fffaf1;color:#35291f;border:1px solid #bd9c76;padding:12px;font:14px/1.6 system-ui;box-shadow:0 4px 18px #0002}button{margin:3px;border:1px solid #ba967b;border-radius:5px;padding:6px;background:white;color:#753919;cursor:pointer}p{margin:6px 0;white-space:pre-wrap}");
  add("strong",task.brand+" · "+task.id);
  add("p",task.title);
  const status = add("p","");
  const button = (label,action) => {
    add("button",label).onclick = event => {
      if (!event.isTrusted) return;
      if (!context()) {status.textContent="原稿已变化，停止操作。";return;}
      status.textContent = action() || "请在微信窗口中核对并确认。";
    };
  };
  const dialog = () => unique(all('[role=dialog],.weui-desktop-dialog,.dialog_wrp').filter(e=>
    !e.querySelector('[role=dialog],.weui-desktop-dialog')));
  const row = label => {
    const heading=exact(document,".setting-group__title,.frm_checkbox_label .lbl_content",label);
    if (heading) return heading.closest(".frm_checkbox_label,.setting-group__content");
    const items=all("label,span,div,strong,h3,h4").filter(e=>text(e)===label && !e.closest('[contenteditable=true]'));
    const el=unique(items.filter(e=>!items.some(child=>child!==e && e.contains(child))));
    if (!el) return null;
    for(let p=el.parentElement;p && p!==document.body;p=p.parentElement){
      if(text(p).length>150) break;
      if(text(p)!==label && text(p).startsWith(label)) return p;
    }
    return null;
  };
  const read = () => ["原创","创作来源","合集","留言"].map(k=>text(row(k)||{}) || k+" · 未识别").join("\n");
  const open = label => {
    if (dialog()) return "请先完成当前弹窗。";
    const el = row(label);
    if (!el || !/未声明|未添加/.test(text(el))) return "已有设置或未识别，请核对。";
    if (el.matches(".frm_checkbox_label,.setting-group__content") && !el.querySelector("button,a")) {
      el.click();
      return;
    }
    const target = unique(all("a,button,span,div",el).filter(e=>/^(未声明|未添加)$/.test(text(e)) && !e.children.length));
    if (!target) {el.scrollIntoView({block:"center"});return "请点击对应设置，再使用助手选填。";}
    target.click();
  };
  const pick = (kind,label) => {
    const box = dialog();
    if (!box || !text(box).includes(kind)) return "请先打开对应设置弹窗。";
    const choice = exact(box,"label,[role=radio],[role=checkbox],li",label);
    if (!choice || choice.closest('a,button') || choice.querySelector('button,a')) return "未匹配唯一选项，请手动选择。";
    const input=choice.querySelector('input[type=radio],input[type=checkbox]');
    if (!input && !choice.hasAttribute("aria-checked")) return "请手动选择。";
    if (input?.checked || choice.getAttribute("aria-checked")==="true") return "已经选中。";
    choice.click();
  };
  if (task.original) {
    button("打开原创",()=>open("原创"));
    button("填写作者",()=>{
      const box=dialog();
      if (!box || !text(box).includes("原创")) return "请打开原创声明。";
      const author=unique(all('input[placeholder*="作者"],input[name=author]',box));
      if (!author || author.value.trim()) return "请核对现有作者，助手不会覆盖。";
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(author,task.author);
      author.dispatchEvent(new Event("input",{bubbles:true}));
      author.dispatchEvent(new Event("change",{bubbles:true}));
      return "请本人确认协议与原创资格。";
    });
    if (task.allow_reprint) button("快捷转载",()=>pick("原创","允许所有账号快捷转载"));
  }
  button("打开来源",()=>open("创作来源"));
  if (task.creation_source==="ai") button("含AI生成内容",()=>pick("创作来源","含AI生成内容"));
  button("打开合集",()=>open("合集"));
  button("选 "+task.collection,()=>pick("合集",task.collection));
  button("重新检查",read);
  add("p","协议、弹窗确认和保存为草稿请在微信中完成。");
  add("button","关闭").onclick=()=>host.remove();
  status.textContent=read();
  document.body.append(host);
  return "助手已打开，请回到原稿。";
}

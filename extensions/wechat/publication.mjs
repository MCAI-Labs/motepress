// Standalone activeTab inspection. No clicks, network, storage, or page URLs in errors.
export function inspectPublication(task, structured = false) {
  const clean = s => (s || "").replace(/\s+/g," ").trim();
  const visible = (s, root=document) => [...root.querySelectorAll(s)].filter(e =>
    e.getClientRects().length && e.checkVisibility({visibilityProperty:true,opacityProperty:true}));
  if (location.origin !== "https://mp.weixin.qq.com" || location.pathname !== "/cgi-bin/home")
    return "请打开微信公众平台首页。";
  const names = visible(".appmsg_account_name,.acount_box-nickname,.account_nickname,.weui-desktop-account__nickname,.weui-desktop_name");
  if (!names.length || names.some(n=>clean(n.innerText)!==clean(task.brand))) return "账号不匹配。";
  const links = visible("a.weui-desktop-mass-appmsg__title[href]").filter(e=>{
    const title=e.cloneNode(true);
    title.querySelectorAll(".weui-desktop-key-tag").forEach(tag=>tag.remove());
    return !e.closest(".weui-desktop-timer__list") && clean(title.textContent)===clean(task.title)
      && /^https:\/\/mp\.weixin\.qq\.com\/s\/[A-Za-z0-9_-]+$/.test(e.href);
  });
  if(links.length!==1) return "没有唯一的同名公开短链接，请人工查看发表记录。";
  const row=links[0].closest(".publish_hover_content,.publish_record_index,li,.weui-desktop-mass");
  if(!row || visible(".weui-desktop-mass-appmsg__title",row).length!==1)
    return "请人工核对发表记录。";
  const status=row.querySelector(".js_status");
  // The notification popover is already in the row, even before hover.
  const text=clean(status?.textContent || row.innerText);
  if(status && !text.startsWith("已发表")) return "发表状态待核对。";
  const count=label=>{
    const matches=[...text.matchAll(new RegExp("(?:^| )"+label+"[：: ]*([0-9,]+)\\s*人?(?= |$|失败|通知范围)","g"))];
    if(matches.length!==1 || !/^(?:\d+|\d{1,3}(?:,\d{3})+)$/.test(matches[0][1])) return null;
    const n=Number(matches[0][1].replaceAll(",",""));
    return Number.isSafeInteger(n)?n:null;
  };
  const times=visible(".weui-desktop-mass__time",row);
  const time=times.length===1 ? clean(times[0].innerText) : "";
  const [day]=task.at.split(" ");
  const [y,m,d]=day.split("-").map(Number);
  const today=Math.floor((Date.now()+8*3600000)/86400000);
  const dateMs=Date.UTC(y,m-1,d);
  const age=today-dateMs/86400000;
  const allowed=[day,y+"年"+m+"月"+d+"日",day.replace("-","年").replace("-","月")+"日"];
  if(age>=0 && age<365) allowed.push(day.slice(5).replace("-","月")+"日",m+"月"+d+"日");
  if(age>=0 && age<7) allowed.push("星期"+"日一二三四五六"[new Date(dateMs).getUTCDay()]);
  if(age===0) allowed.push("今天");
  if(age===1) allowed.push("昨天");
  if(age===2) allowed.push("前天");
  const [date,clock,...rest]=time.split(" ");
  if(!allowed.includes(date)||rest.length||!/^([01]\d|2[0-3]):[0-5]\d$/.test(clock))
    return structured===true?"":"请核对发表日期。";
  const reads=clean(row.querySelector(".appmsg-view")?.innerText);
  const reading=/^\d+$/.test(reads)?Number(reads):null;
  const notified=count("已通知"), failed=count("失败"), delivered=count("(?:已)?送达");
  const info={url:links[0].href,at:day+" "+clock,delivered,failed,notified,reading,
    all:/通知范围\s*全部用户/.test(text)};
  if(structured===true) return JSON.stringify(info);
  return [info.at,info.url,"已通知 "+(notified??"待核实")+" · 失败 "+(failed??"待核实"),
    "送达 "+(delivered??"待核实")+" · 阅读 "+(reading??"待核实")].join("\n");
}

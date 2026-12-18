// Standalone activeTab inspection. No clicks, network, storage, or page URLs in errors.
export function inspectPublication(task, structured = false) {
  const clean = s => (s || "").replace(/\s+/g," ").trim();
  const visible = (s, root=document) => [...root.querySelectorAll(s)].filter(e =>
    e.getClientRects().length && e.checkVisibility({visibilityProperty:true,opacityProperty:true}));
  if (location.origin !== "https://mp.weixin.qq.com" || location.pathname !== "/cgi-bin/home")
    return "请打开微信公众平台首页。";
  const names = visible(".appmsg_account_name,.acount_box-nickname,.account_nickname,.weui-desktop-account__nickname,.weui-desktop_name");
  if (!names.length || names.some(n=>clean(n.innerText)!==clean(task.brand))) return "账号不匹配。";
  const links = visible("a[href]").filter(e=>!e.closest(".weui-desktop-timer__list") &&
    clean(e.innerText)===clean(task.title) && /^https:\/\/mp\.weixin\.qq\.com\/s\/[A-Za-z0-9_-]+$/.test(e.href));
  if(links.length!==1) return "没有唯一的同名公开短链接，请人工查看发表记录。";
  const row=links[0].closest("li,.weui-desktop-mass");
  if(!row || visible(".weui-desktop-mass-appmsg__title",row).length!==1)
    return "请人工核对发表记录。";
  const text=clean(row.innerText);
  const count=label=>{
    const matches=[...text.matchAll(new RegExp("(?:^| )"+label+"[：: ]+([0-9]+)人?(?= |$)","g"))];
    return matches.length===1 ? matches[0][1] : "待核实";
  };
  const times=visible(".weui-desktop-mass__time",row);
  const time=times.length===1 ? clean(times[0].innerText) : "";
  if(structured) {
    const [day]=task.at.split(" ");
    const today=new Date(Date.now()+8*3600000).toISOString().slice(0,10);
    const [y,m,d]=day.split("-");
    const allowed=[day,y+"年"+m+"月"+d+"日"];
    if(day===today) allowed.push("今天",m+"月"+d+"日",Number(m)+"月"+Number(d)+"日");
    const [date,clock,...rest]=time.split(" ");
    if(!allowed.includes(date)||rest.length||!/^([01]\d|2[0-3]):[0-5]\d$/.test(clock)) return "";
    const value=label=>count(label)==="待核实"?null:Number(count(label));
    return JSON.stringify({url:links[0].href,at:day+" "+clock,delivered:value("送达"),failed:value("失败")});
  }
  return ["同名公开链接，请另核对发表日期和文章版本",links[0].href,
    "送达 "+count("送达")+" · 失败 "+count("失败")].join("\n");
}

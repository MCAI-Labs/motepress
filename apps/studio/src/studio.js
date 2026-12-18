"use strict";
const $ = selector => document.querySelector(selector);
const all = selector => Array.from(document.querySelectorAll(selector));
const now = $("main").dataset.now;
const today = now.slice(0,10);
const stories = all(".story");
const days = new Set(stories.map(s=>s.dataset.at.slice(0,10)));
const pad = n=>String(n).padStart(2,"0");
const date = new Date(today+"T00:00:00");
$("#date").textContent = date.toLocaleDateString("zh-CN",{year:"numeric",month:"long",day:"numeric",weekday:"long"});
let month = new Date(date.getFullYear(),date.getMonth(),1);
let selected = "", page = "", current = "";
function drawCalendar(){
  const y=month.getFullYear(), m=month.getMonth();
  $("#month").textContent=y+" 年 "+(m+1)+" 月";
  const grid=$("#days");
  grid.replaceChildren();
  for(let i=0;i<(month.getDay()+6)%7;i++)grid.append(document.createElement("span"));
  for(let n=1;n<=new Date(y,m+1,0).getDate();n++){
    const day=y+"-"+pad(m+1)+"-"+pad(n);
    const b=document.createElement("button");
    b.textContent=n;
    b.setAttribute("aria-label",day+(days.has(day)?" 有排期":""));
    if(day===today)b.setAttribute("aria-current","date");
    b.classList.toggle("marked",days.has(day));
    b.setAttribute("aria-pressed",day===selected);
    b.onclick=()=>{selected=day===selected?"":day; show("calendar");};
    grid.append(b);
  }
}
function filter(){
  const term=$("#search").value.toLowerCase().trim();
  const state=$("#filter").value;
  let hits=0;
  for(const s of stories){
    const {query,at}=s.dataset;
    const visible=page==="articles" ? query.toLowerCase().includes(term) && (state==="全部状态"||state===s.dataset.state):
      page==="home"?at>now && hits<5 : !!at && at.startsWith(selected);
    s.hidden=!visible;
    if(visible)hits++;
  }
  $("#empty").hidden=hits>0;
  $("#clear-date").hidden=page!=="calendar"||!selected;
  $("#list-heading").textContent=page==="home"?"最近排期":page==="articles"?"全部文章 · "+hits:selected||"全部排期";
  const checks=all("[data-review]");
  for(const row of checks)row.hidden=$("#only").checked&&row.dataset.review!=="true";
  $("#no-checks").hidden=checks.some(r=>!r.hidden);
}
function show(key){
  const tab=all("nav button").find(t=>t.dataset.go===key);
  if(!tab)return;
  const changed=key!==page;
  page=key;
  $("#title").textContent=tab.textContent.trim();
  document.title=$("#title").textContent+" · MotePress Studio";
  for(const el of all("[data-pages]"))el.hidden=!el.dataset.pages.split(" ").includes(page);
  for(const b of all("nav button"))b.setAttribute("aria-current",String(b===tab));
  $("#layout").className="grid "+key;
  $("#layout").hidden=!["home","calendar","articles"].includes(key);
  if(page!=="calendar")selected="";
  drawCalendar();
  filter();
  if(changed)window.scrollTo(0,0);
}
for(const b of all("[data-go]"))b.onclick=()=>{
  $("#only").checked=b.dataset.metric==="需复核";
  if(b.dataset.go==="articles"){$("#search").value="";$("#filter").selectedIndex=0;}
  show(b.dataset.go);
};
$("#filter").onchange=$("#only").onchange=$("#search").oninput=filter;
for(const [name,step] of [["prev",-1],["next",1]])$("#"+name).onclick=()=>{
  month.setMonth(month.getMonth()+step);selected="";drawCalendar();filter();
};
$("#today").onclick=()=>{month=new Date(date.getFullYear(),date.getMonth(),1);selected=today;show("calendar");};
$("#clear-date").onclick=()=>{selected="";show("calendar");};
$("#refresh").onclick=()=>location.reload();
const modal=$("#detail"),frame=$("iframe");
function preview(){frame.src="/preview/"+encodeURIComponent(current)+"/"+$("#theme").value;}
$("#theme").onchange=preview;
for(const b of all("[data-open]"))b.onclick=()=>{
  current=b.dataset.open;
  for(const p of all("[data-info]")){
    p.hidden=p.dataset.info!==current;
    if(!p.hidden)$("#preview").hidden=p.dataset.local!=="true";
  }
  $("#theme").value="paper-letter";
  if(!$("#preview").hidden)preview();
  modal.showModal();
};
modal.onclose=()=>frame.removeAttribute("src");
for(const b of all("[data-image]"))b.onclick=()=>{
  $("#photo img").src=b.dataset.image;
  $("#photo").showModal();
};
for(const b of all("[data-close]"))b.onclick=()=>b.closest("dialog").close();
for(const d of all("dialog"))d.onclick=e=>{if(e.target===d)d.close();};
show("home");

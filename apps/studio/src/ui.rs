use super::catalog::{Catalog, Entry};
use leptos::prelude::*;

fn icon(name: &str) -> impl IntoView + use<> {
    let path = match name {
        "home" => "M3 3H11V11H3ZM15 3H21V11H15ZM3 15H11V21H3ZM15 15H21V21H15Z",
        "articles" => "M5 3H15L20 8V21H5ZM14 3V9H20M8 13H16M8 17H13",
        "calendar" => "M4 5H20V21H4ZM8 3V7M16 3V7M4 10H20M8 14H9M12 14H13M16 14H17M8 17H9M12 17H13",
        "checks" => "M9 5H5V21H19V5H15M9 3H15V7H9ZM8 14L11 17L16 11",
        "media" => "M3 4H21V20H3ZM3 17L9 11L15 17L18 14L21 17M15 9a1.5 1.5 0 1 0 .01 0",
        "channels" => "M12 3L22 8L12 13L2 8ZM2 12L12 17L22 12M2 16L12 21L22 16",
        "refresh" => "M20 4V10H14M20 10A8 8 0 1 0 19 17",
        "search" => "M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10M15 15L21 21",
        "clock" => "M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12M12 7V12L15 14",
        "prev" => "M15 6L9 12L15 18",
        "close" => "M6 6L18 18M18 6L6 18",
        "arrow" => "M3 12H21M15 6L21 12L15 18",
        "desktop" => "M3 4H21V17H3ZM8 21H16M12 17V21",
        _ => "M9 6L15 12L9 18",
    };
    view! {<svg class="icon" aria-hidden="true" viewBox="0 0 24 24"><path d=path/></svg>}
}
fn cover(r: &Entry) -> impl IntoView + use<> {
    let src = r.cover.map(|n| format!("/asset/{}/{n}", r.id));
    view! {<span class="cover">{src.map(|url|view!{<img src=url alt=""/>})}</span>}
}
fn line(r: &Entry) -> impl IntoView + use<> {
    let at = r.at.clone();
    let short = if at.is_empty() {
        "未排期".to_owned()
    } else {
        format!("{} 月 {} 日  {}", &at[5..7], &at[8..10], &at[11..])
    };
    view! {
        <button class="story" data-open=r.id.clone() data-at=at data-state=r.state data-query=format!("{} {} {} {}",r.title,r.id,r.author,r.brand)>
        {cover(r)}
        <span class="story-copy"><strong>{r.title.clone()}</strong><small>{r.id.clone()}" · "{r.author.clone()}</small><small class="booking">{r.booking}" · "{r.check.clone()}</small></span>
        <span class="slot">{short}</span><span class="badge">{r.state}</span>{icon("next")}
        </button>
    }
}
fn panel(r: &Entry) -> impl IntoView + use<> {
    let source = r.source.clone();
    let schedule = if r.at.is_empty() {
        "未排期".to_string()
    } else {
        r.at.clone()
    };
    view! {
        <section hidden data-info=r.id.clone() data-local=r.local.to_string()>
          <small>{r.brand.clone()}" / "{r.id.clone()}</small><h2>{r.title.clone()}</h2>
          <dl><dt>"作者"</dt><dd>{r.author.clone()}</dd><dt>"计划发表"</dt><dd>{schedule}</dd>
          <dt>"计划通知"</dt><dd>{r.audience.clone()}</dd>
          <dt>"微信首页"</dt><dd class="booking">{r.booking}</dd><dt>"素材"</dt><dd>{r.count}" 张（含封面）"</dd>
          <dt>"渠道输出"</dt><dd>{r.channels.clone()}</dd>
          <dt>"验收进度"</dt><dd>{r.check.clone()}" · 已检查 "{r.attempts}" 次"</dd>
          <dt>"最近报告"</dt><dd>{if r.checked.is_empty(){"暂无".to_owned()}else{r.checked.clone()}}</dd><dt>"下次检查"</dt><dd>{r.next.clone()}</dd>
          <dt>"送达记录"</dt><dd>{r.delivery.clone()}</dd></dl>
          {(!source.is_empty()).then(||view!{<a href=source target="_blank" rel="noopener noreferrer">"打开原文链接 ↗"</a>})}
          <p class="note">"预览来自本地工作空间。实际预约和送达情况请以微信记录为准。"</p>
        </section>
    }
}
fn calendar() -> impl IntoView + use<> {
    view! {<section class="surface month"><div class="row"><h2>"发布日历"</h2><button class="today" id="today">"今天"</button></div>
    <div class="monthnav"><button aria-label="上个月" id="prev">{icon("prev")}</button><strong id="month"></strong><button aria-label="下个月" id="next">{icon("next")}</button></div>
    <div class="week">{["一","二","三","四","五","六","日"].into_iter().map(|d|view!{<span>{d}</span>}).collect_view()}</div>
    <div id="days"></div><div class="legend"><i></i>"有排期"<span>"北京时间"</span></div></section>}
}
fn dashboard(data: Catalog, editing: bool) -> impl IntoView + use<> {
    let rows = &data.rows;
    let now = &data.now;
    let scheduled = rows
        .iter()
        .filter(|r| r.at.as_str() > now.as_str())
        .collect::<Vec<_>>();
    let next = scheduled.first();
    let checks = rows.iter().filter(|r| !r.next.is_empty()).count();
    let flagged = rows.iter().filter(|r| r.review).count();
    let mut brands = rows.iter().map(|r| r.brand.as_str()).collect::<Vec<_>>();
    brands.sort();
    brands.dedup();
    let brand = match brands.as_slice() {
        [b] if !b.is_empty() => b.to_string(),
        _ => "本地工作空间".to_owned(),
    };
    let nav = [
        ("home", "今日概览"),
        ("articles", "文章库"),
        ("calendar", "发布日历"),
        ("checks", "验收中心"),
        ("media", "素材库"),
        ("channels", "渠道状态"),
    ];
    let items = rows.iter().map(line).collect_view();
    let details = rows.iter().map(panel).collect_view();
    let feature=next.map(|r|view!{
        <section class="surface feature">
          {cover(r)}
          <div class="feature-body">
          <div class="eyebrow">{icon("clock")}"下一篇 · "{if r.at[..10]==now[..10]{"今天".to_string()}else{r.at[5..10].to_string()}}" "{r.at[11..].to_string()}</div>
          <h2>{r.title.clone()}</h2>
          <p>{r.brand.clone()}"　/　"{r.author.clone()}</p>
          <button class="primary" data-open=r.id.clone()>"查看详情"{icon("arrow")}</button>
          </div>
        </section>
    });
    view! {
     <aside>
       <div class="logo"><svg viewBox="0 0 36 36" aria-hidden="true"><path fill="#ff873c" d="M2 5L17 11V33L2 27Z"/><path fill="#fff" d="M20 11L34 5V27L20 33Z"/><path fill="#ffbd78" d="M11 2L24 5L18 8Z"/></svg><span>"MotePress"<small>"STUDIO"</small></span></div>
       <nav>{nav.into_iter().map(|(key,name)|view!{<button data-go=key>{icon(key)}{name}</button>}).collect_view()}</nav>
       <footer>{icon("desktop")}<div>"本机工作空间"<small>"v"{env!("CARGO_PKG_VERSION")}{if editing{" · 隔离创作"}else{" · 只读模式"}}</small></div></footer>
     </aside>
     <main data-now=now.clone()>
       <header><div class="workspace"><b>"M"</b>{brand}</div><div class="tools">{editing.then(||view!{<a class="compose" href="/editor">"创作室"</a>})}<span id="date"></span><button id="refresh" title="重新读取本地数据" aria-label="刷新">{icon("refresh")}</button></div></header>
       <div class="wrap">
       <div class="heading"><h1 id="title">"今日概览"</h1><span class="stamp">"只读更新 · "{now[11..].to_string()}</span></div>
       {(data.invalid>0).then(||view!{<p class="warn">{data.invalid}" 条本地记录无法读取，请核对文件格式或权限。"</p>})}
       <section class="metrics surface" data-pages="home">
       {[(rows.len(),"文章总数","articles"),(scheduled.len(),"待发表","calendar"),(checks,"待验收","checks"),(flagged,"需复核","checks")].into_iter().map(|(count,label,go)|view!{
          <button data-go=go data-metric=label><span>{icon(go)}{label}</span><strong>{count}</strong></button>
       }).collect_view()}
       </section>
       <div class="grid" id="layout">
       <div class="left">
       <div data-pages="home">{feature}</div>
       <section class="surface list" data-pages="home articles calendar">
         <div class="row"><h2 id="list-heading">"最近排期"</h2><button data-go="articles" data-pages="home" class="link">"全部文章"{icon("next")}</button>
         <button id="clear-date" class="link" hidden>"清除日期"</button></div>
         <div class="search" data-pages="articles">{icon("search")}<input type="search" id="search" placeholder="搜索标题、编号或作者" aria-label="搜索文章"/>
         <select id="filter" aria-label="文章状态">{["全部状态","已排期","未排期","待核实","已核对公开页"].into_iter().map(|s|view!{<option>{s}</option>}).collect_view()}</select></div>
         <div id="stories">{items}</div><p class="empty" id="empty" hidden>"暂无匹配的文章"</p>
       </section>
       </div>
       <div class="right" data-pages="home calendar">
        {calendar()}
        <section class="surface tasks" data-pages="home"><div class="row"><h2>"今日验收"</h2><button data-go="checks" aria-label="全部验收">{icon("next")}</button></div>
         {rows.iter().filter(|r|r.next.starts_with(&now[..10])).map(|r|view!{<button data-open=r.id.clone() class="task"><b>{r.next[11..].to_string()}</b><span>{r.title.clone()}<small>{r.check.clone()}</small></span></button>}).collect_view()}
         {(!rows.iter().any(|r|r.next.starts_with(&now[..10]))).then(||view!{<p class="empty">"今天没有待验收任务"</p>})}
        </section>
       </div>
       </div>
       <section data-pages="checks" class="surface records">
        <div class="row"><h2>"发布后检查"</h2><label><input id="only" type="checkbox"/>" 只看需复核"</label></div>
        {rows.iter().map(|r|view!{<button class="record" data-review=r.review.to_string() data-open=r.id.clone()>
          <span>{r.title.clone()}<small>{r.id.clone()}" · 已检查 "{r.attempts}" 次"</small><small class="booking">{r.at.clone()}" "{r.booking}</small></span>
          <span>{r.check.clone()}<small>{r.next.clone()}</small></span><span>{r.delivery.clone()}</span>{icon("next")}</button>}).collect_view()}
        <p class="empty" id="no-checks" hidden>"没有符合条件的记录"</p>
       </section>
       <section data-pages="channels" class="surface records">
         <div class="row"><h2>"本地渠道版本"</h2></div>
         <p class="note">"微信预览、GitHub 教程和 Zola 页面共用一个本地版本。文件校验通过后显示版本号，线上发布情况请分别核实。"</p>
         {rows.iter().map(|r|view!{<button class="record" data-open=r.id.clone()><span>{r.title.clone()}<small>{r.id.clone()}</small></span><span>{r.channels.clone()}</span><span>{r.state}</span>{icon("next")}</button>}).collect_view()}
       </section>
       <section data-pages="media" class="gallery">
       {rows.iter().flat_map(|r|(0..r.count).map(move|n|view!{<button data-image=format!("/asset/{}/{n}",r.id)><img loading="lazy" src=format!("/asset/{}/{n}",r.id) alt=r.id.clone()/><span>{r.id.clone()}" · "{if r.cover==Some(n){"封面".to_string()}else{format!("素材 {}",n+1)}}</span></button>})).collect_view()}
       </section>
       <p class="note bottom">"每 15 秒读取本地排期与验收报告。微信首页仅核对当前可见的标题、时间和通知，未显示不代表取消。所有时间均为北京时间。"</p>
       </div>
     </main>
     <dialog id="detail" aria-label="文章详情"><div class="dialogbar"><strong>"文章详情"</strong><button aria-label="关闭" data-close="">{icon("close")}</button></div>
      <div class="split"><div class="info">{details}</div>
      <div id="preview"><select aria-label="切换预览模板" id="theme">
       { [("paper-letter","纸上来信"),("blue-lab","蓝色实验室"),("terminal-night","终端之夜"),("jade-minimal","青玉简约"),("comic-story","漫画故事")].into_iter().map(|(v,l)|view!{<option value=v>{l}</option>}).collect_view() }
      </select><iframe title="本地排版预览" sandbox=""></iframe></div></div>
     </dialog>
     <dialog id="photo" aria-label="素材预览"><button aria-label="关闭图片" data-close="">{icon("close")}</button><img alt="素材大图"/></dialog>
    }
}
pub fn page(data: Catalog, editing: bool) -> String {
    let owner = Owner::new();
    let html = owner.with(|| dashboard(data, editing).to_html());
    format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>MotePress Studio</title><link rel="stylesheet" href="/studio.css"><script defer src="/studio.js"></script></head><body>{html}</body></html>"#
    )
}

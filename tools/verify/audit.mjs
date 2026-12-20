// Isolated Chrome context. Never attach to a profile, submit forms, or click links.
import { chromium } from "playwright-core";
import { createHash } from "node:crypto";
import { realpathSync } from "node:fs";
import { pathToFileURL } from "node:url";
const digest = s => createHash("sha256").update(s).digest("hex");
const normalize = s => s.replace(/\s+/g, " ").trim();
const hosts = new Set(["mp.weixin.qq.com", "mmbiz.qpic.cn", "mmbiz.qlogo.cn", "res.wx.qq.com", "wx.qlogo.cn"]);
export async function audit(t, fixture) {
  const browser = await chromium.launch({channel:"chrome",headless:true});
  try {
    const ctx = await browser.newContext({serviceWorkers:"block", acceptDownloads:false,
      viewport:{width:390,height:844}, isMobile:true, deviceScaleFactor:1});
    await ctx.route("**/*", route => {
      const r=route.request(), u=new URL(r.url());
      if(fixture) return fixture(route);
      if(r.method()!=="GET" || u.protocol!=="https:" || u.port || !hosts.has(u.hostname) ||
         !["document","image","stylesheet","script","font"].includes(r.resourceType()) ||
         (r.isNavigationRequest() && r.url()!==t.url)) return route.abort();
      return route.continue();
    });
    await ctx.routeWebSocket("**/*", socket => socket.close());
    const page=await ctx.newPage();
    page.setDefaultTimeout(6000);
    const response=await page.goto(t.url,{waitUntil:"domcontentloaded",timeout:20000});
    if(!response?.ok() || page.url()!==t.url) return {ok:false,error:"链接或重定向异常"};
    await page.locator("#js_content").waitFor({state:"visible"});
    for(const img of await page.locator("#js_content img").all()){
      await img.scrollIntoViewIfNeeded({timeout:1200}).catch(()=>{});
      await page.waitForTimeout(180);
    }
    await page.evaluate(()=>window.scrollTo(0,0));
    const actual=await page.evaluate(()=>{
      const root=document.querySelector("#js_content");
      const txt=s=>document.querySelector(s)?.innerText||"";
      const images=[...root.querySelectorAll("img")];
      for(const img of images){
        img.loading="eager";
        if(img.dataset.src && !img.currentSrc) img.src=img.dataset.src;
      }
      return {title:txt("#activity-name"),brand:txt("#js_name"),body:root.textContent,
        images:images.length,links:[...root.querySelectorAll("a[href]")].map(a=>a.getAttribute("href")),
        source:document.querySelector("#js_view_source")?.getAttribute("href")||""};
    });
    if(normalize(actual.title)!==normalize(t.title)||normalize(actual.brand)!==normalize(t.brand))
      return {ok:false,error:"账号或标题不符"};
    const links=actual.links.map(digest);
    let missing=0;
    for(const hash of t.links||[]){
      const i=links.indexOf(hash);
      if(i<0) missing++; else links.splice(i,1);
    }
    const text=digest(actual.body.replace(/\s+/g,""))===t.hash;
    const images=actual.images===t.images;
    let source=t.source ? actual.source===t.source : null;
    const allowed=t.source && t.sourceOrigin && new URL(t.source).origin===t.sourceOrigin &&
      /^https:\/\/[^/?#@]+\//.test(t.source) && !/[?#]/.test(t.source);
    let reachable=null;
    const views=[];
    for(const width of t.mobile?[360,390,430]:[390]){
      for(const scheme of t.dark&&t.mobile?["light","dark"]:["light"]){
        await page.setViewportSize({width,height:844});
        await page.emulateMedia({colorScheme:scheme,reducedMotion:"reduce"});
        const metrics=await page.evaluate(async()=>{
          const root=document.querySelector("#js_content");
          await Promise.race([Promise.allSettled([...root.querySelectorAll("img")].map(i=>i.decode())),
            new Promise(r=>setTimeout(r,2000))]);
          const broken=[...root.querySelectorAll("img")].filter(i=>!i.naturalWidth||!i.getClientRects().length).length;
          const overflow=document.documentElement.scrollWidth>innerWidth+1 ||
            [...root.querySelectorAll("img,p,pre,table,section")].some(e=>e.getBoundingClientRect().right>innerWidth+1);
          const lum=c=>{
            const rgb=c.match(/^rgb\((\d+), (\d+), (\d+)\)$/);
            if(!rgb) return null;
            const [r,g,b]=rgb.slice(1).map(n=>n/255).map(n=>n<=0.04045?n/12.92:((n+0.055)/1.055)**2.4);
            return .2126*r+.7152*g+.0722*b;
          };
          let lowContrast=0, unknownContrast=0;
          for(const el of root.querySelectorAll("strong,b,em,a")){
            const fg=lum(getComputedStyle(el).color);
            let bg=null;
            for(let e=el;e&&bg===null;e=e.parentElement) bg=lum(getComputedStyle(e).backgroundColor);
            if(bg===null||fg===null) unknownContrast++;
            else if((Math.max(fg,bg)+.05)/(Math.min(fg,bg)+.05)<4.5) lowContrast++;
          }
          return {broken,overflow,lowContrast,unknownContrast};
        });
        const file=t.mobile?width+"-"+scheme+".png":null;
        if(file) await page.screenshot({path:file,fullPage:true,animations:"disabled"});
        views.push({width,scheme,file,...metrics});
      }
    }
    // Observe the dynamic entry in the isolated context. Block navigation
    // during the click, then fetch only the exact approved target with no cookies.
    if(allowed && !actual.source && text && images){
      const entry=page.locator("#js_view_source");
      if(await entry.count()===1 && normalize(await entry.innerText())==="阅读原文"){
        let observed=false;
        await ctx.route("**/*",route=>{
          const r=route.request();
          if(r.method()==="GET" && r.isNavigationRequest() && r.url()===t.source) observed=true;
          return r.isNavigationRequest()?route.abort():route.fallback();
        });
        await entry.click({timeout:2000}).catch(()=>{});
        const prompt=page.getByText("即将打开第三方页面",{exact:true}).filter({visible:true});
        if(await prompt.waitFor({timeout:1200}).then(()=>true,()=>false)){
          const confirm=prompt.locator("xpath=..").getByText("允许",{exact:true}).filter({visible:true});
          if(await confirm.count()===1) await confirm.click({timeout:2000}).catch(()=>{});
        }
        await new Promise(r=>setTimeout(r,2200));
        source=observed;
      }
    }
    if(allowed && source){
      const dest=await browser.newContext({javaScriptEnabled:false,serviceWorkers:"block"});
      try{
        if(fixture){
          await dest.route("**/*",fixture);
          const tab=await dest.newPage();
          reachable=await tab.goto(t.source,{timeout:5000}).then(r=>!!r?.ok()&&tab.url()===t.source,()=>false);
        }else{
          reachable=await dest.request.get(t.source,{timeout:10000,maxRedirects:0})
            .then(r=>r.ok()&&r.url()===t.source,()=>false);
        }
      }finally{await dest.close();}
    }
    const ok=text && images && t.links!==null && !missing && !links.length &&
      (!t.source || (source && reachable)) && views.every(v=>!v.broken&&!v.overflow&&!v.lowContrast&&!v.unknownContrast);
    return {ok:!!ok,identity:true,text,images,source,reachable,missing:t.links?missing:null,
      extra:t.links?links.length:null,views};
  } finally {await browser.close();}
}
if(process.argv[1] && import.meta.url===pathToFileURL(realpathSync(process.argv[1])).href){
  const timer=setTimeout(()=>process.exit(1),90000);
  try {
    let input="";
    for await(const chunk of process.stdin.setEncoding("utf8"))input+=chunk;
    console.log(JSON.stringify(await audit(JSON.parse(input))));
  } catch {console.log(JSON.stringify({ok:false,error:"页面加载异常或需人工验证"}));}
  finally {clearTimeout(timer);}
}

// Standalone smoke test. Run in a temporary directory with Playwright installed.
import {chromium} from "playwright";
import assert from "node:assert/strict";
import {pathToFileURL} from "node:url";
import path from "node:path";
const dir=path.resolve("extensions/wechat");
const {mount}=await import(pathToFileURL(path.join(dir,"helper.mjs")));
const browser=await chromium.launchPersistentContext("",{channel:"chromium",headless:true,args:["--disable-extensions-except="+dir,"--load-extension="+dir]});
try {
  const page=await browser.newPage();
  await page.goto("chrome://extensions/");
  await page.getByText("MotePress · 微信草稿助手",{exact:true}).first().waitFor({timeout:6000});
  const task={schema:1,brand:"示例",id:"AI-001",author:"甲",title:"练习",original:true,allow_reprint:true,collection:"实验",creation_source:"ai"};
  await page.route("**/*",route=>route.fulfill({contentType:"text/html; charset=utf-8",body:`
    <input id="title" value="练习"><span class="acount_box-nickname">示例</span>
    <button>保存为草稿</button><button>发表</button><button>群发</button>
    <div><span>原创</span><span>未声明</span></div>
    <div><span>合集</span><span>未添加</span></div>
    <div><span>创作来源</span><span>未添加</span></div>
    <div role="dialog">原创 合集 创作来源<input placeholder="作者">
    <label><input type="checkbox">允许所有账号快捷转载</label>
    <label><input type="radio">含AI生成内容</label>
    <label><input type="checkbox">实验</label></div>
    <script>document.querySelectorAll('button').forEach(b=>b.onclick=()=>document.body.dataset.unsafe=1)</script>`}));
  await page.goto("https://mp.weixin.qq.com/cgi-bin/appmsg");
  assert.match(await page.evaluate(mount,{...task,title:"另一稿"}),/停止/);
  assert.match(await page.evaluate(mount,{...task,brand:"其他"}),/停止/);
  // Expose only the synthetic fixture's shadow tree for browser assertions.
  await page.evaluate(()=>{const attach=Element.prototype.attachShadow;Element.prototype.attachShadow=function(){return attach.call(this,{mode:"open"})}});
  assert.match(await page.evaluate(mount,task),/已打开/);
  assert.match(await page.evaluate(mount,task),/已打开/);
  for(const name of ["填写作者","快捷转载","含AI生成内容","选 实验","选 实验","重新检查"])
    await page.getByRole("button",{name,exact:true}).click({timeout:3000});
  assert.equal(await page.getByPlaceholder("作者").inputValue(),"甲");
  assert.equal(await page.locator("input:checked").count(),3);
  await page.locator("#title").fill("已切换");
  await page.getByRole("button",{name:"重新检查"}).click();
  assert.match(await page.locator("aside p").last().evaluate(p=>p.previousElementSibling.parentNode.textContent),/停止操作/);
  assert.equal(await page.locator("body").getAttribute("data-unsafe"),null);
  console.log("MV3 loaded; synthetic editor, identity guards and choices OK");
}finally{await browser.close()}

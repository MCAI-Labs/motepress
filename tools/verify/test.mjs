import { audit } from "./audit.mjs";
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { mkdtemp, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
const hash=s=>createHash("sha256").update(s).digest("hex");
const dir=await mkdtemp(join(tmpdir(),"motepress-audit-"));
const start=process.cwd();
try{
  process.chdir(dir);
  const task={title:"模拟标题",brand:"测试账号",url:"https://mp.weixin.qq.com/s/mock",
    hash:hash("模拟正文"),images:1,source:"",links:[hash("https://example.org/")],mobile:true,dark:true};
  const fixture=route=>route.fulfill({contentType:"text/html; charset=utf-8",body:`
    <meta name="viewport" content="width=device-width"><style>
    body{background:white;color:black}a{color:inherit}
    @media(prefers-color-scheme:dark){body{background:black;color:white}}
    </style><h1 id="activity-name">模拟标题</h1><div id="js_name">测试账号</div>
    <article id="js_content"><strong>模拟</strong><a href="https://example.org/">正文</a>
    <img src="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='10' height='10'/%3E"></article>`});
  const r=await audit(task,fixture);
  assert.equal(r.ok,true,JSON.stringify(r));
  assert.equal(r.views.length,6);
  for(const v of r.views) assert.ok((await stat(v.file)).size>100);
  const bad=await audit({...task,hash:"wrong",images:0,links:[hash("absent")],mobile:false},fixture);
  assert.equal(bad.text,false);
  assert.equal(bad.images,false);
  assert.equal(bad.missing,1);
  assert.equal(bad.extra,1);
  assert.equal(bad.ok,false);
  const source="https://example.org/story/";
  const dynamic=target=>route=>{
    if(route.request().url()===source) return route.fulfill({status:200,body:"Story"});
    assert.equal(route.request().url(),task.url);
    return route.fulfill({contentType:"text/html; charset=utf-8",body:`
      <style>body{background:white;color:black}</style>
      <h1 id="activity-name">模拟标题</h1><div id="js_name">测试账号</div>
      <article id="js_content">模拟正文</article>
      <a id="js_view_source" onclick="document.querySelector('section').hidden=false">阅读原文</a>
      <section hidden><div>即将打开第三方页面</div><button onclick="location.href='${target}'">允许</button></section>`});
  };
  const probe={...task,source,sourceOrigin:"https://example.org",images:0,links:[],mobile:false};
  assert.equal((await audit(probe,dynamic(source))).ok,true);
  assert.equal((await audit(probe,dynamic(source+"other/"))).source,false);
  assert.equal((await audit({...probe,sourceOrigin:"https://other.example"},dynamic(source))).reachable,null);
  console.log("Mobile readback verified offline");
}finally{process.chdir(start);await rm(dir,{recursive:true,force:true});}

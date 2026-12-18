import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { validate } from "../../extensions/wechat/helper.mjs";

const task = {schema:1, brand:"测试",id:"WX-1",title:"试稿",author:"甲",collection:"连载",original:true,allow_reprint:true,creation_source:"ai"};
test("accept only editorial metadata",()=>{
  assert.equal(validate(task),task);
  for (const invalid of [{original:false},{collection:"发表"},{creation_source:"other"},{brand:""},{extra:"x"},{schema:2}])
    assert.throws(()=>validate({...task,...invalid}));
});
test("no persistent host access or background scripts",()=>{
  const manifest=JSON.parse(readFileSync(new URL("../../extensions/wechat/manifest.json",import.meta.url)));
  assert.deepEqual(manifest.permissions,["activeTab","scripting"]);
  for(const k of ["host_permissions","content_scripts","background","externally_connectable"]) assert.equal(manifest[k],undefined);
});

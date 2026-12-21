"""One approved generation to a fresh review branch. Never push main or publish."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def check(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def encoded(obj):
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode()


def read(root, rel):
    path = root/rel
    check(path.resolve(strict=True) == path and root in path.parents and path.is_file(), "路径异常")
    check(path.stat().st_size <= 16*1024*1024, "单个文件过大")
    return path.read_bytes()


def snapshot(root, article, slug, channel, repo):
    check(all(re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_-]*', v) for v in [article,slug]), "编号异常")
    base = f"exports/{article}/channels/{slug}"
    head = json.loads(read(root,base+"/HEAD.json"))
    index = head['current'][channel]
    folder = f"{base}/{channel}-{sha(encoded(index))}/"
    result = {}
    for path, digest in index.items():
        parts = path.split('/')
        check(all(re.fullmatch(r'[\w][\w.-]*', p) for p in parts), "不支持该文件路径")
        if channel == 'github':
            check(parts[0] == repo and len(parts)>2, "仓库不匹配")
            rel = '/'.join(parts[1:])
        else:
            check(channel=='zola' and parts[0] in ('content','static'), "站点路径异常")
            rel = path
        check(Path(rel).suffix.lower() in ('.md','.png','.jpg','.jpeg','.webp'), "不支持的文件类型")
        data = read(root,folder+path)
        check(sha(data)==digest, "导出文件有改动，请重新生成")
        result[rel]=data
    check(result and any(p.endswith('.md') for p in result), "没有正文")
    return head['generation'],result


def invoke(folder, *args):
    env={k:v for k,v in os.environ.items() if not k.startswith(('GIT_', 'GH_REPO','GH_HOST'))}
    env.update(GIT_TERMINAL_PROMPT='0',GIT_CONFIG_NOSYSTEM='1',GIT_CONFIG_GLOBAL=os.devnull,
               GH_PROMPT_DISABLED='1',GH_HOST='github.com')
    if args[0]=='git':
        args=('git','-c','core.hooksPath='+os.devnull,'-c','credential.helper=!gh auth git-credential',*args[1:])
    result=subprocess.run(args,cwd=folder,env=env,capture_output=True,stdin=subprocess.DEVNULL,timeout=120)
    check(result.returncode==0, "命令未确认成功，请检查工具、网络、权限和目标分支，再重新核对")
    return result.stdout.decode(errors='replace').strip()


def review(url, files, slug, generation, channel, approval='', run=invoke):
    with tempfile.TemporaryDirectory() as tmp:
        work=Path(tmp).resolve()/'repo'
        run(tmp,'git','clone','-q','--depth=1','--single-branch','-b','main','--',url,str(work))
        def git(*args):
            return run(work,'git',*args)
        base=git('rev-parse','HEAD')
        for rel,data in files.items():
            path=work/rel
            check(path.resolve()==path and work in path.parents and not path.is_symlink(),"目标存在链接")
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_bytes(data)
        git('add','-f','--',*files)
        diff=git('diff','--cached','--no-ext-diff','--no-textconv','--stat','--patch')
        check(diff,"远端内容一致，无需提交")
        tree=git('write-tree')
        stamp=sha(encoded([url,base,tree,channel,generation,slug]))
        branch=f"motepress/{slug}-{stamp[:12]}"
        title=f"Update {channel} article {slug} (generation {generation})"
        if not approval:
            check(len(diff)<500000,"差异过长，请在本地审阅")
            return f"{url}\nmain @ {base} → {branch}\n{title}\n{diff}",stamp
        check(approval==stamp,"远端或本地版本变化，请重新审阅")
        git('-c','user.name=MotePress','-c','user.email=motepress@users.noreply.github.com','commit','-qm',title)
        commit=git('rev-parse','HEAD')
        ref="refs/heads/"+branch
        check(not git("ls-remote","origin",ref), "分支已存在，请先检查远端记录")
        git('push',f'--force-with-lease={ref}:','origin','HEAD:'+ref)
        check(git('ls-remote','origin',ref).split()[0]==commit,"远端待核验，请勿重复提交")
        return f"{branch}\n{commit}\n已核对远端，请等待 CI。",''


def build(root, files, article):
    base=root/'site-previews'
    check(base.resolve()==base,"预览路径异常")
    base.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=base) as tmp:
        site=Path(tmp)
        (site/'config.toml').write_text('base_url = "https://example.invalid"\n',encoding='utf8')
        (site/'templates').mkdir()
        (site/'templates/page.html').write_text('<!doctype html><meta charset="utf-8"><title>{{ page.title }}</title><article>{{ page.content | safe }}</article>',encoding='utf8')
        for rel,data in files.items():
            path=site/rel
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_bytes(data)
        invoke(site,'zola','build')
        pages=[p for p in (site/'public').rglob('*.html') if b'<article>' in p.read_bytes()]
        check(len(pages)==1,"站点稿未生成")
        page=pages[0]
        media=Path(os.path.relpath(site/'public/media',page.parent)).as_posix()
        page.write_text(page.read_text(encoding='utf8').replace('src="/media/',f'src="{media}/'),encoding='utf8')
        dest=base/(article+'-'+site.name)
        (site/'public').rename(dest)
        return str(dest/pages[0].relative_to(site/'public'))


def tracking(root,target,commit,run=invoke):
    def query(*args):
        for attempt in range(2):
            try:
                return json.loads(run(root,'gh',*args))
            except (ValueError,subprocess.TimeoutExpired):
                if attempt:
                    raise
    runs=query('run','list','-R',target,'--commit',commit,'--json','name,status,conclusion,headSha,url')
    lines=[f"{r['name']} · {r['conclusion'] or r['status']}  {r['url']}" for r in runs if r['headSha']==commit]
    if not lines:
        lines.append("该提交没有工作流记录")
    try:
        jobs=query('api',f'repos/{target}/deployments?sha={commit}')
        job=next((d for d in jobs if d['sha']==commit),None)
        if job:
            statuses=query('api',f"repos/{target}/deployments/{int(job['id'])}/statuses")
            state=statuses[0]['state'] if statuses else '待确认'
            lines.append(f"部署 · {job['environment']} · {state}")
        else:
            lines.append("该提交没有部署记录")
    except (ValueError,KeyError,subprocess.TimeoutExpired):
        lines.append("部署状态未确认")
    return '\n'.join(lines)


def main(root,article,slug,channel,target,action,approval):
    root=Path(root).resolve(strict=True)
    check(re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_-]*',article),"请检查文章编号")
    if action=="report":
        lines=[]
        for name in ("github","zola"):
            try:
                cfg=json.loads(read(root,f'channels/{article}.json'))
                gen,files=snapshot(root,article,slug,name,cfg["repo"])
                lines.append(f"{name} · 本地版本 {gen} · {len(files)} 个文件校验通过")
            except (KeyError,ValueError,OSError):
                lines.append(name+" · 导出缺失或已变化，请重新比较")
        for name in ("github","zola"):
            log=root/f"exports/{article}/last-{name}.json"
            if log.is_file():
                data=json.loads(read(root,str(log.relative_to(root))))
                if data['slug']==slug:
                    lines.append(f"{name} · {data['target']} · 历史查询 · {data['commit']}\n{data['result']}")
        return '\n'.join(lines),''
    check(re.fullmatch(r'[\w][\w-]*/[\w][\w.-]*',target,re.ASCII),"请输入组织名/仓库名")
    owner,repo=target.split('/')
    generation,files=snapshot(root,article,slug,channel,repo)
    url='https://github.com/'+target+'.git'
    if action=='build':
        check(channel=='zola',"请选择 Zola")
        return build(root,files,article),''
    if action=='status':
        check(re.fullmatch('[a-f0-9]{40}',approval),"请输入完整提交号")
        result=tracking(root,target,approval)
        base=root/'exports'/article
        check(base.resolve()==base,"渠道目录异常")
        with tempfile.NamedTemporaryFile(dir=base,delete=False) as f:
            f.write(encoded(dict(target=target,slug=slug,commit=approval,result=result)))
        os.replace(f.name,base/f'last-{channel}.json')
        return result,''
    check(action in ('review','submit') and (action=='review' or re.fullmatch('[a-f0-9]{64}',approval)),"请重新比较")
    return review(url,files,slug,generation,channel,approval if action=='submit' else '')


if __name__=='__main__':
    os.umask(0o077)
    try:
        print(json.dumps(main(*sys.argv[1:])))
    except Exception as exc:
        print(json.dumps([str(exc) if type(exc)==ValueError else '未完成，请检查本地版本、gh、git、Zola 和网络','']))
        sys.exit(1)

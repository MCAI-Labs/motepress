"""Offline upgrades. Never unload a job or execute a binary supplied by a workspace."""
from pathlib import Path
import argparse
import hashlib
import json
import os
import plistlib
import re
import shutil
import subprocess
import tempfile


def require(ok, msg):
    if not ok:
        raise ValueError(msg)


def digest(path):
    require(path.is_file() and not path.is_symlink(), "需要普通文件")
    h = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024*1024), b''):
            h.update(chunk)
    return h.hexdigest()


def fingerprint(path):
    require(path.resolve(strict=True) == path, "请使用真实绝对路径")
    if path.is_file():
        return digest(path)
    require(path.is_dir(), "组件目录无效")
    files = []
    for item in sorted(path.rglob('*')):
        require(not item.is_symlink(), "组件含链接")
        if not item.is_dir():
            files.append([str(item.relative_to(path)), digest(item), item.stat().st_mode & 0o111])
    require(files, "空组件")
    return hashlib.sha256(json.dumps(files, ensure_ascii=True).encode()).hexdigest()


def signature(path, identifier):
    subprocess.run(['/usr/bin/codesign', '--verify', '--strict', '--deep', str(path)],
                   check=True, timeout=45)
    data = subprocess.run(['/usr/bin/codesign', '-dv', '--verbose=4', str(path)],
                          check=True, capture_output=True, text=True, timeout=15).stderr.splitlines()
    require(any('runtime' in line for line in data) and 'Identifier='+identifier in data, "签名标识不符")
    team = next((v.split('=', 1)[1] for v in data if v.startswith('TeamIdentifier=')), '')
    if 'Signature=adhoc' in data:
        return 'adhoc'
    require(team and team != 'not set', "无法确认开发团队")
    return team


def inspect_bundle(path):
    require(path.name == 'MotePress.app', "请选择 MotePress.app")
    root = path / 'Contents'
    team = signature(path, 'org.mcai-labs.motepress.desktop')
    meta = plistlib.loads((root/'Info.plist').read_bytes())
    version = meta['CFBundleShortVersionString']
    require(meta['CFBundleIdentifier']=='org.mcai-labs.motepress.desktop' and re.fullmatch(r'0\.8\.\d+', version) and meta['CFBundleVersion'] == version
            and meta['CFBundleExecutable'] == 'motepress-desktop', "版本或启动项不匹配")
    require(signature(root/'MacOS/motepress','org.mcai-labs.motepress.cli') == team, "签名不一致")
    return version, team


def idle(path, component, run=subprocess.run, home=None):
    if component != 'desktop':
        base = path.parent
        if component == 'verify':
            plans = {p.name.removesuffix('.schedule.json') for p in (base/'schedules').glob('*.schedule.json')}
            jobs = {p.parent.name: p for p in (base/'verification').glob('*/job.json')}
            require(plans and plans == set(jobs), "验收清单不完整")
            for key, job in jobs.items():
                record = json.loads(job.read_bytes())
                plan = json.loads((base/'schedules'/(key+'.schedule.json')).read_bytes())
                require(plan['id'] == key and record['task'] == plan and record['done'] is True and record['attempts'] > 0,
                        "存在未完成或不匹配的验收任务")
    found = 0
    for plist in ((home or Path.home())/'Library/LaunchAgents').glob('org.mcai-labs.motepress.*.plist'):
        spec = plistlib.loads(plist.read_bytes())
        args = spec['ProgramArguments']
        exe = path if component == 'verify' else path/'Contents/MacOS/motepress-desktop'
        if Path(args[0]).resolve() != exe:
            continue
        require(component != "desktop", "目标是后台程序，请选择对应组件")
        label = spec['Label']
        require(plist.stem == label and label.startswith('org.mcai-labs.motepress.'), "任务身份不匹配")
        found += 1
        probe = run(['/bin/launchctl','print',f'gui/{os.getuid()}/{label}'],capture_output=True,timeout=10)
        require(probe.returncode == 113, "后台任务尚在加载或状态未知")
    require((found == 0) if component == "desktop" else (found > 0), "未识别对应后台任务")
    check = run(['/usr/sbin/lsof','-t'] + (['+D'] if path.is_dir() else []) + [str(path)],
                capture_output=True,timeout=45)
    require(check.returncode == 1 and not check.stdout and not check.stderr, "组件在用或占用状态未知")


def swap(source, target, expected, original, guard, validate):
    """Stage on the same volume. Old copy survives both commit and verification failure."""
    require(source != target and source not in target.parents and target not in source.parents,
            "源目录与安装目录必须独立")
    require(fingerprint(source) == expected and fingerprint(target) == original, "内容已变化")
    require(expected != original, "组件内容相同")
    guard()
    with tempfile.TemporaryDirectory(dir=target.parent, prefix='.mp-new-') as tmp:
        staged = Path(tmp)/target.name
        if source.is_dir():
            shutil.copytree(source, staged, symlinks=True)
        else:
            shutil.copy2(source, staged)
        require(fingerprint(staged) == expected, "暂存校验失败")
        validate(staged)
        guard()
        require(fingerprint(target) == original, "原组件已变化")
        vault = Path(tempfile.mkdtemp(dir=target.parent,prefix='.mp-rollback-'))
        backup = vault/target.name
        target.rename(backup)
        try:
            require(fingerprint(backup) == original, "备份异常")
            staged.rename(target)
            validate(target)
            require(fingerprint(target) == expected, "安装校验失败")
        except BaseException:
            if target.exists():
                target.rename(staged)
            backup.rename(target)
            require(fingerprint(target) == original, "回滚校验失败")
            vault.rmdir()
            raise
        return backup


def check_version(path, program, version=None):
    result = subprocess.run([str(path), "--version"], timeout=15,
                            capture_output=True, check=True, text=True)
    reported = result.stdout.strip()
    expected = program + " " + version if version is not None else None
    require(reported == expected if expected else re.fullmatch(
        re.escape(program) + r" [0-9]+\.[0-9]+\.[0-9]+", reported),
        "组件版本自检失败")


def automatic(directory,target,expected,guard=idle,inspect=inspect_bundle):
    """Consume only the pre-approved local candidate. Repeating the check is safe."""
    require(re.fullmatch(r'[a-f0-9]{64}',expected) and target.name=="MotePress.app","需要固定安装位置和预先授权的摘要")
    original=fingerprint(target)
    current,team=inspect(target)
    if original==expected:
        return "已是指定构建"
    source=directory/"MotePress.app"
    require(fingerprint(source)==expected,"更新包与授权摘要不符")
    version,publisher=inspect(source)
    require(publisher==team and int(version.split('.')[-1])>int(current.split('.')[-1]),"签名或版本不匹配")
    def verify(path):
        require(inspect(path)==(version,team),"更新后签名异常")
        check_version(path/"Contents/MacOS/motepress-desktop", "motepress-desktop", version)
    saved=swap(source,target,expected,original,lambda:guard(target,"desktop"),verify)
    return f"已更新 {version}，原件 {saved} SHA256 {original}"


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('component',choices=['desktop','official','verify','auto'])
    parser.add_argument('bundle',type=Path)
    parser.add_argument('target',type=Path)
    parser.add_argument('--apply',metavar='TRUSTED_SHA256')
    parser.add_argument('--rollback',action='store_true')
    parser.add_argument('--preflight',action='store_true',
                        help='Check whether the target is idle and safe to replace')
    args=parser.parse_args()
    require(not args.preflight or args.apply is None, "预检与安装请分开运行")
    if args.component=="auto":
        require(not args.preflight, "请选择要预检的组件")
        require(args.apply and not args.rollback,"自动更新需要 --apply，回滚请使用 desktop")
        print(automatic(args.bundle,args.target,args.apply))
        return
    cli=args.component=='verify'
    target=args.target
    require(target.name==('motepress' if cli else 'MotePress.app'), "目标组件名不符")
    if args.rollback:
        require(args.bundle.parent.name.startswith(".mp-rollback-") and args.bundle.parent.parent == target.parent, "请使用本组件的回滚目录")
    original=fingerprint(target)
    if cli and args.rollback:
        source=args.bundle
        require(source.name=='motepress' and source.parent.name.startswith('.mp-rollback-'),"请选择已备份的验收程序")
        team=signature(source,'org.mcai-labs.motepress.cli')
        version='backup'
    else:
        fingerprint(args.bundle)
        version,team=inspect_bundle(args.bundle)
        source=args.bundle/'Contents/MacOS/motepress' if cli else args.bundle
    expected=fingerprint(source)
    def verify(path):
        if cli:
            require(signature(path,'org.mcai-labs.motepress.cli')==team, "验收程序签名不一致")
        else:
            require(inspect_bundle(path)==(version,team),"安装身份不符")
    if cli:
        require(signature(target,'org.mcai-labs.motepress.cli')==team,"签名身份变化")
    else:
        previous, signer=inspect_bundle(target)
        require(signer==team, "签名身份变化")
        require(args.rollback or int(previous.split('.')[-1])<=int(version.split('.')[-1]),"降级需指定 --rollback")
    print(f"{args.component} {version} {team} SHA256 {expected}")
    if args.preflight:
        idle(target, args.component)
        print("配置和空闲状态核对通过")
    if args.apply is not None:
        require(args.apply==expected,"请核对独立来源的组件摘要")

        def verify_install(path):
            verify(path)
            if cli:
                check_version(path, "motepress", None if args.rollback else version)
            else:
                check_version(path/"Contents/MacOS/motepress-desktop", "motepress-desktop", version)
                check_version(path/"Contents/MacOS/motepress", "motepress", version)

        saved=swap(source,target,expected,original,lambda:idle(target,args.component),verify_install)
        print("已安装，保留原组件",saved,"SHA256",original)


if __name__=='__main__':
    os.umask(0o077)
    main()

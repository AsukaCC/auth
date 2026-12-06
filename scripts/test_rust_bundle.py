"""Exercise Rust offline packaging, installation, update and a real agent rollback."""
import hashlib
import http.cookiejar
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request


def run(*args, **kw):
    return subprocess.check_output(args, text=True, **kw).strip()


def verify(ctl, server_tag, agent_tag, legacy=None):
    repo = Path(__file__).resolve().parents[1]
    project = 'rust-bundle-test-' + secrets.token_hex(6)
    server, agent = [json.loads(run('docker', 'image', 'inspect', i))[0] for i in (server_tag, agent_tag)]
    version = server['Config']['Labels']['org.opencontainers.image.version']
    arch = server['Architecture']
    with tempfile.TemporaryDirectory(prefix=project) as tmp:
        tmp = Path(tmp)
        for name in ['README.md','compose.yaml','.env.docker.example','docs/rust-migration.md']:
            (tmp / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(repo / name, tmp / name)
        run(ctl, 'package', tmp, version, arch, server['Id'], agent['Id'])
        bundle, = (tmp / 'dist').glob('*.tar.gz')
        manifest = json.loads(next((tmp / 'dist').glob('*.json')).read_text())
        with bundle.open('rb') as f:
            assert manifest['format'] == 2 and manifest['sha256'] == hashlib.file_digest(f, 'sha256').hexdigest()
        with tarfile.open(bundle) as archive:
            assert all(Path(n).name not in ('.env','auth.db','master.key','authctl.sh') for n in archive.getnames())
            archive.extractall(tmp, filter='data')
        root = tmp / 'auth-center'
        password=secrets.token_urlsafe(24)
        with socket.socket() as s:
            s.bind(('127.0.0.1',0)); port=s.getsockname()[1]
        base=f'http://127.0.0.1:{port}'
        (root / '.env').write_text(f'AUTH_PORT={port}\nAUTH_PUBLIC_URL={base}\nAUTH_ADMIN_EMAIL=test@example.test\nAUTH_ADMIN_PASSWORD={password}\n')
        env=dict(os.environ,AUTH_PROJECT_NAME=project)
        opener=urllib.request.build_opener(urllib.request.ProxyHandler({}),urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        def api(path, body=None):
            request=urllib.request.Request(base+path,None if body is None else json.dumps(body).encode(),headers={'Content-Type':'application/json'})
            with opener.open(request,timeout=8) as r: return json.load(r)
        tag=project+':newer'
        assert not run('docker','image','ls','-q',tag)
        created=False
        try:
            if legacy:
                old=root/'fixture-old.json'
                old.write_text(json.dumps({'services':{'auth':{'image':legacy,'platform':'linux/amd64','ports':[f'127.0.0.1:{port}:8080'],'environment':{'AUTH_ADMIN_EMAIL':'test@example.test','AUTH_ADMIN_PASSWORD':password,'AUTH_ADDR':'0.0.0.0:8080','AUTH_PUBLIC_URL':base,'AUTH_DATA_DIR':'/data'},'volumes':['auth-data:/data']}},'volumes':{'auth-data':{}}}))
                run('docker','compose','-p',project,'-f',old,'up','-d','--wait','--pull','never')
                api('/api/auth/login',{'email':'test@example.test','password':password})
                name=project+'_auth-data'; mount=run('docker','volume','inspect','--format','{{.Mountpoint}}',name)
                # Linux host helper for Docker Desktop: expose only the fixture volume at
                # its daemon-reported path. Bind installation under its real host path.
                run('docker','run','--rm','--network','none','-e','AUTH_PROJECT_NAME='+project,'-v','/var/run/docker.sock:/var/run/docker.sock','-v',f'{root}:{root}','--mount',f'type=bind,src={mount},dst={mount}','--entrypoint','/usr/local/bin/authctl',agent['Id'],'upgrade-go',root,mount)
                assert api('/api/me')['email']=='test@example.test'
                assert (root/'.deployment/schema-floor').read_text().strip()=='4'
                assert len(list((root/'backups').glob('rust-cutover-*')))==1
            else:
                run(ctl,'install',root,env=env)
            api('/api/auth/login',{'email':'test@example.test','password':password})
            first=api('/api/admin/deployment'); assert first['connected'] and first['managed'] and first['current']['id']==server['Id'] and not first['rollback_allowed'], first
            if legacy:
                print('PASS full Go → Rust cutover, retained session, no Go rollback')
                return
            next_version='99.0.0'
            subprocess.run(['docker','build','--provenance=false','-t',tag,'-'],input=f'FROM {server_tag}\nLABEL org.opencontainers.image.version={next_version}\n',text=True,check=True)
            created=True
            image=json.loads(run('docker','image','inspect',tag))[0]['Id']
            tar=root/'packages'/f'{next_version}.tar'
            run('docker','save','-o',tar,image)
            with tar.open('rb') as f: digest=hashlib.file_digest(f,'sha256').hexdigest()
            # Simulate a release exported on a classic Docker store and imported on containerd.
            with tarfile.open(tar) as archive:
                record, = json.load(archive.extractfile('manifest.json'))
                config = archive.extractfile(record['Config'])
                published_id = 'sha256:' + hashlib.file_digest(config, 'sha256').hexdigest()
            tar.with_suffix('.meta').write_text(f'{published_id}\n{digest}\n4\n')
            update_env = dict(env, AUTH_EXPECT_TARGET_ID=published_id)
            run(ctl,'update',root,next_version,env=update_env)
            api('/api/auth/login',{'email':'test@example.test','password':password})
            current=api('/api/admin/deployment'); assert current['rollback_allowed'] and current['current']['id']==image, current
            operation={'action':'rollback','expected_image':image,'target_image':server['Id'],'idempotency_key':secrets.token_hex(12),'password':password}
            job=api('/api/admin/deployment',operation); assert job['status']=='queued'
            for _ in range(100):
                try:
                    state=api('/api/admin/deployment')
                except OSError:
                    time.sleep(1); continue
                if state['job'] and state['job']['status'] in ('failed','succeeded'): break
                time.sleep(1)
            assert state['job']['status']=='succeeded' and state['current']['id']==server['Id'], state
            assert api('/api/admin/deployment',operation)['id']==job['id']
            assert api('/api/me')['email']=='test@example.test'
            print('PASS Rust offline install, real agent, update, rollback, idempotency and persisted session')
        finally:
            run('docker','compose','-p',project,'-f',root/'compose.yaml','down','--volumes',cwd=root)
            if created: run('docker','image','rm',tag)


if __name__=='__main__':
    verify(Path(sys.argv[1]).resolve(),sys.argv[2],sys.argv[3],sys.argv[4] if len(sys.argv)>4 else None)

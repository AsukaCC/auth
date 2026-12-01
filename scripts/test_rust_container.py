"""Exercise one local Rust image in a new, isolated Compose project."""
import json
import pathlib
import secrets
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request


def main(image, ctl=None):
    project = "auth-rust-test-" + secrets.token_hex(8)
    inspect = subprocess.check_output(["docker", "image", "inspect", image])
    meta, = json.loads(inspect)
    assert meta["Config"]["User"] == "10001:10001"
    assert meta["Config"]["Labels"]["io.authcenter.runtime"] == "rust"
    with tempfile.TemporaryDirectory() as work:
        root = pathlib.Path(work)
        config = pathlib.Path(work) / "compose.json"
        password = secrets.token_urlsafe(18)
        email = "first@example.test"
        service = {"image": meta["Id"], "read_only": True, "cap_drop": ["ALL"],
                   "security_opt": ["no-new-privileges:true"], "tmpfs": ["/tmp"],
                   "ports": ["127.0.0.1::8080"], "volumes": ["auth-data:/data"],
                   "environment": {"AUTH_ADMIN_EMAIL": email, "AUTH_ADMIN_PASSWORD": password}}
        def save():
            config.write_text(json.dumps({"services": {"auth": service}, "volumes": {"auth-data": {}}}))
        def compose(*args):
            return subprocess.check_output(["docker", "compose", "-p", project, "-f", str(config), *args], cwd=work, text=True).strip()
        def check(cookie=None):
            addr = "http://" + compose("port", "auth", "8080")
            http = urllib.request.build_opener(urllib.request.ProxyHandler({}))
            with http.open(addr + "/healthz", timeout=3) as health:
                assert health.status == 204
            with http.open(addr + "/", timeout=3) as page:
                assert b'<div id="root"' in page.read()
            for path in ("/security", "/applications", "/admin/users", "/oauth/complete", "/reset-password"):
                with http.open(addr + path, timeout=3) as page:
                    assert page.headers.get_content_type() == "text/html"
                    assert "noindex" in page.headers["X-Robots-Tag"]
                    assert b'<div id="root"' in page.read()
            for path in ("/unknown-page", "/assets/missing.js", "/api/unknown", "/v1/unknown"):
                try:
                    http.open(addr + path, timeout=3).close()
                except urllib.error.HTTPError as e:
                    assert e.code == 404
                else:
                    raise AssertionError(f"expected 404 for {path}")
            if not cookie:
                req = urllib.request.Request(addr + "/api/auth/login", json.dumps({"email":email,"password":password}).encode(), {"Content-Type":"application/json"})
                with http.open(req, timeout=5) as response:
                    cookie = response.headers["Set-Cookie"].split(";", 1)[0]
            req = urllib.request.Request(addr + "/api/me", headers={"Cookie":cookie})
            with http.open(req, timeout=3) as response:
                assert json.load(response)["email"] == email
            return cookie
        save()
        compose("config", "--quiet")
        try:
            compose("up", "-d", "--no-build", "--pull", "never", "--wait")
            cookie = check()
            service["environment"] = {}  # Reopening must not require bootstrap credentials.
            save()
            compose("up", "-d", "--force-recreate", "--no-build", "--pull", "never", "--wait")
            check(cookie)
            if ctl:
                previous = meta["Config"]["Labels"]["org.opencontainers.image.version"]
                version = "99.0.0"
                tag = project + ":newer"
                assert not subprocess.check_output(["docker", "image", "ls", "-q", tag]).strip()
                recipe = f"FROM {image}\nLABEL org.opencontainers.image.version={version}\n"
                subprocess.run(["docker", "build", "-t", tag, "-"], input=recipe,text=True,check=True)
                try:
                    current = json.loads(subprocess.check_output(["docker","image","inspect",tag]))[0]["Id"]
                    service["image"] = "${AUTH_IMAGE:-" + current + "}"
                    save()
                    compose("up", "-d", "--force-recreate", "--no-build", "--pull", "never", "--wait")
                    cookie = check()   # Mint on the newer release, not the previous one.
                    (root / ".env").touch()
                    state = root / ".deployment"
                    for ver, image_id in [(previous, meta["Id"]),(version,current)]:
                        directory=state / "versions" / ver
                        directory.mkdir(parents=True)
                        (directory / "image").write_text(image_id + "\n")
                        (directory / "compose.yaml").write_bytes(config.read_bytes())
                    (state / "project").write_text(project + "\n")
                    (state / "schema-floor").write_text("4\n")
                    (state / "state").write_text(f"{version}\n{current}\n{previous}\n{meta['Id']}\n")
                    subprocess.run([ctl,"rollback",root], check=True)
                    check(cookie)
                    assert (state / "state").read_text().splitlines()[:2] == [previous,meta["Id"]]
                    assert not (state / "rust-switch").exists()
                    assert len(list((root / "backups").glob("rust-switch-*.tar.gz"))) == 1
                finally:
                    subprocess.run(["docker", "image", "rm", tag],check=True)
        finally:
            # Only this random project and its newly provisioned test volume.
            compose("down", "--volumes")


if __name__ == "__main__":
    main(sys.argv[1], pathlib.Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None)

"""Check staged Rust migration against a database created by a real offline Go bundle."""
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import sqlite3
import subprocess
import sys
import tarfile
import tempfile
import time


def docker(*args, **kwargs):
    return subprocess.run(["docker", *args], check=True, capture_output=True, text=True, **kwargs).stdout.strip()


def verify(bundle, ctl):
    with tempfile.TemporaryDirectory(prefix="auth-rust-legacy-") as tmp:
        tmp = Path(tmp)
        with tarfile.open(bundle) as archive:
            version = archive.extractfile("auth-center/RELEASE").read().decode().strip()
            assert re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[a-zA-Z0-9.]+)?", version)
            prefix = f"auth-center/packages/{version}"
            image, digest, schema = archive.extractfile(prefix + ".meta").read().decode().splitlines()
            assert re.fullmatch(r"sha256:[0-9a-f]{64}", image) and schema in ("1", "2", "3")
            with (tmp / "image.tar").open("wb") as out:
                shutil.copyfileobj(archive.extractfile(prefix + ".tar"), out)
        with (tmp / "image.tar").open("rb") as src:
            assert hashlib.file_digest(src, "sha256").hexdigest() == digest
        # Never overwrite a local tag that is already pointing at another image.
        with tarfile.open(tmp / "image.tar") as tar:
            manifest = json.load(tar.extractfile("manifest.json"))
            assert len(manifest) == 1
            for tag in manifest[0].get("RepoTags", []):
                prior = docker("image", "ls", "--no-trunc", "--quiet", tag)
                assert not prior or prior == image, f"Tag {tag} is in use"
        docker("load", "-i", str(tmp / "image.tar"))
        assert docker("image", "inspect", "--format", "{{.Id}}", image) == image
        env = dict(os.environ, AUTH_ADMIN_PASSWORD=secrets.token_urlsafe(24))
        cid = docker("create", "--network", "none", "--platform", "linux/amd64", "-e", "AUTH_ADMIN_PASSWORD", "-e", "AUTH_ADMIN_EMAIL=migrate@example.test", image, env=env)
        try:
            docker("start", cid)
            for _ in range(120):
                ping = subprocess.run(["docker", "exec", cid, "wget", "-qO-", "http://127.0.0.1:8080/healthz"], capture_output=True)
                if ping.returncode == 0:
                    break
                time.sleep(.25)
            else:
                raise RuntimeError("旧版未就绪")
            docker("stop", cid)
            old = tmp / "old"
            old.mkdir(mode=0o700)
            docker("cp", cid + ":/data/.", str(old))
            staged = tmp / "staged"
            subprocess.run([ctl, "stage-copy", old, staged], check=True)
            with sqlite3.connect(old / "auth.db") as a, sqlite3.connect(staged / "auth.db") as b:
                assert a.execute("pragma user_version").fetchone()[0] in (0, int(schema))
                assert b.execute("pragma user_version").fetchone() == (4,)
                assert a.execute("SELECT id,password FROM users").fetchall() == b.execute("SELECT id,password FROM users").fetchall()
            assert (old / "master.key").read_bytes() == (staged / "master.key").read_bytes()
            print(f"PASS {version}: schema {schema} -> 4; password, identity and master key preserved", flush=True)
        finally:
            docker("rm", "-fv", cid)  # only this fixture's container and anonymous volume


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit("Usage: test_rust_legacy.py AUTHCTL OFFLINE_AMD64_BUNDLE [...]")
    for bundle in sys.argv[2:]:
        verify(bundle, Path(sys.argv[1]).resolve())

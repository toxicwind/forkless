
import os, subprocess, pathlib, tempfile, shutil, sys
EXE = pathlib.Path(r"C:/dev/forkless/target/debug/forkless.exe").as_posix()
out_lines=[]
def run(cell, script_bytes, stdin=b"", setup=None):
    d = pathlib.Path(tempfile.mkdtemp(prefix=f"doctor28-live-{cell}-"))
    try:
        if setup: setup(d)
        sp = d/(cell+".sh"); sp.write_bytes(script_bytes)
        p = subprocess.run([EXE, sp.as_posix()], input=stdin, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=str(d), timeout=20)
        files={}
        for fp in sorted(d.rglob("*")):
            if fp.is_file():
                try: files[str(fp.relative_to(d))]=fp.read_bytes()
                except Exception as e: files[str(fp.relative_to(d))]=repr(e).encode()
        out_lines.append(f"cell={cell} rc={p.returncode} stdout={p.stdout!r} stderr={p.stderr!r} files={ {k:v for k,v in files.items() if k!=cell+'.sh'} !r} scriptpath={sp.as_posix()}")
    finally:
        # longpath-aware cleanup for cell12
        try: shutil.rmtree(d)
        except Exception:
            # try verbatim
            import subprocess as sp2
            sp2.run(["powershell","-NoProfile","-Command",f"Remove-Item -Recurse -Force -LiteralPath '\\\\?\\{d}'"], capture_output=True, timeout=20)

run("01", b"echo one\recho two\r")
run("02", b"echo a\r\necho b\necho c\recho d\n")
run("03", b"\xef\xbb\xbfecho bom\n")
run("04", b"#!/bin/sh\r\necho shebang\n")
run("05", b"cat <<EOF\r\nbody1\r\nbody2\nEOF\r\necho after\n")
run("05b", b"cat <<EOF\nbody1\r\nEOF\r\necho after\n")
run("05c", b"cat <<EOF\r\nbody1\nEOF\necho after\n")
run("05d", b"cat <<'EOF'\nbody1\r\nEOF\necho after\n")
run("06", b"printf '%sEND' \"a\r\nb\"\necho \"\"\nprintf '%sEND' 'x\r\ny'\necho \"\"\nprintf '%sEND' \"x\ny\"\n")
run("07", b"cat\n", stdin=bytes(range(256)))
run("08", b"echo hi > NUL\necho rc:$?\nls -1a\necho catstart\ncat NUL\necho catrc:$?\n")
def s09(d): pass
run("09", b"echo data > 'file.txt '\nls -1a\necho data2 > file.txt.\nls -1a\necho catspace:\ncat 'file.txt '\necho catdot:\ncat file.txt.\n")
def s10(d):
    # placeholder, script built after tempdir known: handled below inline custom
    pass
# 10 custom
d = pathlib.Path(tempfile.mkdtemp(prefix="doctor28-live-10-"))
try:
    abs_fwd=(d/"drive.txt").as_posix(); abs_back=str(d/"drive.txt")
    script10=("echo fwd > drive.txt\ncat drive.txt\necho backslashname > sub\\back.txt\nls -1a\ncat \""+abs_fwd+"\"\necho fwdrc:$?\ncat \""+abs_back+"\"\necho backrc:$?\n").encode()
    sp=d/"10.sh"; sp.write_bytes(script10)
    p=subprocess.run([EXE, sp.as_posix()], stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=str(d), timeout=20)
    files={str(fp.relative_to(d)):fp.read_bytes() for fp in sorted(d.rglob("*")) if fp.is_file() and fp.name!="10.sh"}
    out_lines.append(f"cell=10 rc={p.returncode} stdout={p.stdout!r} stderr={p.stderr!r} files={files!r} script={script10!r}")
finally: shutil.rmtree(d, ignore_errors=True)
run("11", b"echo upper > Foo.txt\necho lower > foo.txt\nls -1a\necho readFoo:\ncat Foo.txt\necho readfoo:\ncat foo.txt\n")
# 12 custom longpath
d = pathlib.Path(tempfile.mkdtemp(prefix="doctor28-live-12-"))
try:
    deep=d
    while len(deep.as_posix())+len("/deep.txt") < 281:
        deep=deep/"aaaaaaaaaa"
    deep.mkdir(parents=True, exist_ok=True)
    (deep/"deep.txt").write_bytes(b"deepcontent\n")
    longpath=(deep/"deep.txt").as_posix()
    script12=("cat "+longpath+"\necho longrc:$?\n").encode()
    sp=d/"12.sh"; sp.write_bytes(script12)
    p=subprocess.run([EXE, sp.as_posix()], stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=str(d), timeout=20)
    out_lines.append(f"cell=12 len={len(longpath)} rc={p.returncode} stdout={p.stdout!r} stderr={p.stderr!r}")
except Exception as e:
    out_lines.append(f"cell=12 EXC {e!r}")
finally:
    # verbatim delete via python \\?\ walk? use shutil with long path prefix
    try: shutil.rmtree("\\\\?\\"+str(d))
    except Exception as e: out_lines.append(f"cell=12 cleanup failed {e!r} dir={d}")
run("13a", b"echo noeol")
run("13b", b"")
run("13c", b"\r\n\r\n\necho afterblank\n")
run("14", b"x=$(printf 'a\\tb \\r\\nc\\r\\n')\nprintf '%s|END\\n' \"$x\"\nprintf 'a\\tb\\r\\nc\\r\\n' | cat\necho \"|PIPEEND\"\n")
pathlib.Path(r"C:/dev/forkless/doctor28-live.txt").write_text("\n".join(out_lines)+"\n")
print("\n".join(out_lines))

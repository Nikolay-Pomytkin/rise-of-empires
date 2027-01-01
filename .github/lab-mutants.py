"""Plants one mistake after another, runs the tests named for it and says whether they noticed. The list is lab-mutants.json:
[{"name": ..., "file": ..., "old": ..., "new": ..., "tests": "sim systems::ai::tests::scouts"}, ...]. Part i of n with the words i/n."""
import json, os, re, subprocess, sys, time
part, of = (int(x) for x in sys.argv[1].split('/')) if len(sys.argv) > 1 else (1, 1)
here = os.path.dirname(os.path.abspath(__file__)); bad = 0
for k, m in enumerate(json.load(open(f"{here}/lab-mutants.json"))):
    if k % of != part - 1: continue
    text = open(m["file"]).read(); began = time.time()
    if text.count(m["old"]) != 1: print(f"== {m['name']}: its place is there {text.count(m['old'])} times", flush=True); bad += 1; continue
    open(m["file"], "w").write(text.replace(m["old"], m["new"]))
    package, *tests = m["tests"].split()
    kind = ["--bins"] if package == "client" else ["--lib"]   # the client is only a program: send its mistakes as "mutants 1/2 client"
    r = subprocess.run(["cargo", "test", "-p", package, *kind, "--", *tests], capture_output=True, text=True, env={**os.environ, "RUSTFLAGS": ""})
    out = r.stdout + r.stderr; open(m["file"], "w").write(text)
    failed = re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M); ran = re.search(r"^running (\d+) test", out, re.M)
    if r.returncode == 0: verdict = f"NOT NOTICED by {ran[1] if ran else '?'} tests"; bad += 1
    elif not failed: verdict = "doesn't compile: " + "; ".join(re.findall(r"^error.*", out, re.M)[:3]); bad += 1
    else: verdict = f"noticed by {len(failed)}: " + ", ".join(f.split("::")[-1] for f in failed[:4])
    print(f"== {m['name']}: {verdict} ({time.time() - began:.0f} s)", flush=True)
print("== all noticed" if not bad else f"== {bad} to look at"); sys.exit(bad > 0)

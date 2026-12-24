# The program as one file fetched the ordinary way, instead of four parts put together in the page.
import glob, os, re, sys
d = sys.argv[1]; parts = sorted(glob.glob(d + '/play/client-*_bg.part*.wasm')); assert len(parts) >= 2, parts
with open(d + '/play/client-one_bg.wasm', 'wb') as f:
    for p in parts: f.write(open(p, 'rb').read()); os.remove(p)
p = d + '/play/index.html'; s = open(p).read()
s, n = re.subn(r'<script>\(function downloadGame.*?</script>', '<script>globalThis.gameDownload={received:0,total:0,error:null,response:null};</script>', s, flags=re.S); assert n == 1, n
assert s.count('module_or_path: gameDownload.response') == 1
open(p, 'w').write(s.replace('module_or_path: gameDownload.response', "module_or_path: '/play/client-one_bg.wasm'"))
print('one file of', os.path.getsize(d + '/play/client-one_bg.wasm'))

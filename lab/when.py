"""when.py <folder> <prefix> <pictures a second>: when the screen first changed, and when it came to rest."""
import glob, sys
from PIL import Image, ImageChops, ImageStat
folder, prefix, rate = sys.argv[1], sys.argv[2], float(sys.argv[3])
files = sorted(glob.glob(f"{folder}/{prefix}-*.jpg"))
small = [Image.open(f).convert("RGB").resize((240, 135)) for f in files]
moved = [0.0] + [sum(ImageStat.Stat(ImageChops.difference(a, b)).mean) / 3 for a, b in zip(small, small[1:])]
colours = [len(set(p.getdata())) for p in small]
print("  seconds  change  colours")
for i, (m, c) in enumerate(zip(moved, colours)):
    if m > 0.8: print(f"  {i / rate:6.2f}  {m:6.1f}  {c:6d}")
rich = next((i for i, c in enumerate(colours) if c > 2000), None)
print("no picture with many colours" if rich is None else f"a picture with many colours after {rich / rate:.2f} s")
step = max(1, len(files) // 15); picked = files[::step][:16]
sheet = Image.new("RGB", (4 * 480, 4 * 270))
for n, f in enumerate(picked): sheet.paste(Image.open(f).resize((480, 270)), (n % 4 * 480, n // 4 * 270))
sheet.save(f"{folder}/{prefix}-sheet.jpg", quality=85)

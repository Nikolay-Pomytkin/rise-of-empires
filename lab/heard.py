"""heard.py <raw file>: whether the game made a sound (32-bit floats or 16-bit numbers, two channels)."""
import array, os, sys
path = sys.argv[1]
if not os.path.exists(path): sys.exit(print("no sound was written") or 0)
size = os.path.getsize(path)
with open(path, "rb") as f: data = f.read(min(size, 80_000_000) // 4 * 4)
whole = array.array("f", data); fits = [abs(x) for x in whole[::97] if x == x]
floats = bool(fits) and max(fits) <= 4
if not floats: whole = array.array("h", data); fits = [abs(x) / 32768 for x in whole[::97]]
loud = sum(1 for x in fits if x > 0.003) / max(1, len(fits))
print(f"sound written: {size / 1e6:.0f} MB as {'floats' if floats else '16 bit'}, loudest {max(fits, default=0):.2f}, {loud:.0%} of it above a whisper")

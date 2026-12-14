"""Coverage and atlas invariants of the production browser packer."""

import runpy
import tempfile
import unittest
from pathlib import Path

from PIL import Image

encode = runpy.run_path(str(Path(__file__).with_name("pack-web-units.py")))["encode"]


class TestBrowserSheets(unittest.TestCase):
    def packed(self, image, layer):
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / f"citizen_walk_{layer}.png"
            dest = Path(tmp) / "browser.png"
            image.save(src)
            encode((src, dest))
            with Image.open(dest) as packed:
                self.assertEqual(packed.size, image.size)
                self.assertEqual(packed.mode, "P")
                return packed.convert("RGBA")

    def test_shadow_and_margin(self):
        src = Image.new("RGBA", (256, 2))
        for x in range(256):
            src.putpixel((x, 0), (10, 15, 26, x))
            src.putpixel((x, 1), (x, 70, 50, 0))
        result = self.packed(src, "base")
        for x in range(256):
            self.assertLessEqual(abs(x - result.getpixel((x, 0))[3]), 5)
            self.assertEqual(result.getpixel((x, 1))[3], 0)

    def test_grey_and_coverage_are_independent(self):
        src = Image.new("RGBA", (256, 16))
        for x in range(256):
            for y in range(16):
                src.putpixel((x, y), (17*y, 17*y, 17*y, x))
        result = self.packed(src, "team")
        for x in range(256):
            for y in range(16):
                r, g, b, a = result.getpixel((x, y))
                self.assertLessEqual(abs(x - a), 12)
                if a:
                    self.assertEqual((r, g, b), (17*y,) * 3)
        self.assertEqual(result.getpixel((115, 15)), (255, 255, 255, 115))


if __name__ == "__main__":
    unittest.main()

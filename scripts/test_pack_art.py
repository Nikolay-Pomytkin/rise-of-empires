"""What the packed art must keep: coverage, atlas rectangles, and colours."""

import runpy
import tempfile
import unittest
from pathlib import Path

from PIL import Image

encode = runpy.run_path(str(Path(__file__).with_name("pack-units.py")))["encode"]
pack = runpy.run_path(str(Path(__file__).with_name("pack-world.py")))["pack"]


class TestWorld(unittest.TestCase):
    def test_snow_and_wave_channels_are_lossless(self):
        with tempfile.TemporaryDirectory() as tmp:
            terrain = Path(tmp) / "terrain"
            terrain.mkdir()
            for name, mode in (("grass_winter", "RGB"), ("water", "RGBA")):
                src = terrain / f"{name}.png"
                dest = src.with_suffix(".webp")
                image = Image.frombytes(mode, (16, 16), bytes(range(256)) * len(mode))
                image.save(src)
                pack(src, dest)
                with Image.open(dest) as packed:
                    self.assertEqual(packed.convert(mode).tobytes(), image.tobytes())

    def test_full_size_coverage_and_exact_team_colours(self):
        with tempfile.TemporaryDirectory() as tmp:
            image = Image.new("RGBA", (256, 7))
            for x in range(256):
                for y in range(7):
                    image.putpixel((x, y), (x, 40 * y, 255 - x, x))
            for layer in ("base", "team"):
                src = Path(tmp) / f"city_{layer}.png"
                dest = src.with_suffix(".webp")
                image.save(src)
                original = src.read_bytes()
                pack(src, dest)
                self.assertEqual(src.read_bytes(), original)
                with Image.open(dest) as packed:
                    self.assertEqual(packed.format, "WEBP")
                    self.assertEqual(packed.size, image.size)
                    decoded = packed.convert("RGBA")
                    self.assertEqual(decoded.getchannel("A").tobytes(), image.getchannel("A").tobytes())
                    if layer == "team":
                        self.assertEqual(decoded.tobytes(), image.tobytes())
                # Desktop packages keep every texel, and the colours of empty
                # ones, which show at filtered edges.
                pack(src, dest, lossless=True)
                with Image.open(dest) as packed:
                    self.assertEqual(packed.convert("RGBA").tobytes(), image.tobytes())


class TestSheets(unittest.TestCase):
    def packed(self, image, layer):
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / f"citizen_walk_{layer}.png"
            dest = Path(tmp) / "packed.png"
            image.save(src)
            encode((src, dest))
            # The website's address of a file is made from its contents.
            again = Path(tmp) / "again.png"
            encode((src, again))
            self.assertEqual(again.read_bytes(), dest.read_bytes())
            # The client keeps a sheet at a byte a texel only if its header
            # says 8 bits (byte 24), indexed (3) and not interlaced (0).
            header = dest.read_bytes()[:29]
            self.assertEqual((header[24], header[25], header[28]), (8, 3, 0))
            with Image.open(dest) as packed:
                self.assertEqual(packed.size, image.size)
                self.assertEqual(packed.mode, "P")
                return packed.convert("RGBA")

    def test_few_colours_still_make_an_8_bit_sheet(self):
        # Pillow writes fewer bits a texel when a palette is short.
        for layer in ("base", "team", "silhouette"):
            self.packed(Image.new("RGBA", (8, 8)), layer)

    def test_shadow_and_margin(self):
        src = Image.new("RGBA", (256, 2))
        for x in range(256):
            src.putpixel((x, 0), (10, 15, 26, x))
            src.putpixel((x, 1), (x, 70, 50, 0))
        result = self.packed(src, "base")
        for x in range(256):
            self.assertLessEqual(abs(x - result.getpixel((x, 0))[3]), 5)
            self.assertEqual(result.getpixel((x, 1))[3], 0)

    def test_a_small_bright_detail_keeps_its_colour(self):
        # Cloth in a thousand shades, and a red buckle of nine texels.
        src = Image.new("RGBA", (128, 128))
        for x in range(128):
            for y in range(128):
                src.putpixel((x, y), (60 + x, 70 + y, 90 + (x + y) // 2, 255))
        src.paste((210, 30, 20, 255), (60, 60, 63, 63))
        result = self.packed(src, "base")
        for x in range(128):
            for y in range(128):
                for kept, was in zip(result.getpixel((x, y)), src.getpixel((x, y))):
                    self.assertLessEqual(abs(kept - was), 12)

    def test_grey_and_coverage_are_independent(self):
        src = Image.new("RGBA", (256, 16))
        for x in range(256):
            for y in range(16):
                src.putpixel((x, y), (17*y, 17*y, 17*y, x))
        team = self.packed(src, "team")
        silhouette = self.packed(src, "silhouette")
        for x in range(256):
            for y in range(16):
                r, g, b, a = team.getpixel((x, y))
                self.assertEqual((r, r), (g, b))
                self.assertEqual(a == 0, x == 0)
                self.assertLessEqual(abs(x - a), 16)
                # What it adds to the picture: as much of its grey as covers.
                self.assertLessEqual(abs(17*y*x - r*a), 12 * 255)
                r, g, b, a = silhouette.getpixel((x, y))
                self.assertLessEqual(abs(x - a), 12)
                if a:
                    self.assertEqual((r, g, b), (17*y,) * 3)
        # The silhouette's flat fill.
        self.assertEqual(silhouette.getpixel((115, 15)), (255, 255, 255, 115))


if __name__ == "__main__":
    unittest.main()

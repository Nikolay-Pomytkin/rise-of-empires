"""Selective art packing and movement metadata. No Blender."""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import post
import roster_review


class ManifestTests(unittest.TestCase):
    def test_kneeling_stance_matches_the_low_fall_in_every_heading(self):
        from blender.falls import KNEELING

        def heights(clip, frame):
            # Ignore the translucent ground shadow. Each clip has its own
            # crop, anchor and texels per world pixel.
            path = roster_review.ASSETS / "sprites/units" / (clip["path"] + "_base.png")
            with Image.open(path) as image:
                alpha = image.convert("RGBA").getchannel("A").point(lambda a: 255 if a > 140 else 0)
            w, h = clip["w"], clip["h"]
            for d in range(clip["rows"]):
                row, col = divmod(d * clip["frames"] + frame, clip.get("columns", clip["frames"]))
                cell = alpha.crop((col*w, row*h, (col+1)*w, (row+1)*h))
                yield (h - clip["y"] - cell.getbbox()[1]) / clip["density"]

        roster = {u["key"]: u["clips"] for u in roster_review.roster(roster_review.ASSETS)}
        starts = [(key, "attack") for key in sorted(KNEELING)]
        starts.extend((key, "saw") for key in roster if key.startswith("citizen"))
        starts.append(("citizen_industrial", "mine"))
        for key, action in starts:
            with self.subTest(key=key, action=action):
                start, fall = roster[key][action], roster[key]["fall"]
                self.assertEqual((start["rows"], fall["rows"], fall["frames"]), (8, 8, 22))
                frame = start["frames"] - 1 if action == "attack" else 0
                # The drill reaches a little higher than the saw. They
                # share the same low fall after the tool is dropped.
                tolerance = 2.5 if action == "mine" else 1.
                for before, low in zip(heights(start, frame), heights(fall, 15)):
                    self.assertAlmostEqual(before, low, delta=tolerance)

    def test_leader_paintings_survive_fresh_and_cached_bakes(self):
        paintings = sorted(Path(post.LEADER_PAINTINGS).glob("leader_*.png"))
        self.assertTrue(paintings)
        manifest = (Path(post.ASSETS) / "data/art.roe").read_text()
        with tempfile.TemporaryDirectory() as tmp:
            for source in paintings:
                name = source.stem
                path = f"sprites/portraits/{source.name}"
                self.assertIn(f'"{name}": "{path}"', manifest)
                self.assertEqual((Path(post.ASSETS) / path).read_bytes(), source.read_bytes())
                # Raw caches created before the painting have no painted flag.
                for subject in ({"team": False}, {"team": False, "painted": True}):
                    with self.subTest(name=name, subject=subject), patch.object(post, "ASSETS", tmp):
                        paths = post.portrait_images(tmp, {"subjects": {name: subject}}, 2)
                        self.assertEqual(paths, {name: path})
                        output = Path(tmp) / path
                        self.assertEqual(output.read_bytes(), source.read_bytes())
                        output.unlink()

    def test_partial_bake_writes_the_selected_culture_and_all_three_layers(self):
        # Empty margins deliberately differ between frames and directions.
        # The packer must preserve the location of each dot within a shared
        # crop, even when the heading count changes between clips.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            frames = root / "citizen_asian"
            frames.mkdir()
            (root / "data").mkdir()
            out = root / "data/art.roe"
            out.write_text('    citizens: {\n        "asian": (old),\n        "other": (kept),\n    },\n')
            info = {"directions": 8, "anchor": [8, 5], "animations": {"walk": 2, "idle": 1},
                    "animation_directions": {"walk": 16}, "animation_extra": {"walk": {"stride": 2.25}}}
            config = {"density": 3, "supersample": 1}
            (root / "meta.json").write_text(json.dumps({"citizen_asian": info, "_config": config}))
            for anim, rows in [("walk", 16), ("idle", 8)]:
                for row in range(rows):
                    for frame in range(info["animations"][anim]):
                        img = Image.new("RGBA", (28, 28))
                        img.putpixel((6 + frame, 6 + row), (255, 255, 255, 255))
                        for suffix in ("", "_mask"):
                            img.save(frames / f"{anim}_{row}_{frame}{suffix}.png")
            args = ["post.py", str(root), "--only", "citizen_asian"]
            with patch.object(post, "ASSETS", tmp), patch.object(sys, "argv", args):
                post.main()
            text = out.read_text()
            self.assertIn('"other": (kept)', text)
            self.assertNotIn("(old)", text)
            self.assertIn("directions: Some(16)", text)
            for layer in ("base", "team", "silhouette"):
                with Image.open(root / f"sprites/units/citizen_asian_walk_{layer}.png") as img:
                    w, h = img.width // 2, img.height // 16
                    for row in range(16):
                        for frame in range(2):
                            x = frame * w + (w - 2) // 2 + frame
                            y = row * h + (h - 16) // 2 + row
                            expected = round(post.SILHOUETTE_FILL * 255) if layer == "silhouette" else 255
                            self.assertEqual(img.getpixel((x, y))[3], expected, (layer, row, frame))

    def test_a_wrapped_clip_keeps_direction_major_order_across_rows(self):
        # Three poses in four columns puts the second heading across a seam.
        with tempfile.TemporaryDirectory() as tmp, patch.object(post, "ASSETS", tmp):
            root = Path(tmp)
            frames = root / "citizen"
            frames.mkdir()
            info = {"directions": 8, "anchor": [8, 5], "animations": {"chop": 3},
                    "animation_extra": {"chop": {"fps": 12.5, "columns": 4}}}
            for direction in range(8):
                for frame in range(3):
                    img = Image.new("RGBA", (24, 24))
                    img.putpixel((5 + frame, 5 + direction), (255, 255, 255, 255))
                    img.save(frames / f"chop_{direction}_{frame}.png")
                    img.save(frames / f"chop_{direction}_{frame}_mask.png")
            look = post.citizen_sheets(tmp, "citizen", info, 1, 3)
            self.assertIn("columns: Some(4)", "\n".join(post.citizen_block(look, 0)))
            w, h = look["animations"]["chop"]["frame"]
            with Image.open(root / "sprites/units/citizen_chop_base.png") as sheet:
                self.assertEqual(sheet.size, (4*w, 6*h))
                for index in range(24):
                    direction, frame = divmod(index, 3)
                    row, col = divmod(index, 4)
                    pos = (col*w + (w-3)//2 + frame, row*h + (h-8)//2 + direction)
                    self.assertEqual(sheet.getpixel(pos)[3], 255, index)
        with self.assertRaises(ValueError):
            post.sheet_grid(3, 8, {"columns": 5})

    def test_shared_ship_can_be_packed_before_or_after_one_siege_engine(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(post, "ASSETS", tmp):
            out = Path(tmp) / "data/art.roe"
            out.parent.mkdir()
            out.write_text((roster_review.ASSETS / "data/art.roe").read_text())
            row = dict(sheet=post.AFLOAT_SHEET, frames=18, fps=18., columns=12,
                       frame=(150, 155), anchor=(77., 58.), density=1.25)
            siege = dict(sheet="sprites/units/catapult_{anim}_{layer}.png", directions=8,
                         footprint=6., animations={})
            # A cargo ship bake must leave the four powered ferries alone.
            ferry = dict(frames=18, fps=22.5, columns=12, frame=(170, 121), anchor=(85., 42.))
            guns = {
                key: dict(siege, sheet=f"sprites/units/{key}_{{anim}}_{{layer}}.png", animations={"row": ferry})
                for key in ("catapult_modern", "trebuchet_modern", "catapult_type63", "trebuchet_k9")
            }
            post.update_manifest([], guns, {})
            post.update_manifest([], {}, {}, afloat=row)
            post.update_manifest([], {"catapult": siege}, {})
            refs = [line for line in out.read_text().splitlines() if post.AFLOAT_SHEET in line]
            self.assertEqual(refs, [post.clip_line("row", row, 16)] * 6)
            row["frame"] = (146, 140)
            post.update_manifest([], {"catapult": siege, **guns}, {}, afloat=row)
            self.assertEqual(out.read_text().count(post.clip_line("row", row, 16)), 6)
            self.assertEqual(out.read_text().count(post.clip_line("row", ferry, 16)), 4)

    def test_partial_bake_can_replace_the_default_citizen(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "data").mkdir()
            out = root / "data/art.roe"
            other = '    citizens: {\n        "asian": (kept),\n    },\n'
            out.write_text('    citizen: (\n        old,\n    ),\n' + other)
            config = {"density": 3, "supersample": 1}
            info = {"directions": 8, "anchor": [8, 5], "animations": {"idle": 1}}
            (root / "meta.json").write_text(json.dumps({"citizen": info, "_config": config}))
            (root / "citizen").mkdir()
            img = Image.new("RGBA", (16, 16), (255, 255, 255, 255))
            for row in range(8):
                for suffix in ("", "_mask"):
                    img.save(root / "citizen" / f"idle_{row}_0{suffix}.png")
            args = ["post.py", str(root), "--only", "citizen"]
            with patch.object(post, "ASSETS", tmp), patch.object(sys, "argv", args):
                post.main()
            text = out.read_text()
            self.assertIn('sheet: "sprites/units/citizen_{anim}_{layer}.png"', text)
            self.assertNotIn("old,", text)
            self.assertTrue(text.endswith(other))
            self.assertTrue((root / "sprites/units/citizen_idle_base.png").is_file())

    def test_heading_grids_preserve_frame_direction_and_layer(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "scout"
            root.mkdir()
            info = {"size": (3, 2), "grid": (4, 2)}
            for start in (0, 8):
                for f in range(2):
                    for layer, suffix in enumerate(("", "_mask", "_shadow")):
                        grid = Image.new("RGBA", (24, 8))
                        for i in range(8):
                            grid.putpixel((6*(i % 4), 4*(i // 4)), (start + i, f, layer, 255))
                        grid.save(root / f"walk_grid{start}_{f}{suffix}.png")
            def read():
                return list(post.animation_frames(tmp, "scout", info, "walk", 2, 16, 2))
            cells = read()
            self.assertEqual({(d, f) for d, f, _, _ in cells},
                             {(d, f) for d in range(16) for f in range(2)})
            for d, f, _, layers in cells:
                for layer, cell in enumerate(layers):
                    self.assertEqual(cell.size, (6, 4))
                    self.assertEqual(cell.getpixel((0, 0)), (d, f, layer, 255))
            info["grid"] = (3, 2)
            with self.assertRaisesRegex(ValueError, "incomplete heading grid"):
                read()
            info["grid"] = (2, 4)
            with self.assertRaisesRegex(ValueError, "grid size"):
                read()

    def test_more_work_and_attack_poses_keep_the_original_duration(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(post, "ASSETS", tmp):
            frames = Path(tmp) / "citizen"
            frames.mkdir()
            info = {
                "size": (16, 16), "anchor": (8, 5), "grid": (4, 2), "directions": 8,
                "animations": {"mine": 18, "attack": 18, "chop": 40},
                "animation_extra": {
                    "mine": {"columns": 12}, "attack": {"columns": 9},
                    "chop": {"columns": 16, "fps": 12.5},
                },
                "shadow": False,
            }
            for anim, count in info["animations"].items():
                for f in range(count):
                    stem = frames / f"{anim}_grid0_{f}"
                    Image.new("RGBA", (64, 32), "white").save(str(stem) + ".png")
                    Image.new("RGBA", (64, 32)).save(str(stem) + "_mask.png")
            clips = post.citizen_sheets(tmp, "citizen", info, 1, 3)["animations"]
            for anim, seconds in (("mine", 8/11), ("attack", 8/12), ("chop", 40/12.5)):
                self.assertAlmostEqual(clips[anim]["frames"] / clips[anim]["fps"], seconds)

    def test_rolling_is_preserved_only_on_the_vehicle_walk(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(post, "ASSETS", tmp):
            key = "caravan_modern"
            frames = Path(tmp) / key
            frames.mkdir()
            info = {
                "size": (16, 16), "anchor": (8, 5), "grid": (4, 2), "directions": 8,
                "animations": {"idle": 1, "walk": 12},
                "animation_directions": {"walk": 16},
                "animation_extra": {"walk": {"stride": .5, "rolling": True, "fps": 48.}},
                "shadow": False,
            }
            for anim, count in info["animations"].items():
                for start in range(0, post.direction_count(info, anim), 8):
                    for f in range(count):
                        stem = frames / f"{anim}_grid{start}_{f}"
                        Image.new("RGBA", (64, 32), "white").save(str(stem) + ".png")
                        Image.new("RGBA", (64, 32)).save(str(stem) + "_mask.png")
            unit = post.citizen_sheets(tmp, key, info, 1, 3, *post.unit_cfg(key))
            lines = post.citizen_block(unit, 12)
            self.assertNotIn("rolling", next(line for line in lines if '"idle"' in line))
            walk = next(line for line in lines if '"walk"' in line)
            self.assertIn("fps: 48.0,", walk)
            self.assertIn("stride: Some(0.5), rolling: true", walk)

    def test_numbers_keep_a_decimal(self):
        self.assertEqual(post.fmt_num(12), "12.0")
        self.assertEqual(post.fmt_num(2), "2.0")
        self.assertEqual(post.fmt_num(2.25), "2.25")
        self.assertEqual(post.fmt_num(16 * 2 / 2.25), "14.222222")

    def test_walk_carries_headings_and_stride_only(self):
        unit = {
            "sheet": "sprites/units/citizen_asian_{anim}_{layer}.png",
            "footprint": 72.9,
            "directions": 8,
            "animations": {
                "idle": {"frames": 6, "fps": 6.0, "frame": (100, 120), "anchor": (24.0, 9.0)},
                "walk": {
                    "frames": 16,
                    "fps": 16 * 2 / 2.25,
                    "frame": (120, 130),
                    "anchor": (40.0, 18.0),
                    "directions": 16,
                    "stride": 2.25,
                },
            },
        }
        text = "\n".join(post.citizen_block(unit, 8))
        self.assertIn("directions: 8,", text)
        idle = next(line for line in text.splitlines() if '"idle"' in line)
        walk = next(line for line in text.splitlines() if '"walk"' in line)
        self.assertNotIn("stride", idle)
        self.assertNotIn("directions: Some", idle)
        self.assertIn("fps: 6.0,", idle)
        self.assertIn("frames: 16, fps: 14.222222,", walk)
        self.assertIn("directions: Some(16)", walk)
        self.assertIn("stride: Some(2.25)", walk)
        self.assertGreater(walk.index("anchor:"), walk.index("fps:"))
        self.assertGreater(walk.index("directions:"), walk.index("anchor:"))
        self.assertGreater(walk.index("stride:"), walk.index("directions:"))


if __name__ == "__main__":
    unittest.main()

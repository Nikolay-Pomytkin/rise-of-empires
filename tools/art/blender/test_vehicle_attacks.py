"""Check recoil, flashes and recovery on the sixteen poses baked for each attack.

blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_vehicle_attacks.py
"""
import os
import sys


def check_ship(ship):
    displacement = []
    for frame in range(16):
        ship.pose("attack", frame / 16)
        displacement.append(-ship.float.location.x)
        if hasattr(ship, "flash"):  # Turtle Ship's single bow cannon
            assert ship.flash.hide_render == (frame >= 2)
            if frame == 1:
                assert 0 < ship.flash.scale.x < 1
            continue
        for i, gun in enumerate(ship.guns):
            if gun.aft:
                assert gun.barrel.location.x == 0
                continue
            # Fire low then high, with the barrel stopping a pose later.
            age = frame - 2*i
            assert all(part.hide_render == (age != 0) for part in gun.flashes)
            if age == 1:
                assert gun.barrel.location.x < -.16
            if age <= 0 or age >= 8:
                assert gun.barrel.location.x == 0
    assert max(displacement[:5]) > .05
    assert min(displacement[5:10]) < -.01
    assert displacement[-1] == 0
    assert max(abs(a - b) for a, b in zip(displacement, displacement[1:])) < .055


def check_car(car):
    recoil, pitch = [], []
    for frame in range(16):
        car.pose("attack", frame / 16)
        recoil.append(-car.gun.location.x)
        pitch.append(car.body.rotation_euler.y)
        for i, blast in enumerate(car.blasts):
            assert all(part.hide_render == (frame != 2*i) for part in blast.flash)
        assert car.ride.location.z == 0
        assert all(abs(w.location.z - car.WHEEL_R) < 1e-6 for w in car.wheels)
    assert min(recoil[1], recoil[3]) > .95 * car.RECOIL
    assert recoil[2] < .3 * car.RECOIL
    assert min(pitch[:5]) < -.015 and max(pitch[5:]) > .003
    assert recoil[-1] == pitch[-1] == 0


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    for key, check in (
        ("warship_koreans", check_ship),
        ("warship_churruca", check_ship),
        ("heavy_warship_yamato", check_ship),
        ("mounted_archer_modern", check_car),
    ):
        render_all.kit.reset_scene()
        check(render_all.UNITS[key][0]())
        print(f"{key} passed")

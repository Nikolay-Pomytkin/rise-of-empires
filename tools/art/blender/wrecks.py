"""One-shot failures of land engines. Baked by falls.py in the eight combat views."""

import math

from mathutils import Vector

import kit
from industrial_engines import _halo, _haze, _quiet


def keys(units):
    engines = {key for key in units if key.startswith(("catapult", "trebuchet"))}
    return engines | {"cavalry_modern", "cavalry_t34", "cavalry_churchill", "mounted_archer_modern"}


def _ease(t):
    u = max(0, min(1, t))
    return u * u * (3 - 2 * u)


def _hop(t):
    # Flight under constant gravity, then a short bounce with a third of
    # the impact speed. Reach the ground again at t=1.
    u = t if t < .75 else t - .75
    return max(0, 4 * u * ((.75 if t < .75 else .25) - u) / .75**2)


class Wreck:
    def __init__(self, actor, frames):
        self.actor = actor
        self.frames = frames
        actor.pose("idle", 0)
        self.wood = hasattr(actor, "arm")
        self.tank = hasattr(actor, "turret")
        if self.tank:
            self.chassis = actor.hull if hasattr(actor, "hull") else actor.body
            self.base = actor.turret.location.copy()
            actor.exhaust.pose(0, 0)
        if hasattr(actor, "wheels"):
            # Break the near axle. The loose wheel keeps its original
            # scale but no longer tips with the carriage.
            self.wheel = min(actor.wheels, key=lambda w: (w.location.y, -w.location.x))
            if self.wheel.parent == actor.body:
                self.wheel.parent = actor.body.parent
            self.hub = self.wheel.location.copy()
        if self.wood:
            self.rest = actor.arm.rotation_euler.y
        else:
            self.mount = getattr(actor, "cradle", None) or getattr(actor, "rack", None) or actor.gun
            self.rest = self.mount.rotation_euler.y

        # A brief hot core behind the armour, then coals and heavier,
        # unlit fragments which stay beside the wreck.
        fire = _halo("deck fire", (1, .28, .016), 6)
        flame = _halo("burning oil", (1, .1, .001), 2)
        soot = _haze("burst", (.13, .075, .035), (.018, .013, .011))
        amber = kit.solid_emission("cinders", (3.8, .48, .033))
        scrap = kit.paint("splinters", (.26, .115, .032) if self.wood else (.11, .093, .071))
        self.fire = []
        self.smoke = []
        self.fragments = []
        height = .63 if self.tank else .42
        for i in range(6):
            theta = i * math.tau / 6
            p = (.29 * math.cos(theta), .31 * math.sin(theta), height + .13 * (i % 3))
            self.fire.append(_quiet(kit.sphere(.32, p, flame if i % 2 else fire, parent=actor.root)))
            self.smoke.append(_quiet(kit.sphere(.38, p, soot, parent=actor.root)))
        for i in range(15):
            theta = i * 2.4
            r = .68 + (i * 7 % 11) * .073
            hot = i % 2 == 1
            part = kit.box((.029, .034, .12) if hot else (.13 + .032 * (i % 3), .067, .048),
                           (0, 0, 0), amber if hot else scrap, parent=actor.root, bevel=False)
            self.fragments.append((part, r * math.cos(theta), r * math.sin(theta), hot))

    def pose(self, anim, phase):
        t = round(phase * self.frames) / (self.frames - 1)
        a = self.actor
        kick = math.sin(math.pi * min(1, t * 2.8))
        settle = _ease((t - .17) * 1.45)
        drop = settle - .13 * _hop(max(0, t - .7) / .3)
        if self.tank:
            # The running gear stays down. The turret lifts, turns as it
            # falls out of its ring and jams against the collapsed deck.
            self.chassis.rotation_euler = (.085 * drop - .08 * kick, -.08 * kick, 0)
            self.chassis.location.z = .055 * kick - .052 * drop
            a.turret.location = self.base + Vector((-.16 * settle, -.125 * settle, .31 * _hop(t)))
            a.turret.rotation_euler = (.23 * drop, -.13 * kick, -.83 * _ease(t))
            a.gun.location.x = -.13 * _ease(t * 3)
        else:
            # The intact wheel takes the weight as the other end drops.
            a.body.rotation_euler.x = .78 * self.hub.z * drop
            a.body.location.z = abs(self.hub.y) * -math.sin(a.body.rotation_euler.x) + .09 * kick
        if hasattr(self, "wheel"):
            u = min(1, t * 1.08)
            tip = _ease((u - .35) / .65) * math.pi / 2
            w = self.wheel
            w.rotation_euler = (tip, 0, -.35 * u)
            w.rotation_euler.rotate_axis("Y", -3.8 * u)
            w.location = (self.hub.x - .48 * u, self.hub.y - .81 * u,
                          self.hub.z * math.cos(tip) + .05 * math.sin(tip) + .38 * _hop(u))
        if self.wood:
            # Unload the windlass, then let the beam drop across the bed.
            angle = self.rest + .55 * kick - .12 * drop
            a.arm.rotation_euler.y = angle
            a.winch.rotation_euler.y = -3.1 * _ease(t)
            a.rope.hide_render = t > 0
            a._carry(angle, 0)
        else:
            self.mount.rotation_euler.y = self.rest * (1 - drop) + .21 * drop - .17 * kick
            self.mount.rotation_euler.z = 0 if self.tank else -.35 * settle
        if hasattr(getattr(a, "pennant", None), "hinges"):
            a.pennant.pose(t, amp=.55 * kick, droop=.5 * kick - 1.4 * settle)
        for i, puff in enumerate(self.smoke):
            u = _ease(t * 1.5)
            puff.location.z = (.56 if self.tank else .34) + (.38 + i * .105) * u
            puff.scale = (.2 + .9 * u,) * 3
            puff.color[3] = .83 * math.sin(math.pi * t)
            puff.hide_render = t == 0 or t == 1
        for i, ball in enumerate(self.fire):
            pulse = math.sin(math.pi * min(1, t * (2.8 + .41 * (i % 3))))
            ball.hide_render = pulse < .01
            ball.scale = (pulse, pulse, pulse * (1.4 + (i % 3) * .54))
        for i, (piece, x, y, hot) in enumerate(self.fragments):
            u = min(1, t * (1 + .075 * (i % 5)))
            piece.hide_render = t == 0 or (hot and u >= .72)
            rise = (.38 + .11 * (i % 5)) * _hop(u)
            z = (.63 if self.tank else .42) * max(0, 1 - u / .75)
            piece.location = (x * u, y * u, z + rise + .04)
            piece.rotation_euler = (0, math.tau * u, i + 2 * u)

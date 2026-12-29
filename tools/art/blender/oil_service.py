"""Oil well maintenance shared by Industrial and Modern citizens."""

import math

from mathutils import Vector

from kit import cylinder, empty, paint, ring, sphere
from models import Citizen, show


class OilWorker(Citizen):
    WHEEL_RADIUS = .182

    def _kits(self, m):
        super()._kits(m)
        # A gate valve on a short riser. Only the handwheel turns on the
        # spindle, so the whole assembly stays planted as the worker leans.
        iron = paint("valve iron", (.32, .37, .4), (.13, .15, .17), metallic=.55)
        brass = paint("valve brass", (.87, .65, .31), (.55, .33, .14), metallic=.6)
        red = paint("valve enamel", (.93, .22, .07), (.53, .055, .025), roughness=.35)
        stand = empty("well valve", parent=self.root)
        self.wheel = empty("handwheel", (.424, 0, .89), parent=stand)
        x, _, z = self.wheel.location
        pipe = x + .18
        axis = (0, math.pi / 2, 0)
        cylinder(.049, z, (pipe, 0, z / 2), iron, parent=stand)
        cylinder(.11, .045, (pipe, 0, .0225), iron, parent=stand)
        for height in (.12, z - .13, z + .085):
            cylinder(.075, .036, (pipe, 0, height), brass, parent=stand)
        sphere(.094, (pipe, 0, z), iron, parent=stand)
        cylinder(.035, pipe - x, ((x + pipe) / 2, 0, z), brass, rot=axis, parent=stand)
        ring(self.WHEEL_RADIUS, .016, (0, 0, 0), red, rot=axis, parent=self.wheel, segments=36)
        for angle in (math.pi / 4, -math.pi / 4):
            cylinder(.011, 2 * self.WHEEL_RADIUS, (0, 0, 0), red, rot=(angle, 0, 0), parent=self.wheel)
        cylinder(.039, .064, (0, 0, 0), red, rot=axis, parent=self.wheel)
        cylinder(.023, .023, (-.035, 0, 0), brass, verts=6, rot=axis, parent=self.wheel)
        self.kits["service"] = [stand]
        show(stand, False)

    def pose(self, anim, t):
        super().pose(anim, t)
        if anim != "service":
            return
        # Rock a stiff valve back and forth. The chest turns with the
        # raised arm and the weight comes forward through the power stroke.
        turn, drive = math.cos(math.tau * t), math.sin(math.tau * t)
        self._stand(.614 - .009 * drive, .21 + .04 * drive, .08 * turn, feet=(-.124, .152))
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, .35 - .04 * drive, -.08 * turn)
        self.wheel.rotation_euler = (.60 * turn, 0, 0)
        wheel = self.wheel.matrix_basis
        for side in (-1, 1):
            grip = wheel @ Vector((0, side * self.WHEEL_RADIUS, 0))
            self._work_arm(side, grip, wheel.to_3x3().col[2], (-.4, side, -.65))

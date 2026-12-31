"""Fit the sculpted actor to the clothing and prop rigs of the other eras.

The original rig poses job-specific parts and both grips. The performance
only drives the body in transit. On a carried pose the change of torso
frame applies to the cargo too, preserving the hand contacts.
"""

import math

from mathutils import Matrix
from kit import empty, ring, sphere, MeshBuilder
import citizen_sculpt as sculpt
from citizen_sculpt import _dye, _loft
from medieval_people import Merchant, Scout, _beard, _locks, breath_time, glance
from miniature_citizen import HEEL, TOE, _hermite, take_knee
from stride_study import Runner


class _Motion:
    """Use the same foot solver on an actor in any period costume."""

    def __init__(self, actor):
        self.actor = actor
        for name in ("head", "hat_pivot", "body", "legs", "knees", "ankles", "arms", "elbows", "wrists"):
            setattr(self, name, getattr(actor, name))

    def _drape(self, twist, lift):
        # These actors have separate rigid panels, not a wrapped jacket.
        pass

    def _run_arm(self, i, q, side, body):
        if self.actor.free_arms:
            super()._run_arm(i, q, side, body)


class Jog(_Motion, Runner):
    pass


class Recon(_Motion, Scout):
    pass


class Carry(_Motion, Merchant):
    def plant_stick(self, t):
        u = (t + .5) % 1
        down = self.STAFF_DOWN
        x, lift = .553 - self.GROUND*u, 0.
        if u >= down:
            w = (u-down)/(1-down)
            dx = -self.GROUND*(1-down)
            x = _hermite(.553-self.GROUND*down, .553, dx, dx, w)
            lift = .053*math.sin(math.pi*w)**2
        self.actor._place_staff((x, -.278, lift), (.312+.27*(x-.23), -.243, .793+.55*lift))
        self.actor._arm_to(1, self.actor._body_point((.15, .10, .93)))


def costume(base, key):
    """Keep each period's headwear, layers, work kit and task choreography."""
    role = key.split("_")[0]
    ancient = key.endswith("_ancient")
    modern = key.endswith("_modern")
    industrial = key.endswith("_industrial")
    porter = role == "merchant"
    scout = role == "scout"
    civilian = role == "citizen"
    short = ancient and ("mediterranean" in key or not civilian)
    motion = Carry if porter else Recon if scout else Jog

    class Actor(base):
        NECK = 1.15
        HIP_Y = .064
        free_arms = civilian or (scout and not ancient)
        stride_tiles = motion.STRIDE_TILES

        def __init__(self, *args, **kwargs):
            self.bindings = []
            self.hands = []
            self.ready = False
            super().__init__(*args, **kwargs)
            if key in ("infantry", "cavalry", "archer", "mounted_archer"):
                # A contrasting collar and hand-bound trim on each sleeve
                # break the large team-colour blocks at map scale.
                cloth = _dye("buff binding", (.76,.51,.28), (.40,.175,.068))
                ring(.094, .017, (.003,0,1.098), self.ink, parent=self.body)
                ring(.094, .006, (.003,0,1.111), cloth, parent=self.body)
                for arm in self.arms:
                    ring(.049, .011, (0,0,-.145), self.ink, parent=arm)
                    ring(.05, .005, (0,0,-.131), cloth, parent=arm)
            self.performance = motion(self)
            # The boat, tools and any carried equipment are posed in root
            # coordinates. A common pivot carries them only during a run.
            roots = [obj for obj in self.root.children if obj not in [self.body, *self.legs]]
            self.load_pivot = empty("carried pose", parent=self.root)
            for obj in roots:
                obj.parent = self.load_pivot
            self.ready = True

        def _head(self, m):
            sculpt.wardrobe(self)
            self.skin = _dye("sun", (.66,.289,.139), (.32,.119,.056), 5) if short else (
                _dye("ochre", (.74,.405,.228), (.46,.184,.099), 5) if porter or "asian" in key
                else _dye("maple", (.80,.452,.29), (.49,.215,.141), 5))
            self.ink = _dye("boot", (.14,.078,.051), (.031,.021,.024))
            self.trouser = self.skin if short else _dye("jean", (.118,.20,.27), (.038,.058,.10)) if modern else (
                _dye("drill", (.34,.30,.23), (.14,.103,.08)) if industrial else self.trouser)
            self.linen = self.skin if short else self.ink if industrial or modern else self.linen
            hair = self.hair
            def dress(head, scalp):
                # Period hats use absolute shoulder-frame coordinates. Move
                # the frame to the neck pivot, retaining their local offsets.
                torso = self.body
                # The legacy head was centred behind the neck and its eyes
                # sat lower. Size the cap around the new brow, not the origin.
                offset = .024 if role in ("archer", "infantry", "cavalry", "mounted") else .009
                self.body = empty("headwear", (offset, 0, .127-1.08*self.HEAD), parent=self.hat_pivot)
                self.body.scale = (1.13, 1.08, 1.08)
                self._hat(m)
                self.body = torso
                if key == "citizen_ancient":
                    _locks(head, scalp, 17, .027, rear_only=True)
                    braid = MeshBuilder("plait")
                    for j in range(2):
                        braid.tube([(-.105, .011*math.sin(i*1.6+j*math.pi), .084-i*.018)
                                    for i in range(13)], .014, scalp, radius_end=.006)
                    braid.finish(parent=head)
                if key in ("infantry_ancient", "citizen_mediterranean_ancient", "scout_ancient",
                           "merchant_industrial", "scout_industrial", "archer"):
                    _beard(head, hair, .083 if porter else .042)
                if key in ("infantry", "cavalry", "citizen_ancient"):
                    _beard(head, scalp, .031)
            sculpt.head(self, m, dress)
            self.head.scale = (1.03, 1.06, 1.) if porter or role == "infantry" else (.98, .96, 1.)

        def _legs(self, m):
            sculpt.legs(self, m, self._shoe)

        def _shoe(self, ankle, m):
            sculpt.foot(self, ankle, dict(m, straw=m["leather"]), HEEL[0], TOE[0])
            if modern or industrial:
                _loft("boot collar", ankle, self.ink, ((.038,.042,.037,0),(.081,.04,.038,-.003),
                                                      (.087,.046,.04,-.003)))
                ring(.04,.005,(-.003,0,.082),m["leather"],parent=ankle)
            elif short:
                for z in (.077,.115,.151):
                    ring(.041 + (z-.077)*.15, .006, (0,0,-self.SHIN+z),
                         self.ink, rot=(0,.17,0), parent=ankle.parent)

        def _arms(self, m):
            # Match the colour blocks of the original outerwear. Keep the
            # visible wrist and fingers separate from a long sleeve.
            if porter:
                self.team = self.coat
            elif industrial and civilian:
                # The waistcoat stops at the shoulders. Roll the shirt
                # sleeves up so the forearms read against the coat.
                self.team = self.dress["shirt"]
            elif modern:
                self.team = getattr(self, "dress", {}).get("tee", self.trouser)
            elif short:
                self.team = _dye("raw linen", (.82,.658,.421), (.52,.304,.16))
            elif scout and industrial:
                self.team = self.trouser
            self.sleeve = self.team if porter or ((industrial or modern) and not civilian) else self.skin
            sculpt.arms(self, m)
            if self.sleeve != self.skin:
                for elbow in self.elbows:
                    ring(.025, .006, (0,0,-.185), m["leather"], parent=elbow)

        def pose(self, anim, t):
            if not self.ready:
                super().pose(anim, t)
                return
            if civilian and anim == "kneel":
                return take_knee(self, t, "saw")
            if civilian and industrial and anim == "drill_kneel":
                return take_knee(self, t, "mine")
            p = self.performance
            p._reset_extras()
            self.load_pivot.matrix_basis = Matrix.Identity(4)
            seated = getattr(self, "mounted", False) or anim == "row"
            # Keep hands, props and shoulders on one clock. Riders still
            # follow the saddle, and a worker keeps the original rest pose.
            watching = anim == "idle" and not civilian
            phase = breath_time(t) if watching and not seated else t
            super().pose(anim, phase)
            if anim == "walk" and not seated:
                prior = self.body.matrix_basis.copy()
                p._run(t)
                if porter:
                    p.plant_stick(t)
                elif not self.free_arms:
                    self.load_pivot.matrix_basis = self.body.matrix_basis @ prior.inverted()
            elif anim == "idle" and not seated:
                # Rest over one hip, with one relaxed knee and the other
                # slightly bent. Preserve the original arm and prop poses.
                sway = math.sin(math.tau*phase)
                if not porter:
                    for i, x in enumerate((-.065, .117) if scout else (-.115, .042)):
                        leg = self.legs[i]
                        leg.location.z = .635
                        a, b = self._leg_to(x, -.635)
                        leg.rotation_euler = (0, a, 0)
                        self.knees[i].rotation_euler = (0, b, 0)
                    self.body.location.z -= .025
                    self.load_pivot.location.z = -.025
                self.head.rotation_euler = (0, -.045, 0) if watching else (0, -.045 + .024*sway, .09*sway)
                if self.free_arms:
                    for i, side in enumerate((-1, 1)):
                        self.arms[i].rotation_euler = (.126*side, .1 + side*(.055+.031*sway), 0)
                        self.elbows[i].rotation_euler.y = -.38 + .14*side
            if watching:
                glance(self.head, t, .3 if scout else .16 if porter else .12)
            if anim != "walk" and not seated:
                for leg, knee, ankle in zip(self.legs, self.knees, self.ankles):
                    pitch = leg.rotation_euler.y + knee.rotation_euler.y
                    if abs(pitch) < 1.1:
                        ankle.rotation_euler.y = -pitch
            for closed, relaxed in self.hands:
                loose = anim == "idle" and self.free_arms
                closed.hide_render, relaxed.hide_render = loose, not loose
            sculpt.deform(self)

    return Actor

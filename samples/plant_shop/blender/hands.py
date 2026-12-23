"""The keeper's own hands, which the player always sees from behind. Fingers point to +Y, which is ahead in the
game. The origin is in the palm, where things touch it."""
from people import KEEPER
from shapes import Model


def hand(name, side):
    """`side` is 1 for the right hand and -1 for the left one."""
    m = Model()
    skin, sleeve = m.mat("skin", KEEPER["skin"]), m.mat("shirt", KEEPER["shirt"])
    cuff = m.mat("cuff", "#dccfb4")

    def at(points):
        return [(side * x, y, z) for x, y, z in points]

    m.ball((side * 0.016, -0.035, 0), (0.022, 0.052, 0.044), skin, 14, 10)
    for i, z in enumerate((0.031, 0.0105, -0.0105, -0.03)):
        far = (0.0, 0.006, 0.002, -0.012)[i]
        m.tube(at([(0.016, 0.0, z), (0.01, 0.04 + far, z), (-0.012, 0.064 + far, z), (-0.036, 0.062 + far, z), (-0.042, 0.06 + far, z)]),
               [0.0125, 0.0125, 0.0115, 0.0105, 0.006], skin, 8)
    m.tube(at([(0.012, -0.05, 0.03), (0.0, -0.02, 0.052), (-0.016, 0.012, 0.058), (-0.024, 0.026, 0.056)]), [0.014, 0.0145, 0.0125, 0.007], skin, 8)
    # The arm goes back and down, to where the shoulder would be.
    m.tube(at([(0.018, -0.07, -0.002), (0.024, -0.12, -0.012), (0.04, -0.2, -0.05)]), [0.027, 0.025, 0.032], skin, 12)
    m.tube(at([(0.036, -0.18, -0.04), (0.043, -0.21, -0.055)]), [0.05, 0.051], cuff, 14)
    m.tube(at([(0.041, -0.2, -0.05), (0.07, -0.34, -0.13), (0.1, -0.5, -0.24)]), [0.046, 0.055, 0.062], sleeve, 14)
    m.build(name)


def pour():
    """Water from the spout of the can, which is at the origin."""
    m = Model()
    water = m.mat("pour", "#a9dbe8")
    for side, ahead in ((-0.014, 0.0), (0.0, 0.012), (0.014, 0.0)):
        m.tube([(0, 0, 0), (side * 0.6, 0.03 + ahead, -0.05), (side, 0.045 + ahead, -0.16), (side * 1.2, 0.05 + ahead, -0.3)],
               [0.004, 0.0045, 0.005, 0.003], water, 6)
    m.build("pour")

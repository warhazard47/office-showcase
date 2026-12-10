import math
from geo import *
from models import MATS, PI

MATS.update({
 'cee_blue':      dict(c=(0.02,0.10,0.55), m=0.0, r=0.42),
 'cee_blue_dark': dict(c=(0.01,0.05,0.30), m=0.0, r=0.5),
 'metal_light':   dict(c=(0.66,0.68,0.70), m=0.7, r=0.4),
 'olive':         dict(c=(0.20,0.21,0.12), m=0.6, r=0.5),
 'olive_dark':    dict(c=(0.12,0.13,0.08), m=0.6, r=0.55),
 'insert_green':  dict(c=(0.0,0.52,0.42),  m=0.0, r=0.5),
})

def gear_poly(r_out, r_in, teeth, steps=3):
    pts = []
    for i in range(teeth):
        a0 = 2*PI*i/teeth; da = 2*PI/teeth
        for k, rr in enumerate((r_in, r_out, r_out, r_in)):
            a = a0 + da*(k/4.0 + 0.0)
            pts.append((rr*math.cos(a), rr*math.sin(a)))
    return np.array(pts)

def screw_holes(g, pts, z, rr=2.6, ring=4.2):
    for x, y in pts:
        g.add('cavity', extrude_poly(circle_poly(rr, 20), z-0.8, z+0.03, caps=(False, True)), T(x, y, 0))
        g.add('metal_dark', annulus(ring, rr, z+0.04), T(x, y, 0))

def pin(g, mat, x, y, r, z0, z1, taper=0.6):
    g.add(mat, loft([(circle_poly(r,20), z0), (circle_poly(r,20), z1-1.8), (circle_poly(r*taper,20), z1-0.5), (circle_poly(r*0.25,20), z1)]), T(x, y, 0))

# =========================================================== CEE 16A 3-pin biru (IEC 60309)
CEE_PINS = [(-7.2, 4.8, 2.4), (7.2, 4.8, 2.4), (0.0, -8.2, 3.0)]   # L, N, PE

def socket_cee():
    g = Geo()
    g.add('metal_light', rbox(80, 80, 3, 6, 3), T(0, 0, -35.5))
    screw_holes(g, [(sx*31, sy*31) for sx in (-1,1) for sy in (-1,1)], -34.0)
    g.add('cee_blue', loft([(circle_poly(27,48), -34), (circle_poly(24,48), -31.5), (circle_poly(21.5,48), -27)]))
    g.add('cee_blue', extrude_poly(circle_poly(21.5,48), -27, 0, caps=(False, False)))
    g.add('cee_blue', annulus(21.5, 17.0, 0.0, n=48))
    g.add('cee_blue', rbox(8, 5, 12, 1.2, 1), T(0, -22.5, -4))
    g.add('plastic_dark', extrude_poly(circle_poly(17,48), -34.2, 0, caps=(False, False), inward=True))
    g.add('plastic_dark', extrude_poly(circle_poly(17,48), -34.4, -33.9, caps=(False, True)))
    for x, y, r in CEE_PINS: pin(g, 'gold', x, y, r, -34.0, -10)
    return g

def plug_cee():
    g = Geo()
    g.add('plastic_dark', extrude_poly(circle_poly(16.4,48), -33, 0, caps=(True, False)))
    for x, y, r in CEE_PINS:
        g.add('cavity', extrude_poly(circle_poly(r+0.25,20), -33.06, -33.0, caps=(True, False)), T(x, y, 0))
        g.add('gold', annulus(r+1.2, r+0.25, -33.02, nz=-1, n=20), T(x, y, 0))
    g.add('cee_blue_dark', annulus(23.5, 16.4, 0.0, nz=-1, n=48))
    g.add('cee_blue', extrude_poly(circle_poly(23.5,48), 0, 34, caps=(False, False)))
    g.add('cee_blue_dark', extrude_poly(circle_poly(25.2,48), 0, 22, caps=(False, True)))
    g.add('cee_blue_dark', annulus(25.2, 23.5, 0.0, nz=-1, n=48))
    for i in range(36):
        a = 2*PI*i/36
        g.add('cee_blue_dark', rbox(2.0, 1.8, 20.0, 0.5, 1), T(25.6*math.cos(a), 25.6*math.sin(a), 11.0) @ Rz(a))
    g.add('rubber', loft([(circle_poly(23.0,40), 33.5), (circle_poly(17.0,40), 46), (circle_poly(10.5,40), 62)]))
    g.add('cable_black', extrude_poly(circle_poly(9.0,32), 61.5, 61.5+8.0, caps=(False, False)))
    return g, -33.0, 61.5+8.0, 9.0

# =========================================================== konektor militer bulat (MIL-DTL-5015 style)
def mil_contacts():
    return [(12*math.cos(math.radians(a)), 12*math.sin(math.radians(a))) for a in (45,135,225,315)]

def socket_mil():
    g = Geo()
    g.add('olive', rbox(70, 70, 4, 6, 3), T(0, 0, -24))
    screw_holes(g, [(sx*27, sy*27) for sx in (-1,1) for sy in (-1,1)], -22.0, rr=2.4, ring=4.0)
    g.add('olive', extrude_poly(circle_poly(23.5,56), -22, 0, caps=(False, False)))
    g.add('olive', annulus(23.5, 20.8, 0.0, n=56))
    for a in (90, 210, 330):
        g.add('olive_dark', rbox(5, 3, 4, 0.8, 1), T(25*math.cos(math.radians(a)), 25*math.sin(math.radians(a)), -5) @ Rz(math.radians(a)))
    g.add('olive_dark', rbox(4, 4, 6, 0.6, 1), T(0, 22.8, -3))
    g.add('cavity', extrude_poly(circle_poly(20.8,56), -22, 0, caps=(False, False), inward=True))
    g.add('insert_green', extrude_poly(circle_poly(20.6,56), -30, -21.5, caps=(False, True)))
    for x, y in mil_contacts(): pin(g, 'gold', x, y, 2.2, -21.5, -7, taper=0.7)
    g.add('metal', extrude_poly(circle_poly(4.0,6), -27, -20.7, caps=(False, True)))
    return g

def plug_mil():
    g = Geo()
    # hidung + insert hijau (kontak soket emas, pusat hex perak)
    g.add('olive', extrude_poly(circle_poly(20.4,56), -22, -8, caps=(False, False)))
    g.add('olive', annulus(20.4, 18.8, -22.0, nz=-1, n=56))
    g.add('cavity', extrude_poly(circle_poly(18.8,56), -22, -21.0, caps=(False, False), inward=True))
    g.add('insert_green', extrude_poly(circle_poly(18.7,56), -21, -8, caps=(True, False)))
    for x, y in mil_contacts():
        g.add('cavity', extrude_poly(circle_poly(1.7,16), -21.06, -21.0, caps=(True, False)), T(x, y, 0))
        g.add('gold', annulus(3.0, 1.7, -21.02, nz=-1, n=16), T(x, y, 0))
    g.add('metal', extrude_poly(circle_poly(4.4,6), -21.4, -19.3, caps=(True, False)))
    # cincin kopling beralur + badan
    g.add('olive', extrude_poly(gear_poly(26.5, 25.3, 40), -8, 22, caps=(True, True)))
    g.add('olive', extrude_poly(circle_poly(21.5,48), 21.5, 40, caps=(False, False)))
    # siku -> ke bawah (-Y)
    g.add('olive', rbox(30, 30, 24, 8, 2), T(0, 0, 34))
    g.add('olive', extrude_poly(circle_poly(14.0,40), 0, 38, caps=(False, False)), T(0,0,34) @ Rx(PI/2))
    g.add('olive_dark', extrude_poly(circle_poly(11.8,36), 36, 50, caps=(False, True)), T(0,0,34) @ Rx(PI/2))
    g.add('rubber', loft([(circle_poly(10.2,32), 49.5), (circle_poly(8.0,32), 70)]), T(0,0,34) @ Rx(PI/2))
    g.add('cable_black', extrude_poly(circle_poly(8.0,32), 69.5, 69.5+8.0, caps=(False, False)), T(0,0,34) @ Rx(PI/2))
    return g, -22.0, 8.0

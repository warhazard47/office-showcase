import math, numpy as np
from geo import *

PI = math.pi
MATS = {
 'chassis':     dict(c=(0.075,0.078,0.086), m=0.75, r=0.42),
 'chassis_top': dict(c=(0.105,0.108,0.12),  m=0.8,  r=0.36),
 'keycap':      dict(c=(0.05,0.052,0.058),  m=0.0,  r=0.55),
 'touchpad':    dict(c=(0.035,0.037,0.046), m=0.1,  r=0.22),
 'bezel':       dict(c=(0.008,0.008,0.011), m=0.0,  r=0.3),
 'screen_off':  dict(c=(0.012,0.015,0.024), m=0.0,  r=0.08, e=(0.012,0.022,0.045)),
 'cavity':      dict(c=(0.006,0.006,0.007), m=0.0,  r=0.95),
 'metal':       dict(c=(0.80,0.81,0.82),    m=1.0,  r=0.26),
 'metal_dark':  dict(c=(0.30,0.31,0.33),    m=1.0,  r=0.35),
 'gold':        dict(c=(1.0,0.78,0.34),     m=1.0,  r=0.2),
 'usb3_blue':   dict(c=(0.04,0.22,0.9),     m=0.0,  r=0.55),
 'tongue':      dict(c=(0.03,0.03,0.035),   m=0.0,  r=0.6),
 'rubber':      dict(c=(0.02,0.02,0.023),   m=0.0,  r=0.72),
 'cable_lan':   dict(c=(0.12,0.62,0.96),    m=0.0,  r=0.45),
 'cable_black': dict(c=(0.025,0.025,0.028), m=0.0,  r=0.6),
 'plastic_clear': dict(c=(0.86,0.92,0.97), a=0.45, m=0.0, r=0.12),
 'plastic_dark':  dict(c=(0.05,0.05,0.055), m=0.0, r=0.5),
 'plastic_white': dict(c=(0.86,0.87,0.89), m=0.0, r=0.42),
 'led_green':   dict(c=(0.05,0.3,0.08), e=(0.2,1.0,0.3), r=0.4),
 'led_amber':   dict(c=(0.3,0.15,0.02), e=(1.0,0.6,0.05), r=0.4),
 'led_white':   dict(c=(0.8,0.8,0.8), e=(1.0,1.0,1.0), r=0.4),
 'accent':      dict(c=(0.25,0.05,0.4), e=(0.65,0.2,1.0), r=0.4),
 'foot':        dict(c=(0.015,0.015,0.017), m=0.0, r=0.85),
}
_glow = [(0.55,0.12,0.95),(0.72,0.12,0.9),(0.9,0.15,0.75),(0.95,0.2,0.55),(0.7,0.2,0.9),(0.45,0.25,0.98),(0.2,0.45,1.0),(0.1,0.7,0.95)]
for i,c in enumerate(_glow): MATS[f'glow_{i}'] = dict(c=tuple(x*0.3 for x in c), e=c, r=0.5)

# ============================================================ SOCKET (sisi device)
# frame lokal: +Z = arah keluar dari device, origin = tengah mulut port, bidang plat di z=0.
def hdmi_hole():
    return np.array([(-7.0,2.3),(-7.0,-0.4),(-5.3,-2.3),(5.3,-2.3),(7.0,-0.4),(7.0,2.3)])
def rj45_hole():
    return np.array([(-6.0,-4.3),(-2.1,-4.3),(-2.1,-5.9),(2.1,-5.9),(2.1,-4.3),(6.0,-4.3),(6.0,4.3),(-6.0,4.3)])
def c14_hole():
    return np.array([(-13.9,9.9),(-13.9,-1.0),(-9.6,-9.9),(9.6,-9.9),(13.9,-1.0),(13.9,9.9)])

HOLE_W = dict(usb_a=12.7, usb_c=8.7, rj45=12.0, dc=7.3, hdmi=14.0, audio=6.4, ac=48.0, c14=27.8)

def _hole_bbox(h):
    return h[:,0].min(), h[:,0].max(), h[:,1].min(), h[:,1].max()

def _frame(g, hole, mg=1.1):
    x0,x1,y0,y1 = _hole_bbox(hole)
    g.add('metal_dark', plate_with_hole((x0-mg,x1+mg,y0-mg,y1+mg), hole, z=0.1))

def socket(kind, rect, plate='chassis', led=True):
    g = Geo()
    _orig_add = g.add
    def _framed(mat, part, M=None):
        return _orig_add(mat, part, M)
    def cav(hole, depth, mat='cavity'):
        g.add(mat, extrude_poly(hole, -depth, 0, caps=(True, False), inward=True))
    if kind == 'usb_a':
        hole = rrect_poly(12.7, 5.6, 0.5); cav(hole, 14)
        g.add(plate, plate_with_hole(rect, hole)); _frame(g, hole)
        g.add('usb3_blue', box(11.6,1.9,10.5), T(0,-0.5,-8.75))
        for x in (-3.5,-1.0,1.0,3.5): g.add('gold', box(0.9,0.06,5.0), T(x,0.48,-7.0))
        for x in (-4.4,-2.2,0,2.2,4.4): g.add('gold', box(0.7,0.06,2.2), T(x,0.48,-11.8))
    elif kind == 'usb_c':
        hole = stadium(8.7, 2.9); cav(hole, 7.5)
        g.add(plate, plate_with_hole(rect, hole)); _frame(g, hole)
        g.add('tongue', box(6.8,0.72,6.0), T(0,0,-4.5))
        for i in range(12):
            x=(i-5.5)*0.5
            for s in (-1,1): g.add('gold', box(0.28,0.05,1.5), T(x,s*0.37,-2.6))
    elif kind == 'rj45':
        hole = rj45_hole(); cav(hole, 16)
        g.add(plate, plate_with_hole(rect, hole)); _frame(g, hole)
        g.add('plastic_dark', box(10.6,1.6,3.0), T(0,3.5,-14.6))
        for i in range(8): g.add('gold', box(0.38,0.1,9.0), T((i-3.5)*1.02, 3.35, -10.0))
        if led:
            xm = (rect[1]-3.0)
            g.add('led_green', box(1.8,1.0,0.12), T(xm, 6.1, 0.05)); g.add('led_amber', box(1.8,1.0,0.12), T(-xm, 6.1, 0.05))
    elif kind == 'dc':
        hole = circle_poly(3.65, 32); cav(hole, 12)
        g.add(plate, plate_with_hole(rect, hole)); _frame(g, hole)
        g.add('metal', extrude_poly(circle_poly(1.5,20), -12, -2.0, caps=(False, True)))
    elif kind == 'hdmi':
        hole = hdmi_hole(); cav(hole, 12)
        g.add(plate, plate_with_hole(rect, hole)); _frame(g, hole)
        g.add('tongue', box(11.6,0.9,9.0), T(0,0.1,-7.5))
        for i in range(10): g.add('gold', box(0.3,0.05,2.0), T((i-4.5)*0.95,0.56,-3.2))
    elif kind == 'audio':
        hole = circle_poly(3.2, 28); cav(hole, 12)
        g.add(plate, plate_with_hole(rect, hole)); _frame(g, hole)
        g.add('metal', extrude_poly(circle_poly(2.6,20), -12, -6.0, caps=(False,True), inward=True))
    elif kind == 'ac':   # stop kontak 2 lubang bulat (tipe C/F); rect = (xmin,xmax,ymin,ymax) di sekitar titik tengah
        hole = circle_poly(2.55, 28)
        for sx in (-1, 1):
            rel = (rect[0]+9.5, 9.5, rect[2], rect[3]) if sx < 0 else (-9.5, rect[1]-9.5, rect[2], rect[3])
            g.add(plate, plate_with_hole(rel, hole), T(sx*9.5,0,0))
            g.add('cavity', extrude_poly(hole, -18, 0, caps=(True,False), inward=True), T(sx*9.5,0,0))
            g.add('metal', extrude_poly(circle_poly(3.5,28), 0, 0.3, caps=(False,False)), T(sx*9.5,0,0))
            g.add('metal', annulus(3.5, 2.55, 0.3), T(sx*9.5,0,0))
        for sy in (-1,1): g.add('metal', box(7,2.6,0.4), T(0,sy*(rect[3]-4.5),0.2))
    elif kind == 'c14':   # inlet IEC C14 berflens 47x28 mm, 2 lubang baut (jarak 40 mm), shroud menonjol 6 mm
        hole = c14_hole(); collar = hole*1.14; H = 6.0
        g.add(plate, rbox(47, 28, 3.0, 2.5, 3), T(0, 0, -H-1.5))
        g.add(plate, extrude_poly(collar, -H, 0, caps=(False, False)))
        g.add(plate, poly_ring(collar, hole, z=0.0))
        g.add('metal_dark', poly_ring(collar*1.0, collar*0.985, z=0.02))
        g.add('cavity', extrude_poly(hole, -14, 0, caps=(True, False), inward=True))
        for sx in (-1, 1):
            g.add('cavity', extrude_poly(circle_poly(2.0, 24), -H-0.6, -H+0.03, caps=(False, True)), T(sx*20, 0, 0))
            g.add('metal_dark', annulus(3.1, 2.0, -H+0.04), T(sx*20, 0, 0))
        for x in (-5.0, 5.0): g.add('metal', box(4.8, 1.2, 12), T(x, 3.2, -8))
        g.add('metal', box(4.8, 1.2, 12), T(0, -4.8, -8))
    return g

SOCKET_RECT = dict(usb_a=(-14,14,-9,9), usb_c=(-12,12,-9,9), rj45=(-15,15,-11,11), dc=(-11,11,-9,9),
                   hdmi=(-15,15,-9,9), audio=(-10,10,-9,9), ac=(-30,30,-24,24), c14=(-20,20,-16,16))
SOCKET_NAME = dict(usb_a='USB-A', usb_c='USB-C', rj45='RJ45', dc='DC_Barrel', hdmi='HDMI', audio='Audio35', ac='AC_TypeCF', c14='IEC_C14')

# ============================================================ PLUG (sisi kabel)
# frame lokal: ujung colok di z<0, badan/kabel ke +Z, origin = bidang mulut socket saat tercolok penuh.
STUB = 8.0   # mm: sisa kabel sangat pendek; sisanya kabel dinamis (Bezier/tube) dari node cable_end
def cable_stub(g, mat, r, z0, z1):
    g.add(mat, extrude_poly(circle_poly(r), z0, z0+STUB, caps=(False, False)))

def plug_rj45():
    g = Geo()
    g.add('plastic_clear', rbox(11.7,8.0,19.0,0.5,2), T(0,0,-5.0))
    g.add('plastic_dark', box(10.0,5.0,12.0), T(0,0,-3.0))
    for i in range(8): g.add('gold', box(0.42,0.1,8.5), T((i-3.5)*1.02, 4.03, -9.85))
    g.add('plastic_clear', box(6.6,0.7,11.0), T(0,-4.0,-5.5) @ Rx(math.radians(12)) @ T(0,0,5.5))
    g.add('plastic_clear', box(1.0,3.0,1.0), T(-2.9,-5.2,-0.2)); g.add('plastic_clear', box(1.0,3.0,1.0), T(2.9,-5.2,-0.2))
    g.add('cable_lan', loft([(superellipse(6.1,4.6,6),3.5),(superellipse(6.1,4.6,6),9.5),(circle_poly(3.0),26)]))
    cable_stub(g, 'cable_lan', 3.0, 25.5, 90)
    return g, -14.5, 25.5+8.0, 3.0

def plug_usb_a():
    g = Geo()
    outer = rrect_poly(12.0, 4.5, 0.4); inner = rrect_poly(11.4, 3.9, 0.3)
    g.add('metal', extrude_poly(outer, -12, 0, caps=(False,False)))
    g.add('metal', plate_with_hole((-6,6,-2.25,2.25), inner, z=-12, nz=-1))
    g.add('cavity', extrude_poly(inner, -12, -2.0, caps=(False,True), inward=True))
    for x in (-3.5,-1.0,1.0,3.5): g.add('gold', box(0.9,0.06,3.5), T(x,1.93,-8.5))
    for x in (-4.4,-2.2,0,2.2,4.4): g.add('gold', box(0.7,0.06,2.0), T(x,1.93,-4.8))
    g.add('usb3_blue', box(11.2,3.7,0.1), T(0,0,-2.05))
    g.add('rubber', rbox(14.5,7.4,22,1.6,2), T(0,0,11))
    g.add('rubber', rbox(15.0,7.8,3,1.2,2), T(0,0,2.2))
    g.add('rubber', loft([(superellipse(5.3,2.9,4),21.5),(circle_poly(2.2),36)]))
    cable_stub(g, 'cable_black', 2.2, 35.5, 100)
    return g, -12.0, 35.5+8.0, 2.2

def plug_usb_c():
    g = Geo()
    outer = stadium(8.4, 2.6); inner = stadium(7.8, 2.0)
    g.add('metal', extrude_poly(outer, -6.5, 0, caps=(False,False)))
    g.add('metal', plate_with_hole((-4.3,4.3,-1.4,1.4), inner, z=-6.5, nz=-1))
    g.add('cavity', extrude_poly(inner, -6.5, -1.0, caps=(False,True), inward=True))
    for i in range(12):
        x=(i-5.5)*0.5
        for s in (-1,1): g.add('gold', box(0.28,0.05,2.0), T(x,s*0.98,-3.6))
    g.add('rubber', rbox(10.6,6.0,20,1.8,2), T(0,0,10))
    g.add('rubber', loft([(superellipse(4.9,2.7,3.5),19.5),(circle_poly(2.1),34)]))
    cable_stub(g, 'cable_black', 2.1, 33.5, 100)
    return g, -6.5, 33.5+8.0, 2.1

def plug_dc():
    g = Geo()
    g.add('metal', extrude_poly(circle_poly(3.6,32), -11, 0, caps=(False,False)))
    g.add('metal', annulus(3.6, 1.6, -11, nz=-1))
    g.add('cavity', extrude_poly(circle_poly(1.6,20), -11, -2.0, caps=(False,True), inward=True))
    g.add('metal_dark', extrude_poly(circle_poly(3.9,32), -0.5, 1.5, caps=(False,False)))
    g.add('rubber', loft([(circle_poly(4.6),1.0),(circle_poly(5.3),4.0),(circle_poly(5.3),22),(circle_poly(4.2),25)], ))
    g.add('rubber', loft([(circle_poly(4.2),24.5),(circle_poly(2.9),38)]))
    cable_stub(g, 'cable_black', 2.9, 37.5, 100)
    return g, -11.0, 37.5+8.0, 2.9

def plug_ac():   # Europlug / tipe C-F 2 pin bulat
    g = Geo()
    for sx in (-1,1):
        g.add('metal', loft([(circle_poly(1.2,20),-19),(circle_poly(1.9,20),-18.2),(circle_poly(1.95,20),-9.5)]), T(sx*9.5,0,0))
        g.add('plastic_dark', extrude_poly(circle_poly(2.0,20), -9.5, 0, caps=(False,False)), T(sx*9.5,0,0))
    g.add('rubber', rbox(34,15,3,1.0,2), T(0,0,-1.5))
    g.add('rubber', rbox(36,17,24,3,2), T(0,0,12))
    g.add('rubber', loft([(superellipse(10,6,4),23.5),(circle_poly(3.6),46)]))
    cable_stub(g, 'cable_black', 3.6, 45.5, 110)
    return g, -19.0, 45.5+8.0, 3.6

def plug_c13():
    g = Geo()
    s = c14_hole()*0.965
    g.add('plastic_dark', extrude_poly(s, -12, 0, caps=(False,True), smooth=30))
    g.add('plastic_dark', extrude_poly(s, -12, -11.9, caps=(True,False)))
    for x in (-5.0,5.0): g.add('cavity', box(5.3,1.7,0.06), T(x,3.2,-12.02))
    g.add('cavity', box(5.3,1.7,0.06), T(0,-4.8,-12.02))
    g.add('rubber', rbox(31,23,30,3,2), T(0,0,15))
    g.add('rubber', loft([(superellipse(13,9.5,4),29.5),(circle_poly(4.0),50)]))
    cable_stub(g, 'cable_black', 4.0, 49.5, 110)
    return g, -12.0, 49.5+8.0, 4.0

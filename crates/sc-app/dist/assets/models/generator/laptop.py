import math
from geo import *
from models import *

W, D = 354.0, 264.0
WALL_Y0, WALL_Y1, WT = 3.0, 18.0, 3.0
YC = (WALL_Y0 + WALL_Y1)/2        # 10.5 : tinggi tengah port
FEET = 2.2
LEFT  = [('dc',-98),('rj45',-62),('hdmi',-22),('usb_c',18),('usb_c',50)]
RIGHT = [('usb_a',-70),('usb_a',-35),('audio',0)]
NAMES = dict(dc='DC_In', rj45='RJ45_LAN', hdmi='HDMI', usb_c='USB_C', usb_a='USB_A', audio='Audio35')

def build_laptop(lid_open_deg=105.0):
    root = Node('ROG_Strix_G16', extras={'note':'unit=meter, +Y atas, depan laptop = +Z'})
    base_g = Geo(); base = Node('Base', t=(0, FEET, 0), geo=base_g); root.add(base)
    g = base_g
    # ---- cangkang
    g.add('chassis', rbox(W-2, 3.0, D-2, 1.4, 3), T(0,1.5,0))
    g.add('chassis_top', rbox(W, 4.6, D, 2.4, 3), T(0,20.3,0))
    g.add('chassis', box(W-2*WT, 15, WT), T(0,YC,-D/2+WT/2)); g.add('chassis', box(W-2*WT, 15, WT), T(0,YC, D/2-WT/2))
    # ---- dinding samping + port
    anchors = []
    for sign, ports in ((-1, LEFT), (1, RIGHT)):
        cur = -D/2 + WT
        for kind, zc in sorted(ports, key=lambda p: p[1]):
            tw = HOLE_W[kind] + 9
            z0, z1 = zc - tw/2, zc + tw/2
            if z0 > cur: g.add('chassis', box(WT,15,z0-cur), T(sign*(W/2-WT/2), YC, (cur+z0)/2))
            rect = (-tw/2, tw/2, -7.5, 7.5)
            M = T(sign*W/2, YC, zc) @ Ry(sign*PI/2)
            g.merge(socket(kind, rect, 'chassis', led=True), M)
            anchors.append((kind, sign, zc, M))
            cur = z1
        end = D/2 - WT
        if end > cur: g.add('chassis', box(WT,15,end-cur), T(sign*(W/2-WT/2), YC, (cur+end)/2))
    cnt = {}
    for kind, sign, zc, M in anchors:
        cnt[kind] = cnt.get(kind,0)+1
        name = f"port_{NAMES[kind]}_{cnt[kind]}"
        side = 'left' if sign<0 else 'right'
        base.add(Node(name, t=(sign*W/2, YC, zc), axis=(0,1,0), angle=sign*PI/2,
                      extras={'port':NAMES[kind], 'side':side, 'note':'+Z node = arah keluar; plug dengan origin di node ini = tercolok penuh'}))
    # ---- belakang: ventilasi
    for gx in (-1, 1):
        for i in range(8):
            g.add('cavity', box(11, 8, 0.3), T(gx*(58+i*13.5), YC, -D/2-0.05))
    # ---- kaki karet
    for sx in (-1,1):
        for sz in (-1,1): g.add('foot', extrude_poly(circle_poly(7,24),0,1,caps=(True,True)).__class__ and rbox(14,FEET,14,1.0,1), T(sx*(W/2-28), -FEET/2, sz*(D/2-24)))
    # ---- dek: area keyboard
    top = 22.6
    g.add('bezel', rbox(338, 0.6, 108, 0.25, 1), T(0, top+0.3, -41))
    for i in range(8):
        bw = 326/8
        g.add(f'glow_{i}', box(bw+0.01, 0.2, 100), T(-163+bw*(i+.5), top+0.7, -41))
    pitch = 17.6; main_u = 15.0
    x0 = -163.7
    rows = [([1]*13+[2], 12.5, -85.75),
            ([1]*13+[2], pitch, -69.7),
            ([1.5]+[1]*12+[1.5], pitch, -52.1),
            ([1.75]+[1]*11+[2.25], pitch, -34.5),
            ([2.25]+[1]*10+[2.75], pitch, -16.9),
            ([1.25,1.25,1.25,1.25,6.25,1,1,1], pitch, 0.7)]
    kz = 24.6
    for widths, rh, zc in rows:
        sc = main_u/sum(widths); xx = x0
        for w in widths:
            w *= sc; kw = w*pitch
            g.add('keycap', rbox(kw-1.7, 2.4, rh-1.7, 0.9, 1), T(xx+kw/2, kz, zc))
            xx += kw
    npitch = 14.6; nx0 = x0 + main_u*pitch + 3.0
    for r in range(5):
        for c in range(4):
            g.add('keycap', rbox(npitch-1.6, 2.4, 15.9, 0.9, 1), T(nx0+npitch*(c+.5), kz, -69.7+17.6*r))
    for c in range(4):
        g.add('keycap', rbox(npitch-1.6, 2.4, 10.8, 0.9, 1), T(nx0+npitch*(c+.5), kz, -85.75))
    # touchpad + tombol power + speaker
    g.add('touchpad', rbox(130,0.6,80,0.25,1), T(-10, top+0.3, 72))
    g.add('chassis', extrude_poly(circle_poly(6.5,28), 0, 1.4, caps=(True,True)), T(150, top, -105) @ Rx(-PI/2))
    g.add('led_white', extrude_poly(circle_poly(1.3,16), 0, 0.15, caps=(True,True)), T(150, top+1.42, -105) @ Rx(-PI/2))
    for sx in (-1,1):
        for i in range(14): g.add('cavity', box(0.9, 0.15, 16), T(sx*(W/2-11.5+ (i%2)*0) + sx*(-(i*2.1)) , top+0.02, 55))
    # ---- engsel
    hz, hy = -D/2+12, top+1.0
    for sx in (-1,1):
        g.add('metal_dark', extrude_poly(circle_poly(3.4,24),-20,20,caps=(True,True)), T(sx*(W/2-60), hy, hz) @ Ry(PI/2))
        g.add('chassis_top', rbox(56, 7.5, 13, 2.2, 2), T(sx*(W/2-60), top+0.6, hz-1))
    g.add('chassis_top', rbox(W-150, 4, 12, 1.6, 2), T(0, top+0.2, hz-2))
    # ---- LID (pose terbuka, pivot = engsel)
    tilt = math.radians(lid_open_deg - 90)
    lid_g = Geo()
    lid = Node('Lid', t=(0, hy, hz), axis=(1,0,0), angle=-tilt, geo=lid_g)
    base.add(lid)
    LH = 250.0
    lid_g.add('chassis_top', rbox(W, LH, 6.5, 2.5, 3), T(0, LH/2, -3.25))
    lid_g.add('bezel', rbox(W-6, LH-6, 0.5, 0.2, 1), T(0, LH/2, 0.25))
    lid_g.add('bezel', extrude_poly(circle_poly(1.5,16), 0, 0.2, caps=(True,True)), T(0, LH-5.5, 0.55))
    lid_g.add('accent', box(2.2, 120, 0.3), T(W/2-40, 70, -6.6) @ Rz(math.radians(35)))
    lid_g.add('accent', box(1.2, 80, 0.3), T(W/2-52, 55, -6.6) @ Rz(math.radians(35)))
    sw, sh = 344.6, 215.4; cy = 20 + sh/2
    sg = Geo()
    P = np.array([[-sw/2,-sh/2,0],[sw/2,-sh/2,0],[sw/2,sh/2,0],[-sw/2,sh/2,0]],float)
    N = np.tile([0,0,1.0],(4,1)); UV = np.array([[0,1],[1,1],[1,0],[0,0]],float)
    sg.add('screen_off', (P,N,UV,np.array([[0,1,2],[0,2,3]])))
    lid.add(Node('Screen', t=(0, cy, 0.6), geo=sg, extras={'note':'quad 16:10 344.6x215.4 mm; UV (0,0)=kiri-atas. Ganti material dengan texture UI layar yang sudah ada.'}))
    return root

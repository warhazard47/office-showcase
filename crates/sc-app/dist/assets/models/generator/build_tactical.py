import sys, os; sys.path.insert(0,'.')
from tactical import *
OUT = sys.argv[1] if len(sys.argv) > 1 else '..'
def wr(name, g, tip=None, end=None, kind='socket', endrot=False, rad=0.0):
    r = Node(name, geo=g, extras={'note':'origin = bibir mulut socket / bidang colok penuh; +Z keluar dari device'})
    if kind == 'socket': r.add(Node('mouth'))
    else:
        r.add(Node('plug_tip', t=(0,0,tip)))
        if endrot: r.add(Node('cable_end', t=end, axis=(1,0,0), angle=PI/2, extras={'note':'kabel keluar ke -Y; +Z node = arah kabel', 'cable_radius_m': rad*0.001}))
        else: r.add(Node('cable_end', t=(0,0,end), extras={'note':'arah +Z', 'cable_radius_m': rad*0.001}))
    return write_glb(os.path.join(OUT, name+'.glb'), r, MATS)
wr('socket_cee_blue_16a', socket_cee())
g,tip,end,rad = plug_cee(); wr('plug_cee_blue_16a', g, tip, end, 'plug', rad=rad)
wr('socket_mil_circular_4p', socket_mil())
g,tip,ext = plug_mil(); wr('plug_mil_circular_4p_rightangle', g, tip, (0,-(69.5+ext),34), 'plug', endrot=True, rad=8.0)

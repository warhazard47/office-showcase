import sys, os, math
sys.path.insert(0,'/home/claude/gen')
from geo import *; from models import *; from laptop import build_laptop
OUT='/mnt/user-data/outputs/models'
os.makedirs(OUT, exist_ok=True)
sizes = {}
# laptop
sizes['rog_strix_g16.glb'] = write_glb(f'{OUT}/rog_strix_g16.glb', build_laptop(), MATS)
# plugs
for fn, nm in ((plug_rj45,'rj45'),(plug_usb_a,'usb_a'),(plug_usb_c,'usb_c'),(plug_dc,'dc_barrel'),(plug_ac,'ac_type_cf'),(plug_c13,'iec_c13')):
    g, tip, end, rad = fn()
    r = Node('Plug_'+nm, geo=g, extras={'note':'origin = bidang mulut socket saat tercolok penuh; ujung colok di -Z; kabel keluar ke +Z'})
    r.add(Node('plug_tip', t=(0,0,tip))); r.add(Node('cable_end', t=(0,0,end), extras={'note':'titik awal kabel dinamis, arah +Z', 'cable_radius_m': rad*0.001}))
    sizes[f'plug_{nm}.glb'] = write_glb(f'{OUT}/plug_{nm}.glb', r, MATS)
# sockets (untuk dipasang di modem / hub / phonebank / power strip)
for k in HOLE_W:
    g = socket(k, SOCKET_RECT[k], 'chassis', led=True)
    r = Node('Socket_'+SOCKET_NAME[k], geo=g, extras={'note':'origin = tengah mulut port; +Z = arah keluar dari device'})
    r.add(Node('mouth'))
    nm = {'dc':'dc_barrel','ac':'ac_type_cf','c14':'iec_c14'}.get(k,k)
    sizes[f'socket_{nm}.glb'] = write_glb(f'{OUT}/socket_{nm}.glb', r, MATS)
for k,v in sizes.items(): print(f'{k:24s} {v/1024:8.1f} KB')

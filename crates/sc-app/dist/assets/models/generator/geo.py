"""Mini toolkit: primitif mesh (numpy) + penulis GLB. Satuan kerja: mm, ditulis ke GLB sebagai meter."""
import numpy as np, json, struct, math

def _nz(v, axis=-1):
    n = np.linalg.norm(v, axis=axis, keepdims=True)
    n[n == 0] = 1
    return v / n

def T(x=0, y=0, z=0):
    m = np.eye(4); m[:3, 3] = [x, y, z]; return m
def Rx(a):
    c, s = math.cos(a), math.sin(a); m = np.eye(4); m[1,1]=c; m[1,2]=-s; m[2,1]=s; m[2,2]=c; return m
def Ry(a):
    c, s = math.cos(a), math.sin(a); m = np.eye(4); m[0,0]=c; m[0,2]=s; m[2,0]=-s; m[2,2]=c; return m
def Rz(a):
    c, s = math.cos(a), math.sin(a); m = np.eye(4); m[0,0]=c; m[0,1]=-s; m[1,0]=s; m[1,1]=c; return m

def fix_winding(P, N, I):
    a, b, c = P[I[:,0]], P[I[:,1]], P[I[:,2]]
    tn = np.cross(b - a, c - a)
    vn = N[I[:,0]] + N[I[:,1]] + N[I[:,2]]
    flip = (tn * vn).sum(1) < 0
    I = I.copy()
    I[flip] = I[flip][:, [0, 2, 1]]
    return I

class Geo:
    def __init__(s): s.parts = {}
    def add(s, mat, part, M=None):
        P, N, UV, I = part
        if M is not None:
            R = M[:3, :3]
            P = P @ R.T + M[:3, 3]
            N = _nz(N @ R.T)
        s.parts.setdefault(mat, []).append((P, N, UV, I))
        return s
    def merge(s, other, M=None):
        for mat, lst in other.parts.items():
            for part in lst: s.add(mat, part, M)
        return s
    def merged(s):
        out = {}
        for mat, lst in s.parts.items():
            off = 0; Ps=[];Ns=[];Us=[];Is=[]
            for P,N,UV,I in lst:
                Ps.append(P);Ns.append(N);Us.append(UV);Is.append(I+off);off+=len(P)
            out[mat] = (np.concatenate(Ps).astype(np.float32), np.concatenate(Ns).astype(np.float32),
                        np.concatenate(Us).astype(np.float32), np.concatenate(Is).astype(np.uint32))
        return out

# ---------------- poligon 2D
def circle_poly(r, n=32):
    a = np.linspace(0, 2*math.pi, n, endpoint=False)
    return np.stack([r*np.cos(a), r*np.sin(a)], 1)
def superellipse(a, b, p=2.0, n=32):
    t = np.linspace(0, 2*math.pi, n, endpoint=False)
    c, s = np.cos(t), np.sin(t)
    return np.stack([a*np.sign(c)*np.abs(c)**(2/p), b*np.sign(s)*np.abs(s)**(2/p)], 1)
def rrect_poly(w, h, r, n=5):
    r = max(min(r, w/2, h/2), 0.05)
    cs = [(w/2-r, -h/2+r, -90), (w/2-r, h/2-r, 0), (-w/2+r, h/2-r, 90), (-w/2+r, -h/2+r, 180)]
    pts = []
    for cx, cy, a0 in cs:
        for k in range(n+1):
            a = math.radians(a0 + 90*k/n); pts.append((cx + r*math.cos(a), cy + r*math.sin(a)))
    return np.array(pts)
def stadium(w, h, n=10): return rrect_poly(w, h, h/2, n)

# ---------------- primitif
def _coords(h, r, m):
    if r <= 0: return np.array([-h, h])
    t = [r*math.tan(math.radians(45*k/m)) for k in range(m+1)]
    return np.array([-(h-r)-x for x in reversed(t)] + [(h-r)+x for x in t])

def rbox(sx, sy, sz, r=0.0, m=3):
    h = np.array([sx, sy, sz], float)/2
    r = min(r, h.min()*0.999)
    cs = [_coords(h[i], r, m) for i in range(3)]
    P=[];N=[];UV=[];I=[];off=0
    for a in range(3):
        b, c = (a+1)%3, (a+2)%3
        for sgn in (-1, 1):
            gb, gc = np.meshgrid(cs[b], cs[c], indexing='ij')
            v = np.zeros(gb.shape+(3,)); v[...,a]=sgn*h[a]; v[...,b]=gb; v[...,c]=gc
            if r > 0:
                inner = np.clip(v, -(h-r), h-r); d = v-inner
                n = _nz(d); p = inner + n*r
            else:
                n = np.zeros_like(v); n[...,a]=sgn; p = v
            nb, nc = gb.shape; idx = np.arange(nb*nc).reshape(nb, nc)
            i00=idx[:-1,:-1].ravel(); i10=idx[1:,:-1].ravel(); i01=idx[:-1,1:].ravel(); i11=idx[1:,1:].ravel()
            tr = np.concatenate([np.stack([i00,i10,i11],1), np.stack([i00,i11,i01],1)]) + off
            P.append(p.reshape(-1,3)); N.append(n.reshape(-1,3))
            UV.append(np.stack([(gb/(2*h[b])+.5).ravel(), (gc/(2*h[c])+.5).ravel()],1))
            I.append(tr); off += nb*nc
    P=np.concatenate(P);N=np.concatenate(N);UV=np.concatenate(UV);I=np.concatenate(I)
    return P, N, UV, fix_winding(P, N, I)
def box(sx, sy, sz): return rbox(sx, sy, sz, 0.0)

def extrude_poly(poly, z0, z1, caps=(True, True), inward=False, smooth=40):
    poly = np.asarray(poly, float)
    keep = [0]
    for i in range(1, len(poly)):
        if np.linalg.norm(poly[i]-poly[keep[-1]]) > 1e-7: keep.append(i)
    poly = poly[keep]
    if np.linalg.norm(poly[0]-poly[-1]) < 1e-7: poly = poly[:-1]
    n = len(poly)
    area = 0.5*np.sum(poly[:,0]*np.roll(poly[:,1],-1) - np.roll(poly[:,0],-1)*poly[:,1])
    if area < 0: poly = poly[::-1]
    e = np.roll(poly, -1, axis=0) - poly
    en = _nz(np.stack([e[:,1], -e[:,0]], 1))
    thr = math.cos(math.radians(smooth))
    P=[];N=[];UV=[];I=[];off=0
    for i in range(n):
        j=(i+1)%n; ip=(i-1)%n
        ns = _nz(en[ip]+en[i]) if en[ip]@en[i] > thr else en[i]
        ne = _nz(en[j]+en[i]) if en[j]@en[i] > thr else en[i]
        vs = [(poly[i],z0,ns),(poly[j],z0,ne),(poly[j],z1,ne),(poly[i],z1,ns)]
        for p, z, nn in vs:
            P.append([p[0],p[1],z]); N.append([nn[0],nn[1],0]); UV.append([p[0]*0.02, z*0.02])
        I += [[off,off+1,off+2],[off,off+2,off+3]]; off += 4
    cen = poly.mean(0)
    for zc, nz, on in ((z0,-1,caps[0]), (z1,1,caps[1])):
        if not on: continue
        base = off
        P.append([cen[0],cen[1],zc]); N.append([0,0,nz]); UV.append([.5,.5]); off+=1
        for p in poly:
            P.append([p[0],p[1],zc]); N.append([0,0,nz]); UV.append([p[0]*0.02,p[1]*0.02]); off+=1
        for k in range(n):
            I.append([base, base+1+k, base+1+(k+1)%n])
    P=np.array(P,float);N=np.array(N,float);UV=np.array(UV,float);I=np.array(I,int)
    if inward: N = -N
    return P, N, UV, fix_winding(P, N, I)

def _ray_poly(d, poly):
    best = None
    for i in range(len(poly)):
        a = poly[i]; b = poly[(i+1)%len(poly)]; e = b-a
        den = d[0]*e[1]-d[1]*e[0]
        if abs(den) < 1e-12: continue
        t = (a[0]*e[1]-a[1]*e[0])/den; u = (a[0]*d[1]-a[1]*d[0])/den
        if t > 1e-9 and -1e-9 <= u <= 1+1e-9 and (best is None or t < best): best = t
    return best

def plate_with_hole(rect, hole, z=0.0, nz=1):
    """Plat datar persegi panjang rect=(xmin,xmax,ymin,ymax) dengan lubang bentuk 'star-shaped' di sekitar (0,0)."""
    xmin, xmax, ymin, ymax = rect
    hole = np.asarray(hole, float)
    angs = [math.atan2(p[1], p[0]) for p in hole] + [math.atan2(y, x) for x in (xmin, xmax) for y in (ymin, ymax)]
    angs = sorted(angs); ua = [angs[0]]
    for a in angs[1:]:
        if a - ua[-1] > 1e-9: ua.append(a)
    inn=[];out=[]
    for a in ua:
        d = np.array([math.cos(a), math.sin(a)])
        inn.append(d*_ray_poly(d, hole))
        ts = []
        if d[0] > 1e-12: ts.append(xmax/d[0])
        if d[0] < -1e-12: ts.append(xmin/d[0])
        if d[1] > 1e-12: ts.append(ymax/d[1])
        if d[1] < -1e-12: ts.append(ymin/d[1])
        out.append(d*min(ts))
    k = len(ua); P=[];I=[]
    for p in inn+out: P.append([p[0],p[1],z])
    for i in range(k):
        j = (i+1)%k
        I += [[i, k+i, k+j], [i, k+j, j]]
    P=np.array(P,float); N=np.tile([0,0,nz],(len(P),1)).astype(float)
    UV=np.stack([(P[:,0]-xmin)/(xmax-xmin),(P[:,1]-ymin)/(ymax-ymin)],1)
    I=np.array(I,int)
    return P, N, UV, fix_winding(P, N, I)

def poly_ring(outer, inner, z=0.0, nz=1):
    """Cincin datar antara dua poligon star-shaped di sekitar (0,0)."""
    outer = np.asarray(outer, float); inner = np.asarray(inner, float)
    angs = sorted(math.atan2(p[1], p[0]) for p in np.concatenate([outer, inner]))
    ua = [angs[0]]
    for a in angs[1:]:
        if a - ua[-1] > 1e-9: ua.append(a)
    k = len(ua); P = []
    for poly in (inner, outer):
        for a in ua:
            d = np.array([math.cos(a), math.sin(a)]); t = _ray_poly(d, poly); P.append([d[0]*t, d[1]*t, z])
    I = []
    for i in range(k):
        j = (i+1) % k; I += [[i, k+i, k+j], [i, k+j, j]]
    P = np.array(P, float); N = np.tile([0, 0, nz], (len(P), 1)).astype(float); I = np.array(I)
    return P, N, P[:, :2]*0.03+0.5, fix_winding(P, N, I)

def annulus(r_out, r_in, z, nz=1, n=32):
    a = np.linspace(0, 2*math.pi, n, endpoint=False)
    c, s = np.cos(a), np.sin(a)
    P = np.concatenate([np.stack([r_in*c, r_in*s, np.full(n,z)],1), np.stack([r_out*c, r_out*s, np.full(n,z)],1)])
    N = np.tile([0,0,nz],(2*n,1)).astype(float)
    I = []
    for i in range(n):
        j=(i+1)%n; I += [[i,n+i,n+j],[i,n+j,j]]
    I = np.array(I)
    return P, N, P[:,:2]*0.05+0.5, fix_winding(P, N, I)

def loft(rings, caps=(False, False)):
    """rings: list[(poly Nx2, z)] dengan jumlah titik sama. Normal halus."""
    k = len(rings); n = len(rings[0][0])
    V = np.array([[[p[0], p[1], z] for p in poly] for poly, z in rings])
    Nn = np.zeros_like(V)
    for i in range(k):
        for j in range(n):
            tr = V[i,(j+1)%n]-V[i,(j-1)%n]
            tl = V[min(i+1,k-1),j]-V[max(i-1,0),j]
            Nn[i,j] = np.cross(tr, tl)
    Nn = _nz(Nn)
    P=V.reshape(-1,3); N=Nn.reshape(-1,3)
    UV=np.stack([np.tile(np.arange(n)/n,k), np.repeat(np.arange(k)/max(k-1,1),n)],1)
    I=[]
    for i in range(k-1):
        for j in range(n):
            a=i*n+j;b=i*n+(j+1)%n;c=(i+1)*n+(j+1)%n;d=(i+1)*n+j
            I += [[a,b,c],[a,c,d]]
    P=P.copy();N=N.copy();I=np.array(I)
    parts=[(P,N,UV,fix_winding(P,N,I))]
    out = parts[0]
    return out

# ---------------- GLB
class Node:
    def __init__(s, name, t=(0,0,0), axis=None, angle=0.0, geo=None, extras=None):
        s.name=name; s.t=t; s.geo=geo; s.extras=extras; s.children=[]
        if axis is None: s.q=(0,0,0,1)
        else:
            ax=np.array(axis,float); ax/=np.linalg.norm(ax); h=angle/2
            s.q=tuple(list(ax*math.sin(h))+[math.cos(h)])
    def add(s, *c): s.children += list(c); return s

def write_glb(path, root, MATS, scale=0.001):
    buf = bytearray(); views=[]; accs=[]; meshes=[]; nodes=[]; mat_index={}; mats=[]
    def mat_id(name):
        if name in mat_index: return mat_index[name]
        p = MATS[name]
        m = {"name": name, "pbrMetallicRoughness": {"baseColorFactor": [*p['c'], p.get('a',1.0)],
             "metallicFactor": p.get('m',0.0), "roughnessFactor": p.get('r',0.5)}}
        if 'e' in p: m["emissiveFactor"] = list(p['e'])
        if p.get('a',1.0) < 1.0: m["alphaMode"] = "BLEND"
        mats.append(m); mat_index[name] = len(mats)-1; return mat_index[name]
    def push(data, target):
        while len(buf) % 4: buf.append(0)
        views.append({"buffer":0,"byteOffset":len(buf),"byteLength":len(data),"target":target})
        buf.extend(data); return len(views)-1
    def acc(arr, ctype, vtype, target, minmax=False):
        vi = push(arr.tobytes(), target)
        a = {"bufferView":vi,"componentType":ctype,"count":len(arr),"type":vtype}
        if minmax: a["min"]=arr.min(0).tolist(); a["max"]=arr.max(0).tolist()
        accs.append(a); return len(accs)-1
    def walk(n):
        d = {"name": n.name}
        if any(abs(x)>1e-12 for x in n.t): d["translation"] = [float(x)*scale for x in n.t]
        if n.q != (0,0,0,1): d["rotation"] = [float(x) for x in n.q]
        if n.extras: d["extras"] = n.extras
        if n.geo is not None and n.geo.parts:
            prims=[]
            for mat,(P,N,UV,I) in n.geo.merged().items():
                prims.append({"attributes":{
                    "POSITION": acc((P*scale).astype(np.float32),5126,"VEC3",34962,True),
                    "NORMAL": acc(N.astype(np.float32),5126,"VEC3",34962),
                    "TEXCOORD_0": acc(UV.astype(np.float32),5126,"VEC2",34962)},
                    "indices": acc(I.reshape(-1).astype(np.uint32),5125,"SCALAR",34963),
                    "material": mat_id(mat), "mode": 4})
            meshes.append({"name": n.name+"_mesh", "primitives": prims}); d["mesh"]=len(meshes)-1
        idx = len(nodes); nodes.append(d)
        ch = [walk(c) for c in n.children]
        if ch: d["children"] = ch
        return idx
    r = walk(root)
    js = {"asset":{"version":"2.0","generator":"office3d-polish gen_models.py"},"scene":0,"scenes":[{"nodes":[r]}],
          "nodes":nodes,"meshes":meshes,"materials":mats,"accessors":accs,"bufferViews":views,
          "buffers":[{"byteLength":len(buf)}]}
    jb = json.dumps(js, separators=(',',':')).encode()
    while len(jb)%4: jb += b' '
    while len(buf)%4: buf.append(0)
    total = 12 + 8 + len(jb) + 8 + len(buf)
    with open(path,'wb') as f:
        f.write(struct.pack('<III',0x46546C67,2,total))
        f.write(struct.pack('<II',len(jb),0x4E4F534A)); f.write(jb)
        f.write(struct.pack('<II',len(buf),0x004E4942)); f.write(bytes(buf))
    return total

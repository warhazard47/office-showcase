import json, struct, numpy as np, math, sys
from PIL import Image

def qmat(q):
    x,y,z,w = q
    return np.array([[1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],[2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],[2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)]])

def load_glb(path):
    d = open(path,'rb').read()
    jl = struct.unpack('<I', d[12:16])[0]; js = json.loads(d[20:20+jl])
    off = 20+jl; bl = struct.unpack('<I', d[off:off+4])[0]; bin_ = d[off+8:off+8+bl]
    def acc(i):
        a = js['accessors'][i]; v = js['bufferViews'][a['bufferView']]
        ct = {5126:np.float32,5125:np.uint32}[a['componentType']]; nc = {'VEC3':3,'VEC2':2,'SCALAR':1}[a['type']]
        return np.frombuffer(bin_, ct, a['count']*nc, v['byteOffset']).reshape(-1,nc)
    tris=[]; nodes={}
    def walk(i, M):
        n = js['nodes'][i]; L = np.eye(4)
        if 'rotation' in n: L[:3,:3] = qmat(n['rotation'])
        if 'translation' in n: L[:3,3] = n['translation']
        W = M @ L; nodes[n['name']] = W
        if 'mesh' in n:
            for p in js['meshes'][n['mesh']]['primitives']:
                P = acc(p['attributes']['POSITION']).astype(float); N = acc(p['attributes']['NORMAL']).astype(float)
                I = acc(p['indices']).reshape(-1,3)
                P = P@W[:3,:3].T + W[:3,3]; N = N@W[:3,:3].T
                m = js['materials'][p['material']]; pb = m['pbrMetallicRoughness']
                tris.append((P,N,I,pb['baseColorFactor'],m.get('emissiveFactor',[0,0,0]),pb['metallicFactor'],pb['roughnessFactor']))
        for c in n.get('children',[]): walk(c, W)
    walk(js['scenes'][0]['nodes'][0], np.eye(4))
    return tris, nodes

def place(tris, M):
    out=[]
    for P,N,I,c,e,m,r in tris: out.append((P@M[:3,:3].T+M[:3,3], N@M[:3,:3].T, I,c,e,m,r))
    return out

def render(tris, eye, target, size=(900,600), fov=35, up=(0,1,0), SS=2, bg=(26,29,36)):
    w,h = size[0]*SS, size[1]*SS
    eye=np.array(eye,float); target=np.array(target,float)
    f = target-eye; f/=np.linalg.norm(f); r = np.cross(f,up); r/=np.linalg.norm(r); u = np.cross(r,f)
    focal = 0.5*h/math.tan(math.radians(fov)/2)
    img = np.zeros((h,w,3)); img[:] = np.array(bg)/255.0
    zb = np.full((h,w), np.inf)
    L1 = np.array([0.5,0.85,0.45]); L1/=np.linalg.norm(L1); L2 = np.array([-0.6,0.3,-0.5]); L2/=np.linalg.norm(L2)
    later=[]
    for P,N,I,c,e,mt,rg in tris:
        rel = P-eye; cam = np.stack([rel@r, rel@u, rel@f],1)
        z = cam[:,2]; ok = z>1e-3
        sx = cam[:,0]/np.maximum(z,1e-6)*focal + w/2; sy = -cam[:,1]/np.maximum(z,1e-6)*focal + h/2
        col = np.array(c[:3]); em = np.array(e)
        V = -(rel)/np.maximum(np.linalg.norm(rel,axis=1,keepdims=True),1e-9)
        Nn = N/np.maximum(np.linalg.norm(N,axis=1,keepdims=True),1e-9)
        diff = 0.25 + 0.75*np.clip(Nn@L1,0,1) + 0.25*np.clip(Nn@L2,0,1)
        Hh = V+L1; Hh/=np.linalg.norm(Hh,axis=1,keepdims=True)
        spec = (np.clip((Nn*Hh).sum(1),0,1)**(2+(1-rg)*60))*(0.15+0.7*mt)
        base = col*(1-0.6*mt)
        shade = base[None,:]*diff[:,None] + spec[:,None]*(0.3+0.7*mt) + em[None,:]
        alpha = c[3]
        for t in I:
            if not ok[t].all(): continue
            xs, ys = sx[t], sy[t]
            x0,x1 = int(max(0,math.floor(xs.min()))), int(min(w-1,math.ceil(xs.max())))
            y0,y1 = int(max(0,math.floor(ys.min()))), int(min(h-1,math.ceil(ys.max())))
            if x1<x0 or y1<y0: continue
            den = (ys[1]-ys[2])*(xs[0]-xs[2])+(xs[2]-xs[1])*(ys[0]-ys[2])
            if abs(den)<1e-9: continue
            # backface cull
            if den>0: continue
            gx,gy = np.meshgrid(np.arange(x0,x1+1)+0.5, np.arange(y0,y1+1)+0.5)
            a = ((ys[1]-ys[2])*(gx-xs[2])+(xs[2]-xs[1])*(gy-ys[2]))/den
            b = ((ys[2]-ys[0])*(gx-xs[2])+(xs[0]-xs[2])*(gy-ys[2]))/den
            cc = 1-a-b; m_ = (a>=0)&(b>=0)&(cc>=0)
            if not m_.any(): continue
            zz = 1/(a/z[t[0]]+b/z[t[1]]+cc/z[t[2]])
            sub = zb[y0:y1+1,x0:x1+1]
            vis = m_&(zz<sub)
            if not vis.any(): continue
            colr = a[...,None]*shade[t[0]]+b[...,None]*shade[t[1]]+cc[...,None]*shade[t[2]]
            if alpha<1.0:
                later.append((y0,y1,x0,x1,vis.copy(),colr.copy(),alpha,zz.copy())); continue
            sub[vis]=zz[vis]; img[y0:y1+1,x0:x1+1][vis]=colr[vis]
    for y0,y1,x0,x1,vis,colr,alpha,zz in later:
        v = vis&(zz<=zb[y0:y1+1,x0:x1+1]+1e-6)
        img[y0:y1+1,x0:x1+1][v] = img[y0:y1+1,x0:x1+1][v]*(1-alpha)+colr[v]*alpha
    img = np.clip(img,0,1)**(1/2.2)
    im = Image.fromarray((img*255).astype(np.uint8)).resize(size, Image.LANCZOS)
    return im

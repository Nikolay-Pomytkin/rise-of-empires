"""compare.py <before.png> <after.png> [out.png] [crops]: how far two pictures are apart, and their most different places side by side."""
import sys
import numpy as np
from PIL import Image
def load(p): return np.asarray(Image.open(p).convert('RGB')).astype(np.int16)
def report(a,b,name=''):
    d=np.abs(a-b).max(2); same=(d==0).mean(); there=d[d>0]
    print(f"{name:34s} {a.shape[1]}x{a.shape[0]}  largest {d.max():3d}  same pixels {same:6.1%}  over 12: {(d>12).mean():.3%}  over 30: {(d>30).mean():.4%}  mean where different {there.mean() if len(there) else 0:.1f}")
    return d
if __name__=='__main__':
    a,b=load(sys.argv[1]),load(sys.argv[2]); d=report(a,b,sys.argv[1].split('/')[-1])
    if len(sys.argv)>3:
        n=int(sys.argv[4]) if len(sys.argv)>4 else 4; S=120; K=3
        h,w=d.shape; g=np.add.reduceat(np.add.reduceat((d.astype(np.float64))**2,np.arange(0,h,40),0),np.arange(0,w,40),1); rows=[]
        for _ in range(n):
            y,x=np.unravel_index(g.argmax(),g.shape); g[max(0,y-3):y+4,max(0,x-3):x+4]=0
            t,l=min(max(0,y*40+20-S//2),h-S),min(max(0,x*40+20-S//2),w-S); c=[Image.fromarray(q[t:t+S,l:l+S].astype(np.uint8)).resize((S*K,S*K),0) for q in (a,b)]
            rows.append(np.hstack([np.asarray(c[0]),np.zeros((S*K,6,3),np.uint8),np.asarray(c[1])])); print('   spot',l,t,'largest',d[t:t+S,l:l+S].max())
        Image.fromarray(np.vstack([np.vstack([r,np.zeros((6,r.shape[1],3),np.uint8)]) for r in rows])).save(sys.argv[3])

"""Un tout petit GPU logiciel, pour voir le résultat : triangles, profondeur par pixel, niveau de mipmap choisi selon le zoom."""
import numpy as np,cv2,maison as M
class Rendu:
    def __init__(s,d,W,H,ox,oy,e,sol=(118,150,128),q=2):
        M.A=M.charger(d);s.q=q;s.W,s.H,s.ox,s.oy,s.e=W*q,H*q,ox*q,oy*q,e*q;s.im=np.zeros((s.H,s.W,3),np.float32);s.im[:]=sol;s.z=np.full((s.H,s.W),-1e9,np.float32);s.niv=min([n for n in (1,2,4,8,16) if n>=e*.95] or [16]);s.tex=cv2.imread(f'{d}/atlas_{s.niv}.png');s.poly=0;s.tri=0
    def ombres(s,L,al=.30):
        m=np.zeros((s.H,s.W),np.uint8)
        for P in L:p=np.array([[s.ox+M.ecran((x,y,0),s.e)[0],s.oy+M.ecran((x,y,0),s.e)[1]] for x,y in P],np.float32);cv2.fillConvexPoly(m,np.round(cv2.convexHull(p)*8).astype(np.int32),255,cv2.LINE_AA,3)
        s.im*=1-al*cv2.GaussianBlur(m,(0,0),1.2)[...,None]/255*np.array([.8,.95,1.],np.float32)
    def dessiner(s,Q):
        for P,U,C in Q:
            s.poly+=1;S=np.array([(s.ox+x,s.oy+y) for x,y in (M.ecran(p,s.e) for p in P)],np.float64);Z=np.array([M.profondeur(p) for p in P]);T=np.array(U)*s.niv/16.;C_=np.array(C)
            for i in range(1,len(P)-1):s.tri+=1;s.triangle(S[[0,i,i+1]],Z[[0,i,i+1]],T[[0,i,i+1]],C_[[0,i,i+1]])
    def triangle(s,S,Z,T,C):
        x0,y0=np.floor(S.min(0)).astype(int);x1,y1=np.ceil(S.max(0)).astype(int)+1;x0,y0,x1,y1=max(0,x0),max(0,y0),min(s.W,x1),min(s.H,y1)
        if x1<=x0 or y1<=y0:return
        D=np.linalg.det([[S[1,0]-S[0,0],S[2,0]-S[0,0]],[S[1,1]-S[0,1],S[2,1]-S[0,1]]])
        if abs(D)<1e-6:return
        X,Y=np.meshgrid(np.arange(x0,x1)+.5-S[0,0],np.arange(y0,y1)+.5-S[0,1]);b=(X*(S[2,1]-S[0,1])-Y*(S[2,0]-S[0,0]))/D;c=(Y*(S[1,0]-S[0,0])-X*(S[1,1]-S[0,1]))/D;a=1-b-c;m=(a>=-1e-6)&(b>=-1e-6)&(c>=-1e-6);z=a*Z[0]+b*Z[1]+c*Z[2];m&=z>s.z[y0:y1,x0:x1]+1e-4
        if not m.any():return
        g=lambda V:(a*V[0]+b*V[1]+c*V[2]).astype(np.float32);t=cv2.remap(s.tex,g(T[:,0])-.5,g(T[:,1])-.5,cv2.INTER_LINEAR,borderMode=cv2.BORDER_REPLICATE).astype(np.float32);k=np.stack([g(C[:,j]) for j in (2,1,0)],-1)
        s.im[y0:y1,x0:x1][m]=np.clip(t*k,0,255)[m];s.z[y0:y1,x0:x1][m]=z[m]
    def image(s):return cv2.resize(np.clip(s.im,0,255),(s.W//s.q,s.H//s.q),interpolation=cv2.INTER_AREA).astype(np.uint8)

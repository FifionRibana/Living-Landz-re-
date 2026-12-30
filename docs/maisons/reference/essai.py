"""Vérifie les règles du rangement, puis dessine les captures.
Usage : python3 essai.py <dossier de l'atlas> <dossier de sortie>"""
import sys,math,time
import cv2,numpy as np,maison as M,rangement as G
from rendu import Rendu
AT,OUT=(sys.argv+['../atlas','../captures'][len(sys.argv)-1:])[1:3]
PEAUX=[('gres','tuile'),('colombage','tuile'),('granite','ardoise'),('colombage','chaume')]
def bez(a,b,c,n=10):return [((1-t)**2*a[0]+2*t*(1-t)*b[0]+t*t*c[0],(1-t)**2*a[1]+2*t*(1-t)*b[1]+t*t*c[1]) for t in [i/n for i in range(n+1)]]
def rues_de(CH):
    """des chemins de case en case, arrondis, découpés en segments"""
    R={};i=1
    for L in CH:
        C=[G.centre(a) for a in L];m=[((p[0]+q[0])/2,(p[1]+q[1])/2) for p,q in zip(C,C[1:])]
        for S in [[C[0],m[0]]]+[bez(a,c,b) for a,c,b in zip(m,C[1:],m[1:])]+[[m[-1],C[-1]]]:R[i]=(S,5,2);i+=1
    return R
def peau(a,n):return ('calcaire','ardoise') if n>=10 else ('bois','chaume') if n<4 else PEAUX[int(G.alea(*a,5)*4)]
def plier(a,n,L,neige=False,mt=None):
    H=[];O=[]
    for x,y,u,w,d,et,m,p in L:
        z=lambda j:G.alea(*p[5],j);t=math.atan2(u[1],u[0]);g='logis' if p[7] or m<7 else ['boutique','atelier','logis','arcade' if m>=10 else 'boutique'][int(z(11)*4)];f='croupe' if w>11.5 and m>=7 else 'rue' if w>d*1.15 or z(12)<.6 else 'pignon'
        H.append(M.maison(x,y,t,w,d,et,*(mt or peau(a,n)),g,f,int(z(13)*1e6),p[6],2 if m>=10 and z(14)<.6 else 0,'chope' if g!='logis' and z(15)<.5 else None,neige));O.append(M.ombre(x,y,t,w,d,5+2.7*(et-1)))
    return H,O
def scene(T,niv,rues,e,W,H,c=(0,0),neige=False,mt=None):
    sol=(236,232,228) if neige else (118,150,128);x,y=M.ecran((*c,0),e);r=Rendu(AT,W,H,W/2-x,H/2-y,e,sol);k=r.e
    for P,w,_ in rues.values():
        for (x,y),(x2,y2) in zip(P,P[1:]):l=math.hypot(x2-x,y2-y)+1e-9;a,b=-(y2-y)/l*w/2,(x2-x)/l*w/2;cv2.fillConvexPoly(r.im,np.round(np.array([[r.ox+(X-Y)*k,r.oy+(X+Y)*k/2] for X,Y in ((x+a,y+b),(x2+a,y2+b),(x2-a,y2-b),(x-a,y-b))])).astype(np.int32),(176,186,192) if neige else (140,158,168))
    HS=[];OM=[]
    for a,(L,_) in T.items():h,o=plier(a,niv[a],L,neige,mt);HS+=h;OM+=o
    r.ombres(OM);[r.dessiner(h) for h in HS];return r.image(),r,len(HS)
CH=[[(-4,-2),(-3,-1),(-2,-2),(-1,-1),(0,0),(1,1),(2,0),(3,1),(4,2)],[(0,0),(0,-2),(1,-3),(1,-5)],[(0,0),(-1,1),(-1,3),(-2,4),(-2,6)]]
rues=rues_de(CH);niv={}
for c in range(-4,5):
    for h in range(-6,8):
        x,y=G.centre((c,h));r=math.hypot((x-y)*.8,(x+y)*.5)
        if (c+h)%2==0 and r<115:niv[(c,h)]=11 if r<25 else 8 if r<60 else 5 if r<90 else 2
T={a:G.maisons(a,n,7,rues) for a,n in niv.items()}
def verifier():
    for a,n in niv.items():
        V=G.voisines(a);r={i:q for i,q in rues.items() if any(G.case(*p) in V for p in q[0])};assert G.maisons(a,n,7,r)[0]==T[a][0],'dépend de rues lointaines'
        av=set()
        for k in range(1,13):b={m[7][5] for m in G.maisons(a,k,7,rues)[0]};assert av<=b,'une maison a disparu en montant de niveau';av=b
    H=[m for v in T.values() for m in v[0]];assert not any(G.touche(H[i],H[j],-.15) for i in range(len(H)) for j in range(i)),'chevauchement'
    p=[v[1] for v in T.values()];print(len(niv),'cases,',len(H),'maisons : règles tenues ; habitants logés, au pire %d %%, en moyenne %d %%'%(min(p)*100,sum(min(1,x) for x in p)/len(p)*100))
def tour():
    r=Rendu(AT,1240,820,80,60,11);Q=[]
    L=[('gres','ardoise','logis','rue',2),('calcaire','tuile','boutique','pignon',3),('basalte','tuile','atelier','rue',2),('brique','ardoise','arcade','croupe',4),('colombage','chaume','passage','rue',2),('bois','bardeau','remise','pignon',1),('granite','ardoise','boutique','rue',3),('bois','chaume','logis','rue',1),('colombage','tuile','boutique','pignon',3),('calcaire','ardoise','arcade','rue',4),('colombage','tuile','logis','rue',1),('brique','tuile','atelier','croupe',3)]
    for i,(m,t,g,f,n) in enumerate(L):X,Y=100+(i%4)*300,190+(i//4)*250;x,y=(X/11+Y/5.5)/2,(Y/5.5-X/11)/2;a=math.radians(i*30);Q.append((M.maison(x,y,a,10,8,n,m,t,g,f,i,1 if math.cos(a)>=math.sin(a) else -1,2 if n==4 else 0,'chope' if g=='boutique' else None),M.ombre(x,y,a,10,8,5+2.7*(n-1))))
    r.ombres([o for _,o in Q]);[r.dessiner(q) for q,_ in Q];return r.image()
if __name__=='__main__':
    verifier();S=lambda n,i:cv2.imwrite(f'{OUT}/{n}',i);S('1_douze_angles.png',tour())
    i,r,n=scene(T,niv,rues,3.6,1280,800);S('2_quartier.png',i);print('%.1f polygones et %.1f triangles par maison'%(r.poly/n,r.tri/n))
    B=[(0,0),(1,1),(0,2),(-1,1)];P=[]
    for k in (2,5,8,11):N={a:k for a in B};P.append(scene({a:G.maisons(a,k,7,rues) for a in B},N,rues,3.1,480,360,G.centre((0,1)))[0])
    S('3_meme_case_niveaux_2_5_8_11.png',np.vstack([np.hstack(P[:2]),np.hstack(P[2:])]))
    N={a:8 for a in B};D={a:G.maisons(a,8,7,rues) for a in B};S('4_memes_maisons_quatre_chantiers.png',np.vstack([np.hstack([scene(D,N,rues,3.1,480,360,G.centre((0,1)),z,m)[0] for z,m in q]) for q in (((0,('basalte','tuile')),(0,('gres','ardoise'))),((0,('brique','bardeau')),(1,('granite','tuile'))))]))
    Z=np.full((520,1240,3),40,np.uint8);x=0
    for e,w in ((2.512,700),(1.256,350),(.628,190)):h=int(w*.7);Z[:h,x:x+w]=scene(T,niv,rues,e,w,h)[0];x+=w
    S('5_zoom_du_jeu_0.5_1_et_2.png',Z)

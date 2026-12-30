"""Peint l'atlas des maisons : des pièces vues de face, à plat, que le client plie en maisons.
Sortie : atlas_16.png, _8, _4, _2, _1 (pixels par mètre, soit cinq niveaux de mipmap) et atlas.json (les cellules, en mètres et en pixels à 16 px/m).
Chaque niveau est redessiné à son échelle, pas réduit : de loin une fenêtre redevient un petit rectangle.
Usage : python3 atlas.py <dossier de sortie>   (il faut pycairo, numpy et opencv-python)"""
import sys,os,json,math,random
OUT=os.path.abspath((sys.argv+['../atlas'])[1])
import cairo,numpy as np,cv2
import kit,relief_bat as RB
from kit import rgb,mul,mix,BOIS,MAT,MURS,TOITS,ENS,TOILE,TR
E0=16;PAD=8;W=H=2048
REZ,ETA,TRA,LB=3.0,2.7,2.5,17.5       # hauteur du rez-de-chaussée, d'un étage, largeur d'une travée, longueur d'une bande
class Plat(kit.K):
    """face vue de face. L'épaisseur (y, vers la rue) part vers la gauche ou la droite selon la façade : c'est la vue iso, redressée"""
    def __init__(s,sf,ox,oy,e,cote):s.e,s.ox,s.oy,s.cote,s.sf=e,ox,oy,cote,sf;s.W=s.H=0;s.c=cairo.Context(sf);s.c.set_line_join(cairo.LINE_JOIN_ROUND);s.c.set_line_cap(cairo.LINE_CAP_ROUND);s.lw=max(.42,min(1.7,e*.135))
    def P(s,x,y,z=0):return s.ox+(x-y*s.cote)*s.e,s.oy-(z-y)*s.e
N=(0,1,0)
def fond(k,f,mat,b0,R,om=1.):
    c,mo,_=MURS[mat]
    if mat=='colombage':
        if b0==0:kit.appareil(k,f,'pierre','#a39a8b',om,R)
        else:kit.appareil(k,f,'enduit',c,om,R)
    else:kit.appareil(k,f,mo,c,om,R)
def bois(f,mat,pas,quoi,lien=1):
    """poteaux et sablières : ils tombent sur le bord des travées, une bande coupée à n travées reste juste"""
    if mat not in('colombage','bois'):return
    L,h=f.L,f.H;n=round(L/pas);w=1.5
    for i in range(n+1):f.ln((L*i/n,0),(L*i/n,h),o=BOIS,w=w*1.3)
    if lien and mat=='colombage':
        for i in range(n):
            a,b=L*i/n,L*(i+1)/n
            if i%3!=1:f.ln((a,h*.45),(a+.55,0),o=BOIS,w=w);f.ln((b,h*.45),(b-.55,0),o=BOIS,w=w)
            elif quoi=='plein' or i%2:f.ln((a,h*.98),(a+.6,h*.6),o=BOIS,w=w)
    for z in (0,h):f.ln((0,z),(L,z),o=BOIS,w=w*1.5)
def ombre(k,f,h=1.4,a=.46):Q=f.Q;L,H=f.L,f.H;RB.deg(k,[Q(0,H),Q(L,H),Q(L,H-h),Q(0,H-h)],Q(0,H),Q(0,H-h),[(0,RB.OMB,a),(.3,RB.OMB,a*.56),(1,RB.OMB,0)])
def pied(k,f):Q=f.Q;L=f.L;RB.deg(k,[Q(0,0),Q(L,0),Q(L,.9),Q(0,.9)],Q(0,0),Q(0,.9),[(0,RB.OMB,.26),(1,RB.OMB,0)])
FEN={'petite':(.75,.95),'croisee':(1.05,1.6),'claire':(.85,1.1)}
def murs(k,f,mat,quoi,R):
    """une bande ou une pièce de mur"""
    t=MURS[mat][2];sty=dict(mur=MURS[mat][0],fen=t);g=quoi.split('_')[0];b=0 if g in('rez','porte','boutique','atelier','arcade','passage','remise') else 1
    fond(k,f,mat,b,R);wf,hf=FEN[t];n=round(f.L/TRA)
    if g in('etage','plein') or (g=='rez' and mat=='bois'):bois(f,mat,TRA,g)
    if b==0 and mat=='colombage':f.ln((0,f.H),(f.L,f.H),o=BOIS,w=2.4)
    if g=='pignon':
        L,h=f.L,f.H
        if mat in('colombage','bois'):
            f.ln((0,0),(L,0),o=BOIS,w=2.2);f.ln((L/2,0),(L/2,h),o=BOIS,w=1.5);f.ln((L*.25,0),(L*.25,h*.5),o=BOIS,w=1.5);f.ln((L*.75,0),(L*.75,h*.5),o=BOIS,w=1.5);f.ln((L*.25,h*.45),(L*.75,h*.45),o=BOIS,w=1.5)
            for s in (0,1):f.ln((L*s,0),(L/2,h),o=BOIS,w=2.6)
        else:
            RB.fenetre(k,f,L/2-.42,h*.22,.84,1.05,t,1.,R)
            for s in (0,1):
                A,B=f.Q(L*s,0),f.Q(L/2,h);d=(.9*(1 if s==0 else -1));RB.deg(k,[A,B,f.Q(L/2+d*.1,h-1.2),f.Q(L*s+d*1.6,0)],f.Q(L*s,0),f.Q(L*s+d*1.1,-.6),[(0,RB.OMB,.34),(1,RB.OMB,0)])
        return
    if g=='rez':
        for i in range(n):RB.fenetre(k,f,TRA*(i+.5)-.45,1.,.9,1.05,t,1.,R)
    elif g=='etage':
        for i in range(n):RB.fenetre(k,f,TRA*(i+.5)-wf/2,.8 if hf<1.4 else .55,wf,hf,t,1.,R)
    elif g=='plein':
        for i in range(n):
            if i%3==1:RB.fenetre(k,f,TRA*(i+.5)-.36,.85,.72,.9,t,1.,R)
    elif g=='porte':RB.porte(k,f,f.L/2-.62,1.24,2.2,1.,sty['mur'])
    elif g=='arcade':RB.rdc(k,f,'arcade',f.H,1.,N,R,dict(sty,arc=mix(sty['mur'],'#e6dabd',.35)),1)
    else:RB.rdc(k,f,{'passage':'porche','remise':'grange'}.get(g,g),f.H,1.,N,R,sty,1)
    if quoi.endswith('_t'):ombre(k,f)
    else:f.ln((0,f.H),(f.L,f.H),o=mul(sty['mur'],.62),w=.6)
    if b==0:pied(k,f)
# ---- la liste des cellules : nom, largeur et hauteur en mètres, dessin
def cellules():
    L=[]
    for mat in MURS:
        for cote,s in (('g',1),('d',-1)):
            for q,w,h in (('rez',LB,REZ),('rez_t',LB,REZ),('etage',LB,ETA),('etage_t',LB,ETA),('plein',LB,ETA),('arcade',LB,REZ)):L.append((f'{mat}/{q}/{cote}',w,h,s,lambda k,f,R,m=mat,q=q:murs(k,f,m,q,R)))
    for mat in MURS:
        for cote,s in (('g',1),('d',-1)):
            for q,w in (('porte',TRA),('boutique',6.),('atelier',6.),('passage',5.),('remise',5.)):L.append((f'{mat}/{q}/{cote}',w,REZ,s,lambda k,f,R,m=mat,q=q:murs(k,f,m,q,R)))
    for mat in MURS:
        for cote,s in (('g',1),('d',-1)):L.append((f'{mat}/pignon/{cote}',8.,6.,s,lambda k,f,R,m=mat:murs(k,f,m,'pignon',R)))
    for neige in (0,1):
        for t in TOITS:
            for v in (0,1):
                def d(k,f,R,t=t,n=neige):k.neige=n;kit.toit(k,f,TOITS[t][0],R,1.,None,0);RT(k,f,t,n);k.neige=0
                L.append((f'toit/{t}/{v}'+('/neige' if neige else ''),18.8,9.5,1,d))
    for e in ENS:
        def d(k,f,R,e=e):f.rect(0,0,2.2,2.2,fc='#4a3324',o=None);f.rect(.17,.17,1.86,1.86,fc='#6e8a6a' if e=='chope' else '#4d6072',o=None);ENS[e](f,1.1,1.1,1.1)
        L.append((f'enseigne/{e}',2.2,2.2,1,d))
    for i,(a,b) in enumerate(TOILE):
        def d(k,f,R,a=a,b=b):
            for j in range(10):f.rect(j*.6,0,.6,1.7,fc=a if j%2 else b,o=None)
            f.ln((0,.04),(6,.04),o=mul(a,.6),w=1);RB.deg(k,[f.Q(*q) for q in ((0,0),(6,0),(6,1.7),(0,1.7))],f.Q(0,1.7),f.Q(0,0),[(0,RB.OMB,.26),(.35,RB.OMB,0),(.7,'#fff4dc',0),(1,'#fff4dc',.22)])
        L.append((f'auvent/{i}',6.,1.7,1,d))
    for cote,s in (('g',1),('d',-1)):
        def d(k,f,R):f.rect(0,0,1.6,1.7,fc='#cfc2a6',o=None);RB.fenetre(k,f,.42,.3,.76,.95,'petite',1.,R)
        L.append((f'lucarne/{cote}',1.6,1.7,s,d))
    L.append(('uni',2.,2.,1,lambda k,f,R:f.rect(0,0,2,2,fc='#ffffff',o=None)));return L
def RT(k,f,t,neige):
    if k.e<=3.2 or neige:return
    pas=1.5 if t=='chaume' else .95
    for i in range(int(f.H/pas)+1):
        y=i*pas;RB.deg(k,[f.Q(0,y),f.Q(f.L,y),f.Q(f.L,y+pas*.42),f.Q(0,y+pas*.42)],f.Q(0,y+pas*.42),f.Q(0,y),[(0,'#fff0d2',0),(1,'#fff0d2',.15)])
        if y:RB.deg(k,[f.Q(0,y),f.Q(f.L,y),f.Q(f.L,y-pas*.3),f.Q(0,y-pas*.3)],f.Q(0,y),f.Q(0,y-pas*.3),[(0,RB.OMB,.32),(1,RB.OMB,0)])
def ranger(L):
    x=y=h=0;o={}
    for n,w,hh,_,_ in L:
        a=lambda v:math.ceil((v*E0+2*PAD)/16)*16
        cw,ch=a(w),a(hh)
        if x+cw>W:x,y,h=0,y+h,0
        o[n]=(x+PAD,y+PAD);x+=cw;h=max(h,ch)
    assert y+h<=H,(y+h);return o,y+h
def peindre():
    L=cellules();o,haut=ranger(L)
    for e in (16,8,4,2,1):
        s=e/E0;A=np.zeros((int(H*s),int(W*s),3),np.uint8)
        for i,(n,w,h,cote,d) in enumerate(L):
            m=PAD+16;sw,sh=int((w*E0+2*m)*s)+1,int((h*E0+2*m)*s)+1;sf=cairo.ImageSurface(cairo.FORMAT_ARGB32,sw,sh);k=Plat(sf,m*s,m*s+h*e,e,cote);k.c.set_antialias(cairo.ANTIALIAS_BEST)
            k.c.rectangle(m*s,m*s,w*e,h*e);k.c.clip();f=k.face((0,0,0),(1,0,0),(0,0,1),w,h);f.rect(0,0,w,h,fc='#8a8378',o=None);d(k,f,random.Random(n))
            I=np.ndarray((sh,sw,4),np.uint8,sf.get_data(),strides=(sf.get_stride(),4,1))[...,:3].copy();X0,Y0=int(m*s),int(m*s);X1,Y1=max(X0+1,int(m*s+w*e)),max(Y0+1,int(m*s+h*e));C=I[Y0:Y1,X0:X1]
            p=max(1,round(PAD*s));C=cv2.copyMakeBorder(C,p,p,p,p,cv2.BORDER_REPLICATE);x,y=round(o[n][0]*s)-p,round(o[n][1]*s)-p;x_,y_=max(0,x),max(0,y);C=C[y_-y:,x_-x:];t=A[y_:y_+C.shape[0],x_:x_+C.shape[1]];t[:]=C[:t.shape[0],:t.shape[1]]
        cv2.imwrite(f'{OUT}/atlas_{e}.png',A)
    json.dump({'px_par_metre':E0,'taille':[W,H],'marge_px':PAD,'travee_m':TRA,'rez_m':REZ,'etage_m':ETA,'cellules':{n:{'x':o[n][0],'y':o[n][1],'l_m':w,'h_m':h} for n,w,h,_,_ in L}},open(f'{OUT}/atlas.json','w'),ensure_ascii=False,indent=0);print(len(L),'cellules, hauteur utile',haut)
if __name__=='__main__':peindre()

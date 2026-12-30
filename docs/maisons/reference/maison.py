"""Référence : plier l'atlas en maisons. C'est ce que le client doit refaire en Rust.
Une maison est une petite liste de polygones plats. Chaque sommet porte : position à l'écran, profondeur, coordonnée dans l'atlas, teinte.
Repère au sol, en mètres : x vers le bas-droite, y vers le bas-gauche, z vers le haut."""
import json,math,random,os
ICI=os.path.dirname(os.path.abspath(__file__))
def charger(d):
    A=json.load(open(f'{d}/atlas.json'));return A
A=None;TRA,REZ,ETA=2.5,3.0,2.7
PENTE={'tuile':.86,'ardoise':1.10,'chaume':1.10,'bardeau':1.0}
COUL={'calcaire':'#d9d0ba','gres':'#bb9c70','basalte':'#57585c','granite':'#a39a95','brique':'#9c5f49','bois':'#8d7356','colombage':'#d0bd98'}
TOIT={'tuile':'#81483a','ardoise':'#4a545d','chaume':'#968150','bardeau':'#5c4434'}
hx=lambda h:tuple(int(h[i:i+2],16)/255 for i in (1,3,5))
mu=lambda c,k:tuple(v*k for v in c)
def lum(n,a=.9,b=.15,lo=.7,hi=1.08):
    """la lumière vient d'en haut à gauche : un pan tourné à gauche est clair, à droite sombre"""
    return max(lo,min(hi,a+b*(n[1]-n[0])))
def uv(nom,a,b):
    """point (a,b) en mètres, depuis le bas-gauche de la cellule, vers les pixels de l'atlas"""
    c=A['cellules'][nom];e=A['px_par_metre'];return (c['x']+a*e,c['y']+(c['h_m']-b)*e)
def maison(cx,cy,angle,l,p,etages,murs,toit,rdc='logis',faite='rue',graine=0,rue=1,lucarnes=0,enseigne=None,neige=False):
    """l : largeur sur la rue ; p : profondeur ; angle de la rue en radians ; rue : +1 ou -1, le côté où elle passe ;
    faite : 'rue' (faîte parallèle), 'pignon' (pignon sur rue) ou 'croupe' (quatre pans)"""
    R=random.Random(graine);u=(math.cos(angle),math.sin(angle));v=(-u[1],u[0]);T=R.uniform(.95,1.05);H=REZ+ETA*(etages-1);Q=[]
    crp=faite=='croupe';long=(faite=='rue' or (crp and l>=p));a,b=(u,v) if long else (v,u);La,hd=(l,p/2) if long else (p,l/2);h=hd*PENTE[toit];nn=lambda w,s:(w[0]*s,w[1]*s)
    def poly(P,U,c):Q.append((P,U,(c,)*len(P) if not isinstance(c[0],tuple) else c))
    # --- les murs : au plus deux ou trois sont visibles
    for n,larg,prof,surrue in ((nn(v,1),l,p,rue==1),(nn(v,-1),l,p,rue==-1),(nn(u,1),p,l,False),(nn(u,-1),p,l,False)):
        if n[0]+n[1]<=.02:continue                                          # tourné vers le fond
        t=(n[1],-n[0]);cote='g' if n[1]>=n[0] else 'd';k=lum(n)*T;O=(cx+n[0]*prof/2-t[0]*larg/2,cy+n[1]*prof/2-t[1]*larg/2);X=lambda s,z,d=0.:(O[0]+t[0]*s+n[0]*d,O[1]+t[1]*s+n[1]*d,z)
        m=max(1,min(7,round(larg/TRA)));w=larg/m;pignon=not crp and abs(n[0]*a[0]+n[1]*a[1])>.5
        def bande(nom,i0,i1,z0,z1):
            """travées i0 à i1 : un seul rectangle, coupé au bord des travées"""
            if i1<=i0:return
            d=R.randrange(0,8-m);c=A['cellules'][nom];poly([X(i0*w,z0),X(i1*w,z0),X(i1*w,z1),X(i0*w,z1)],[uv(nom,(d+i0)*TRA,0),uv(nom,(d+i1)*TRA,0),uv(nom,(d+i1)*TRA,c['h_m']),uv(nom,(d+i0)*TRA,c['h_m'])],(k,k,k))
        def piece(nom,s0,s1,z1):
            c=A['cellules'][nom];poly([X(s0,0),X(s1,0),X(s1,z1),X(s0,z1)],[uv(nom,0,0),uv(nom,c['l_m'],0),uv(nom,c['l_m'],c['h_m']),uv(nom,0,c['h_m'])],(k,k,k))
        om='_t' if etages==1 and not pignon else ''
        base='etage' if etages==1 and murs=='colombage' else 'rez'
        if surrue and rdc=='arcade':q=max(1,min(5,round(larg/3.5)));c=f'{murs}/arcade/{cote}';poly([X(0,0),X(larg,0),X(larg,REZ),X(0,REZ)],[uv(c,0,0),uv(c,q*3.5,0),uv(c,q*3.5,REZ),uv(c,0,REZ)],(k,k,k))
        elif surrue and rdc!='logis':
            large={'boutique':6.,'atelier':6.,'passage':5.,'remise':5.}[rdc];j=min(m,max(1,round(large/w)));piece(f'{murs}/{rdc}/{cote}',0,j*w,REZ);bande(f'{murs}/{base}{om}/{cote}',j,m,0,REZ)
        elif surrue:j=R.randrange(m);bande(f'{murs}/{base}{om}/{cote}',0,j,0,REZ);piece(f'{murs}/porte/{cote}',j*w,(j+1)*w,REZ);bande(f'{murs}/{base}{om}/{cote}',j+1,m,0,REZ)
        else:bande(f'{murs}/{"plein" if etages==1 and murs in("bois","colombage") else base+om}/{cote}',0,m,0,REZ)
        for i in range(1,etages):bande(f'{murs}/{"etage" if surrue or i%2 else "plein"}{"_t" if i==etages-1 and not pignon and (surrue or i%2) else ""}/{cote}',0,m,REZ+ETA*(i-1),REZ+ETA*i)
        if pignon:c=f'{murs}/pignon/{cote}';poly([X(0,H),X(larg,H),X(larg/2,H+h)],[uv(c,0,0),uv(c,8,0),uv(c,4,6)],(k,k,k))
        if surrue and rdc=='boutique':i=R.randrange(5);j=min(larg,j*w);poly([X(.3,2.05,1.5),X(j-.3,2.05,1.5),X(j-.3,2.85),X(.3,2.85)],[uv(f'auvent/{i}',0,0),uv(f'auvent/{i}',6,0),uv(f'auvent/{i}',6,1.7),uv(f'auvent/{i}',0,1.7)],(k*1.06,)*3)
        if surrue and enseigne:
            s=larg-.5;c=f'enseigne/{enseigne}';z0,z1=min(H,4.7)-1.9,min(H,4.7);poly([X(s,z0,.3),X(s,z0,2.2),X(s,z1,2.2),X(s,z1,.3)] if n[0]*t[1]-n[1]*t[0]<0 or True else [],[uv(c,0,0),uv(c,2.2,0),uv(c,2.2,2.2),uv(c,0,2.2)],(1.,1.,1.))
    # --- le toit : deux pans, ou quatre
    o=.45;L=math.hypot(hd,h);ct=f'toit/{toit}/{R.randrange(2)}'+('/neige' if neige else '');dx=R.uniform(0,.4);bord=mu(hx(TOIT[toit]),.62*T);U1=uv('uni',1,1)
    def pan(n,lon,recul,av):
        """lon : longueur de l'égout ; recul : de combien le faîte est plus court de chaque côté ; av : distance de l'égout au centre"""
        if h/hd*0+h*(n[0]+n[1])+hd*1.0<=.02:return                          # pan vu par la tranche ou par derrière
        t=(n[1],-n[0]);k=lum(n,.92,.14,.74)*T;e=av+o*hd/L;z0=H-o*h/L;f=av-hd;X=lambda s,q,z:(cx+n[0]*q+t[0]*s,cy+n[1]*q+t[1]*s,z);D=lon/2+o;F=lon/2+(o if not recul else 0)-recul;sl=L+o
        P=[X(-D,e,z0),X(D,e,z0),X(F,f,H+h)]+([X(-F,f,H+h)] if F>.05 else []);V=[(D-D,0),(2*D,0),(D+F,sl)]+([(D-F,sl)] if F>.05 else []);r=min(1,18.4/(2*D),9.3/sl)
        poly(P,[uv(ct,.1+x*r,z*r) for x,z in V],((k*.93,)*3,(k*.93,)*3)+((k*1.08,)*3,)*(len(P)-2))
        poly([X(-D,e,z0-.24),X(D,e,z0-.24),X(D,e,z0),X(-D,e,z0)],[U1]*4,mu(bord,k))
        if F>.05:poly([X(-F,f+.28,H+h-.28*h/hd),X(F,f+.28,H+h-.28*h/hd),X(F,f,H+h+.06),X(-F,f,H+h+.06)],[U1]*4,mu(bord,1.25*k) if not neige else (.86,.88,.92))
        for i in range(lucarnes if n[0]+n[1]>.1 and not neige and lon-2*recul>2.4*lucarnes else 0):
            s=(lon-2*recul)*((i+.5)/lucarnes-.5);q=av-hd+hd*.72;z=H+h*(1-.72);w=.8;pe=h/hd;cote='g' if n[1]>=n[0] else 'd';kk=lum(n)*T;c=mu(hx(TOIT[toit]),1.25);c2=lambda x:mu(c,x);W=mu(hx(COUL[murs]),1)
            poly([X(s-w,q,z),X(s+w,q,z),X(s+w,q,z+1.3),X(s-w,q,z+1.3)],[uv(f'lucarne/{cote}',0,0),uv(f'lucarne/{cote}',1.6,0),uv(f'lucarne/{cote}',1.6,1.7),uv(f'lucarne/{cote}',0,1.7)],(kk,)*3);poly([X(s-w,q,z+1.3),X(s+w,q,z+1.3),X(s,q,z+2.1)],[U1]*3,mu(W,kk))
            for sg in (-1,1):
                nl=(t[0]*sg,t[1]*sg);poly([X(s+sg*(w+.12),q+.15,z+1.2),X(s,q+.15,z+2.15),X(s,q-2.15/pe,z+2.15),X(s+sg*(w+.12),q-1.2/pe,z+1.2)],[U1]*4,c2(lum(nl,.94,.16)))
                if nl[0]+nl[1]>.02:poly([X(s+sg*w,q,z),X(s+sg*w,q,z+1.3),X(s+sg*w,q-1.3/pe,z+1.3)],[U1]*3,mu(W,lum(nl)*T*.92))
    for s in (1,-1):pan(nn(b,s),La,hd if crp else 0,hd)
    if crp:
        for s in (1,-1):pan(nn(a,s),2*hd,hd,La/2)
    # --- la cheminée
    if etages>1:
        s=R.uniform(-.3,.3)*(La-(2*hd if crp else 0));x,y=cx+a[0]*s,cy+a[1]*s;c=hx('#8f7a68');r=.45
        for n in (u,nn(u,-1),v,nn(v,-1)):
            if n[0]+n[1]>.02:t=(n[1],-n[0]);P=lambda q,z:(x+n[0]*r+t[0]*q,y+n[1]*r+t[1]*q,z);poly([P(-r,H+h-.9),P(r,H+h-.9),P(r,H+h+1.3),P(-r,H+h+1.3)],[U1]*4,mu(c,lum(n)))
        poly([(x+u[0]*i*r+v[0]*j*r,y+u[1]*i*r+v[1]*j*r,H+h+1.3) for i,j in ((-1,-1),(1,-1),(1,1),(-1,1))],[U1]*4,mu(c,.42))
    return Q
def ecran(q,e):
    """mètres -> écran : l'iso 2:1 du jeu, y vers le bas"""
    return ((q[0]-q[1])*e,(q[0]+q[1])*e/2-q[2]*e)
def profondeur(q):
    """le point du sol sous ce sommet : plus il est bas à l'écran, plus il est devant. La hauteur n'y entre pas."""
    return q[0]+q[1]
def ombre(cx,cy,angle,l,p,H,d=(.62,-.62)):
    """l'emprise, plus la même décalée vers la droite de l'écran : l'enveloppe des deux, à poser à plat sur le sol"""
    u=(math.cos(angle),math.sin(angle));v=(-u[1],u[0]);C=[(cx+u[0]*i*l/2+v[0]*j*p/2,cy+u[1]*i*l/2+v[1]*j*p/2) for i,j in ((-1,-1),(1,-1),(1,1),(-1,1))];return C+[(x+d[0]*H,y+d[1]*H) for x,y in C]

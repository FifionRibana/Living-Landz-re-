"""Référence : où vont les maisons d'une case. Tout se décide avec la case, ses six voisines et leurs rues :
le résultat ne dépend ni de l'ordre de chargement, ni du reste de la ville. Aucune maison ne bouge quand la case change de niveau.
Longueurs en mètres. Une case est repérée par (colonne, demi-rangée), comme dans les scripts ; dans le jeu, par (q, r)."""
import math
KM=108/43.                                                                   # une case de 43 m
HAB=[0,10,17,28,45,70,105,150,210,285,370,460,555]                             # GDD, annexe 2 : habitants par case
SURF=[0,12,11,10,8.5,8,7.5,6.5,6,5.6,5.2,4.9,4.6]                              # m² de plancher par habitant (réglage)
ETAGES=[0,1,1,1,2,2,2,2,3,3,4,4,5]
def alea(*k):
    """un nombre entre 0 et 1, le même sur toutes les machines : pas de générateur de bibliothèque, dont la suite peut changer"""
    h=0xcbf29ce484222325
    for v in k:
        h^=int(v)&0xffffffffffffffff;h=h*0x100000001b3&0xffffffffffffffff;h^=h>>32
    h=h*0x9E3779B97F4A7C15&0xffffffffffffffff;h^=h>>29;h=h*0xBF58476D1CE4E5B9&0xffffffffffffffff;return ((h^h>>32)&0xffffffff)/2**32
def centre(a):X,Y=a[0]*108/KM,a[1]*54/KM*2;return (X+Y)/2,(Y-X)/2
def case(x,y):
    X,Y=(x-y)*KM,(x+y)*KM/2;c0=round(X/108);best=None
    for c in (c0-1,c0,c0+1):
        h0=math.floor(Y/54)
        for h in range(h0-1,h0+3):
            if (c+h)%2:continue
            dx,dy=abs(X-108*c),abs(Y-54*h);q=max(dy/54,(dx+dy*36/54)/72)
            if best is None or q<best[0]:best=(q,(c,h))
    return best[1]
def voisines(a):c,h=a;return [(c,h),(c,h-2),(c,h+2),(c+1,h-1),(c+1,h+1),(c-1,h-1),(c-1,h+1)]
def coins(l,m=0.):x,y,u,w,d=l[:5];w,d=w/2+m,d/2+m;return [(x+u[0]*i*w-u[1]*j*d,y+u[1]*i*w+u[0]*j*d) for i,j in ((-1,-1),(1,-1),(1,1),(-1,1))]
def touche(A,B,m=0.):
    """deux rectangles tournés se chevauchent-ils ? (axes séparateurs)"""
    if (A[0]-B[0])**2+(A[1]-B[1])**2>(A[3]+A[4]+B[3]+B[4])**2/3.9:return False
    P,Q=coins(A,m),coins(B,m)
    for u in (A[2],(-A[2][1],A[2][0]),B[2],(-B[2][1],B[2][0])):
        p=[x*u[0]+y*u[1] for x,y in P];q=[x*u[0]+y*u[1] for x,y in Q]
        if max(p)<=min(q) or max(q)<=min(p):return False
    return True
def a_long(P,s):
    for a,b in zip(P,P[1:]):
        l=math.dist(a,b)
        if s<=l or b is P[-1]:t=min(1.,s/l);return a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t
        s-=l
def parcelles_rue(id_,rue):
    """découpe les deux bords d'un segment de rue. rue : (points, largeur, pavée). Une parcelle : x, y, axe, largeur, profondeur, priorité, côté, rang"""
    P,lr,pav=rue;L=sum(math.dist(a,b) for a,b in zip(P,P[1:]));out=[]
    for cote in (1,-1):
        s=alea(id_,cote,9)*2;i=0
        while s<L:
            r=alea(id_,cote,i);w=5.4+4.2*r+(5. if r>.86 else 0);p=7.5+3.5*alea(id_,cote,i,1);a,b=a_long(P,max(0,s+w*.15)),a_long(P,min(L,s+w*.85));l=math.dist(a,b)
            if s+w>L+2 or l<.5:break
            u=((b[0]-a[0])/l,(b[1]-a[1])/l);x,y=a_long(P,s+w/2);recul=max(0,-(u[0]-u[1])*cote/1.414)   # devant la rue, vue d'ici : on recule un peu
            for rang in (0,1):q=lr/2+.6+p/2+recul*2+rang*(p+3.5);out.append((x+u[1]*q*cote,y-u[0]*q*cote,u,w,p,(rang,id_,cote,i),cote,rang))
            s+=w;i+=1
    return out
def parcelles_fond(a):
    """le reste d'une case : des places semées, tournées comme la rue la plus proche au moment de bâtir"""
    cx,cy=centre(a);o=[]
    for i in range(40):
        x,y=cx+(alea(*a,i,20)-.5)*62,cy+(alea(*a,i,21)-.5)*62
        if case(x,y)==a:t=alea(*a,i,22)*math.pi;o.append((x,y,(math.cos(t),math.sin(t)),6+3.5*alea(*a,i,23),5.5+2.5*alea(*a,i,24),(2,a[0]*4096+a[1],0,i),1,2))
    return o
def libres(a,rues):
    """les parcelles de la case qui ne gênent rien. Une parcelle cède à TOUTE candidate plus prioritaire, même refusée : c'est ce qui garde la règle locale.
    rues : {id: (points, largeur, pavée)} pour la case et ses voisines"""
    V=voisines(a);S={i:r for i,r in rues.items() if any(case(*p) in V for p in r[0])};T=[p for i,r in S.items() for p in parcelles_rue(i,r)]
    bandes=[((p[0]+q[0])/2,(p[1]+q[1])/2,((q[0]-p[0])/l,(q[1]-p[1])/l),l,r[1]) for r in S.values() for p,q in zip(r[0],r[0][1:]) for l in (math.dist(p,q),) if l>.1]
    for b in V:
        for f in parcelles_fond(b):
            if bandes:n=min(bandes,key=lambda s:(s[0]-f[0])**2+(s[1]-f[1])**2);f=f[:2]+(n[2],)+f[3:]
            T.append(f)
    ok=[p for p in T if case(p[0],p[1])==a and not any(touche(p,b) for b in bandes)]
    return [p for p in ok if not any(q[5]<p[5] and touche(p,q,-.15) and not any(touche(q,b) for b in bandes) for q in T)]
def maisons(a,niveau,graine,rues):
    """les maisons d'une case, de la première bâtie à la dernière"""
    L=sorted(libres(a,rues),key=lambda p:(p[7],alea(graine,*p[5],7)));nb=0;R=[]
    for n in range(1,niveau+1):                                               # niveau après niveau : on n'enlève jamais une maison
        R=[];log=0
        for i,p in enumerate(L):
            if log>=HAB[n]*.96 and i>=nb:break
            m=max(1,n-int(alea(graine,*p[5],3)*3));et=max(1,ETAGES[m]-(alea(graine,*p[5],4)<.3));k=.80 if m<4 else .92 if m<7 else 1.;w,d=p[3]*k,p[4]*k
            R.append((p[0],p[1],p[2],w,d,et,m,p));log+=w*d*et/SURF[n]
        nb=max(nb,len(R))
    for i in range(len(R)*2):                                                 # la case est pleine et il manque des lits : on ajoute des étages, cinq au plus
        x,y,u,w,d,et,m,p=R[i%len(R)]
        if log>=HAB[niveau]*.96:break
        if et<5 and m>=5:R[i%len(R)]=(x,y,u,w,d,et+1,m,p);log+=w*d/SURF[niveau]
    return R,(log/HAB[niveau] if niveau else 1)

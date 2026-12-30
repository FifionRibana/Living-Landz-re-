# Kit de bâtiments en iso 2:1. Monde : x vers le bas-droite, y vers le bas-gauche, z vers le haut, en mètres.
# Une case vaut 43 m ; ses voisines 4h et 8h sont exactement en +x et +y, la 6h en (+1,+1).
import cairo,math,random,numpy as np,cv2
C=43.
TR=(.225,.165,.125)   # trait plus doux, comme sur ses maisons
def rgb(h):
    if not isinstance(h,str):return h
    h=h.lstrip('#');return tuple(int(h[i:i+2],16)/255 for i in (0,2,4))
def mul(c,k):c=rgb(c);return tuple(max(0,min(1,v*k)) for v in c)
def mix(a,b,t):a,b=rgb(a),rgb(b);return tuple(x*(1-t)+y*t for x,y in zip(a,b))
class K:
    def __init__(s,W,H,ox,oy,e,c=None):
        s.W,s.H,s.ox,s.oy,s.e=W,H,ox,oy,e
        s.sf=cairo.ImageSurface(cairo.FORMAT_ARGB32,W,H);s.c=cairo.Context(s.sf);s.c.set_line_join(cairo.LINE_JOIN_ROUND);s.c.set_line_cap(cairo.LINE_CAP_ROUND)
        s.lw=max(.42,min(1.7,e*.135))
    def P(s,x,y,z=0):return s.ox+(x-y)*s.e,s.oy+(x+y)*s.e/2-z*s.e
    def inv(s,X,Y):a,b=(X-s.ox)/s.e,2*(Y-s.oy)/s.e;return (a+b)/2,(b-a)/2
    def poly(s,p,f=None,o=TR,w=1.,al=1,ferme=1):
        c=s.c;c.new_path()
        for q in p:c.line_to(*s.P(*q))
        if ferme:c.close_path()
        if f is not None:c.set_source_rgba(*rgb(f),al);c.fill_preserve()
        if o is not None:c.set_source_rgba(*rgb(o),al);c.set_line_width(s.lw*w);c.stroke_preserve()
        c.new_path()
    def ligne(s,p,o=TR,w=1.,al=1):s.poly(p,None,o,w,al,0)
    def face(s,O,u,v,L,H):return F(s,O,u,v,L,H)
class F:
    # une face plane : on dessine en mètres dessus, la transformation fait la perspective
    def __init__(_,k,O,u,v,L,H):_.k,_.O,_.u,_.v,_.L,_.H=k,O,u,v,L,H
    def Q(_,a,b,n=0):return tuple(_.O[i]+_.u[i]*a+_.v[i]*b for i in range(3))
    def pts(_,p,**o):_.k.poly([_.Q(*q) for q in p],**o)
    def rect(_,a,b,la,h,fc=None,o=TR,**q):_.pts([(a,b),(a+la,b),(a+la,b+h),(a,b+h)],f=fc,o=o,**q)
    def ln(_,*p,**o):_.k.ligne([_.Q(*q) for q in p],**o)
    def arc(_,a,b,la,h,fc=None,o=TR,brise=0,**q):
        w0=la;r=w0/2;hp=max(0,h-r*(1.35 if brise else 1));p=[(a,b),(a,b+hp)]
        for i in range(1,10):
            t=i/10
            if brise:
                x=a+r*(1-math.cos(t*math.pi/2)) if t<.5 else a+w0-r*(1-math.cos((1-t)*math.pi/2));p.append((a+w0*t,b+hp+r*1.35*(1-abs(2*t-1)**1.7)))
            else:p.append((a+r-r*math.cos(t*math.pi),b+hp+r*math.sin(t*math.pi)))
        p+=[(a+w0,b+hp),(a+w0,b)];_.pts(p,f=fc,o=o,**q)
    def clip(_,p):
        c=_.k.c;c.save();c.new_path()
        for q in p:c.line_to(*_.k.P(*_.Q(*q)))
        c.close_path();c.clip()
    def fin(_):_.k.c.restore()
MAT={'chaume':('#b99d5f','#97804a'),'tuile':('#a9694a','#84503a'),'tuile2':('#9b6450','#774a3b'),'brun':('#7d5b43','#5e4432'),'ardoise':('#656e73','#4b545b'),'ardoise2':('#59636c','#424b53'),'zinc':('#83919a','#6a7880'),'plomb':('#738580','#5b6b66'),'planche':('#80664d','#614c39'),'m_tuile':('#a35f4a','#81483a'),'m_ardoise':('#657079','#4a545d'),'m_chaume':('#b8a068','#968150'),'m_bardeau':('#7c5e46','#5c4434'),'m_lauze':('#8d877b','#6b665c')}
def toit(k,f,mat,rng,om=1.,poly=None,bord=1):
    # rangées de tuiles sur un pan ; a = le long de l'égout, b = vers le faîte
    a,b=MAT[mat];mat=mat.replace('m_','');p=poly or [(0,0),(f.L,0),(f.L,f.H),(0,f.H)];f.pts(p,f=mul(a,om),o=None);f.clip(p)
    e=k.e;pas={'chaume':1.5,'zinc':1.7}.get(mat,.95)
    if e<4.5:pas*=1.55
    n=int(f.H/pas)+1
    if mat=='zinc':
        for i in range(int(f.L/pas)+1):f.ln((i*pas,0),(i*pas,f.H),o=mul(b,om*.85),w=.55)
    else:
        for i in range(n):
            y=i*pas;l=1.5 if mat!='chaume' else 2.4
            if e<4.5:l*=1.5
            x=-rng.random()*l
            while x<f.L:
                w=l*rng.uniform(.8,1.25);t=rng.random()
                if t<.55 and not (mat=='chaume' and e>3.2):f.rect(x,y,w,pas,fc=mul(mix(a,b,rng.uniform(.0,.9)) if t<.4 else mul(a,1.13),om),o=None)
                if mat!='chaume' and e>3.2:f.ln((x,y),(x,y+pas),o=mul(b,om*.7),w=.45)
                x+=w
            f.ln((0,y),(f.L,y),o=mul(b,om*(.62 if mat!='chaume' else .8)),w=.62)
    if mat=='chaume' and e>3.2:
        for i in range(int(f.L*f.H*2.2)):x=rng.uniform(0,f.L);y=rng.uniform(0,f.H);f.ln((x,y),(x+rng.uniform(-.06,.06),y+rng.uniform(.5,1.3)),o=mul(b if rng.random()<.6 else mix(a,'#fff0c0',.35),om*.92),w=.5)
    if getattr(k,'neige',0):
        f.pts(p,f=(.95,.97,1.),o=None,al=.9 if om>.9 else .78)
        for i in range(int(f.L*1.2)):f.rect(rng.uniform(0,f.L),0,rng.uniform(.4,1.2),rng.uniform(.3,1.3),fc=mul(a,om),o=None)
    f.fin()
    if bord:f.pts(p,f=None,w=1.25)
STY={ 'halle':dict(mur='#41362d',mo='ouvert',toit='brun',fen='petite',pente=.95),'grange':dict(mur='#8a7156',mo='planche',toit='brun',fen='petite',pente=1.),
 # mur, matière, toit, fenêtre : couleurs relevées dans ses douze images d'îlot
 'chaume':dict(mur='#8f7a60',mo='planche',toit='chaume',fen='petite',pente=1.05),
 'colomb':dict(mur='#c9b08a',mo='colomb',toit='tuile',fen='petite',pente=1.05),
 'pierre':dict(mur='#97928a',mo='pierre',toit='ardoise',fen='petite',pente=.95),
 'bourg':dict(mur='#b9a88a',mo='enduit',toit='tuile2',fen='volet',pente=.9),
 'haut':dict(mur='#b39a78',mo='colomb',toit='ardoise2',fen='petite',pente=1.05),
 'lyon':dict(mur='#b99a7a',mo='enduit',toit='tuile2',fen='meneau',pente=.52),
 'rivoli':dict(mur='#c2b79d',mo='taille',toit='zinc',fen='haute',pente=1.0),
 'lille':dict(mur='#93604a',mo='brique',toit='tuile',fen='croisee',pente=1.15),
}
BOIS='#5d4632'
# la peau : ce avec quoi on a bâti. mur = couleur + appareil ; toit = clé de MAT + pente
MURS={'calcaire':('#d9d0ba','pierre','petite'),'gres':('#bb9c70','pierre','petite'),'basalte':('#57585c','pierre','claire'),'granite':('#a39a95','pierre','petite'),'brique':('#9c5f49','brique','croisee'),'bois':('#8d7356','planche','petite'),'colombage':('#d0bd98','colomb','petite')}
TOITS={'tuile':('m_tuile',.82),'ardoise':('m_ardoise',1.05),'chaume':('m_chaume',1.05),'bardeau':('m_bardeau',.95)}
for _m,(_c,_a,_f) in MURS.items():
    for _t,(_k,_p) in TOITS.items():STY[f'{_m}+{_t}']=dict(mur=_c,mo=_a,toit=_k,fen=_f,pente=_p)
def appareil(k,f,mo,mur,om,rng,e0=0):
    L,H=f.L,f.H;f.rect(0,0,L,H,fc=mul(mur,om),o=None);e=k.e
    for _ in range(int(L*H*.07)):
        a,b=rng.uniform(0,L),rng.uniform(0,H);w=rng.uniform(.5,1.6);f.rect(a,b,min(w,L-a),min(rng.uniform(.3,.9),H-b),fc=mul(mur,om*rng.uniform(.86,1.1)),o=None,al=.6)
    if mo=='planche':
        for i in range(1,int(L/.55)):f.ln((i*.55,0),(i*.55,H),o=mul(mur,om*rng.uniform(.62,.8)),w=.45)
    if mo in('pierre','moellon') :
        for _ in range(int(L*H*(.42 if e>4 else .22))):
            a,b=rng.uniform(0,L-.5),rng.uniform(0,H-.4);w=min(rng.uniform(.6,1.3),L-a);h=min(rng.uniform(.35,.6),H-b);f.rect(a,b,w,h,fc=mul(mur,om*rng.uniform(.78,1.12)),o=mul(mur,om*.55),w=.38)
    if mo=='brique':
        s=.5 if e>5 else 1.
        for i in range(int(H/s)):f.ln((0,i*s),(L,i*s),o=mul(mur,om*.72),w=.3)
    if mo=='taille' and e>5:
        for i in range(int(H/.9)):f.ln((0,i*.9),(L,i*.9),o=mul(mur,om*.86),w=.35)
def fenetre(k,f,a,b,w,h,t,om,rng,nuit=0):
    v=mul('#33424c',.9 if om>.9 else .72);e=k.e
    if nuit or rng.random()<.07:v=mul('#d9ae62',om)
    cad={'petite':mul(BOIS,om),'volet':mul('#cfc3a6',om),'meneau':mul('#d2c4a4',om),'haute':mul('#d6ccb4',om),'croisee':mul('#cfc1a0',om),'claire':mul('#cfc6b2',om)}[t]
    f.rect(a-.14,b-.14,w+.28,h+.28,fc=cad,o=TR if e>5 else None,w=.45);f.rect(a,b,w,h,fc=v,o=TR,w=.4)
    if t=='meneau':f.ln((a+w/2,b),(a+w/2,b+h),o=cad,w=.9);f.ln((a,b+h*.62),(a+w,b+h*.62),o=cad,w=.9)
    elif t=='croisee' and e>4:f.ln((a+w/2,b),(a+w/2,b+h),o=cad,w=.6);f.ln((a,b+h*.5),(a+w,b+h*.5),o=cad,w=.6)
    elif t=='volet' and e>3:
        c=mul(rng.choice(['#5b6c5e','#64727d','#7d5a4a']),om)
        for x in (a-.55,a+w+.08):f.rect(x,b,.46,h,fc=c,o=TR,w=.4)
    elif t=='haute' and e>3:f.ln((a+w/2,b),(a+w/2,b+h),o=cad,w=.5);f.rect(a-.15,b-.1,w+.3,.45,fc=None,o=mul('#2a2a2a',1),w=.45)
TOILE=[('#9c4a40','#ddd0b4'),('#566f80','#ddd0b4'),('#6b7d56','#ddd0b4'),('#b08a48','#ddd0b4'),('#75586f','#ddd0b4')]
def auvent(k,f,a,w,b,nrm,rng,c=None):
    c=c or rng.choice(TOILE);n=max(3,int(w/.8));q=lambda x,z,d:tuple(f.Q(x,z)[i]+nrm[i]*d for i in range(3))
    for i in range(n):
        x0,x1=a+w*i/n,a+w*(i+1)/n;k.poly([q(x0,b,0),q(x1,b,0),q(x1,b-.75,1.5),q(x0,b-.75,1.5)],f=c[i%2],o=None);k.poly([q(x0,b-.75,1.5),q(x1,b-.75,1.5),q(x1,b-1.05,1.5),q(x0,b-1.05,1.5)],f=mul(c[i%2],.85),o=None)
    k.poly([q(a,b,0),q(a+w,b,0),q(a+w,b-.75,1.5),q(a+w,b-1.05,1.5),q(a,b-1.05,1.5),q(a,b-.75,1.5)],w=.8)
def etal(k,f,a,w,nrm,rng):
    q=lambda x,z,d:tuple(f.Q(x,z)[i]+nrm[i]*d for i in range(3))
    k.poly([q(a,.95,.2),q(a+w,.95,.2),q(a+w,.95,1.3),q(a,.95,1.3)],f='#9a6a3c',w=.7);k.poly([q(a,.95,1.3),q(a+w,.95,1.3),q(a+w,0,1.3),q(a,0,1.3)],f='#6e4527',w=.7)
    for i in range(int(w/.45)):
        X,Y=k.P(*q(a+.25+i*.45,1.02,.75));k.c.arc(X,Y,max(.8,k.e*.17),0,7);k.c.set_source_rgb(*rgb(rng.choice(['#d8842c','#b93a2c','#7d9a3a','#e2c257','#d9b98a'])));k.c.fill()
ENS={'pain':lambda F,a,b,r:(F.arc(a-r*.7,b-r*.4,r*1.4,r*.8,fc='#d9a04e',o=TR,w=.6)),
 'marteau':lambda F,a,b,r:(F.rect(a-.1*r,b-r*.7,.22*r,r*1.2,fc='#c9a26a',o=TR,w=.4),F.rect(a-r*.55,b+r*.2,r*1.1,r*.45,fc='#cfd6d8',o=TR,w=.5)),
 'pot':lambda F,a,b,r:F.pts([(a-r*.35,b-r*.65),(a+r*.35,b-r*.65),(a+r*.6,b),(a+r*.28,b+r*.45),(a+r*.4,b+r*.65),(a-r*.4,b+r*.65),(a-r*.28,b+r*.45),(a-r*.6,b)],f='#d0713c',w=.6),
 'botte':lambda F,a,b,r:F.pts([(a-r*.35,b+r*.7),(a+r*.1,b+r*.7),(a+r*.1,b-r*.15),(a+r*.65,b-r*.35),(a+r*.65,b-r*.65),(a-r*.35,b-r*.65)],f='#d8a566',w=.6),
 'chope':lambda F,a,b,r:(F.rect(a-r*.45,b-r*.6,r*.8,r*1.1,fc='#e4b544',o=TR,w=.6),F.rect(a-r*.5,b+r*.4,r*.9,r*.3,fc='#fff6df',o=TR,w=.5),F.rect(a+r*.35,b-r*.3,r*.3,r*.5,fc=None,o=TR,w=.7)),
 'anneau':lambda F,a,b,r:F.pts([(a+r*.6*math.cos(t/8*math.pi),b+r*.6*math.sin(t/8*math.pi)) for t in range(16)],f=None,o='#f2c14e',w=1.6)}
def enseigne(k,f,a,b,nrm,quoi,rng,t=1.15):
    # posée d'équerre sur le mur : elle se lit depuis la rue
    O=f.Q(a,b);g=F(k,tuple(O[i]+nrm[i]*.35 for i in range(3)),nrm,(0,0,1),2,2);k.ligne([O,tuple(O[i]+nrm[i]*(.5+2*t) for i in range(3))],w=1.4)
    g.rect(0,-2*t-.1,2*t,2*t,fc='#4a2a1a',o=TR,w=1);g.rect(.18*t,-2*t+.08*t,1.64*t,1.64*t,fc='#6e8a6a' if quoi in('chope',) else '#3d5266',o=None);ENS[quoi](g,t,-t-.1,t*1.05)
def rdc(k,f,g,h,om,nrm,rng,sty,cote):
    # bande du rez-de-chaussée : c'est elle seule qui change
    L=f.L;bois=mul(BOIS,om);apres=[]
    if g=='logis':
        n=max(1,round(L/3.2));p=rng.randrange(n)
        for i in range(n):
            a=L*(i+.5)/n
            if i==p and cote:f.rect(a-.65,0,1.3,2.2,fc=mul('#6d452b',om),o=TR,w=.7)
            else:fenetre(k,f,a-.45,1.05,.9,1.1,sty['fen'],om,rng)
    elif g=='aveugle':pass
    elif g=='boutique':
        w=L-1.2;f.rect(.6,0,w,h-.55,fc=bois,o=TR,w=.7);f.rect(.9,.85,w*.62,h-1.6,fc=mul('#e8b65a',om),o=TR,w=.6);f.rect(.9+w*.62+.3,0,max(.8,w*.38-.9),h-.8,fc=mul('#2f211a',1),o=TR,w=.6)
        c=rng.choice(TOILE);apres.append(lambda:(etal(k,f,.9,w*.62,nrm,rng),auvent(k,f,.4,L-.8,h-.25,nrm,rng,c)))
    elif g=='atelier':
        w=min(L*.62,4.4);a=(L-w)*.35;f.arc(a-.3,0,w+.6,h-.1,fc=mul('#b8ac98',om),o=TR,w=.7);f.arc(a,0,w,h-.4,fc='#2a1610',o=TR,w=.7);f.arc(a+w*.2,0,w*.6,h*.5,fc='#e0702a',o=None);f.arc(a+w*.32,0,w*.36,h*.32,fc='#ffd27a',o=None)
        if L-a-w>1.6:fenetre(k,f,a+w+.6,1.1,.8,1.,sty['fen'],om,rng)
    elif g in('arcade','galerie'):
        n=max(1,round(L/3.4));p=L/n;f.rect(0,0,L,h,fc=mul(sty.get('arc','#dccfae'),om),o=None)
        for i in range(n):
            a=i*p+.45;w=p-.9;f.arc(a,0,w,h-.35,fc='#2d2620',o=TR,w=.6);c=k.c;f.clip([(a,0),(a+w,0),(a+w,h-.9),(a,h-.9)]);f.rect(a+w*.3,0,w*.7,h*.72,fc='#6b5136',o=None);f.rect(a+w*.42,.6,w*.4,h*.4,fc='#e7b75f',o=None);f.rect(a+w*.3,0,.12,h*.72,fc='#241c17',o=None);f.fin();f.rect(a,0,w,.12,fc='#8a7c69',o=None)
        f.ln((0,h-.12),(L,h-.12),o=mul('#f3e9cf',om),w=1.3);f.ln((0,h),(L,h),w=.6)
    elif g=='porche':
        w=min(3.4,L*.5);a=(L-w)/2;f.arc(a-.3,0,w+.6,h+.1,fc=mul('#e9d3a8',om),o=TR,w=.7);f.arc(a,0,w,h-.25,fc='#1d1512',o=TR,w=.7);f.arc(a+w*.3,0,w*.42,h*.6,fc='#c8a869',o=None)
        for x in (a/2-.4,a+w+a/2-.4):fenetre(k,f,x,1.1,.8,1.05,sty['fen'],om,rng)
    elif g=='grange':
        w=min(3.6,L*.6);a=(L-w)/2;f.rect(a,0,w,h-.4,fc=mul('#6b3f27',om),o=TR,w=.8);f.ln((a+w/2,0),(a+w/2,h-.4),w=.6);f.ln((a,0),(a+w/2,h-.4),w=.5);f.ln((a+w,0),(a+w/2,h-.4),w=.5)
    return apres
def mur(k,f,sty,n,g,om,nrm,rng,hg=3.4,he=2.9,cote=1,haut=None,nuit=0):
    # f : la face sans le pignon ; haut : sommet du pignon (a,b)
    L=f.L;H=hg+he*(n-1);mo=sty['mo']
    if mo=='ouvert':
        f.rect(0,0,L,H,fc=mul('#41362d',om),o=None);f.rect(0,0,L,H*.3,fc=mul('#57493b',om),o=None)
        if haut:f.pts([(0,H),(L,H),haut],f=mul('#7a5f45',om),w=.8)
        q=max(1,round(L/3.4))
        for i in range(q+1):
            x=L*i/q;f.ln((x,0),(x,H),o=mul('#8a6c50',om),w=2.6)
            if i<q:f.ln((x,H-1.1),(x+1.1,H),o=mul('#8a6c50',om),w=1.5);f.ln((x+L/q,H-1.1),(x+L/q-1.1,H),o=mul('#8a6c50',om),w=1.5)
        f.ln((0,H),(L,H),o=mul('#8a6c50',om),w=2.4);return []
    if mo=='colomb' :
        F(k,f.O,f.u,f.v,L,min(H,1. if n==1 else hg)).k;appareil(k,F(k,f.O,f.u,f.v,L,hg if n>1 else 1.),'pierre','#a39a8b',om,rng);b=hg if n>1 else 1.;appareil(k,F(k,f.Q(0,b),f.u,f.v,L,H-b),'enduit',sty['mur'],om,rng)
    else:appareil(k,f if abs(f.H-H)<.01 else F(k,f.O,f.u,f.v,L,H),mo,sty['mur'],om,rng)
    if haut:f.pts([(0,H),(L,H),haut],f=mul(sty['mur'],om),o=None)
    if mo in('colomb','torchis','planche'):
        w=1.35 if k.e>4 else 1.1;b0=(hg if n>1 else 1.) if mo=='colomb' else 0;m=max(2,round(L/2.3))
        for i in range(m+1):f.ln((L*i/m,b0),(L*i/m,H),o=mul(BOIS,om),w=w*1.3)
        for i in range(n):
            y=hg+he*i
            if y<=H+.01:f.ln((0,y),(L,y),o=mul(BOIS,om),w=w*1.5)
        if mo=='colomb':
            f.ln((0,b0),(L,b0),o=mul(BOIS,om),w=w*1.6)
            for i in range(1 if n>1 else 0,n):
                y0=hg+he*(i-1);j=0
                f.ln((0,y0),(L/m,y0+he),o=mul(BOIS,om),w=w);f.ln((L,y0),(L-L/m,y0+he),o=mul(BOIS,om),w=w)
        if haut:f.ln((L/2,H),haut,o=mul(BOIS,om),w=w);f.ln((L*.25,H),(L/2,(H+haut[1])/2),o=mul(BOIS,om),w=w);f.ln((L*.75,H),(L/2,(H+haut[1])/2),o=mul(BOIS,om),w=w)
    if mo in('brique','taille','enduit') and n>1:
        t=mul('#ecdcb6' if mo!='enduit' else mix(sty['mur'],'#fff2d8',.55),om)
        for i in range(n-1):f.ln((0,hg+he*i),(L,hg+he*i),o=t,w=1.3 if mo!='enduit' else .8)
    if mo=='brique':
        for x in (0,L-.55):
            for i in range(int(H/1.3)):f.rect(x,i*1.3,.55,.62,fc=mul('#e6d5ab',om),o=None)
    ap=rdc(k,f,g,hg,om,nrm,rng,sty,cote)
    m=max(1,round(L/(2.5 if sty['fen']!='haute' else 2.7)));wf,hf={'petite':(.75,.95),'volet':(.8,1.3),'meneau':(1.15,1.55),'haute':(.95,1.9),'croisee':(1.05,1.65),'claire':(.85,1.1)}[sty['fen']]
    for i in range(1,n):
        for j in range(m):
            if g=='aveugle' and rng.random()<.5:continue
            fenetre(k,f,L*(j+.5)/m-wf/2,hg+he*(i-1)+(.75 if hf<1.6 else .5),wf,hf,sty['fen'],om,rng,nuit)
    if haut and haut[1]-H>2.6 and mo!='colomb':fenetre(k,f,L/2-.4,H+.5,.8,1.,sty['fen'],om,rng)
    f.pts([(0,0),(L,0),(L,H)]+([haut] if haut else [])+[(0,H)],f=None,w=1.15)
    return ap
class Piece:
    def __init__(p,b,d,o=1.,ground=None):p.b=b;p.d=d;p.o=o;p.g=ground
def boite(k,x0,y0,x1,y1,z0,z1,c,mo='enduit',seed=0,dessus=None):
    r=random.Random(seed);f=k.face((x0,y1,z0),(1,0,0),(0,0,1),x1-x0,z1-z0);appareil(k,f,mo,c,1.02,r);f.rect(0,0,f.L,f.H);g=k.face((x1,y1,z0),(0,-1,0),(0,0,1),y1-y0,z1-z0);appareil(k,g,mo,c,.74,r);g.rect(0,0,g.L,g.H);k.poly([(x0,y0,z1),(x1,y0,z1),(x1,y1,z1),(x0,y1,z1)],f=dessus or mul(c,1.1));return f,g
def cheminee(k,x,y,z,h=2.4,w=.9,c='#9b8f80'):boite(k,x-w/2,y-w/2,x+w/2,y+w/2,z,z+h,c,seed=3,dessus='#3a2a22')
def maison(x,y,w,d,n=2,sty='colomb',g='logis',g2=None,seed=0,faite='x',pignon=None,tour=0,ens=None,luc=0,toi=None,mc=None,nuit=0,hg=3.4,he=2.9,z=0,chem=1):
    """x,y : coin arrière ; w le long de x, d le long de y. façade gauche (+y) = g, façade droite (+x) = g2."""
    S=dict(STY[sty]);
    if mc:S['mur']=mc
    tm=toi or S['toit'];H=hg+he*(n-1);p=S['pente'];o=.45
    if n==1:H=max(H*.86,2.9)
    hh=H if n>1 else H
    lar=d if faite=='x' else w;r=lar/2*p*1.12;top=z+H+r+2
    def dessin(k):
        R=random.Random(seed*7919+13);fg=k.face((x,y+d,z),(1,0,0),(0,0,1),w,H);fd=k.face((x+w,y+d,z),(0,-1,0),(0,0,1),d,H);HG=hg if n>1 else H
        a1=mur(k,fg,S,n,g,1.03,(0,1,0),R,HG,he,1,(w/2,H+r) if faite=='y' and not pignon else None,nuit)
        a2=mur(k,fd,S,n,g2 or ('logis' if g not in('aveugle',) else 'aveugle'),.76,(1,0,0),R,HG,he,0,(d/2,H+r) if faite=='x' and not pignon else None,nuit)
        ob=o if not pignon else .1
        if faite=='x':
            l=math.hypot(d/2,r);v=(0,-d/2/l,r/l);k0=o;f=k.face((x-ob*0,y+d+k0*d/2/l,z+H-k0*r/l),(1,0,0),v,w+ob,l+k0);toit(k,f,tm,R,1.0)
            k.ligne([(x,y+d/2,z+H+r),(x+w+ob,y+d/2,z+H+r)],o=mul(MAT[tm][1],.8),w=2.4);k.ligne([(x+w+ob,y+d+k0*d/2/l,z+H-k0*r/l),(x+w+ob,y+d/2,z+H+r),(x+w+ob,y-k0*d/2/l,z+H-k0*r/l)],o=mul(BOIS,.8) if S['mo'] in('colomb','torchis') else TR,w=2.2)
            for i in range(luc):
                a=x+w*(i+.5)/luc;yb=y+d*.93;zb=z+H+.35;lw=.85;prof=2.2
                g3=k.face((a-lw,yb,zb),(1,0,0),(0,0,1),lw*2,1.9);k.poly([(a+lw,yb,zb+1.9),(a+lw,yb-prof,zb+1.9),(a+lw,yb-.4,zb+.1),(a+lw,yb,zb)],f=mul(S['mur'],.7),w=.7);g3.rect(0,0,lw*2,1.9,fc=mul(S['mur'],1.05),w=.7);fenetre(k,g3,.45,.35,.8,1.2,S['fen'],1,R,nuit)
                k.poly([(a,yb+.15,zb+2.75),(a+lw+.2,yb+.15,zb+1.8),(a+lw+.2,yb-prof,zb+1.8),(a,yb-prof,zb+2.75)],f=mul(MAT[tm][0],.75),w=.7);k.poly([(a-lw-.2,yb+.15,zb+1.8),(a,yb+.15,zb+2.75),(a+lw+.2,yb+.15,zb+1.8)],f=mul(S['mur'],1.05),w=.8)
        else:
            l=math.hypot(w/2,r);v=(-w/2/l,0,r/l);f=k.face((x+w+o*w/2/l,y+d+ob,z+H-o*r/l),(0,-1,0),v,d+ob,l+o);toit(k,f,tm,R,.8)
            k.ligne([(x+w/2,y+d+ob,z+H+r),(x+w/2,y,z+H+r)],o=mul(MAT[tm][1],.7),w=2.2);k.ligne([(x+w+o*w/2/l,y+d+ob,z+H-o*r/l),(x+w/2,y+d+ob,z+H+r),(x-o*w/2/l,y+d+ob,z+H-o*r/l)],o=mul(BOIS,.8) if S['mo'] in('colomb','torchis') else TR,w=2.4)
        if pignon:
            gf=fg if faite=='y' else fd;om=1.03 if faite=='y' else .76;L=gf.L;t='#ead9b0';hp=r*1.08
            if pignon=='pas':
                m=4;p2=[(0,H)]
                for i in range(m):p2+=[(L/2*i/m,H+hp*(i+1)/m),(L/2*(i+1)/m,H+hp*(i+1)/m)]
                p2+=[(L-a,b) for a,b in reversed(p2)]
            else:
                p2=[(0,H),(0,H+.7),(L*.06,H+hp*.3),(L*.16,H+hp*.42),(L*.2,H+hp*.55),(L*.2,H+hp*.68),(L*.32,H+hp*.74),(L*.36,H+hp*.92),(L*.5,H+hp*1.12)];p2+=[(L-a,b) for a,b in reversed(p2[:-1])]
            gf.pts(p2,f=mul(S['mur'],om),o=None);gf.clip(p2)
            if S['mo']=='brique':
                for i in range(int(hp/.55)+2):gf.ln((0,H+i*.55),(L,H+i*.55),o=mul(S['mur'],om*.72),w=.3)
            gf.fin();gf.ln((0,H),(L,H),o=mul(t,om),w=1.5);gf.pts(p2,f=None,o=mul(t,om),w=2.6);gf.pts(p2,f=None,w=.9);fenetre(k,gf,L/2-.5,H+hp*.22,1.,1.5,S['fen'],om,R,nuit)
        if chem and n>1 or chem>1:
            q=R.uniform(.2,.4)
            cheminee(k,*((x+w*q,y+d/2-.3,z+H+r-.9) if faite=='x' else (x+w/2-.2,y+d*q,z+H+r-.9)),c='#8a6a58' if S['mo'] in('brique','enduit') else '#9b8f80')
        for q in a2+a1:q()
        if ens:
            enseigne(k,fg,w-.55,min(H-.2,hg+1.5),(0,1,0),ens,R)
    return Piece((x,y,z,x+w,y+d,top),dessin,1,[(x,y),(x+w,y),(x+w,y+d),(x,y+d),H+r*.6])
def cylindre(k,cx,cy,r,z0,z1,c,mo=1,seed=0,cren=0,fen=0):
    X,Y0=k.P(cx,cy,z0);_,Y1=k.P(cx,cy,z1);a=r*math.sqrt(2)*k.e;b=a/2;q=k.c
    def ch():
        q.new_path();q.save();q.translate(X,Y0);q.scale(a,b);q.arc(0,0,1,0,math.pi);q.restore();q.save();q.translate(X,Y1);q.scale(a,b);q.arc_negative(0,0,1,math.pi,0);q.restore();q.close_path()
    ch();g=cairo.LinearGradient(X-a,0,X+a,0);g.add_color_stop_rgb(0,*mul(c,.95));g.add_color_stop_rgb(.3,*mul(c,1.1));g.add_color_stop_rgb(1,*mul(c,.58));q.set_source(g);q.fill()
    if mo:
        R=random.Random(seed);ch();q.save();q.clip()
        for _ in range(int(r*(z1-z0)*(1.5 if k.e>4 else .7))):
            t=R.uniform(.03,.97)*math.pi;h=R.uniform(0,Y0-Y1);w=a*.16*math.sin(t)+.5;q.rectangle(X-a*math.cos(t)-w/2,Y1+h+b*math.sin(t),w,k.e*.5);om=1.05-.45*t/math.pi;q.set_source_rgb(*mul(c,om*R.uniform(.8,1.12)));q.fill_preserve();q.set_source_rgb(*mul(c,om*.6));q.set_line_width(k.lw*.35);q.stroke()
        q.restore()
    ch();q.set_source_rgb(*TR);q.set_line_width(k.lw*1.15);q.stroke()
    q.save();q.translate(X,Y1);q.scale(a,b);q.new_path();q.arc(0,0,1,0,2*math.pi);q.restore();q.set_source_rgb(*mul(c,.82 if not cren else .6));q.fill_preserve();q.set_source_rgb(*TR);q.stroke()
    for t in ([.32,.62] if fen==1 else [.45] if fen else []):
        wx=X-a*math.cos(t*math.pi);wy=(Y0+Y1)/2+b*math.sin(t*math.pi);q.rectangle(wx-k.e*.3,wy-k.e*1.2,k.e*.6,k.e*1.6);q.set_source_rgb(.12,.1,.1);q.fill()
    if cren:
        n=14
        for i in sorted(range(n),key=lambda i:math.sin(i/n*2*math.pi)):
            t=i/n*2*math.pi;w=a*.2*max(.35,abs(math.sin(t)))+k.e*.15;px,py=X+a*math.cos(t),Y1+b*math.sin(t);q.rectangle(px-w/2,py-k.e*1.35,w,k.e*1.35);q.set_source_rgb(*mul(c,1.05-.35*(math.cos(t)+1)/2));q.fill_preserve();q.set_source_rgb(*TR);q.set_line_width(k.lw*.7);q.stroke()
def cone(k,cx,cy,r,z,h,mat,ob=.6):
    X,Y=k.P(cx,cy,z);r+=ob;a=r*math.sqrt(2)*k.e;b=a/2;q=k.c;S=(X,Y-h*k.e);A,B=MAT[mat]
    def ch():q.new_path();q.move_to(*S);q.line_to(X-a,Y);q.save();q.translate(X,Y);q.scale(a,b);q.arc_negative(0,0,1,math.pi,0);q.restore();q.close_path()
    ch();g=cairo.LinearGradient(X-a,0,X+a,0);g.add_color_stop_rgb(0,*mul(A,1.05));g.add_color_stop_rgb(.35,*mul(A,1.12));g.add_color_stop_rgb(1,*mul(B,.75));q.set_source(g);q.fill();ch();q.save();q.clip();q.set_source_rgba(*mul(B,.6),.9);q.set_line_width(k.lw*.5);m=max(3,int(h/1.1/(1 if k.e>4 else 1.7)))
    for i in range(1,m):
        t=i/m;q.save();q.translate(X,Y-(1-t)*h*k.e);q.scale(a*t,b*t);q.new_path();q.arc(0,0,1,0,math.pi);q.restore();q.stroke()
    q.restore();ch();q.set_source_rgb(*TR);q.set_line_width(k.lw*1.15);q.stroke()
def pyramide(k,x0,y0,x1,y1,z,h,mat,ob=.5,seed=0):
    R=random.Random(seed);x0-=ob;y0-=ob;x1+=ob;y1+=ob;S=((x0+x1)/2,(y0+y1)/2,z+h)
    L=x1-x0;l=math.hypot((y1-y0)/2,h);f=k.face((x0,y1,z),(1,0,0),(0,-(y1-y0)/2/l,h/l),L,l);toit(k,f,mat,R,1.05,[(0,0),(L,0),(L/2,l)])
    L=y1-y0;l=math.hypot((x1-x0)/2,h);f=k.face((x1,y1,z),(0,-1,0),(-(x1-x0)/2/l,0,h/l),L,l);toit(k,f,mat,R,.72,[(0,0),(L,0),(L/2,l)])
def tour_ronde(cx,cy,r,h,c='#a9a296',mat='ardoise',ht=None,cren=0,seed=1,z=0,fen=1):
    ht=r*2.6 if ht is None else ht
    def d(k):
        cylindre(k,cx,cy,r,z,z+h,c,1,seed,cren and not ht,fen)
        if ht:cone(k,cx,cy,r,z+h,ht,mat)
    return Piece((cx-r,cy-r,z,cx+r,cy+r,z+h+ht),d,1,[(cx-r,cy-r),(cx+r,cy-r),(cx+r,cy+r),(cx-r,cy+r),h+ht*.4])
# ---------------- tri du fond vers l'avant : par plans séparateurs, pas par simple hauteur d'écran
def ordre(P,k):
    n=len(P);bb=[]
    for p in P:
        x0,y0,z0,x1,y1,z1=p.b;bb.append((k.ox+(x0-y1)*k.e-3,k.oy+(x0+y0)*k.e/2-z1*k.e-3,k.ox+(x1-y0)*k.e+3,k.oy+(x1+y1)*k.e/2-z0*k.e+3))
    e=.02;av=[set() for _ in P]
    for i in range(n):
        a=P[i].b
        for j in range(i+1,n):
            u,v=bb[i],bb[j]
            if u[2]<v[0] or v[2]<u[0] or u[3]<v[1] or v[3]<u[1]:continue
            b=P[j].b
            if a[3]<=b[0]+e or a[4]<=b[1]+e or a[5]<=b[2]+e:r=1
            elif b[3]<=a[0]+e or b[4]<=a[1]+e or b[5]<=a[2]+e:r=0
            else:r=a[0]+a[1]+a[3]+a[4]<=b[0]+b[1]+b[3]+b[4]
            if r:av[j].add(i)
            else:av[i].add(j)
    out=[];fait=set();reste=sorted(range(n),key=lambda i:sum(P[i].b[q] for q in (0,1,3,4)))
    while reste:
        t=next((i for i in reste if av[i]<=fait),reste[0]);out.append(P[t]);fait.add(t);reste.remove(t)
    return out
def ombres(k,P,fl=.9,op=.42):
    m=np.zeros((k.H,k.W),np.uint8)
    for p in P:
        if not p.g:continue
        *b,h=p.g;z=p.b[2];q=[k.P(x,y,0) for x,y in b]+[k.P(x+h*.42,y-h*.30,0) for x,y in b];cv2.fillConvexPoly(m,cv2.convexHull(np.array(q,np.float32)).astype(np.int32),int(255*p.o),cv2.LINE_AA)
    a=np.zeros((k.H,k.W),np.uint8)
    for p in P:
        if p.g:
            b=p.g[:-1];cx=sum(x for x,_ in b)/len(b);cy=sum(y for _,y in b)/len(b);cv2.fillConvexPoly(a,cv2.convexHull(np.array([k.P(cx+(x-cx)*1.1+.5,cy+(y-cy)*1.1+.5) for x,y in b],np.float32)).astype(np.int32),255,cv2.LINE_AA)
    m=cv2.GaussianBlur(m,(0,0),max(.8,k.e*fl*.35)).astype(np.float32)/255*op;a=cv2.GaussianBlur(a,(0,0),max(1,k.e*.6)).astype(np.float32)/255*.38
    return 1-(1-m)*(1-a)
def img(k):
    a=np.ndarray((k.H,k.W,4),np.uint8,k.sf.get_data()).astype(np.float32)/255;return a
def compose(sol,k,om=None):
    b=sol.astype(np.float32)/255
    if om is not None:b=b*(1-om[...,None])+np.array([.17,.13,.11])[None,None]*om[...,None]
    a=img(k);return np.clip((b*(1-a[...,3:])+a[...,:3])*255,0,255).astype(np.uint8)

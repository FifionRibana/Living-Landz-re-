"""Du faux relief dans les murs : les ouvertures ont une profondeur, l'intérieur n'est jamais noir,
le toit et les saillies portent une ombre douce. Remplace les fonctions de kit.py à l'import."""
import sys,math,random,cairo
import kit
from kit import rgb,mul,mix,BOIS,TOILE,TR
anc=dict(mur=kit.mur,toit=kit.toit,auvent=kit.auvent,fenetre=kit.fenetre,rdc=kit.rdc)
OMB=(.15,.10,.12)                                                   # l'ombre est un brun violet, pas un noir
nrm_=lambda f:(-f.u[1],f.u[0],0)
def chem(k,P):
    c=k.c;c.new_path()
    for q in P:c.line_to(*k.P(*q))
    c.close_path()
def deg(k,P,a,b,S):
    """remplit P d'un dégradé entre deux points du monde. S : (position, couleur, alpha)"""
    g=cairo.LinearGradient(*k.P(*a),*k.P(*b))
    for t,col,al in S:g.add_color_stop_rgba(t,*rgb(col),al)
    chem(k,P);k.c.set_source(g);k.c.fill()
def aplat_(k,P,co,al=1.,trait=None,w=.5):
    chem(k,P);k.c.set_source_rgba(*rgb(co),al);k.c.fill_preserve()
    if trait is not None:k.c.set_source_rgba(*rgb(trait),1);k.c.set_line_width(k.lw*w);k.c.stroke_preserve()
    k.c.new_path()
def arc_(a,b,w,h,n=12):
    r=w/2;hp=max(0,h-r);return [(a,b),(a,b+hp)]+[(a+r-r*math.cos(i/n*math.pi),b+hp+r*math.sin(i/n*math.pi)) for i in range(1,n)]+[(a+w,b+hp),(a+w,b)]
rec_=lambda a,b,w,h:[(a,b),(a,b+h),(a+w,b+h),(a+w,b)]
class Creux:
    """une ouverture creusée dans la face f. Le contenu se dessine sur self.fd, la face du fond"""
    def __init__(s,f,P,prof,mur,fond,om,sol='#9c8f7c',ombre=.5):
        k=s.k=f.k;s.f=f;s.P=P;s.om=om;n=nrm_(f);s.d=d=tuple(-n[i]*prof for i in range(3));s.mur=mur;s.ombre=ombre
        s.O3=[f.Q(*p) for p in P];s.B3=[tuple(q[i]+d[i] for i in range(3)) for q in s.O3];c=k.c;c.save();chem(k,s.O3);c.clip()
        zs=[p[1] for p in P];s.b0,s.b1=min(zs),max(zs);s.am=sum(p[0] for p in P)/len(P)
        s.fd=kit.F(k,tuple(f.O[i]+d[i] for i in range(3)),f.u,f.v,f.L,f.H);q=lambda b:s.fd.Q(s.am,b)
        aplat_(k,[s.fd.Q(p[0]*1.6-s.am*.6,p[1]*1.4-s.b0*.4) for p in P]+[],mul(fond,om));deg(k,[s.fd.Q(x,z) for x,z in ((s.am-30,s.b0-1),(s.am+30,s.b0-1),(s.am+30,s.b1+4),(s.am-30,s.b1+4))],q(s.b1),q(s.b0),[(0,mul(fond,om*.62),.85),(.55,mul(fond,om*.85),.4),(1,mul(mix(fond,sol,.5),om*1.1),.55)]);s.sol=sol
    def v(s,a,z=0.):
        """abscisse, sur la face du fond, de ce qu'on voit à travers le point (a,z) de l'ouverture"""
        k=s.k;X,Y=k.P(*s.f.Q(a,z));o=k.P(*s.fd.Q(0,0));u=k.P(*s.fd.Q(1,0));w=k.P(*s.fd.Q(0,1));A,B,D,E=u[0]-o[0],w[0]-o[0],u[1]-o[1],w[1]-o[1];t=A*E-B*D;return ((X-o[0])*E-(Y-o[1])*B)/t
    def joues(s):
        """les faces de l'épaisseur du mur : une joue claire, le sol éclairé"""
        k=s.k;m=len(s.P)
        for i in range(m):
            j=(i+1)%m;A,B=s.P[i],s.P[j];hz=abs(B[1]-A[1])<1e-6 and A[1]<=s.b0+1e-6
            if hz:deg(k,[s.O3[i],s.O3[j],s.B3[j],s.B3[i]],s.O3[i],s.B3[i],[(0,mul(s.sol,s.om*1.12),1),(1,mul(s.sol,s.om*.72),1)])
            else:
                t=(B[1]-A[1])/max(math.hypot(B[0]-A[0],B[1]-A[1]),1e-6);v=.74 if t<-.3 else .56 if t>.3 else .46;aplat_(k,[s.O3[i],s.O3[j],s.B3[j],s.B3[i]],mul(s.mur,s.om*v))
    def ferme(s,trait=.42,w=.75):
        k=s.k;f=s.f;c=k.c;h=s.b1-s.b0;x0=min(p[0] for p in s.P);x1=max(p[0] for p in s.P);R=[f.Q(x0,s.b0),f.Q(x1,s.b0),f.Q(x1,s.b1),f.Q(x0,s.b1)]
        deg(k,R,f.Q(s.am,s.b1),f.Q(s.am,s.b1-h*.55),[(0,OMB,s.ombre),(.4,OMB,s.ombre*.4),(1,OMB,0)]);deg(k,R,f.Q(x0,s.b0),f.Q(x0+(x1-x0)*.34,s.b0),[(0,OMB,s.ombre*.62),(1,OMB,0)])
        c.restore();chem(k,s.O3);c.set_source_rgba(*rgb(mul(s.mur,s.om*trait)),1);c.set_line_width(k.lw*w);c.stroke()
def encadre(k,f,P,co,om,ep=.3):
    """bandeau de pierre en légère saillie autour d'une ouverture"""
    n=nrm_(f);cx=sum(p[0] for p in P)/len(P);b0=min(p[1] for p in P);b1=max(p[1] for p in P);g=[(cx+(x-cx)*(1+ep*2/max(max(q[0] for q in P)-min(q[0] for q in P),.1)),z if z<=b0+1e-6 else z+ep*(z-b0)/(b1-b0)) for x,z in P]
    aplat_(k,[f.Q(x+.10,z-.10) for x,z in g],OMB,.30);aplat_(k,[f.Q(*p) for p in g],mul(co,om),1,mul(co,om*.55),.45);c=k.c;c.set_source_rgba(*rgb(mul(mix(co,'#fff6e0',.6),om)),.8);c.set_line_width(k.lw*.6);c.new_path()
    for x,z in g[:len(g)//2+1]:c.line_to(*k.P(*f.Q(x+.04,z-.04)))
    c.stroke()
def fenetre(k,f,a,b,w,h,t,om,rng,nuit=0):
    e=k.e
    if e<4.2:
        # de loin : pas de noir non plus
        v=mul('#d3ae6c' if (nuit or rng.random()<.07) else '#5a676c',om*.95);f.rect(a,b,w,h,fc=v,o=mul('#6a5a4c',om),w=.35);f.rect(a,b+h*.72,w,h*.28,fc=OMB,o=None,al=.28);return
    al_=nuit or rng.random()<.07;cad={'petite':mul(BOIS,1.1),'volet':'#cfc3a6','meneau':'#d2c4a4','haute':'#d6ccb4','croisee':'#cfc1a0','claire':'#cfc6b2'}[t]
    if t=='volet':
        c=rng.choice(['#5b6c5e','#64727d','#7d5a4a'])
        for x in (a-.6,a+w+.1):
            aplat_(k,[f.Q(*q) for q in ((x+.09,b-.09),(x+.59,b-.09),(x+.59,b+h-.06),(x+.09,b+h-.06))],OMB,.30);f.rect(x,b,.5,h,fc=mul(c,om),o=mul(c,om*.55),w=.35)
            for j in range(1,5):f.ln((x+.07,b+h*j/5),(x+.43,b+h*j/5),o=mul(c,om*.75),w=.35)
            f.ln((x+.04,b+.05),(x+.04,b+h-.05),o=mul(c,om*1.28),w=.4)
    else:encadre(k,f,rec_(a,b,w,h),cad,om,.17)
    C=Creux(f,rec_(a,b,w,h),.24,cad,'#c79d58' if al_ else '#56666c',om,sol=cad,ombre=.42);C.joues();fd=C.fd
    if not al_:deg(k,[fd.Q(*q) for q in ((a-1,b-1),(a+w+1,b-1),(a+w+1,b+h+1),(a-1,b+h+1))],fd.Q(a,b+h),fd.Q(a+w,b),[(0,'#a9b8b8',.50),(.38,'#7d8f94',.18),(.40,'#dfe6e0',.34),(.52,'#dfe6e0',.10),(1,'#3f4a50',.25)])
    if t!='claire':
        fd.ln((a+w/2,b-.2),(a+w/2,b+h+.2),o=mul(cad,om*1.02),w=.9 if t=='meneau' else .6);fd.ln((a-.2,b+h*.56),(a+w+.2,b+h*.56),o=mul(cad,om*1.02),w=.9 if t=='meneau' else .5)
    C.ferme(.5,.45)
    # appui : une petite tablette, son ombre dessous
    n=nrm_(f);q=lambda x,z,d:tuple(f.Q(x,z)[i]+n[i]*d for i in range(3));deg(k,[f.Q(a-.2,b-.18),f.Q(a+w+.2,b-.18),f.Q(a+w+.24,b-.62),f.Q(a-.16,b-.62)],f.Q(a,b-.18),f.Q(a,b-.62),[(0,OMB,.34),(1,OMB,0)])
    aplat_(k,[q(a-.2,b,0),q(a+w+.2,b,0),q(a+w+.2,b,.22),q(a-.2,b,.22)],mul(mix(cad,'#f4ead2',.45),om*1.06));aplat_(k,[q(a-.2,b,.22),q(a+w+.2,b,.22),q(a+w+.2,b-.18,.22),q(a-.2,b-.18,.22)],mul(cad,om*.86),1,mul(cad,om*.5),.3)
def porte(k,f,a,w,h,om,mur,co='#7a5336'):
    encadre(k,f,rec_(a,0,w,h),mix(mur,'#e8dcc0',.35),om,.2);C=Creux(f,rec_(a,0,w,h),.32,mur,co,om,ombre=.45);C.joues();fd=C.fd
    for i in range(1,5):fd.ln((a+w*i/5,-.3),(a+w*i/5,h+.3),o=mul(co,om*.66),w=.4)
    for z in (h*.24,h*.76):fd.ln((a,z),(a+w*.8,z),o=mul('#6d6a66',om),w=.9)
    C.ferme();n=nrm_(f);q=lambda x,z,d:tuple(f.Q(x,z)[i]+n[i]*d for i in range(3));aplat_(k,[q(a-.15,.12,0),q(a+w+.15,.12,0),q(a+w+.15,.12,.55),q(a-.15,.12,.55)],mul('#b3a892',om*1.1));aplat_(k,[q(a-.15,.12,.55),q(a+w+.15,.12,.55),q(a+w+.15,0,.55),q(a-.15,0,.55)],mul('#8b8070',om))
def lueur(k,p,r,co,al):
    x,y=k.P(*p);g=cairo.RadialGradient(x,y,0,x,y,r*k.e);g.add_color_stop_rgba(0,*rgb(co),al);g.add_color_stop_rgba(.45,*rgb(co),al*.45);g.add_color_stop_rgba(1,*rgb(co),0);k.c.set_source(g);k.c.arc(x,y,r*k.e,0,7);k.c.fill()
def rdc(k,f,g,h,om,nrm,rng,sty,cote):
    L=f.L;apres=[];mu=sty['mur'];pr=mix(mu,'#e6dabd',.4)
    if k.e<4.2 and g in('atelier','arcade','galerie','porche','boutique','grange'):
        co='#7b6350' if g!='atelier' else '#8a5f45'
        if g in('arcade','galerie'):
            n=max(1,round(L/3.4));p=L/n
            for i in range(n):f.arc(i*p+.45,0,p-.9,h-.35,fc=mul('#87755f',om),o=mul(mu,om*.55),w=.5);f.rect(i*p+.6,h*.45,p-1.2,h*.2,fc=OMB,o=None,al=.22)
        else:
            w=min(3.6,L*.6);a=(L-w)/2;f.arc(a,0,w,h-.3,fc=mul(co,om),o=mul(mu,om*.5),w=.6)
            if g=='atelier':f.arc(a+w*.28,0,w*.44,h*.4,fc=mul('#d98d4c',om),o=None)
            if g=='boutique':c=rng.choice(TOILE);apres.append(lambda:auvent(k,f,.4,L-.8,h-.25,nrm,rng,c))
        return apres
    if g=='logis':
        n=max(1,round(L/3.2));p=rng.randrange(n)
        for i in range(n):
            a=L*(i+.5)/n
            if i==p and cote:porte(k,f,a-.65,1.3,2.25,om,mu)
            else:fenetre(k,f,a-.45,1.05,.9,1.1,sty['fen'],om,rng)
    elif g=='aveugle':pass
    elif g=='boutique':
        w=L-1.2;vw=w*.6;P=rec_(.8,.85,vw,h-1.7);encadre(k,f,rec_(.6,0,w,h-.7),mul(BOIS,1.25),om,.1);aplat_(k,[f.Q(*q) for q in rec_(.6,0,w,h-.6)],mul(mul(BOIS,1.2),om),1,mul(BOIS,om*.6),.5)
        for i in range(1,int(vw/.5)):f.ln((.8+i*.5,.1),(.8+i*.5,.75),o=mul(BOIS,om*.8),w=.4)
        C=Creux(f,P,.55,mul(BOIS,1.2),'#8f6d48',om,sol='#8a6a48',ombre=.55);C.joues();fd=C.fd
        for z in (.45,.72):
            y=.85+(h-1.7)*z;fd.ln((0,y),(L,y),o=mul('#6b4f38',om),w=1.1)
            for j in range(int(vw/.42)):fd.arc(1.+j*.42,y+.04,.26,rng.uniform(.26,.42),fc=mul(rng.choice(['#b98a4f','#9a5e48','#7c8a66','#c9b083','#6f7f88']),om),o=None)
        lueur(k,fd.Q(.8+vw*.5,1.9),1.7,'#f2c987',.34);C.ferme(.6,.6)
        a=.8+vw+.28;ww=max(.8,w-vw-.6);C=Creux(f,rec_(a,0,ww,h-.95),.8,mul(BOIS,1.2),'#7d604a',om,ombre=.5);C.joues();lueur(k,C.fd.Q(a+ww*.4,1.3),1.2,'#f0c27c',.30);C.ferme(.6,.6)
        c=rng.choice(TOILE);apres.append(lambda:(kit.etal(k,f,.9,w*.62,nrm,rng),auvent(k,f,.4,L-.8,h-.25,nrm,rng,c)))
    elif g=='atelier':
        w=min(L*.62,4.4);a=(L-w)*.35;P=arc_(a,0,w,h-.45);encadre(k,f,P,pr,om,.38);C=Creux(f,P,.95,mu,'#6a4c3e',om,sol='#806650',ombre=.55);C.joues();fd=C.fd
        # le foyer : une hotte de brique, des braises, la lumière sur le sol
        x=C.v(a+w*.58,1.2);fd.pts([(x-1.1,0),(x+1.1,0),(x+1.1,1.1),(x+.5,2.6),(x+.5,4),(x-.5,4),(x-.5,2.6),(x-1.1,1.1)],f=mul('#8d6350',om),o=mul('#5f4438',om),w=.5);fd.arc(x-.62,.35,1.24,.95,fc=mul('#b9653a',om),o=None);fd.arc(x-.42,.35,.84,.72,fc='#f3bd6c',o=None);fd.arc(x-.2,.35,.4,.4,fc='#fbe0a4',o=None);lueur(k,fd.Q(x,.85),2.6,'#f3a357',.62)
        y=C.v(a+w*.16,1.6);fd.ln((y,1.9),(y+.8,1.9),o=mul('#5d4a3c',om),w=.8);[fd.ln((y+.15+j*.25,1.9),(y+.15+j*.25,1.3-.12*(j%2)),o=mul('#c3c0b6',om*.8),w=.7) for j in range(3)]
        n=nrm_(f);q=lambda X,z,d:tuple(f.Q(X,z)[i]-n[i]*d for i in range(3));X=a+w*.24;aplat_(k,[q(X-.2,0,.4),q(X+.2,0,.4),q(X+.2,.45,.4),q(X-.2,.45,.4)],mul('#8d745a',om));aplat_(k,[q(X-.5,.45,.4),q(X+.36,.45,.4),q(X+.36,.72,.4),q(X-.62,.72,.4)],mul('#7f858a',om),1,mul('#4d4f52',om),.4)
        C.ferme(.45,.7);lueur(k,tuple(f.Q(a+w*.5,0)[i]+n[i]*.7 for i in range(3)),2.3,'#eaa565',.34)
        if L-a-w>1.6:fenetre(k,f,a+w+.6,1.1,.8,1.,sty['fen'],om,rng)
    elif g in('arcade','galerie'):
        n=max(1,round(L/3.4));p=L/n;ac=sty.get('arc',mix(mu,'#e6dabd',.35));f.rect(0,0,L,h,fc=mul(ac,om),o=None)
        for i in range(n):
            a=i*p+.5;w=p-1.;P=arc_(a,0,w,h-.45);encadre(k,f,P,mix(ac,'#efe4c8',.4),om,.2);C=Creux(f,P,1.25,ac,mix(mu,'#5f4d40',.62),om,sol='#a3957f',ombre=.52);C.joues();fd=C.fd
            # au fond de la galerie : une devanture éclairée, une porte
            x=C.v(a+w*.32,1.2);fd.rect(x-.2,.75,w*.55,1.25,fc=mul('#d8b071',om),o=mul('#6d5440',om),w=.6);fd.ln((x-.2+w*.275,.75),(x-.2+w*.275,2.),o=mul('#6d5440',om),w=.5);fd.rect(x+w*.55,0,1.,2.1,fc=mul('#7d5a40',om),o=mul('#5a4232',om),w=.5);lueur(k,fd.Q(x+w*.1,1.3),1.5,'#f3cf90',.30)
            nn=nrm_(f);q=lambda X,z,d:tuple(f.Q(X,z)[j]-nn[j]*d for j in range(3));aplat_(k,[q(a+w*.05,0,0),q(a+w*.75,0,0),q(a+w*.9,0,.7),q(a+w*.25,0,.7)],'#efe2c2',.26);C.ferme(.5,.6)
            for X in (a-.5,a+w):f.rect(X-.02,h-.45-w/2-.18,.54,.2,fc=mul(mix(ac,'#fff4da',.5),om),o=mul(ac,om*.6),w=.35);f.rect(X-.02,0,.54,.3,fc=mul(ac,om*.92),o=mul(ac,om*.6),w=.35)
        deg(k,[f.Q(0,h-.1),f.Q(L,h-.1),f.Q(L,h-.55),f.Q(0,h-.55)],f.Q(0,h-.1),f.Q(0,h-.55),[(0,OMB,.30),(1,OMB,0)]);f.rect(0,h-.12,L,.24,fc=mul(mix(ac,'#fff4da',.55),om),o=mul(ac,om*.6),w=.35)
    elif g=='porche':
        w=min(3.4,L*.5);a=(L-w)/2;P=arc_(a,0,w,h-.3);encadre(k,f,P,pr,om,.4);C=Creux(f,P,1.3,mu,'#6f5c4b',om,sol='#978a75',ombre=.55);C.joues();fd=C.fd
        # au bout du passage, la cour en pleine lumière
        x=C.v(a+w*.3,1.);fd.arc(x,0,w*.56,h*.66,fc='#c9cba6',o=mul(mu,om*.5),w=.6);fd.rect(x+.04,0,w*.56-.08,h*.17,fc='#c0b298',o=None);fd.arc(x+w*.14,.4,w*.3,h*.3,fc='#8da37a',o=None);lueur(k,fd.Q(x+w*.28,.8),1.6,'#e9e3bd',.30);C.ferme(.45,.7)
        for x in (a/2-.4,a+w+a/2-.4):fenetre(k,f,x,1.1,.8,1.05,sty['fen'],om,rng)
    elif g=='grange':
        w=min(3.6,L*.6);a=(L-w)/2;co='#80573c';encadre(k,f,rec_(a,0,w,h-.45),mul(BOIS,1.2),om,.18);C=Creux(f,rec_(a,0,w,h-.45),.3,mu,co,om,ombre=.42);C.joues();fd=C.fd
        for i in range(1,8):fd.ln((a+w*i/8,-.3),(a+w*i/8,h),o=mul(co,om*(.6 if i==4 else .75)),w=.7 if i==4 else .4)
        for s in (0,1):x0=a+w*.5*s;fd.ln((x0+.1,.25),(x0+w*.5-.1,h-.8),o=mul(co,om*1.25),w=1.2);[fd.ln((x0+.08,z),(x0+w*.5-.08,z),o=mul(co,om*1.25),w=1.2) for z in (.3,h-.8)]
        C.ferme(.5,.7)
    return apres
def mur(k,f,sty,n,g,om,nrm,rng,hg=3.4,he=2.9,cote=1,haut=None,nuit=0):
    L=f.L;H=hg+he*(n-1);S=dict(sty)
    if sty['mo']=='ouvert':
        C=Creux(f,rec_(0,0,L,H),3.,'#8a6c50','#7d6a56',om,sol='#a89a82',ombre=.4);C.joues();fd=C.fd;q=max(1,round(L/3.4));[fd.ln((L*i/q,0),(L*i/q,H),o=mul('#6d5642',om),w=1.6) for i in range(-1,q+2)];C.ferme()
        if haut:f.pts([(0,H),(L,H),haut],f=mul('#8a6f55',om),o=mul('#5d4632',om),w=.8)
        for i in range(q+1):
            x=L*i/q;f.ln((x+.12,0),(x+.12,H),o=OMB,w=1.6,al=.35);f.ln((x,0),(x,H),o=mul('#97795a',om),w=2.6)
            if i<q:f.ln((x,H-1.1),(x+1.1,H),o=mul('#97795a',om),w=1.5);f.ln((x+L/q,H-1.1),(x+L/q-1.1,H),o=mul('#97795a',om),w=1.5)
        f.ln((0,H),(L,H),o=mul('#97795a',om),w=2.4);return []
    ap=anc['mur'](k,f,sty,n,g,om,nrm,rng,hg,he,cote,haut,nuit);Q=f.Q
    # chaînes d'angle, soubassement, bandeaux
    if k.e>4.2 and sty['mo'] in('enduit','pierre','taille'):
        pc=mix(sty['mur'],'#e9dcc0' if sty['mo']!='pierre' else '#b5ab99',.5);z=0;i=0
        while z<H-.5:
            w=(.72,.46)[i%2]
            for x in (0,L-w):f.rect(x,z,w,.52,fc=mul(pc,om),o=mul(pc,om*.62),w=.3);f.ln((x+.03,z+.47),(x+w-.03,z+.47),o=mul(mix(pc,'#fff8e6',.6),om),w=.4)
            z+=.56;i+=1
        if g not in('arcade','galerie','porche','atelier','boutique','grange'):f.rect(0,0,L,.42,fc=mul(mix(sty['mur'],'#7a7268',.5),om),o=mul(sty['mur'],om*.6),w=.35,al=.55);f.ln((0,.44),(L,.44),o=mul(mix(pc,'#fff8e6',.4),om),w=.5)
    if k.e>4.2 and n>1 and sty['mo'] in('brique','taille','enduit'):
        for i in range(n-1):y=hg+he*i;deg(k,[Q(0,y-.06),Q(L,y-.06),Q(L,y-.42),Q(0,y-.42)],Q(0,y-.06),Q(0,y-.42),[(0,OMB,.24),(1,OMB,0)])
    # ombre du débord de toit, pied du mur, bord fuyant
    if not haut:deg(k,[Q(0,H),Q(L,H),Q(L,H-1.5),Q(0,H-1.5)],Q(0,H),Q(0,H-1.5),[(0,OMB,.46),(.3,OMB,.26),(1,OMB,0)])
    else:
        c=k.c
        for A,B in (((0,H),haut),(haut,(L,H))):
            dx,dy=B[0]-A[0],B[1]-A[1];l=math.hypot(dx,dy);p=(dy/l,-dx/l);p=p if p[1]<0 else (-p[0],-p[1]);D=lambda q,t:Q(q[0]+p[0]*t,q[1]+p[1]*t);c.save();chem(k,[Q(0,0),Q(L,0),Q(L,H),Q(*haut),Q(0,H)]);c.clip();deg(k,[Q(*A),Q(*B),D(B,.9),D(A,.9)],Q(*A),D(A,.9),[(0,OMB,.36),(1,OMB,0)]);c.restore()
    deg(k,[Q(0,0),Q(L,0),Q(L,.9),Q(0,.9)],Q(0,0),Q(0,.9),[(0,OMB,.24),(1,OMB,0)]);t=1 if nrm[0]>nrm[1] else 0;deg(k,[Q(0,0),Q(L,0),Q(L,H),Q(0,H)],Q(L*t,H*.5),Q(L*(1-t),H*.5),[(0,'#fff2d6',.10),(.45,'#fff2d6',0),(1,OMB,.13)]);return ap
def auvent(k,f,a,w,b,nrm,rng,c=None):
    Q=f.Q;deg(k,[Q(a+.2,b-.2),Q(a+w+.3,b-.2),Q(a+w+.3,b-2.1),Q(a+.2,b-2.1)],Q(a,b-.2),Q(a,b-2.1),[(0,OMB,.42),(.5,OMB,.26),(1,OMB,0)]);anc['auvent'](k,f,a,w,b,nrm,rng,c);q=lambda x,z,d:tuple(Q(x,z)[i]+nrm[i]*d for i in range(3))
    deg(k,[q(a,b,0),q(a+w,b,0),q(a+w,b-.75,1.5),q(a,b-.75,1.5)],q(a,b,0),q(a,b-.75,1.5),[(0,OMB,.26),(.35,OMB,0),(.6,'#fff4dc',0),(1,'#fff4dc',.26)])
def toit(k,f,mat,rng,om=1.,poly=None,bord=1):
    anc['toit'](k,f,mat,rng,om,poly,bord);P=[f.Q(*p) for p in (poly or [(0,0),(f.L,0),(f.L,f.H),(0,f.H)])];c=k.c
    c.save();chem(k,P);c.clip();m=mat.replace('m_','');pas={'chaume':1.5,'zinc':1.7}.get(m,.95)*(1.55 if k.e<4.5 else 1)
    if m!='zinc' and k.e>3.2:
        for i in range(int(f.H/pas)+1):
            y=i*pas;deg(k,[f.Q(0,y),f.Q(f.L,y),f.Q(f.L,y+pas*.42),f.Q(0,y+pas*.42)],f.Q(0,y+pas*.42),f.Q(0,y),[(0,'#fff0d2',0),(1,'#fff0d2',.17)]);deg(k,[f.Q(0,y),f.Q(f.L,y),f.Q(f.L,y-pas*.30),f.Q(0,y-pas*.30)],f.Q(0,y),f.Q(0,y-pas*.30),[(0,OMB,.34),(1,OMB,0)])
    deg(k,P,f.Q(0,f.H),f.Q(0,0),[(0,'#fff0d2',.12),(.3,'#fff0d2',0),(.6,OMB,0),(1,OMB,.17)]);c.restore()
    if bord and k.e>4.2:
        A,B=(poly or [(0,0),(f.L,0)])[:2];a,b=f.Q(*A),f.Q(*B);z=.24;aplat_(k,[a,b,(b[0],b[1],b[2]-z),(a[0],a[1],a[2]-z)],mul(kit.MAT[mat][1],om*.62),1,mul(kit.MAT[mat][1],om*.45),.4)
NEUF=dict(mur=mur,toit=toit,auvent=auvent,fenetre=fenetre,rdc=rdc)
def pose(on=True):
    """bascule tous les modules déjà chargés vers la version en relief, ou l'inverse"""
    A,B=(anc,NEUF) if on else (NEUF,anc)
    for M in list(sys.modules.values()):
        for n in NEUF:
            if getattr(M,n,None) is A[n] and M is not sys.modules[__name__] and M is not sys.modules.get('__main___'):setattr(M,n,B[n])

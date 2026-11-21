# Scaled-down model of draft 2 rules G1..G14, one epoch, two parties.
import sys, random, copy
import os
E=2; CAP=int(os.environ.get("CAP","8")); HEAD=CAP+int(os.environ.get("HR","3")); W=HEAD+1; C=int(os.environ.get("C","5")); SK=2*E
MUT=set(sys.argv[3:])   # mutations: boot_fresh, k_any, f_literal, cancel_boot, any_rule, no_g62
class P:
    __slots__=("p","i","lease","a","F","m","A","boot","heard","gact","gpend","b","U","r","k")
    def __init__(s):
        s.p=0;s.i=0;s.lease=0;s.a=0;s.F=None;s.m=0;s.A=0
        s.boot=False;s.heard=False;s.gact=-1;s.gpend=False
        s.b=0;s.U=frozenset((j,i) for j in (0,1) for i in range(E));s.r=0;s.k=0
    def key(s): return (s.p,s.i,s.lease,s.a,s.F,s.m,s.A,s.boot,s.heard,s.gact,s.gpend,s.b,s.U,s.r,s.k)
def capped(s): return s.i==0 and s.p>=s.A+CAP
def cur(s): return s.F is not None and s.m==0
def capann(s): return cur(s) and s.F[2]
def news(s): return s.F is None or s.F[1]!=s.b
def nb(s):
    if s.i>0: return s.p+1
    if s.p==0: return 1
    if s.a==s.p and cur(s): return s.p+1
    return s.p
class Bad(Exception): pass
SEALED={}
def fresh(s,me,out,first=False):
    j=nb(s)
    if j<=s.a: raise Bad("seal at or below announced")
    if j>s.A+HEAD: raise Bad("I2 violated: block %d A %d"%(j,s.A))
    if first and j>s.A+CAP: raise Bad("I5 violated")
    flag=j>=s.A+CAP
    s.p=j;s.i=0;s.lease=j+1;s.a=j;s.F=(j,s.b,flag);s.m=0;s.boot=False;s.gpend=False
    out.append(('R',me,j,s.b,flag))
def Ff(s,me): return ('R',me)+s.F
def settle(s,me,out):
    if capped(s):
        if not capann(s): fresh(s,me,out,True)
        elif s.boot and 'boot_fresh' in MUT and nb(s)<=s.A+HEAD: fresh(s,me,out)
        elif s.boot and 'cancel_boot' in MUT: s.boot=False
    elif s.boot: fresh(s,me,out)
def send(s,me,out):
    settle(s,me,out)
    if capped(s): return
    if s.i==0:
        if not (s.a==s.p and cur(s)) and (s.gpend or (s.p>=1 and not s.heard)): fresh(s,me,out)
        s.gpend=False; s.lease=max(s.lease,s.p+1); s.heard=False
    out.append(('M',me,s.p,s.i)); s.m=1; s.i+=1
    if s.i==E: s.p+=1; s.i=0
    settle(s,me,out)
def addblk(s,js):
    U=set(s.U)
    for j in js:
        for i in range(E): U.add((j,i))
    sk=sorted(x for x in U if x[0]<s.b)
    while len(sk)>SK: U.discard(sk.pop(0))
    s.U=frozenset(U)
def recv(s,me,f,out):
    if f[0]=='M':
        key=(f[2],f[3])
        if key not in s.U: return False
        s.U=s.U-{key}; j=f[2]
        if j==s.b+1: s.b=j; addblk(s,[j+1])
        s.heard=True
        if s.k and (j>=s.k or 'k_any' in MUT): s.k=0
        L=s.F[1] if s.F else 0
        if s.b>=L+C:
            if capped(s):
                if capann(s) and news(s) and nb(s)<=s.A+HEAD: fresh(s,me,out)
            else: fresh(s,me,out)
        return True
    j,ack,flag=f[2],f[3],f[4]
    if max(s.b,s.r)+1<=j<=s.b+W:
        if j>s.b+1: s.b=j; addblk(s,[j,j+1])
        s.r=j; s.k=j
        if ack>s.A: s.A=ack
        s.heard=True; reopen=False
    elif s.k==j: reopen=True
    else: return False
    did=False
    before=len(out); settle(s,me,out); did=len(out)>before
    L=s.F[1] if s.F else 0
    cfire=(not reopen) and s.b>=L+C
    ffire=flag
    gfire=(not reopen) and ack+2<=s.p and s.gact!=s.p
    if capped(s):
        if not did and (cfire or ffire or ('any_rule' in MUT and gfire)) and news(s) and nb(s)<=s.A+HEAD: fresh(s,me,out); did=True
        elif ffire or gfire: out.append(Ff(s,me))
    else:
        if not did:
            if ffire:
                if 'f_literal' in MUT:
                    if s.F is not None and s.b<=s.F[1]: out.append(Ff(s,me))
                    else: fresh(s,me,out)
                elif cur(s) and s.F[1]==s.b and s.F[2]==False: out.append(Ff(s,me))
                else: fresh(s,me,out)
                did=True
            elif cfire: fresh(s,me,out); did=True
        if gfire and not did:
            s.gact=s.p
            if s.i==0 and s.a==s.p and cur(s):
                if 'no_g62' not in MUT: out.append(Ff(s,me))
            else: s.gpend=True
    settle(s,me,out)
    return True
def reboot(s,me,out):
    s.p=s.lease;s.i=0;s.boot=(s.lease>0 or s.a>0);s.heard=False;s.gact=-1;s.gpend=False
    settle(s,me,out)
def drain(ps,q,acc=None):
    n=0
    while q:
        n+=1
        if n>2000: raise Bad("reply storm")
        f=q.pop(0); to=1-f[1]; out=[]
        ok=recv(ps[to],to,f,out)
        if ok and acc is not None and f[0]=='M': acc[f[1]]+=1
        q.extend(out)
def live(ps0):
    ps=[copy.copy(ps0[0]),copy.copy(ps0[1])]
    for rnd in range(12):
        q=[]
        for me in (0,1):
            out=[]; settle(ps[me],me,out); q.extend(out)
            if capped(ps[me]): q.append(Ff(ps[me],me))
        if not q and not capped(ps[0]) and not capped(ps[1]): break
        drain(ps,q)
    if capped(ps[0]) or capped(ps[1]): return "stuck capped"
    last=[0,0]
    for rnd in range(8*E):
        for me in (0,1):
            acc=[0,0]; out=[]; send(ps[me],me,out); drain(ps,out,acc)
            for z in range(4):
                q=[]
                for x in (0,1):
                    if capped(ps[x]): q.append(Ff(ps[x],x))
                if not q: break
                drain(ps,q,acc)
            if rnd>=6*E: last[me]+=acc[me]
    if capped(ps[0]) or capped(ps[1]): return "stuck capped after traffic"
    if last[0]==0 or last[1]==0: return "direction dead %r"%(last,)
    return None
def explore(seed,walks,depth,maxb):
    rnd=random.Random(seed); seen=set(); bad=None; nst=0
    for w in range(walks):
        ps=[P(),P()]; net=[]; netset=set(); trace=[]
        ws=0.3; wb=0.08
        for d in range(depth):
            if d%25==0:
                ws=rnd.choice([0.05,0.3,0.6,0.9]); wb=rnd.choice([0.0,0.05,0.3,0.6])
                tot=ws+wb+rnd.choice([0.0,0.05,0.5,1.0]); ws/=max(tot,1e-9); wb/=max(tot,1e-9)
            r=rnd.random(); out=[]
            if r<ws: me=rnd.randrange(2); act=('send',me); send(ps[me],me,out)
            elif r<ws+wb: me=rnd.randrange(2); act=('boot',me); reboot(ps[me],me,out)
            elif net:
                f=net[rnd.randrange(len(net))] if rnd.random()<0.5 else net[-1-rnd.randrange(min(len(net),4))]
                to=1-f[1]; act=('dlv',f); recv(ps[to],to,f,out)
            else: continue
            trace.append(act)
            for f in out:
                if f[0]=='R':
                    kk=(f[1],f[2]); 
                    if SEALED.setdefault((w,kk),f)!=f: raise Bad("R5 resync reuse")
                if f not in netset: netset.add(f); net.append(f)
            if max(ps[0].p,ps[1].p)>maxb: break
            k=(ps[0].key(),ps[1].key())
            if k in seen: continue
            seen.add(k); nst+=1
            res=live(ps)
            if res: return nst,(res,trace,[ps[0].key(),ps[1].key()])
        SEALED.clear()
    return nst,None
if __name__=="__main__":
    walks=int(sys.argv[1]); depth=int(sys.argv[2])
    try:
        n,bad=explore(int(os.environ.get("SEED","1")),walks,depth,int(os.environ.get("MAXB","40")))
        print("mut",sorted(MUT),"states checked",n)
        if bad:
            print("FAIL:",bad[0]); print("trace len",len(bad[1]))
            for a in bad[1]: print("  ",a)
            print(bad[2])
        else: print("no failure found")
    except Bad as e: print("mut",sorted(MUT),"INVARIANT:",e)

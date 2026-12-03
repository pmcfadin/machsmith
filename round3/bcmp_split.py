import sys,re,collections,os,json,math
root='/home/dev/projects/machsmith'
res={}
percase={}
for tag in 'ABC':
    d=f'{root}/work/r3-profile/cqlite/{tag}/partition_lookup'
    cases=json.load(open(os.path.join(d,'cases.json')))
    tot=0;h=collections.Counter()
    for slug,case in cases.items():
        libc=None
        for l in open(os.path.join(d,slug+'.mmap')):
            m=re.search(r'\[0x([0-9a-f]+)\(0x([0-9a-f]+)\) @ (0x[0-9a-f]+|0) ',l)
            if m and l.rstrip().endswith('libc.so.6'):
                libc=(int(m.group(1),16),int(m.group(2),16),int(m.group(3),16))
        n=0;hc=collections.Counter()
        for l in open(os.path.join(d,slug+'.script')):
            p=l.split()
            if not p: continue
            ip=int(p[0],16)
            if ip>=0xffff800000000000: continue
            n+=1
            if libc[0]<=ip<libc[0]+libc[1]:
                off=ip-libc[0]+libc[2]
                if 0x198680<=off<0x198a00: hc[off]+=1
        tot+=n; h.update(hc)
        percase.setdefault(case,{})[tag]=(n,hc)
    res[tag]=(tot,h)
def reg(h):
    e=sum(c for o,c in h.items() if o<0x19868a)
    m=sum(c for o,c in h.items() if 0x19868a<=o<0x19869e)
    c_=sum(c for o,c in h.items() if 0x19869e<=o<=0x1986ad)
    r=sum(h.values())-e-m-c_
    return e,m,c_,r
for tag,(tot,h) in res.items():
    e,m,c,r=reg(h); b=sum(h.values())
    print(tag,'samples',tot,'bcmp',b,'share %.2f'%(100*b/tot),'entry %.2f mask %.2f compare %.2f other %.2f (pct of workload)'%tuple(100*x/tot for x in (e,m,c,r)),
          ' | of bcmp: entry %.3f mask %.3f compare %.3f other %.3f'%tuple(x/b for x in (e,m,c,r)))
    print('   ips:',' '.join('%x:%.2f'%(o,100*c/tot) for o,c in sorted(h.items()) if c/tot>0.0005))
for case,t in sorted(percase.items()):
    print(case,' '.join('%s %.2f (entry+mask %.3f of bcmp)'%(tag,100*sum(hc.values())/n,(reg(hc)[0]+reg(hc)[1])/sum(hc.values())) for tag,(n,hc) in sorted(t.items())))

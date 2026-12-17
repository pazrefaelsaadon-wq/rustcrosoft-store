# Rebuilds data/app-sites.tsv: which website each winget app belongs to, for its icon.
# 1. Download https://codeload.github.com/microsoft/winget-pkgs/tar.gz/refs/heads/master
# 2. python tools/make-app-sites.py <that file>      (run from the project folder)
# "@name" means a GitHub account; "-" means there is no usable website.
import tarfile,re,sys,os
from urllib.parse import urlparse
cat={}
for l in open(os.path.expandvars(r'%LOCALAPPDATA%\Rustcrosoft Store\catalog.tsv'),encoding='utf-8'):
    for f in l.rstrip('\n').split('\t'):
        if re.fullmatch(r'[^\s.]+(\.[^\s.]+)+',f) and not re.fullmatch(r'[\d.]+',f): cat[f.lower()]=1
pat=re.compile(r'/manifests/.+/([^/]+)/([^/]+?)(?:\.locale\.([A-Za-z-]+))?\.yaml$')
key=lambda v:[(0,int(x)) if x.isdigit() else (1,x) for x in re.split(r'[.\-_+]',v)]
best={}
def cmp(a,b):
    try:return a>=b
    except TypeError:return False
with tarfile.open(sys.argv[1],'r|gz') as t:
    for m in t:
        if not m.isfile(): continue
        g=pat.search(m.name)
        if not g or g[2].endswith('.installer'): continue
        ver,pid,loc=g[1],g[2].lower(),g[3]
        k=(key(ver),loc=='en-US')
        if pid in best and not cmp(k,best[pid][0]): continue
        txt=t.extractfile(m).read().decode('utf-8','replace')
        u={a:b.strip().strip('"\'') for a,b in re.findall(r'^(PackageUrl|PublisherUrl|PurchaseUrl):\s*(\S+)',txt,re.M)}
        if u: best[pid]=(k,u)
SH={"github.com","gitlab.com","sourceforge.net","codeberg.org","apps.microsoft.com","www.microsoft.com","learn.microsoft.com","marketplace.visualstudio.com","google.com","www.google.com","gitee.com","bitbucket.org","www.npmjs.com","pypi.org","crates.io","aka.ms","go.microsoft.com","microsoft.com","www.nuget.org","docs.microsoft.com"}
out=[];n=[0,0,0]
for pid,(k,u) in best.items():
    host=own=None
    for a in('PackageUrl','PublisherUrl','PurchaseUrl'):
        if a not in u: continue
        try:p=urlparse(u[a]);h=(p.hostname or '').lower()
        except ValueError: continue
        if h in('github.com','www.github.com'):
            o=p.path.strip('/').split('/')[0]; own=own or (o if re.fullmatch(r'[\w-]+',o) else None); continue
        if h.endswith('.github.io'): own=own or h[:-10]; continue
        if not host and h and re.fullmatch(r'[a-z0-9.-]+\.[a-z0-9-]+',h) and h not in SH and not h.endswith(('.google.com','sourceforge.io','sourceforge.net')): host=h
    v=host or ('@'+own if own else '-'); n[0 if host else 1 if own else 2]+=1
    out.append((pid,v))
out.sort(key=lambda x:x[0].encode())
open('data/app-sites.tsv','w',encoding='utf-8',newline='\n').write(''.join(f'{a}\t{b}\n' for a,b in out))
print('packages',len(out),'site/github/none',n,'catalog',len(cat),'covered',sum(c in best for c in cat),os.path.getsize('data/app-sites.tsv'))

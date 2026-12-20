# Finds better logos than the website icon Google has saved, and writes their addresses into
# data/app-sites.tsv ("=address") and data/store-logos.tsv. Run after make-app-sites.py and
# make-store-logos.py (and github-logos.py), from the project folder:   python -I tools/improve-logos.py <folder for its notes>
# Sources: UniGetUI's public logo list (MIT), and the larger icons that websites link to.
import collections,concurrent.futures as cf,html,io,json,os,re,sys,urllib.request
from urllib.parse import urljoin,urlparse
from PIL import Image
Image.MAX_IMAGE_PIXELS=30_000_000
notes=sys.argv[1]; GOOD=96
UA={'User-Agent':'Mozilla/5.0 (Windows NT 10.0; Win64; x64)','Accept':'*/*'}
def load(u,most=3_000_000):
    with urllib.request.urlopen(urllib.request.Request(u,headers=UA),timeout=12) as r: return r.read(most),r.geturl()
def size(u):
    """How many sharp pixels the picture has once its empty edges are gone (0: unusable)."""
    try:
        im=Image.open(io.BytesIO(load(u)[0]))
        if im.format not in('PNG','ICO','JPEG','GIF','BMP'): return 0
        if max(im.size)>2048: return 0
        im=im.convert('RGBA'); box=im.getchannel('A').point(lambda a:255 if a>8 else 0).getbbox()
        if not box: return 0
        w,h=box[2]-box[0],box[3]-box[1]
        return 0 if max(w,h)>2.2*min(w,h) else max(w,h)
    except Exception: return 0
def many(f,keys,name):
    """Runs f for every key, remembering the answers so the script can be stopped."""
    p=os.path.join(notes,name); done=json.load(open(p)) if os.path.exists(p) else {}
    todo=[k for k in keys if k not in done]
    with cf.ThreadPoolExecutor(48) as ex:
        for n,(k,v) in enumerate(zip(todo,ex.map(f,todo))):
            done[k]=v
            if n%500==499: json.dump(done,open(p,'w')); print(name,n+1,'of',len(todo),flush=True)
    json.dump(done,open(p,'w')); return done
google=lambda h:f'https://t3.gstatic.com/faviconV2?client=SOCIAL&type=FAVICON&fallback_opts=TYPE,SIZE,URL&url=http://{h}&size=128'
def linked(h):
    """The best icon a website links to: [pixels, address]."""
    try: b,base=load(f'https://{h}/',600_000)
    except Exception: return [0,'']
    c=[]
    for tag in re.findall(r'<link\b[^>]*>',b.decode('utf-8','replace'),re.I):
        a={k.lower():html.unescape(v) for k,_,v in re.findall(r'''([\w-]+)\s*=\s*(["'])(.*?)\2''',tag)}
        rel=a.get('rel','').lower()
        if 'icon' not in rel or 'mask' in rel or not a.get('href') or a['href'].startswith('data:'): continue
        n=max([int(x) for x in re.findall(r'(\d+)x\d+',a.get('sizes',''))] or [180 if 'apple' in rel else 1])
        c.append((-min(n,512),urljoin(base,a['href'])))
    c=[u for _,u in sorted(set(c))[:3]]+[urljoin(base,'/apple-touch-icon.png')]
    best=[0,'']
    for u in c:
        if not u.startswith('https://') or len(u)>160 or re.search(r'\s',u): continue
        s=size(u)
        if s>best[0]: best=[s,u]
        if s>=GOOD: break
    return best
sites=dict(l.rstrip('\n').split('\t') for l in open('data/app-sites.tsv',encoding='utf-8'))
sites={k:v for k,v in sites.items()}
plain=os.path.join(notes,'plain.json')       # the table before any "=address"
if os.path.exists(plain): sites=json.load(open(plain))
else: json.dump(sites,open(plain,'w'))
uni=json.loads(load('https://raw.githubusercontent.com/marticliment/UniGetUI/main/WebBasedData/screenshot-database-v2.json',20_000_000)[0])['icons_and_screenshots']
uni={k.lower():v['icon'] for k,v in uni.items() if (v.get('icon') or '').startswith('https://') and len(v['icon'])<=200 and not re.search(r'\s|imgbox',v['icon'])}  # imgbox answers with a placeholder
short=lambda i:re.sub(r'[ _.]','-','.'.join(i.split('.')[1:]))
count=collections.Counter(map(short,sites))
own=json.load(open('tools/logo-picks.json'))  # checked by hand
cand={}
for i in sites:
    s=short(i); p=i.split('.')[0]
    # The list goes by name alone, so a name that two publishers use can't be trusted,
    # unless the publisher has that name too.
    if s in uni and len(s)>2 and (count[s]==1 or p.replace('-','')==s.replace('-','')): cand[i]=uni[s]
usz=many(size,sorted(set(cand.values())),'uni.json')
hosts=sorted({v for i,v in sites.items() if v[0] not in'-@'})
gsz=many(lambda h:size(google(h)),hosts,'google.json')
poor=[h for h in hosts if gsz[h]<GOOD]; print('hosts',len(hosts),'poor',len(poor),flush=True)
lk=many(linked,poor,'linked.json')
gh=json.load(open(os.path.join(notes,'github.json'))) if os.path.exists(os.path.join(notes,'github.json')) else {}
out={};stat=collections.Counter()
for i,v in sites.items():
    o=[(0,v,'old')]
    if v[0] not in'-@':
        o=[(gsz[v],v,'google')]
        if v in lk: o.append((lk[v][0],'='+lk[v][1][8:],'site link'))
    u=cand.get(i)
    # An app's own logo beats its maker's website icon.
    if u and usz[u]>=48: o.append((usz[u]+1000,'='+u[8:],'unigetui'))
    if i in own: o.append((9999,'='+own[i][8:],'picked'))
    # A logo out of the app's own project also says more than a website or an account.
    if i in gh:
        n,logo,account=gh[i]
        if n: o.append((n+500,'='+logo[8:],'project'))
        if account: o.append((30 if v[0] not in'-@' else 1,'@'+account,'account'))
    b=max(o,key=lambda x:x[0]); stat[b[2]]+=1
    if b[2] in('google','site link') : stat['96+' if b[0]>=96 else '48-95' if b[0]>=48 else '24-47' if b[0]>=24 else 'none']+=1
    if b[1][0] not in '-@' and b[0]<24: b=(0,'-','')
    out[i]=b[1]
open('data/app-sites.tsv','w',encoding='utf-8',newline='\n').write(''.join(f'{a}\t{b}\n' for a,b in sorted(out.items(),key=lambda x:x[0].encode())))
print(stat,os.path.getsize('data/app-sites.tsv'))

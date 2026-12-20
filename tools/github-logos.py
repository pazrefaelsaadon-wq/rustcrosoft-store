# Finds the logo that open-source apps keep in their own GitHub project, which beats the
# picture of the account they belong to. Writes github.json into the notes folder, which
# improve-logos.py then uses. Run from the project folder, after make-app-sites.py:
#   python -I tools/github-logos.py <winget-pkgs .tar.gz> <notes folder>
import collections,concurrent.futures as cf,html,io,json,os,re,sys,tarfile,threading,time,urllib.error,urllib.request
from urllib.parse import quote,unquote,urljoin
from PIL import Image
Image.MAX_IMAGE_PIXELS=30_000_000
tar,notes=sys.argv[1:3]
def path(n): return os.path.join(notes,n)
def read(n): return json.load(open(path(n))) if os.path.exists(path(n)) else None
def keep(n,v): json.dump(v,open(path(n),'w')); return v
busy=threading.Semaphore(24); refused=collections.Counter()
def load(u,most=3_000_000):
    with urllib.request.urlopen(urllib.request.Request(u,headers={'User-Agent':'Mozilla/5.0'}),timeout=12) as r: return r.read(most)
def polite(u,most=3_000_000):
    for wait in(0,5,20):
        time.sleep(wait)
        try: return load(u,most)
        except urllib.error.HTTPError as e:
            if e.code!=429: return None
            refused[e.code]+=1
        except Exception: return None
def picture(u):
    b=polite(u)
    try:
        im=Image.open(io.BytesIO(b))
        if im.format not in('PNG','ICO','JPEG') or max(im.size)>2048: return None
        return im.convert('RGBA')
    except Exception: return None
def sharp(im):
    """Pixels across without the empty edges, 0 unless it's about square and not a pattern."""
    box=im and im.getchannel('A').point(lambda a:255 if a>8 else 0).getbbox()
    if not box: return 0
    w,h=box[2]-box[0],box[3]-box[1]; c=im.convert('RGB').getcolors(4)
    return 0 if max(w,h)>1.3*min(w,h) or (c and len(c)<=2 and im.getpixel((0,0))[3]==255) else max(w,h)
sites=read('plain.json')
repos=read('repos.json')
if repos is None:
    seen={}
    with tarfile.open(tar,'r|gz') as t:
        for m in t:
            g=m.isfile() and re.search(r'/manifests/.+/([^/]+)/([^/]+?)(?:\.locale\.[A-Za-z-]+|\.installer)?\.yaml$',m.name)
            if not g or g[2].lower() not in sites: continue
            txt=t.extractfile(m).read().decode('utf-8','replace')
            for a in re.findall(r'^\s*(?:- )?(?:PackageUrl|InstallerUrl|LicenseUrl|PublisherSupportUrl|ReleaseNotesUrl):\s*["\']?https://github\.com/([\w.-]+/[\w.-]+)',txt,re.M):
                seen.setdefault(g[2].lower(),collections.Counter())[a.removesuffix('.git')]+=1
    repos=keep('repos.json',{k:v.most_common(1)[0][0] for k,v in seen.items()})
print('apps with a GitHub project',len(repos),flush=True)
share=collections.Counter(repos.values())
GUESS=['src-tauri/icons/128x128@2x.png','src-tauri/icons/icon.png','build/icon.png','build/icon.ico','assets/icon.png','resources/icon.png','assets/logo.png','icon.png','logo.png']
def find(repo):
    base=f'https://raw.githubusercontent.com/{repo}/HEAD/'; name=repo.split('/')[1].lower(); c=[]
    text=''
    for f in('README.md','readme.md'):
        b=polite(base+f,60_000)
        if b: text=b.decode('utf-8','replace'); break
    # Pictures near the top of the project's page that are called logo, icon or like the app.
    for u in re.findall(r'!\[[^\]]*\]\(\s*<?([^)\s>]+)',text[:6000])+re.findall(r'<img[^>]+src\s*=\s*["\']([^"\']+)',text[:6000],re.I):
        u=html.unescape(u); u=re.sub(r'^https://github\.com/([^/]+/[^/]+)/(?:blob|raw)/(?:refs/heads/)?',r'https://raw.githubusercontent.com/\1/',u).split('?')[0]
        f=unquote(u.rsplit('/',1)[-1]).lower()
        if not re.search(r'\.(png|ico|jpe?g)$',f) or re.search(r'badge|banner|screenshot|shields|banner|header|social|demo|sponsor|store|download',u.lower()): continue
        if re.search(r'logo|icon|favicon',u.lower()) or re.sub(r'\W','',f.rsplit('.',1)[0])==re.sub(r'\W','',name): c.append(urljoin(base,u))
    for u in c[:3]+[base+g for g in GUESS]:
        if not u.startswith('https://') or len(u)>190 or re.search(r'\s',u): continue
        s=sharp(picture(u))
        if s>=64: return [s,u]
    return [0,'']
def many(f,keys,name,threads):
    done=read(name) or {}; todo=[k for k in keys if k not in done]
    with cf.ThreadPoolExecutor(threads) as ex:
        for n,(k,v) in enumerate(zip(todo,ex.map(f,todo))):
            done[k]=v
            if n%500==499: keep(name,done); print(name,n+1,'of',len(todo),'refused',sum(refused.values()),flush=True)
    return keep(name,done)
# Projects with many apps in them have one logo for all: the account's picture is as good.
good=sorted({r for r in repos.values() if share[r]<=4})
logos=many(find,good,'repo-logos.json',24)
owners=sorted({v[1:] for v in sites.values() if v[0]=='@'}|{r.split('/')[0] for r in repos.values()})
faces=many(lambda o:sharp(picture(f'https://github.com/{o}.png?size=256')),owners,'faces.json',24)
keep('github.json',{i:[*logos.get(r,[0,'']),r.split('/')[0] if faces.get(r.split('/')[0]) else ''] for i,r in repos.items()})
print('projects',len(good),'with a logo',sum(v[0]>0 for v in logos.values()),'accounts',len(owners),'with a picture',sum(v>0 for v in faces.values()))

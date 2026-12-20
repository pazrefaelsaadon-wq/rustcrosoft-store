# Rebuilds data/store-logos.tsv: the logo address and background colour of the Microsoft
# Store apps in the app's own list (open the app once first). Run from the project folder.
import json,os,re,urllib.request,concurrent.futures as cf
ids=sorted({l.rstrip('\n').split('\t')[1] for l in open(os.path.expandvars(r'%LOCALAPPDATA%\Rustcrosoft Store\store.tsv'),encoding='utf-8') if '\t' in l})
def get(i):
    for _ in range(3):
        try:
            p=json.load(urllib.request.urlopen(f'https://storeedgefd.dsx.mp.microsoft.com/v9.0/products/{i}?market=US&locale=en-us&deviceFamily=Windows.Desktop',timeout=20))['Payload']
            im=[x for x in p.get('Images',[]) if x['ImageType'].lower() in('logo','tile') and x.get('Width')==x.get('Height') and x.get('Url')]
            lo=sorted([x for x in im if x['ImageType'].lower()=='logo' and x['Width']>=150],key=lambda x:x['Width'])
            ti=sorted([x for x in im if x['Width']>=150],key=lambda x:x['Width'])
            b=(lo or ti or sorted(im,key=lambda x:-x['Width']) or [None])[0]
            if not b: return i,None
            return i,(re.sub('^https?://','',b['Url']),(b.get('BackgroundColor') or '').lstrip('#').lower(),b['ImageType'],b['Width'],b['Url'].split('/image/')[0])
        except Exception as e: err=e
    return i,None
with cf.ThreadPoolExecutor(12) as ex: r=dict(ex.map(get,ids))
ok={i:v for i,v in r.items() if v}
print(len(ids),'apps,',len(ok),'with a logo')
hexs=lambda c:c if len(c)==6 and all(x in'0123456789abcdef' for x in c) else '-'
open('data/store-logos.tsv','w',encoding='utf-8',newline='\n').write(''.join(f'{i.lower()}\t{v[0]}\t{hexs(v[1])}\n' for i,v in sorted(ok.items(),key=lambda x:x[0].lower())))

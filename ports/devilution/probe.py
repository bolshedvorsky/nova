import json, subprocess, re, collections, shlex, os, concurrent.futures as cf
root=os.getcwd(); L='/opt/homebrew/opt/llvm'
res=subprocess.check_output([L+'/bin/clang','-print-resource-dir'],text=True).strip()
db=json.load(open('build/devilution/host/compile_commands.json'))
src=[e for e in db if '/ports/devilution/src/Source/' in e['file']]
# a minimal libc++ configuration: no threads, locale, filesystem
base=open(L+'/include/c++/v1/__config_site').read()
for k,v in (('_LIBCPP_HAS_THREADS',0),('_LIBCPP_HAS_MONOTONIC_CLOCK',0),('_LIBCPP_HAS_FILESYSTEM',0),('_LIBCPP_HAS_LOCALIZATION',0),('_LIBCPP_HAS_WIDE_CHARACTERS',1),('_LIBCPP_HAS_RANDOM_DEVICE',0),('_LIBCPP_HAS_TIME_ZONE_DATABASE',0),('_LIBCPP_HAS_TERMINAL',0),('_LIBCPP_HAS_THREAD_API_PTHREAD',0),('_LIBCPP_HAS_VENDOR_AVAILABILITY_ANNOTATIONS',0)):
    base=re.sub(r'(#define %s )\S+'%k, r'\g<1>%d'%v, base)
open('build/devilution/probe/cfg/__config_site','w').write(base)
def run(e):
    a=shlex.split(e['command'])
    keep=[x for i,x in enumerate(a) if x.startswith('-D') or x.startswith('-I')]
    keep+=['-I'+a[i+1] for i,x in enumerate(a) if x=='-isystem' and 'MacOSX' not in a[i+1]]
    cmd=[L+'/bin/clang++','--target=aarch64-unknown-windows-msvc','-std=c++20','-fsyntax-only','-ffreestanding','-fshort-wchar','-fno-rtti',
         '-nostdinc','-nostdinc++','-U_WIN32','-U_MSC_VER','-ferror-limit=0','-w',
         '-isystem','build/devilution/probe/cfg','-isystem',L+'/include/c++/v1','-isystem','ports/devilution/shim','-isystem',res+'/include','-isystem','libs/libc/include','-include','bits/types/mbstate_t.h','-include','new']+keep+[e['file']]
    p=subprocess.run(cmd,cwd=root,capture_output=True,text=True)
    return e['file'].split('/Source/')[1],p.returncode,p.stderr
out=list(cf.ThreadPoolExecutor(10).map(run,src))
print('files',len(out),'compile',sum(r==0 for _,r,_ in out))
c=collections.Counter(); ex={}
for f,r,err in out:
    seen=set()
    for line in err.splitlines():
        m=re.search(r'(?:fatal )?error: (.*)',line)
        if m:
            k=m.group(1)[:130]
            if k not in seen: c[k]+=1; seen.add(k); ex.setdefault(k,line.split(': ')[0])
for k,n in c.most_common(30): print(n,k,'\n     e.g.',ex[k].replace(root+'/','')[-110:])

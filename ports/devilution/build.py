#!/usr/bin/env python3
"""Compile DevilutionX for Nova: its libraries into build/devilution/nova/libdeps.a, then the game, devilutionx.efi.

The file list and per-file defines/include paths come from the Mac reference build (host.sh); the compiler, C and C++
libraries and SDL headers are Nova's. Needs fetch.sh, host.sh, `make libc`, ports/libcxx/build.sh, ports/sdl2/build.sh.
"""
import concurrent.futures as cf, glob, json, os, shlex, shutil, subprocess, sys

os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..'))
ROOT = os.getcwd()
LL = '/opt/homebrew/opt/llvm/bin'
D = 'ports/devilution'
O = 'build/devilution/nova'
RES = subprocess.check_output([LL + '/clang', '-print-resource-dir'], text=True).strip() + '/include'
CXX = subprocess.check_output(['bash', 'ports/libcxx/build.sh', 'flags'], text=True).split()
C = ['--target=aarch64-unknown-windows-msvc', '-O2', '-ffreestanding', '-fshort-wchar', '-mno-red-zone', '-fno-stack-protector',
     '-fno-math-errno', '-nostdinc', '-isystem', RES, '-isystem', 'libs/libc/include', '-U_WIN32', '-U_WIN64', '-U_MSC_VER']
INCLUDES = ['-Ibuild/sdl2/include', f'-I{D}/deps/zlib', f'-I{D}/deps/libpng', f'-I{O}/include']

shutil.rmtree(O, ignore_errors=True)
os.makedirs(O + '/obj'); os.makedirs(O + '/include')
shutil.copy(D + '/deps/libpng/scripts/pnglibconf.h.prebuilt', O + '/include/pnglibconf.h')
os.makedirs(O + '/include/SDL2')                         # some sources include <SDL2/SDL.h>
for h in glob.glob('build/sdl2/include/*.h'): shutil.copy(h, O + '/include/SDL2/')

def flags_of(entry):
    """-D and -I from the Mac command, without the Mac's SDK, system libraries and own SDL."""
    a, keep = shlex.split(entry['command']), []
    for i, x in enumerate(a):
        inc = a[i + 1] if x == '-isystem' else x[2:] if x.startswith('-I') else None
        if x.startswith('-D') and not x.startswith(('-DDARWIN_', '-DUSE_COREFOUNDATION', '-DFMT_CONSTEVAL')): keep.append(x)
        elif inc and inc.startswith(ROOT) and 'sdl2-' not in inc: keep.append('-I' + inc)
    return keep

db = json.load(open(D + '/host/compile_commands.json'))
jobs = []
for e in db:
    f = e['file']
    if ('/_deps/' in f or '/3rdParty/' in f) and '/sdl2-src/' not in f and not f.endswith('/libfmt-src/src/os.cc'):
        jobs.append((f, flags_of(e)))
jobs += [(f, []) for f in sorted(glob.glob(D + '/deps/zlib/*.c')) if not os.path.basename(f).startswith('gz')]   # no gzip files
jobs += [(f, ['-DPNG_ARM_NEON_OPT=0']) for f in sorted(glob.glob(D + '/deps/libpng/png*.c')) if not f.endswith('pngtest.c')]

def run(job):
    f, extra = job
    cpp = f.endswith(('.cpp', '.cc'))
    base = [LL + '/clang++'] + CXX + ['-U_WIN64', '-DFMT_EXCEPTIONS=0', '-DFMT_CONSTEVAL=', "-DFMT_STATIC_THOUSANDS_SEPARATOR=','"] if cpp else [LL + '/clang'] + C
    obj = O + '/obj/' + os.path.relpath(f, D).replace('/', '_').replace('..', 'x') + '.obj'
    p = subprocess.run(base + INCLUDES + extra + ['-w', '-c', f, '-o', obj], capture_output=True, text=True)
    return f, p.returncode, p.stderr

results = list(cf.ThreadPoolExecutor(10).map(run, jobs))
bad = [(f, err) for f, r, err in results if r]
print(f'libraries: {len(results) - len(bad)} of {len(results)} files compile')
for f, err in bad:
    print('  FAIL', os.path.relpath(f, D))
    for line in [l for l in err.splitlines() if 'error' in l][:3]: print('      ', line.split('nova/')[-1][:160])
if bad: sys.exit(1)
subprocess.check_call([LL + '/llvm-ar', 'rcs', O + '/libdeps.a'] + glob.glob(O + '/obj/*.obj'))

# the libraries' test program
test = O + '/libtest.o'
subprocess.check_call([LL + '/clang++'] + CXX + ['-DFMT_EXCEPTIONS=0', "-DFMT_STATIC_THOUSANDS_SEPARATOR=','"] + INCLUDES +
                      ['-I' + D + '/host/_deps/libfmt-src/include', '-I' + D + '/host/_deps/libmpq-src', '-I' + D + '/src/3rdParty/libmpq',
                       '-I' + D + '/host/_deps/bzip2-src', '-Wno-unused-command-line-argument', '-c', D + '/test/libtest.cpp', '-o', test])
subprocess.check_call(['lld-link', '/subsystem:efi_application', '/entry:efi_main', '/nodefaultlib', '/base:0', '/filealign:512',
                       f'/out:{O}/libtest.efi', test, O + '/libdeps.a', 'build/sdl2/libSDL2.a', 'build/libcxx/libcxx.a', 'build/libc/libc.a'])
print(f'built {O}/libdeps.a and {O}/libtest.efi')

# the game: Nova takes the POSIX branches of its platform code
GAME = ['-D_POSIX_C_SOURCE=200809L', '-DDVL_NO_FILESYSTEM', '-Dthread_local=', '-include', 'new', '-include', 'cstdlib', '-DFMT_EXCEPTIONS=0', "-DFMT_STATIC_THOUSANDS_SEPARATOR=','",
        '-DFMT_CONSTEVAL=', '-w']
os.makedirs(O + '/game')

def game(e):
    f = e['file']
    obj = O + '/game/' + os.path.relpath(f, D + '/src/Source').replace('/', '_') + '.obj'
    p = subprocess.run([LL + '/clang++'] + CXX + ['-U_WIN64'] + GAME + INCLUDES + flags_of(e) + ['-c', f, '-o', obj], capture_output=True, text=True)
    return f, p.returncode, p.stderr

res = list(cf.ThreadPoolExecutor(10).map(game, [e for e in db if '/src/Source/' in e['file']]))
bad = [(f, err) for f, r, err in res if r]
print(f'game: {len(res) - len(bad)} of {len(res)} files compile')
for f, err in bad:
    print('  FAIL', f.split('Source/')[1])
    for line in [l for l in err.splitlines() if 'error' in l][:3]: print('      ', line.split('nova/')[-1][:180])
if bad: sys.exit(1)
link = subprocess.run(['lld-link', '/subsystem:efi_application', '/entry:efi_main', '/nodefaultlib', '/base:0', '/filealign:512', '/errorlimit:0',
                       f'/out:{O}/devilutionx.efi'] + glob.glob(O + '/game/*.obj') +
                      [O + '/libdeps.a', 'build/sdl2/libSDL2.a', 'build/libcxx/libcxx.a', 'build/libc/libc.a'], capture_output=True, text=True)
if link.returncode:
    missing = sorted({l.split('undefined symbol: ')[1] for l in link.stderr.splitlines() if 'undefined symbol: ' in l})
    print(f'link: {len(missing)} undefined symbols')
    for m in missing: print('  ', m[:150])
    other = [l for l in link.stderr.splitlines() if 'error' in l and 'undefined symbol' not in l]
    print('\n'.join(other[:10]))
    sys.exit(1)
print(f'built {O}/devilutionx.efi ({os.path.getsize(O + "/devilutionx.efi") // 1024} KB)')

#!/usr/bin/env python3
# Fill in libc++'s __config_site template (what its own CMake build would do) for Nova.
import re, sys, shutil
src, out = sys.argv[1], sys.argv[2]
on = {'_LIBCPP_HAS_WIDE_CHARACTERS', '_LIBCPP_HAS_UNICODE'}            # every other _HAS_ / switch is off
values = {'_LIBCPP_ABI_VERSION': '1', '_LIBCPP_ABI_NAMESPACE': '__1', '_LIBCPP_HARDENING_MODE_DEFAULT': '2',
          '_LIBCPP_ASSERTION_SEMANTIC_DEFAULT': '2'}
flags = {'_LIBCPP_NO_VCRUNTIME', '_LIBCPP_DISABLE_VISIBILITY_ANNOTATIONS', '_LIBCPP_PSTL_BACKEND_SERIAL'}
def fill(m):
    kind, name = m.group(1), m.group(2)
    if kind == '01': return '#define %s %d' % (name, name in on)
    if name in values: return '#define %s %s' % (name, values[name])
    if name in flags: return '#define %s' % name
    return '/* #undef %s */' % name
text = open(src + '/include/__config_site.in').read()
text = re.sub(r'#cmakedefine(01)? (\w+)[^\n]*', fill, text)
text = re.sub(r'^@\w+@\n', '', text, flags=re.M)
open(out + '/__config_site', 'w').write(text)
shutil.copy(src + '/vendor/llvm/default_assertion_handler.in', out + '/__assertion_handler')

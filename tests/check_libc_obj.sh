#!/bin/bash
# Static check of the target objects (build/libc/*.o): a library function must never call itself unless that is
# intended (listed below). This catches the compiler lowering e.g. __builtin_sqrt inside sqrt() to a call to sqrt(),
# which only shows on the real target (the host build does not do that) and hangs the program.
# Usage: check_libc_obj.sh <objdump> <objdir>
OBJDUMP=${1:-/opt/homebrew/opt/llvm/bin/llvm-objdump}
DIR=${2:-build/libc}
# Intended recursion: intro (sort.c quicksort), fm (path.c fnmatch backtracking after '*'), strftime / strptime
# (timeconv.c: composite specifiers such as %c, %D, %T, %F are expanded by calling the function on a sub-format).
ALLOWED=" intro fm strftime strptime "
bad=0
for o in "$DIR"/*.o; do
  while read -r fn target; do
    fn=${fn#<}; fn=${fn%>:}
    [ "$fn" = "$target" ] || continue
    case "$ALLOWED" in *" $fn "*) continue ;; esac
    echo "libc object check: $o: function '$fn' calls itself"; bad=1
  done < <("$OBJDUMP" -dr --no-show-raw-insn "$o" | awk '/^[0-9a-f]+ <.*>:/{fn=$2} /IMAGE_REL_ARM64_BRANCH26/{print fn, $NF}')
done
[ $bad = 0 ] && echo "libc object check: no unintended self-calls"
exit $bad

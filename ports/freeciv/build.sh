#!/bin/bash
# Build the spike's headless harness (Freeciv server + AI + a test client in one program).
#   ./build.sh host   -> build/freeciv/host/harness   (runs on the Mac)
#   ./build.sh nova   -> build/freeciv/nova/fcspike.efi (needs `make libc`)
# Run ./fetch.sh first. The Freeciv source is not modified.
set -euo pipefail
cd "$(dirname "$0")/../.."
T=${1:-host}
P=ports/freeciv/port
S=ports/freeciv/src
O=build/freeciv/$T
rm -rf "$O"; mkdir -p "$O/server" "$O/client" "$O/port"
COMMON="-I$P -I$S/common -I$S/server -I$S/ai -I$S -O2 -w"
case $T in
  host) H=/opt/homebrew/opt/llvm/bin/clang; CC="$H -std=gnu89"; PORTCC="$H"; NM=nm ;;
  nova) LL=/opt/homebrew/opt/llvm/bin; C=$LL/clang
        TGT="$C --target=aarch64-unknown-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -fshort-wchar -mno-red-zone -nostdinc
             -isystem $($C -print-resource-dir)/include -Iports/freeciv/shim -Ilibs/libc/include -U_WIN32 -U_MSC_VER"
        CC="$TGT -std=gnu89"; PORTCC="$TGT -std=gnu11"; NM=$LL/llvm-nm ;;
  *) echo "usage: $0 host|nova" >&2; exit 2 ;;
esac
# server side: common, server, ai
for f in $S/common/*.c $S/server/*.c $S/ai/*.c; do
  extra=""; [ "$(basename "$f")" = civserver.c ] && extra="-Dmain=civserver_main"
  $CC $COMMON -include $P/fcwrap.h $extra -c "$f" -o "$O/server/$(basename "${f%.c}").o"
done
# client side: its own copy of common/, every global renamed cl_*, because client and server each keep a world
for f in $S/common/*.c; do $CC $COMMON -include $P/fcwrap.h -c "$f" -o "$O/client/$(basename "${f%.c}").o"; done
# (Mach-O prefixes C symbols with "_", COFF on arm64 does not)
strip='s/^//'; [ $T = host ] && strip='s/^_//'
$NM "$O"/client/*.o | awk '$2 ~ /^[TDBSCR]$/ {print $3}' | sed "$strip" | grep -E '^[A-Za-z_][A-Za-z0-9_]*$' | grep -vE '^(__|l_|ltmp)' |
  sort -u | sed 's/.*/#define & cl_&/' > "$O/rename.h"
for f in $S/common/*.c; do $CC $COMMON -include $P/fcwrap.h -include "$O/rename.h" -c "$f" -o "$O/client/$(basename "${f%.c}").o"; done
$PORTCC $COMMON -include $P/fcwrap.h -include "$O/rename.h" -c $P/harness.c -o "$O/port/harness.o"
$PORTCC $COMMON -c $P/server_side.c -o "$O/port/server_side.o"
$PORTCC $COMMON -c $P/fcnet.c -o "$O/port/fcnet.o"
$PORTCC $COMMON -c $P/fcswitch.c -o "$O/port/fcswitch.o"
echo "client copy: $(wc -l < "$O/rename.h" | tr -d ' ') symbols renamed"
if [ $T = host ]; then
  clang -o "$O/harness" "$O"/server/*.o "$O"/client/*.o "$O"/port/*.o -lm
  echo "built $O/harness"
else
  lld-link /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512 /out:"$O/fcspike.efi" \
    "$O"/server/*.o "$O"/client/*.o "$O"/port/*.o build/libc/libc.a
  echo "built $O/fcspike.efi"
fi

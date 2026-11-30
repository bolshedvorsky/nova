CLANG ?= /opt/homebrew/opt/llvm/bin/clang
LLD   ?= lld-link

BUILD := build
EFI   := $(BUILD)/BOOTAA64.EFI

CFLAGS := --target=aarch64-unknown-windows-msvc -ffreestanding -fno-stack-protector \
          -fshort-wchar -mno-red-zone -Wall -Wextra -Wno-missing-field-initializers -O2 -std=c11 $(EXTRA)
LDFLAGS := /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512

# Sources live in src/<system>/ ; every directory is an include path, every .c is built automatically.
SRCS := $(wildcard src/*/*.c)
HDRS := $(wildcard src/*/*.h)
OBJS := $(patsubst src/%.c,$(BUILD)/%.o,$(SRCS))
INC  := $(addprefix -I,$(wildcard src/*))

# Sample native programs (examples/*.c): UEFI apps linked with libs/libc, copied to /apps on the disk
EXAMPLES := $(patsubst examples/%.c,$(BUILD)/examples/%.efi,$(wildcard examples/*.c))

.PHONY: all disk run clean test quine
all: $(EFI) $(EXAMPLES)

# Version stamp: VERSION (base) + the number of prompts logged in docs/PROMPTS.md + the git commit. Regenerated on every
# build, but the file only changes (and so only rebuilds the files that print it) when a value changes.
GEN := $(BUILD)/gen
.PHONY: FORCE
FORCE:
$(GEN)/version.h: FORCE
	@mkdir -p $(GEN)
	@P=$$(grep -cE '^\| [0-9]+ \|' docs/PROMPTS.md); \
	 G=$$(git rev-parse --short HEAD 2>/dev/null || echo nogit); git diff --quiet 2>/dev/null || G="$$G+"; \
	 printf '#define NOVA_VERSION "%s.%s"\n#define NOVA_PROMPTS %s\n#define NOVA_GIT "%s"\n' "$$(cat VERSION)" "$$P" "$$P" "$$G" > $(GEN)/version.h.new; \
	 cmp -s $(GEN)/version.h.new $@ || cp $(GEN)/version.h.new $@
$(BUILD)/kernel/kernel.o $(BUILD)/shell/dos.o: $(GEN)/version.h

$(BUILD)/%.o: src/%.c $(HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(CFLAGS) $(INC) -I$(GEN) -c $< -o $@

$(EFI): $(OBJS)
	$(LLD) $(LDFLAGS) /out:$@ $(OBJS)

HOSTCC := clang -O1 -Wno-missing-field-initializers $(INC) -Iapps/cc -Itests/hostver
test:
	@mkdir -p $(BUILD)
	$(HOSTCC) -o $(BUILD)/hosttest tests/host_test.c apps/cc/cc.c
	@for t in a b c d e; do $(BUILD)/hosttest tests/cases/$$t.c | diff - tests/cases/$$t.expected || exit 1; done; echo "compiler: OK"
	$(HOSTCC) -o $(BUILD)/hostdos tests/host_dos.c src/shell/dos.c src/fs/fs.c src/kernel/cmd.c src/kernel/klog.c src/apps/exec.c apps/cc/cc.c
	$(BUILD)/hostdos tests/cases/dos.in | diff - tests/cases/dos.expected && echo "dos layer: OK"
	$(BUILD)/hostdos --services
	$(HOSTCC) -o $(BUILD)/hostdisk tests/host_disk.c src/kernel/disk.c src/fs/fs.c src/kernel/klog.c
	$(BUILD)/hostdisk

	$(HOSTCC) -o $(BUILD)/hostdisplay tests/host_display.c src/kernel/display.c src/fs/fs.c src/kernel/cmd.c src/kernel/klog.c
	$(BUILD)/hostdisplay | diff - tests/cases/display.expected && echo "display (mode command): OK"
	$(HOSTCC) -o $(BUILD)/hostklog tests/host_klog.c
	$(BUILD)/hostklog
	clang -O1 -Wall -Wextra -idirafter libs/libc/include -Ilibs/libc/src -o $(BUILD)/hostlibclog tests/host_libclog.c libs/libc/src/log.c
	$(BUILD)/hostlibclog
	$(HOSTCC) -o $(BUILD)/hostlog tests/host_log.c src/kernel/klog.c src/kernel/logfile.c src/kernel/logcmd.c src/kernel/disk.c src/fs/fs.c src/kernel/cmd.c
	$(BUILD)/hostlog | diff - tests/cases/log.expected && echo "log command + /nova.log sink (rotation, batching, failures): OK"
# Everything the Nova disk can hold: kernel, examples, Doom, the Quine compiler, Realms (make fetch-doom.sh once).
# Typical use:   make everything && make run
.PHONY: everything
everything: all doom quine realms winmine rust

disk: $(EFI) $(EXAMPLES)
	./scripts/make-disk.sh

run: disk
	./scripts/run-vbox.sh

clean:
	rm -rf $(BUILD)

# ---- C library (libs/libc) --------------------------------------------------------------------------------------
# A static archive for native programs: `make libc`. Programs provide `int main(int, char **)`; the library's crt0
# provides efi_main. Link:  $(LLD) $(LDFLAGS) /out:prog.efi prog.o build/libc/libc.a   (only needed objects are pulled in)
LLVM_AR   ?= /opt/homebrew/opt/llvm/bin/llvm-ar
LIBC_RES  := $(shell $(CLANG) -print-resource-dir 2>/dev/null)/include
LIBC_INC  := libs/libc/include
LIBC_CFLAGS := --target=aarch64-unknown-windows-msvc -ffreestanding -fno-math-errno -fno-stack-protector -fno-builtin -fshort-wchar -mno-red-zone \
               -nostdinc -isystem $(LIBC_RES) -I$(LIBC_INC) -U_WIN32 -U_MSC_VER -Wall -Wextra -O2 -std=c11
LIBC_SRCS := $(wildcard libs/libc/src/*.c)
LIBC_OBJS := $(patsubst libs/libc/src/%.c,$(BUILD)/libc/%.o,$(LIBC_SRCS))
LIBC_HDRS := $(wildcard libs/libc/include/*.h libs/libc/include/*/*.h libs/libc/src/*.h)
LIBC      := $(BUILD)/libc/libc.a

.PHONY: libc
libc: $(LIBC)

$(BUILD)/libc/%.o: libs/libc/src/%.c $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) -c $< -o $@

$(LIBC): $(LIBC_OBJS)
	@rm -f $@
	$(LLVM_AR) rcs $@ $(LIBC_OBJS)

# examples/*.c: compiled against the library headers and linked with it
$(BUILD)/examples/%.o: examples/%.c $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) -c $< -o $@

$(BUILD)/examples/%.efi: $(BUILD)/examples/%.o $(LIBC)
	$(LLD) $(LDFLAGS) /out:$@ $< $(LIBC)

# Host unit tests: the library's pure parts (strings, printf, math, fd table + pipes, paths, directories, glob, getopt,
# time conversion, environment, setjmp, ...) are compiled natively. tests/libc_rename.h gives every public name a nova_
# prefix (the list is generated from the modules' own symbols, see rename_gen.h) so they can be compared with the host's
# C library; the file system under the fd layer is a fake in-memory backend (tests/host_posix.c).
HOST_LIBC_MODS := string ctype strconv sort printf scanf math errno path fd dir env timeconv getopt setjmp
HOST_LIBC_OBJS := $(patsubst %,$(BUILD)/hostlibc/%.o,$(HOST_LIBC_MODS))
HOST_LIBC_RAW  := $(patsubst %,$(BUILD)/hostlibc/raw/%.o,$(HOST_LIBC_MODS))
HOST_CFLAGS    := -O1 -g -Wall -Wextra -ffreestanding -fno-builtin -nostdinc -isystem $(LIBC_RES) -I$(LIBC_INC) -Ilibs/libc/src
.PHONY: test-libc
test: test-libc
test-libc: $(BUILD)/hostlibc/host_libc $(LIBC)
	$(BUILD)/hostlibc/host_libc
	tests/check_libc_obj.sh $(dir $(CLANG))llvm-objdump $(BUILD)/libc

$(BUILD)/hostlibc/raw/%.o: libs/libc/src/%.c $(LIBC_HDRS)
	@mkdir -p $(@D)
	clang $(HOST_CFLAGS) -c $< -o $@
$(BUILD)/hostlibc/rename_gen.h: $(HOST_LIBC_RAW)
	@nm -gU $(HOST_LIBC_RAW) | awk '$$2 ~ /^[TDBSC]$$/ { n = substr($$3, 2); if (n !~ /^__/ && n !~ /^nova_/ && n != "main") print "#define " n " nova_" n }' | sort -u > $@
$(BUILD)/hostlibc/%.o: libs/libc/src/%.c $(LIBC_HDRS) tests/libc_rename.h $(BUILD)/hostlibc/rename_gen.h
	@mkdir -p $(@D)
	clang $(HOST_CFLAGS) -I$(BUILD)/hostlibc -include tests/libc_rename.h -c $< -o $@
$(BUILD)/hostlibc/host_posix.o: tests/host_posix.c tests/libc_rename.h $(BUILD)/hostlibc/rename_gen.h $(LIBC_HDRS)
	clang $(HOST_CFLAGS) -I$(BUILD)/hostlibc -include tests/libc_rename.h -c $< -o $@
$(BUILD)/hostlibc/host_libc: tests/host_libc.c tests/host_libc_posix.inc tests/libc_nova.h $(HOST_LIBC_OBJS) $(BUILD)/hostlibc/host_posix.o
	bash tests/check_symbols.sh $(HOST_LIBC_OBJS) $(BUILD)/hostlibc/host_posix.o
	clang -O1 -g -Wall -Wno-format -Wno-format-security -Wno-deprecated-declarations -o $@ tests/host_libc.c $(HOST_LIBC_OBJS) $(BUILD)/hostlibc/host_posix.o -lm

# ---- libs/tui + the text-mode applications (apps/): edit, nano, nc, cc, run -----------------------------------------------------
# libs/tui is the screen/keyboard layer on the UEFI text protocols (build/tui/tui.a). Each application is its own program
# linked with libc.a + tui.a and copied to /apps on the disk: build/apps/edit.efi, nano.efi (the same editor with another
# default key style: two tiny mains around apps/edit/edit.c), nc.efi, and cc.efi / run.efi (the MiniC compiler and
# runner: two tiny mains around apps/cc/ccmain.c + the compiler core apps/cc/cc.c).
TUI       := $(BUILD)/tui/tui.a
TUI_HDRS  := $(wildcard libs/tui/*.h)
APP_INC   := -Ilibs/tui -Iapps/edit -Iapps/nc -Iapps/cc -Iapps/logview -Ilibs/logmodel
APP_HDRS  := $(wildcard apps/*/*.h)
APP_EFIS  := $(BUILD)/apps/edit.efi $(BUILD)/apps/nano.efi $(BUILD)/apps/nc.efi $(BUILD)/apps/cc.efi $(BUILD)/apps/run.efi $(BUILD)/apps/logview.efi

.PHONY: tui apps
tui: $(TUI)
apps: $(APP_EFIS)
all: $(APP_EFIS)
disk: $(APP_EFIS)

$(BUILD)/tui/tui.o: libs/tui/tui.c $(TUI_HDRS) $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) -Ilibs/tui -c $< -o $@
$(TUI): $(BUILD)/tui/tui.o
	@rm -f $@
	$(LLVM_AR) rcs $@ $<

$(BUILD)/apps/%.o: apps/%.c $(APP_HDRS) $(TUI_HDRS) $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) $(APP_INC) -c $< -o $@

$(BUILD)/apps/edit.efi: $(BUILD)/apps/edit/main_edit.o $(BUILD)/apps/edit/edit.o $(TUI) $(LIBC)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/apps/nano.efi: $(BUILD)/apps/edit/main_nano.o $(BUILD)/apps/edit/edit.o $(TUI) $(LIBC)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/apps/nc.efi: $(BUILD)/apps/nc/main.o $(BUILD)/apps/nc/nc.o $(TUI) $(LIBC)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/logmodel/logmodel.o: libs/logmodel/logmodel.c libs/logmodel/logmodel.h $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) -c $< -o $@
$(BUILD)/apps/logview.efi: $(BUILD)/apps/logview/main.o $(BUILD)/apps/logview/logview.o $(BUILD)/logmodel/logmodel.o $(TUI) $(LIBC)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/apps/cc.efi: $(BUILD)/apps/cc/main_cc.o $(BUILD)/apps/cc/ccmain.o $(BUILD)/apps/cc/cc.o $(TUI) $(LIBC)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/apps/run.efi: $(BUILD)/apps/cc/main_run.o $(BUILD)/apps/cc/ccmain.o $(BUILD)/apps/cc/cc.o $(TUI) $(LIBC)
	$(LLD) $(LDFLAGS) /out:$@ $^

# Host tests of the applications: the very same sources are built natively against tests/host_tui.c (fake screen, scripted
# keys) and run on REAL files in temp directories, so the POSIX paths go through the host's libc.
#   hostedit: the editor; hostnc: the file manager (nc.c with rename() replaced by a harness function so that a firmware
#   which cannot rename directories can be simulated: hostnc_nodir).
HOSTAPP := clang -O1 -g -Wall -Wextra -Wno-missing-field-initializers $(APP_INC) -Itests -idirafter libs/libc/include
.PHONY: test-apps
test: test-apps
test-apps:
	@mkdir -p $(BUILD)/hostapps
	$(HOSTAPP) -o $(BUILD)/hostedit tests/host_edit.c tests/host_tui.c apps/edit/edit.c
	@bash tests/run_edit_tests.sh | diff - tests/cases/edit.expected && echo "editor (edit, nano; real files): OK"
	@bash tests/run_edit_posix_tests.sh main | diff - tests/cases/edit_posix.expected && echo "editor (new files, save as, long and large files): OK"
	$(HOSTAPP) -Drename=host_rename -c apps/nc/nc.c -o $(BUILD)/hostapps/nc.o
	$(HOSTAPP) -c tests/host_nc.c -o $(BUILD)/hostapps/host_nc.o
	$(HOSTAPP) -DNO_DIR_RENAME -c tests/host_nc.c -o $(BUILD)/hostapps/host_nc_nodir.o
	$(HOSTAPP) -c tests/host_tui.c -o $(BUILD)/hostapps/host_tui.o
	$(HOSTAPP) -o $(BUILD)/hostnc $(BUILD)/hostapps/host_nc.o $(BUILD)/hostapps/host_tui.o $(BUILD)/hostapps/nc.o
	$(HOSTAPP) -o $(BUILD)/hostnc_nodir $(BUILD)/hostapps/host_nc_nodir.o $(BUILD)/hostapps/host_tui.o $(BUILD)/hostapps/nc.o
	@bash tests/run_nc_tests.sh main | diff - tests/cases/nc.expected && echo "nc (panels, copy/move/delete trees through POSIX calls; real files): OK"
	$(HOSTAPP) -o $(BUILD)/hostcc tests/host_cc.c tests/host_tui.c apps/cc/ccmain.c apps/cc/cc.c
	@bash tests/run_cc_tests.sh | diff - tests/cases/cc.expected && echo "cc, run (real files, exit status, errors, keyboard input; compiler cases a-e): OK"
	$(HOSTAPP) -Dusleep=host_usleep -c apps/logview/logview.c -o $(BUILD)/hostapps/logview.o
	$(HOSTAPP) -o $(BUILD)/hostlogview tests/host_logview.c tests/host_tui.c $(BUILD)/hostapps/logview.o libs/logmodel/logmodel.c
	@bash tests/run_logview_tests.sh | diff - tests/cases/logview.expected && echo "logview (scroll, follow, level/facility filters, search, clear): OK"
	@bash tests/run_applog_tests.sh | diff - tests/cases/applog.expected && echo "applications write to the kernel log (cc, run, edit, nc): OK"
	@T=$$(mktemp -d /tmp/novacase.XXXXXX); touch $$T/Aa; \
	 if [ -e $$T/aa ]; then rm -rf $$T; \
	   bash tests/run_edit_posix_tests.sh case | diff - tests/cases/edit_case.expected && echo "editor (case-insensitive names): OK" && \
	   bash tests/run_nc_tests.sh case | diff - tests/cases/nc_case.expected && echo "nc (case-insensitive names): OK"; \
	 else rm -rf $$T; echo "case-insensitive name tests: SKIPPED (this host file system is case-sensitive)"; fi

# ---- Doom (optional): `scripts/fetch-doom.sh` once, then `make doom` -------------------------------------------
DG        := third_party/doomgeneric/doomgeneric
DOOM_SRCS := dummy am_map doomdef doomstat dstrings d_event d_items d_iwad d_loop d_main d_mode d_net f_finale f_wipe g_game hu_lib hu_stuff info i_cdmus i_endoom i_joystick i_scale i_sound i_system i_timer memio m_argv m_bbox m_cheat m_config m_controls m_fixed m_menu m_misc m_random p_ceilng p_doors p_enemy p_floor p_inter p_lights p_map p_maputl p_mobj p_plats p_pspr p_saveg p_setup p_sight p_spec p_switch p_telept p_tick p_user r_bsp r_data r_draw r_main r_plane r_segs r_sky r_things sha1 sounds statdump st_lib st_stuff s_sound tables v_video wi_stuff w_checksum w_file w_main w_wad z_zone w_file_stdc i_input i_video doomgeneric mus2mid
DOOM_OBJS := $(addprefix $(BUILD)/doom/,$(addsuffix .o,$(DOOM_SRCS))) $(BUILD)/doom/doomgeneric_uefi.o
RESDIR    := $(shell $(CLANG) -print-resource-dir 2>/dev/null)/include
DOOM_CFLAGS := --target=aarch64-unknown-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -nostdinc -isystem $(RESDIR) \
               -Iports/doom -I$(DG) -Ilibs/libc/include -U_WIN32 -U_MSC_VER -O2 -w

.PHONY: doom
doom: $(BUILD)/doom/doom.efi

$(BUILD)/doom/%.o: $(DG)/%.c
	@mkdir -p $(@D)
	$(CLANG) $(DOOM_CFLAGS) -c $< -o $@
$(BUILD)/doom/doomgeneric_uefi.o: ports/doom/doomgeneric_uefi.c $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(DOOM_CFLAGS) -c $< -o $@
$(BUILD)/doom/doom.efi: $(DOOM_OBJS) $(LIBC)
	$(LLD) /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512 /out:$@ $(DOOM_OBJS) $(LIBC)

# ---- Quine: our self-hosting C compiler with a native Nova backend (quine/) ------------------------------------
# builds build/quine/qcc (host compiler: `qcc prog.c -o prog.efi`), sample programs hello/fib/... .efi, runs its tests
quine:
	$(MAKE) -C quine B=$(abspath $(BUILD))/quine all efi test

# ---- Nova Realms (games/realms): `make realms` builds build/games/realms.efi, `make test-realms` runs the host tests ----
REALMS_SRCS := games/realms/game.c games/realms/ai.c games/realms/render.c games/realms/app.c games/realms/platform_uefi.c
REALMS_HDRS := $(wildcard games/realms/*.h)
REALMS_CFLAGS := $(filter-out -O2,$(CFLAGS)) -O2 -fno-builtin -Wno-unused-function
REALMS_OBJS := $(patsubst games/realms/%.c,$(BUILD)/games/realms/%.o,$(REALMS_SRCS))

.PHONY: realms test-realms
realms: $(BUILD)/games/realms.efi

$(BUILD)/games/realms/%.o: games/realms/%.c $(REALMS_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(REALMS_CFLAGS) -Ilibs/libc/include -c $< -o $@

$(BUILD)/games/realms.efi: $(REALMS_OBJS)
	$(LLD) $(LDFLAGS) /out:$@ $(REALMS_OBJS)

REALMS_HOST := clang -O1 -g -fsanitize=address,undefined -Wall -Wextra -Wno-unused-function -Wno-missing-field-initializers
test-realms:
	@mkdir -p $(BUILD)/games
	$(REALMS_HOST) -o $(BUILD)/games/test_sim games/realms/test/test_sim.c games/realms/game.c games/realms/ai.c
	$(BUILD)/games/test_sim
	$(REALMS_HOST) -o $(BUILD)/games/test_ui games/realms/test/test_ui.c games/realms/app.c games/realms/render.c games/realms/game.c games/realms/ai.c games/realms/platform_host.c
	$(BUILD)/games/test_ui $(BUILD)/games/shots

# ---- Minesweeper (games/minesweeper): `make winmine` builds build/games/winmine.efi, `make test-winmine` runs the host tests ----
# Linked with libs/libc (not freestanding like Realms) because it keeps its best times in winmine.ini through fopen.
WINMINE_SRCS := games/minesweeper/mine.c games/minesweeper/render.c games/minesweeper/app.c games/minesweeper/platform_uefi.c
WINMINE_HDRS := $(wildcard games/minesweeper/*.h)
WINMINE_OBJS := $(patsubst games/minesweeper/%.c,$(BUILD)/games/winmine/%.o,$(WINMINE_SRCS))

.PHONY: winmine test-winmine
winmine: $(BUILD)/games/winmine.efi
disk: $(BUILD)/games/winmine.efi

$(BUILD)/games/winmine/%.o: games/minesweeper/%.c $(WINMINE_HDRS) $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) -Wno-unused-function -c $< -o $@

$(BUILD)/games/winmine.efi: $(WINMINE_OBJS) $(LIBC)
	$(LLD) $(LDFLAGS) /out:$@ $(WINMINE_OBJS) $(LIBC)

WINMINE_HOST := clang -O1 -g -fsanitize=address,undefined -Wall -Wextra -Wno-unused-function -Wno-missing-field-initializers
test: test-winmine
test-winmine:
	@mkdir -p $(BUILD)/games
	$(WINMINE_HOST) -o $(BUILD)/games/test_mlogic games/minesweeper/test/test_logic.c games/minesweeper/mine.c
	$(BUILD)/games/test_mlogic
	$(WINMINE_HOST) -o $(BUILD)/games/test_mui games/minesweeper/test/test_ui.c games/minesweeper/app.c games/minesweeper/render.c games/minesweeper/mine.c games/minesweeper/platform_host.c
	$(BUILD)/games/test_mui $(BUILD)/games/mshots

# ---- the GUI service and its clients -------------------------------------------------------------------------------
# The window service lives in the kernel (src/gui: wm.c, task.c, gfx.c). The desktop programs are separate EFI programs in
# /apps that talk to it through nova/gui.h: progman (Program Manager), clock, calc, terminal. They draw with the same gfx.c
# (compiled again for the library build) and find the service through libs/gui/guicli.c.
GUICLI    := $(BUILD)/guicli/guicli.a
GUI_INC   := -Isrc/gui -Ilibs/gui -Ilibs/logmodel
GUI_EFIS  := $(BUILD)/apps/progman.efi $(BUILD)/apps/clock.efi $(BUILD)/apps/calc.efi $(BUILD)/apps/terminal.efi $(BUILD)/apps/logwin.efi
.PHONY: guiapps
guiapps: $(GUI_EFIS)
all: $(GUI_EFIS)
disk: $(GUI_EFIS)

$(BUILD)/guicli/gfx.o: src/gui/gfx.c src/gui/gfx.h
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) $(GUI_INC) -c $< -o $@
$(BUILD)/guicli/guicli.o: libs/gui/guicli.c libs/gui/guicli.h $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) $(GUI_INC) -c $< -o $@
$(GUICLI): $(BUILD)/guicli/gfx.o $(BUILD)/guicli/guicli.o
	@rm -f $@
	$(LLVM_AR) rcs $@ $^
$(BUILD)/guiapps/%.o: apps/%.c src/gui/gfx.h libs/gui/guicli.h $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) $(GUI_INC) -c $< -o $@
$(BUILD)/apps/progman.efi: $(BUILD)/guiapps/progman/progman.o $(GUICLI) $(LIBC)
	@mkdir -p $(@D)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/apps/clock.efi: $(BUILD)/guiapps/clock/clock.o $(GUICLI) $(LIBC)
	@mkdir -p $(@D)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/apps/calc.efi: $(BUILD)/guiapps/calc/calc.o $(GUICLI) $(LIBC)
	@mkdir -p $(@D)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/apps/logwin.efi: $(BUILD)/guiapps/logwin/logwin.o $(BUILD)/logmodel/logmodel.o $(GUICLI) $(LIBC)
	@mkdir -p $(@D)
	$(LLD) $(LDFLAGS) /out:$@ $^
$(BUILD)/apps/terminal.efi: $(BUILD)/guiapps/terminal/terminal.o $(GUICLI) $(LIBC)
	@mkdir -p $(@D)
	$(LLD) $(LDFLAGS) /out:$@ $^

# Host tests of the GUI service: the service, the cooperative tasks and the real client programs run natively against a fake
# display with scripted pointer, keys and time (tests/host_gui.c); each client's main() gets a new name. PNG frames go to
# build/gui/. tests/cases/gui_*.in are the scripts, gui_*.expected the expected console output.
HOSTGUI := clang -O1 -g -Wall -Wextra -Wno-missing-field-initializers -DNOVA_HOST_TEST -Itests/hostinc -Ilibs/gui -Ilibs/logmodel -Isrc/gui -Isrc/kernel
HOSTGUI_OBJS := $(BUILD)/guihost/host_gui.o $(BUILD)/guihost/host_gui_clients.o $(BUILD)/guihost/wm.o $(BUILD)/guihost/task.o \
                $(BUILD)/guihost/gfx.o $(BUILD)/guihost/klog.o $(BUILD)/guihost/progman.o $(BUILD)/guihost/clock.o $(BUILD)/guihost/calc.o $(BUILD)/guihost/terminal.o $(BUILD)/guihost/logwin.o $(BUILD)/guihost/logmodel.o
$(BUILD)/guihost/host_gui.o: tests/host_gui.c src/gui/wm.h src/gui/gfx.h
	@mkdir -p $(@D)
	$(HOSTGUI) -c $< -o $@
$(BUILD)/guihost/host_gui_clients.o: tests/host_gui_clients.c src/gui/gfx.h
	@mkdir -p $(@D)
	$(HOSTGUI) -c $< -o $@
$(BUILD)/guihost/wm.o: src/gui/wm.c src/gui/wm.h src/gui/gfx.h src/gui/task.h
	@mkdir -p $(@D)
	$(HOSTGUI) -c $< -o $@
$(BUILD)/guihost/klog.o: src/kernel/klog.c src/kernel/klog.h
	@mkdir -p $(@D)
	$(HOSTGUI) -c $< -o $@
$(BUILD)/guihost/task.o: src/gui/task.c src/gui/task.h
	@mkdir -p $(@D)
	$(HOSTGUI) -c $< -o $@
$(BUILD)/guihost/gfx.o: src/gui/gfx.c src/gui/gfx.h
	@mkdir -p $(@D)
	$(HOSTGUI) -c $< -o $@
$(BUILD)/guihost/progman.o: apps/progman/progman.c src/gui/gfx.h
	@mkdir -p $(@D)
	$(HOSTGUI) -Dmain=progman_main -Dfopen=host_fopen -c $< -o $@
$(BUILD)/guihost/clock.o: apps/clock/clock.c src/gui/gfx.h
	@mkdir -p $(@D)
	$(HOSTGUI) -Dmain=clock_main -c $< -o $@
$(BUILD)/guihost/calc.o: apps/calc/calc.c src/gui/gfx.h
	@mkdir -p $(@D)
	$(HOSTGUI) -Dmain=calc_main -c $< -o $@
$(BUILD)/guihost/logwin.o: apps/logwin/logwin.c src/gui/gfx.h libs/logmodel/logmodel.h
	@mkdir -p $(@D)
	$(HOSTGUI) -Dmain=logwin_main -c $< -o $@
$(BUILD)/guihost/logmodel.o: libs/logmodel/logmodel.c libs/logmodel/logmodel.h
	@mkdir -p $(@D)
	$(HOSTGUI) -c $< -o $@
$(BUILD)/guihost/terminal.o: apps/terminal/terminal.c src/gui/gfx.h
	@mkdir -p $(@D)
	$(HOSTGUI) -Dmain=terminal_main -Dgetcwd=host_getcwd -Dchdir=host_chdir -c $< -o $@
$(BUILD)/guihost/hostgui: $(HOSTGUI_OBJS)
	$(HOSTGUI) -o $@ $^

.PHONY: test-gui
test: test-gui
test-gui: $(BUILD)/guihost/hostgui
	@mkdir -p $(BUILD)/gui
	@for t in look launch win calc clock menu; do $(BUILD)/guihost/hostgui tests/cases/gui_$$t.in $(BUILD)/gui progman | diff - tests/cases/gui_$$t.expected || exit 1; done
	@$(BUILD)/guihost/hostgui tests/cases/gui_ini.in $(BUILD)/gui progman tests/cases/gui_progman.ini | diff - tests/cases/gui_ini.expected || exit 1
	@echo "gui service + Program Manager, Clock, Calculator (desktop, mouse, menus, calculator, clock): OK"
	@$(BUILD)/guihost/hostgui tests/cases/gui_wm.in $(BUILD)/gui testa | diff - tests/cases/gui_wm.expected && echo "gui service (two clients: focus, raise, overlap, drag, resize, close, routing, full screen): OK"
	@$(BUILD)/guihost/hostgui tests/cases/gui_log.in $(BUILD)/gui logwin | diff - tests/cases/gui_log.expected && echo "log console window (scrollback, level/facility filters by keys and mouse, follow, clear): OK"
	@$(BUILD)/guihost/hostgui tests/cases/gui_term.in $(BUILD)/gui terminal | diff - tests/cases/gui_term.expected && echo "terminal (commands, history, scrollback, cd, wrapping): OK"

# ---- Rust (docs/RUST.md): `make rust` builds the cargo workspace in rust/ for aarch64-unknown-uefi ----
# cargo is not on the default PATH: source ~/.cargo/env first. Skipped with a note when Rust is not installed.
RUST_OUT := rust/target/aarch64-unknown-uefi/release
.PHONY: rust
rust:
	@if [ -f "$$HOME/.cargo/env" ]; then . "$$HOME/.cargo/env"; fi; \
	P=$$(grep -cE '^\| [0-9]+ \|' docs/PROMPTS.md); \
	G=$$(git rev-parse --short HEAD 2>/dev/null || echo nogit); git diff --quiet 2>/dev/null || G="$$G+"; \
	if command -v cargo >/dev/null 2>&1; then cd rust && NOVA_VERSION_BASE="$$(cat ../VERSION)" NOVA_PROMPTS=$$P NOVA_GIT="$$G" cargo build --release --target aarch64-unknown-uefi; \
	else echo "rust: cargo not found, skipping (see docs/RUST.md)"; fi

# Host tests of the Rust crates (run on the Mac, not on the UEFI target): the software console, the GUI library and clients, the file API and the
# file manager against real temp directories, including the C nc golden files. Skipped with a note without cargo.
.PHONY: test-rust rust-test
test: test-rust
rust-test: test-rust
test-rust:
	@if [ -f "$$HOME/.cargo/env" ]; then . "$$HOME/.cargo/env"; fi; \
	if command -v cargo >/dev/null 2>&1; then \
	  mkdir -p $(BUILD); \
	  if (cd rust && RUST_TEST_THREADS=1 cargo test -p nova-sys -p nova-fs -p nova-tui -p rnc-core -p redit-core -p rlogview-core -p rcc-core -p rdiag-core -p rsystest-core -p nova-gui -p nova-clients -p realms-core -p winmine-core -p nova-game -p nova-kernel) > $(BUILD)/rust-test.log 2>&1; then \
	    echo "rust ($$(grep -h '^test result: ok' $(BUILD)/rust-test.log | sed 's/.* ok. \([0-9]*\) passed.*/\1/' | paste -sd+ - | bc) tests: nova-sys vs services.h, nova-fs, nova-tui, rnc, redit, rlogview, rcc MiniC goldens, rsystest, nova-gui + desktop clients; nova-kernel (klog/log golden, services layout); Realms and Minesweeper against the C games; C golden files and pixel hashes): OK"; \
	  else cat $(BUILD)/rust-test.log; exit 1; fi; \
	else echo "rust tests: SKIPPED (cargo not found, see docs/RUST.md)"; fi

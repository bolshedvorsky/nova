# Nova: a Rust kernel and Rust programs (kernel/, libs/, apps/, games/), plus the parts that stay C by design: libs/libc + Doom (ports/doom) and
# nrc (tools/nrc/, the self-hosting Rust compiler). See docs/DEVELOPMENT.md.
#
#   make              build the Rust kernel and all Rust programs (cargo, target aarch64-unknown-uefi)
#   make everything   also libc, Doom (after ports/doom/fetch.sh) and the nrc Rust compiler
#   make DEBUG=1      the same with heap red zones (Rust and libc); `make clean` when switching to or from it
#   make test         Rust host tests + libc host tests + nrc tests (self-hosting compiler); must exit 0
#   make disk / run   update the VM disk / boot it in UTM
CLANG ?= /opt/homebrew/opt/llvm/bin/clang
LLD   ?= lld-link

BUILD := build
LDFLAGS := /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512

.PHONY: all rust disk run clean test everything
all: rust

# Everything the Nova disk can hold: the Rust system, the C library, Doom (if fetched) and the nrc compiler.
# Typical use:   make everything && make run
everything: all libc nrc
	@if [ -d $(DG) ]; then $(MAKE) doom; else echo "doom: skipped (run ports/doom/fetch.sh first)"; fi

disk: all nrc
	./scripts/make-disk.sh

# every low-level feature checked inside the VM (powers the VM off and on)
.PHONY: smoke
smoke: all libc nrc test-nrc
	./scripts/smoke.py

run: disk
	./scripts/run.sh

clean:
	rm -rf $(BUILD) target

# ---- C library (libs/libc) --------------------------------------------------------------------------------------
# A static archive for native programs: `make libc`. Programs provide `int main(int, char **)`; the library's crt0
# provides efi_main. Link:  $(LLD) $(LDFLAGS) /out:prog.efi prog.o build/libc/libc.a   (only needed objects are pulled in)
LLVM_AR   ?= /opt/homebrew/opt/llvm/bin/llvm-ar
LIBC_RES  := $(shell $(CLANG) -print-resource-dir 2>/dev/null)/include
LIBC_INC  := libs/libc/include
LIBC_CFLAGS := --target=aarch64-unknown-windows-msvc -ffreestanding -fno-math-errno -fno-stack-protector -fno-builtin -fshort-wchar -mno-red-zone \
               -nostdinc -isystem $(LIBC_RES) -I$(LIBC_INC) -U_WIN32 -U_MSC_VER -Wall -Wextra -O2 -std=c11
ifdef DEBUG
LIBC_CFLAGS += -DNOVA_REDZONE
RUST_FEATURES := --features nova-rt/redzone
endif
LIBC_SRCS := $(wildcard libs/libc/src/*.c)
LIBC_OBJS := $(patsubst libs/libc/src/%.c,$(BUILD)/libc/%.o,$(LIBC_SRCS))
LIBC_HDRS := $(wildcard libs/libc/include/*.h libs/libc/include/*/*.h libs/libc/src/*.h)
LIBC      := $(BUILD)/libc/libc.a

.PHONY: libc
libc: $(LIBC) $(BUILD)/libc/threadtest.efi $(BUILD)/libc/posixcheck.efi
$(BUILD)/libc/posixcheck.efi: libs/libc/tests/posixcheck.c $(LIBC)
	$(CLANG) $(LIBC_CFLAGS) -c $< -o $(BUILD)/libc/posixcheck.obj
	$(LLD) $(LDFLAGS) /out:$@ $(BUILD)/libc/posixcheck.obj $(LIBC)
# a check of the threads on the real machine, installed as /bin/threadtest
$(BUILD)/libc/threadtest.efi: libs/libc/tests/threadtest.c $(LIBC)
	$(CLANG) $(LIBC_CFLAGS) -c $< -o $(BUILD)/libc/threadtest.obj
	$(LLD) $(LDFLAGS) /out:$@ $(BUILD)/libc/threadtest.obj $(LIBC)

$(BUILD)/libc/%.o: libs/libc/src/%.c $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(LIBC_CFLAGS) -c $< -o $@

$(LIBC): $(LIBC_OBJS)
	@rm -f $@
	$(LLVM_AR) rcs $@ $(LIBC_OBJS)

# Host unit tests: the library's pure parts (strings, printf, math, fd table + pipes, paths, directories, glob, getopt,
# time conversion, environment, setjmp, ...) are compiled natively. libs/libc/tests/libc_rename.h gives every public name a nova_
# prefix (the list is generated from the modules' own symbols, see rename_gen.h) so they can be compared with the host's
# C library; the file system under the fd layer is a fake in-memory backend (libs/libc/tests/host_posix.c).
HOST_LIBC_MODS := string ctype strconv sort printf scanf math errno path fd dir env timeconv getopt setjmp wchar
HOST_LIBC_OBJS := $(patsubst %,$(BUILD)/hostlibc/%.o,$(HOST_LIBC_MODS))
HOST_LIBC_RAW  := $(patsubst %,$(BUILD)/hostlibc/raw/%.o,$(HOST_LIBC_MODS))
HOST_CFLAGS    := -O1 -g -Wall -Wextra -ffreestanding -fno-builtin -nostdinc -isystem $(LIBC_RES) -I$(LIBC_INC) -Ilibs/libc/src
# wchar_t is 16 bits on the target
$(BUILD)/hostlibc/raw/wchar.o $(BUILD)/hostlibc/wchar.o: HOST_CFLAGS += -fshort-wchar
.PHONY: test-libc
test: test-libc
test-libc: $(BUILD)/hostlibc/host_libc $(LIBC)
	clang -O1 -Wall -Wextra -idirafter libs/libc/include -Ilibs/libc/src -o $(BUILD)/hostlibclog libs/libc/tests/host_libclog.c libs/libc/src/log.c
	$(BUILD)/hostlibclog
	clang -O1 -ffreestanding -fno-builtin -Wall -idirafter libs/libc/include -Dmalloc=nova_malloc -Dfree=nova_free -Dcalloc=nova_calloc -Drealloc=nova_realloc -c libs/libc/src/malloc.c -o $(BUILD)/hostmalloc.o
	clang -O1 -Wall -Wextra -idirafter libs/libc/include libs/libc/tests/host_malloc.c $(BUILD)/hostmalloc.o -o $(BUILD)/hostmalloc
	$(BUILD)/hostmalloc
	clang -O1 -ffreestanding -fno-builtin -Wall -DNOVA_REDZONE -idirafter libs/libc/include -Dmalloc=nova_malloc -Dfree=nova_free -Dcalloc=nova_calloc -Drealloc=nova_realloc -c libs/libc/src/malloc.c -o $(BUILD)/hostmalloc-rz.o
	clang -O1 -Wall -Wextra -DNOVA_REDZONE -idirafter libs/libc/include libs/libc/tests/host_malloc.c $(BUILD)/hostmalloc-rz.o -o $(BUILD)/hostmalloc-rz
	$(BUILD)/hostmalloc-rz
	clang $(HOST_CFLAGS) -include libs/libc/tests/host_pthread_rename.h -c libs/libc/src/thread.c -o $(BUILD)/hostthread.o
	clang -O1 -g -Wall -Ilibs/libc/tests libs/libc/tests/host_pthread.c $(BUILD)/hostthread.o -o $(BUILD)/hostpthread
	$(BUILD)/hostpthread
	$(BUILD)/hostlibc/host_libc
	libs/libc/tests/check_libc_obj.sh $(dir $(CLANG))llvm-objdump $(BUILD)/libc
	libs/libc/tests/check_headers_cxx.sh $(CLANG) $(LIBC_RES)

$(BUILD)/hostlibc/raw/%.o: libs/libc/src/%.c $(LIBC_HDRS)
	@mkdir -p $(@D)
	clang $(HOST_CFLAGS) -c $< -o $@
$(BUILD)/hostlibc/rename_gen.h: $(HOST_LIBC_RAW)
	@nm -gU $(HOST_LIBC_RAW) | awk '$$2 ~ /^[TDBSC]$$/ { n = substr($$3, 2); if (n !~ /^__/ && n !~ /^nova_/ && n != "main") print "#define " n " nova_" n }' | sort -u > $@
$(BUILD)/hostlibc/%.o: libs/libc/src/%.c $(LIBC_HDRS) libs/libc/tests/libc_rename.h $(BUILD)/hostlibc/rename_gen.h
	@mkdir -p $(@D)
	clang $(HOST_CFLAGS) -I$(BUILD)/hostlibc -include libs/libc/tests/libc_rename.h -c $< -o $@
$(BUILD)/hostlibc/host_posix.o: libs/libc/tests/host_posix.c libs/libc/tests/libc_rename.h $(BUILD)/hostlibc/rename_gen.h $(LIBC_HDRS)
	clang $(HOST_CFLAGS) -I$(BUILD)/hostlibc -include libs/libc/tests/libc_rename.h -c $< -o $@
$(BUILD)/hostlibc/host_libc: libs/libc/tests/host_libc.c libs/libc/tests/host_libc_posix.inc libs/libc/tests/host_libc_wchar.inc libs/libc/tests/libc_nova.h $(HOST_LIBC_OBJS) $(BUILD)/hostlibc/host_posix.o
	bash libs/libc/tests/check_symbols.sh $(HOST_LIBC_OBJS) $(BUILD)/hostlibc/host_posix.o
	clang -O1 -g -Wall -Wno-format -Wno-format-security -Wno-deprecated-declarations -o $@ libs/libc/tests/host_libc.c $(HOST_LIBC_OBJS) $(BUILD)/hostlibc/host_posix.o -lm

# ---- Doom (optional): `ports/doom/fetch.sh` once, then `make doom` -------------------------------------------
DG        := ports/doom/doomgeneric/doomgeneric
DOOM_SRCS := dummy am_map doomdef doomstat dstrings d_event d_items d_iwad d_loop d_main d_mode d_net f_finale f_wipe g_game hu_lib hu_stuff info i_cdmus i_endoom i_joystick i_scale i_sound i_system i_timer memio m_argv m_bbox m_cheat m_config m_controls m_fixed m_menu m_misc m_random p_ceilng p_doors p_enemy p_floor p_inter p_lights p_map p_maputl p_mobj p_plats p_pspr p_saveg p_setup p_sight p_spec p_switch p_telept p_tick p_user r_bsp r_data r_draw r_main r_plane r_segs r_sky r_things sha1 sounds statdump st_lib st_stuff s_sound tables v_video wi_stuff w_checksum w_file w_main w_wad z_zone w_file_stdc i_input i_video doomgeneric mus2mid
DOOM_OBJS := $(addprefix $(BUILD)/doom/,$(addsuffix .o,$(DOOM_SRCS))) $(BUILD)/doom/doomgeneric_uefi.o $(BUILD)/doom/safesave.o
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
# a saved game that cannot be written keeps the old one (ports/doom/safesave.h)
$(BUILD)/doom/g_game.o: DOOM_CFLAGS += -include ports/doom/safesave.h
$(BUILD)/doom/g_game.o: ports/doom/safesave.h
$(BUILD)/doom/safesave.o: ports/doom/safesave.c $(LIBC_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(DOOM_CFLAGS) -c $< -o $@
$(BUILD)/doom/doom.efi: $(DOOM_OBJS) $(LIBC)
	$(LLD) /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512 /out:$@ $(DOOM_OBJS) $(LIBC)

# ---- nrc: our self-hosting Rust compiler (tools/nrc/, docs/NRC.md) ------------------------------------------------------
# builds build/nrc/{nrc0,nrc1.efi,nrc2.efi} (stage 0 by rustc, stages 1 and 2 by nrc itself in the emulator) and checks the fixed point
.PHONY: nrc test-nrc
nrc:
	$(MAKE) -C tools/nrc B=../../$(BUILD)/nrc all
test: test-nrc
test-nrc:
	$(MAKE) -C tools/nrc B=../../$(BUILD)/nrc test

# ---- Rust (docs/DEVELOPMENT.md): `make rust` builds the cargo workspace at the repo root for aarch64-unknown-uefi ----
# cargo is not on the default PATH: source ~/.cargo/env first. Skipped with a note when Rust is not installed.
RUST_OUT := target/aarch64-unknown-uefi/release
.PHONY: rust
rust:
	@if [ -f "$$HOME/.cargo/env" ]; then . "$$HOME/.cargo/env"; fi; \
	P=$$(grep -cE '^\| [0-9]+ \|' docs/PROMPTS.md); \
	G=$$(git rev-parse --short HEAD 2>/dev/null || echo nogit); git diff --quiet 2>/dev/null || G="$$G+"; \
	if command -v cargo >/dev/null 2>&1; then NOVA_VERSION_BASE="$$(cat VERSION)" NOVA_PROMPTS=$$P NOVA_GIT="$$G" cargo build --release --target aarch64-unknown-uefi $(RUST_FEATURES); \
	else echo "rust: cargo not found, skipping (see docs/DEVELOPMENT.md)"; fi

# Host tests of the Rust crates (run on the Mac, not on the UEFI target): the software console, the GUI library and clients, the file API and the
# file manager against real temp directories, against the golden files in tests/cases and the committed pixel hashes. Skipped with a note without cargo.
.PHONY: test-rust rust-test
test: test-rust
rust-test: test-rust
test-rust:
	@if [ -f "$$HOME/.cargo/env" ]; then . "$$HOME/.cargo/env"; fi; \
	if command -v cargo >/dev/null 2>&1; then \
	  mkdir -p $(BUILD); \
	  if (RUST_TEST_THREADS=1 cargo test -p nova-sys -p nova-sh -p nova-fs -p nova-tui -p edit-core -p code-core -p logview-core -p man-core -p coreutils-core -p diag-core -p nova-net -p systest-core -p nova-kbase -p nova-wm -p nova-gui -p nova-clients -p realms-core -p winmine-core -p nova-game -p nova-kernel) > $(BUILD)/rust-test.log 2>&1; then \
	    echo "rust ($$(grep -h '^test result: ok' $(BUILD)/rust-test.log | sed 's/.* ok. \([0-9]*\) passed.*/\1/' | paste -sd+ - | bc) tests: nova-sys vs services.h, nova-fs, nova-tui, edit, logview, systest, nova-gui + desktop clients, nova-kernel (shell, store, disk, log, GUI service, services layout), Realms and Minesweeper; golden files and pixel hashes): OK"; \
	  else cat $(BUILD)/rust-test.log; exit 1; fi; \
	else echo "rust tests: SKIPPED (cargo not found, see docs/DEVELOPMENT.md)"; fi

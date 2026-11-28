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

# Sample native programs (examples/*.c): freestanding UEFI apps, copied to /apps on the disk
EXAMPLES := $(patsubst examples/%.c,$(BUILD)/examples/%.efi,$(wildcard examples/*.c))

.PHONY: all disk run clean test
all: $(EFI) $(EXAMPLES)

$(BUILD)/%.o: src/%.c $(HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(CFLAGS) $(INC) -c $< -o $@

$(EFI): $(OBJS)
	$(LLD) $(LDFLAGS) /out:$@ $(OBJS)

$(BUILD)/examples/%.o: examples/%.c
	@mkdir -p $(@D)
	$(CLANG) $(CFLAGS) -c $< -o $@

$(BUILD)/examples/%.efi: $(BUILD)/examples/%.o
	$(LLD) $(LDFLAGS) /out:$@ $<

HOSTCC := clang -O1 -Wno-missing-field-initializers $(INC)
test:
	@mkdir -p $(BUILD)
	$(HOSTCC) -o $(BUILD)/hosttest tests/host_test.c src/lang/cc.c
	@for t in a b c d e; do $(BUILD)/hosttest tests/cases/$$t.c | diff - tests/cases/$$t.expected || exit 1; done; echo "compiler: OK"
	$(HOSTCC) -o $(BUILD)/hostdos tests/host_dos.c src/shell/dos.c src/fs/fs.c src/kernel/cmd.c src/lang/cccmd.c src/apps/exec.c src/lang/cc.c
	$(BUILD)/hostdos tests/cases/dos.in | diff - tests/cases/dos.expected && echo "dos layer: OK"
	$(HOSTCC) -o $(BUILD)/hostnc tests/host_nc.c src/apps/nc.c src/apps/edit.c src/fs/fs.c src/lang/cc.c src/kernel/cmd.c
	$(BUILD)/hostnc '<enter><tab><down><f5><enter><f7>tmp<enter><home><f6><bs><bs><bs><bs>tmp<enter>' 2>&1 | tee $(BUILD)/nc.log | grep -q "disk_mkdir tmp/src" && grep -q "disk_delete src]" $(BUILD)/nc.log && echo "nc (two panels, dirs): OK"

	@( $(BUILD)/hostnc '<f6><down><f7><^f>two<enter>X<^g>2<enter><tab><enter>Z<^s><^q>' edit notes.txt; $(BUILD)/hostnc 'ZZZ<esc>n' edit notes.txt; $(BUILD)/hostnc 'abc<esc>n' edit brandnew.txt ) 2>/dev/null | diff - tests/cases/edit.expected && echo "editor: OK"

disk: $(EFI) $(EXAMPLES)
	./scripts/make-disk.sh

run: disk
	./scripts/run-vbox.sh

clean:
	rm -rf $(BUILD)

# ---- Doom (optional): `scripts/fetch-doom.sh` once, then `make doom` -------------------------------------------
DG        := third_party/doomgeneric/doomgeneric
DOOM_SRCS := dummy am_map doomdef doomstat dstrings d_event d_items d_iwad d_loop d_main d_mode d_net f_finale f_wipe g_game hu_lib hu_stuff info i_cdmus i_endoom i_joystick i_scale i_sound i_system i_timer memio m_argv m_bbox m_cheat m_config m_controls m_fixed m_menu m_misc m_random p_ceilng p_doors p_enemy p_floor p_inter p_lights p_map p_maputl p_mobj p_plats p_pspr p_saveg p_setup p_sight p_spec p_switch p_telept p_tick p_user r_bsp r_data r_draw r_main r_plane r_segs r_sky r_things sha1 sounds statdump st_lib st_stuff s_sound tables v_video wi_stuff w_checksum w_file w_main w_wad z_zone w_file_stdc i_input i_video doomgeneric mus2mid
DOOM_OBJS := $(addprefix $(BUILD)/doom/,$(addsuffix .o,$(DOOM_SRCS))) $(BUILD)/doom/libc.o $(BUILD)/doom/doomgeneric_uefi.o
RESDIR    := $(shell $(CLANG) -print-resource-dir 2>/dev/null)/include
DOOM_CFLAGS := --target=aarch64-unknown-windows-msvc -ffreestanding -fno-stack-protector -fno-builtin -nostdinc -isystem $(RESDIR) \
               -Iports/doom -Iports/doom/include -I$(DG) -U_WIN32 -U_MSC_VER -O2 -w

.PHONY: doom
doom: $(BUILD)/doom/doom.efi

$(BUILD)/doom/%.o: $(DG)/%.c
	@mkdir -p $(@D)
	$(CLANG) $(DOOM_CFLAGS) -c $< -o $@
$(BUILD)/doom/libc.o: ports/doom/libc.c ports/doom/uefi.h
	@mkdir -p $(@D)
	$(CLANG) $(DOOM_CFLAGS) -c $< -o $@
$(BUILD)/doom/doomgeneric_uefi.o: ports/doom/doomgeneric_uefi.c ports/doom/uefi.h
	@mkdir -p $(@D)
	$(CLANG) $(DOOM_CFLAGS) -c $< -o $@
$(BUILD)/doom/doom.efi: $(DOOM_OBJS)
	$(LLD) /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512 /out:$@ $(DOOM_OBJS)

# ---- Nova Realms (games/realms): `make realms` builds build/games/realms.efi, `make test-realms` runs the host tests ----
REALMS_SRCS := games/realms/game.c games/realms/ai.c games/realms/render.c games/realms/app.c games/realms/platform_uefi.c
REALMS_HDRS := $(wildcard games/realms/*.h)
REALMS_CFLAGS := $(filter-out -O2,$(CFLAGS)) -O2 -fno-builtin -Wno-unused-function
REALMS_OBJS := $(patsubst games/realms/%.c,$(BUILD)/games/realms/%.o,$(REALMS_SRCS))

.PHONY: realms test-realms
realms: $(BUILD)/games/realms.efi

$(BUILD)/games/realms/%.o: games/realms/%.c $(REALMS_HDRS)
	@mkdir -p $(@D)
	$(CLANG) $(REALMS_CFLAGS) -c $< -o $@

$(BUILD)/games/realms.efi: $(REALMS_OBJS)
	$(LLD) $(LDFLAGS) /out:$@ $(REALMS_OBJS)

REALMS_HOST := clang -O1 -g -fsanitize=address,undefined -Wall -Wextra -Wno-unused-function -Wno-missing-field-initializers
test-realms:
	@mkdir -p $(BUILD)/games
	$(REALMS_HOST) -o $(BUILD)/games/test_sim games/realms/test/test_sim.c games/realms/game.c games/realms/ai.c
	$(BUILD)/games/test_sim
	$(REALMS_HOST) -o $(BUILD)/games/test_ui games/realms/test/test_ui.c games/realms/app.c games/realms/render.c games/realms/game.c games/realms/ai.c games/realms/platform_host.c
	$(BUILD)/games/test_ui $(BUILD)/games/shots

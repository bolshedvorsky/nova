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

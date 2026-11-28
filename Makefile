CLANG ?= /opt/homebrew/opt/llvm/bin/clang
LLD   ?= lld-link

BUILD := build
EFI   := $(BUILD)/BOOTAA64.EFI

CFLAGS := --target=aarch64-unknown-windows-msvc -ffreestanding -fno-stack-protector \
          -fshort-wchar -mno-red-zone -Wall -Wextra -Wno-missing-field-initializers -O2 -std=c11
LDFLAGS := /subsystem:efi_application /entry:efi_main /nodefaultlib /base:0 /filealign:512

.PHONY: all disk run clean test
all: $(EFI)

OBJS := $(BUILD)/kernel.o $(BUILD)/cc.o $(BUILD)/fs.o $(BUILD)/nc.o $(BUILD)/dos.o $(BUILD)/cmd.o $(BUILD)/modules.o $(BUILD)/cccmd.o

$(BUILD)/%.o: src/%.c $(wildcard src/*.h)
	@mkdir -p $(BUILD)
	$(CLANG) $(CFLAGS) -c $< -o $@

$(EFI): $(OBJS)
	$(LLD) $(LDFLAGS) /out:$@ $(OBJS)

HOSTCC := clang -O1 -Wno-missing-field-initializers
test:
	@mkdir -p $(BUILD)
	$(HOSTCC) -o $(BUILD)/hosttest tests/host_test.c src/cc.c && $(BUILD)/hosttest tests/cases/a.c | diff - tests/cases/a.expected && $(BUILD)/hosttest tests/cases/b.c | diff - tests/cases/b.expected && echo "compiler: OK"
	$(HOSTCC) -o $(BUILD)/hostdos tests/host_dos.c src/dos.c src/fs.c src/cmd.c src/cccmd.c src/cc.c
	$(BUILD)/hostdos tests/cases/dos.in | diff - tests/cases/dos.expected && echo "dos layer: OK"
	$(HOSTCC) -o $(BUILD)/hostnc tests/host_nc.c src/nc.c src/fs.c src/cc.c src/cmd.c
	$(BUILD)/hostnc '<down><f5><bs><bs><bs><bs><bs><bs><bs>x.c<enter><f10>' 2>&1 | grep -q "disk_save x.c" && echo "nc: OK"

disk: $(EFI)
	./scripts/make-disk.sh

run: disk
	./scripts/run-vbox.sh

clean:
	rm -rf $(BUILD)

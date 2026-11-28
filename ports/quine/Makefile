SRC := $(shell find src rt -name '*.c' -o -name '*.h')
B ?= build

all: $(B)/quine $(B)/qcc $(B)/emu

# ---- Quine itself (macOS asm output), unchanged bootstrap:
# stage 0: built by clang;  stage 1: built by stage 0;  stage 2: built by stage 1
$(B)/quine0: $(SRC)
	@mkdir -p $(B) && clang -w src/main.c -o $@
$(B)/quine1: $(B)/quine0
	$(B)/quine0 src/main.c > $(B)/stage1.s && clang $(B)/stage1.s -o $@
$(B)/quine: $(B)/quine1
	$(B)/quine1 src/main.c > $(B)/stage2.s && clang $(B)/stage2.s -o $@

# ---- qcc: Quine + assembler + PE writer + runtime -> Nova .efi
src/rt_embed.c: rt/rt.c scripts/embed-rt.sh
	sh scripts/embed-rt.sh > $@
$(B)/qcc: $(SRC) src/rt_embed.c
	@mkdir -p $(B) && clang -w src/qcc.c -o $@
# the same compiler built by Quine (proves qcc is inside Quine's C subset)
$(B)/qcc-q: $(B)/quine
	$(B)/quine src/qcc.c > $(B)/qcc-q.s && clang $(B)/qcc-q.s -o $@
# host-side ARM64/UEFI emulator used by the tests
$(B)/emu: tests/emu.c
	@mkdir -p $(B) && clang -O2 -w tests/emu.c -o $@

# Nova programs for the owner to copy to /apps (see README)
efi: $(B)/qcc
	$(B)/qcc tests/nova/fib.c -o $(B)/fib.efi
	$(B)/qcc tests/cases/hello.c -o $(B)/hello.efi
	$(B)/qcc tests/nova/args.c -o $(B)/args.efi
	$(B)/qcc tests/nova/primes.c -o $(B)/primes.efi
	$(B)/qcc tests/nova/fmt.c -o $(B)/fmt.efi
	$(B)/qcc tests/nova/files.c -o $(B)/files.efi
	$(B)/qcc src/qcc.c -o $(B)/qcc.efi

bootstrap:
	sh scripts/bootstrap.sh

# everything: original Quine tests, assembler vs clang, PE validity, programs in the emulator,
# Quine-built qcc == clang-built qcc, and the self-hosting fixed point (qcc.efi run in the emulator)
test: $(B)/quine $(B)/qcc $(B)/qcc-q $(B)/emu
	sh tests/run.sh $(B)/quine $(B)/tests
	bash tests/check.sh $(B)

clean:
	rm -rf $(B)
.PHONY: all bootstrap test clean efi

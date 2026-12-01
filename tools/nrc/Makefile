# nrc - the Nova Rust compiler (see docs/NRC.md). Stage 0 is built by rustc; stage 1 is nrc compiled by stage 0 and run in
# the ARM64/UEFI emulator (tests/emu.rs); stage 2 is nrc compiled by stage 1. Stages 1 and 2 must be byte-identical.
#   make        build stage 0, 1 and 2 (and check the fixed point)
#   make test   run the test programs (compared with rustc) and the bootstrap check
B ?= build
RUSTC ?= rustc
SRC := $(wildcard src/*.rs) rt/rt.rs

.PHONY: all test clean
all: $(B)/nrc2.efi $(B)/emu
	@cmp $(B)/nrc1.efi $(B)/nrc2.efi && echo "nrc: self-hosting fixed point reached (stage 1 == stage 2, $$(wc -c < $(B)/nrc2.efi | tr -d ' ') bytes)"

$(B)/nrc0: $(SRC)
	@mkdir -p $(B)
	@if [ -f "$$HOME/.cargo/env" ]; then . "$$HOME/.cargo/env"; fi; $(RUSTC) --edition 2021 -O -C overflow-checks=off src/main.rs -o $@
$(B)/emu: tests/emu.rs
	@mkdir -p $(B)
	@if [ -f "$$HOME/.cargo/env" ]; then . "$$HOME/.cargo/env"; fi; $(RUSTC) --edition 2021 -O tests/emu.rs -o $@
$(B)/nrc1.efi: $(B)/nrc0
	$(B)/nrc0 src/main.rs -o $@
$(B)/nrc2.efi: $(B)/nrc1.efi $(B)/emu
	$(B)/emu -C . $(B)/nrc1.efi src/main.rs -o $@ > $(B)/stage2.log 2>&1 || (cat $(B)/stage2.log; exit 1)

test: all
	B=$(B) tests/run.sh
	@for d in demo/*.rs; do n=$$(basename $$d .rs); $(B)/nrc0 $$d -o $(B)/demo-$$n.efi && $(B)/emu $(B)/demo-$$n.efi > /dev/null 2>&1; r=$$?; echo "demo $$n: exit $$r"; done
clean:
	rm -rf $(B)

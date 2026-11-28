SRC := $(shell find src -name '*.c' -o -name '*.h')
B := build

all: $(B)/quine

# stage 0: built by clang;  stage 1: built by stage 0;  stage 2: built by stage 1
$(B)/quine0: $(SRC)
	@mkdir -p $(B) && clang -w src/main.c -o $@
$(B)/quine1: $(B)/quine0
	$(B)/quine0 src/main.c > $(B)/stage1.s && clang $(B)/stage1.s -o $@
$(B)/quine: $(B)/quine1
	$(B)/quine1 src/main.c > $(B)/stage2.s && clang $(B)/stage2.s -o $@

# the real test: self-compilation reaches a fixed point
bootstrap:
	sh scripts/bootstrap.sh

test: $(B)/quine
	sh tests/run.sh $(B)/quine

clean:
	rm -rf $(B)
.PHONY: all bootstrap test clean

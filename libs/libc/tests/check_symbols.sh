#!/bin/bash
# Fails if any object file given as argument defines a global symbol that is not prefixed nova_ (or is a __internal name).
# Used by `make test`: an unrenamed public function would silently shadow the host C library in the host unit test.
bad=$(nm -gU "$@" | awk '$2 ~ /^[TDBSC]$/ && $3 !~ /^_(nova_|_)/ { print $3 }')
if [ -n "$bad" ]; then
    echo "host test objects define symbols without the nova_ prefix:" $bad
    exit 1
fi

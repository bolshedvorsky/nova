//! The sample files seeded at boot (identical text to `fs_seed` in src/kernel/kernel.c). A user's saved version wins.

pub const S_HELLO: &str = concat!(
    "int main() {\n",
    "    prints(\"Hello from Nova!\\n\");\n",
    "    return 0;\n",
    "}\n"
);

pub const S_FIB: &str = concat!(
    "int fib(int n) {\n",
    "    if (n < 2) return n;\n",
    "    return fib(n - 1) + fib(n - 2);\n",
    "}\n",
    "int main() {\n",
    "    for (int i = 0; i < 15; i++) print(fib(i));\n",
    "    return 0;\n",
    "}\n"
);

pub const S_PRIMES: &str = concat!(
    "int sieve[200];\n",
    "int main() {\n",
    "    for (int i = 2; i < 200; i++) sieve[i] = 1;\n",
    "    for (int i = 2; i < 200; i++) {\n",
    "        if (sieve[i]) {\n",
    "            print(i);\n",
    "            for (int j = i * i; j < 200; j += i) sieve[j] = 0;\n",
    "        }\n",
    "    }\n",
    "    return 0;\n",
    "}\n"
);

pub const S_DEMO: &str = concat!(
    "@echo off\n",
    "rem Nova demo batch file.  Try:  demo World\n",
    "echo Hello, %1!\n",
    "date\n",
    "echo.\n",
    "echo C programs on this disk:\n",
    "dir *.c\n",
    "echo Lines that mention main:\n",
    "type fib.c | find /n main\n"
);

pub const S_STRINGS: &str = concat!(
    "/* strings, pointers and the built-in library */\n",
    "char name[40];\n",
    "int main() {\n",
    "    prints(\"Your name? \");\n",
    "    readline(name, 40);\n",
    "    prints(\"Hello, \"); prints(name); prints(\"! (\");\n",
    "    print(strlen(name));\n",
    "    puts(\" letters)\");\n",
    "    return 0;\n",
    "}\n"
);

pub const S_STRUCTS: &str = concat!(
    "/* structs and printf */\n",
    "struct Point { int x; int y; };\n",
    "struct Node { int val; struct Node *next; };\n",
    "struct Node pool[3];\n",
    "\n",
    "int main() {\n",
    "    struct Point p; p.x = 3; p.y = 4;\n",
    "    printf(\"point (%d, %d), distance^2 = %d\\n\", p.x, p.y, p.x * p.x + p.y * p.y);\n",
    "    for (int i = 0; i < 3; i++) { pool[i].val = i * 100; if (i < 2) pool[i].next = &pool[i + 1]; }\n",
    "    struct Node *n = pool; int total = 0;\n",
    "    while (n) { printf(\"node %3d\\n\", n->val); total += n->val; n = n->next; }\n",
    "    printf(\"total = %d, hex = 0x%x\\n\", total, total);\n",
    "    return 0;\n",
    "}\n"
);


/// (name, text) in seeding order.
pub const FILES: [(&str, &str); 6] = [
    ("hello.c", S_HELLO), ("fib.c", S_FIB), ("primes.c", S_PRIMES), ("demo.bat", S_DEMO), ("strings.c", S_STRINGS), ("structs.c", S_STRUCTS),
];

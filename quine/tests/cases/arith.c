int printf(char *fmt, ...);
long fact(int n) { if (n <= 1) return 1; return n * fact(n - 1); }
int fib(int n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
int main() {
  int i; long big = 1; int x = 2147483647;
  printf("%d %d %d %d %d\n", 7 + 3, 7 - 10, 7 * 3, 7 / 2, -7 % 3);
  printf("%d %d %d %d\n", 1 << 10, -1024 >> 3, 12 & 10, 12 | 3);
  printf("%d %d %d\n", 12 ^ 5, ~5, !0);
  printf("%d %d\n", x + 1, x * 2);
  printf("%ld %ld\n", fact(15), fact(20));
  for (i = 0; i < 40; i++) big = big * 3;
  printf("%ld %d\n", big, fib(20));
  printf("%d %d %d %d\n", 3 < 4, 3 >= 4, 5 == 5, 5 != 5);
  printf("%d %d\n", 1 && 0, 0 || 2);
  return 0;
}

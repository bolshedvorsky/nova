int printf(char *fmt, ...);
long fib(long n) { if (n < 2) return n; return fib(n - 1) + fib(n - 2); }
int main() {
  long i;
  for (i = 0; i <= 20; i++) printf("fib(%2ld) = %ld\n", i, fib(i));
  printf("fib(30) = %ld\n", fib(30));
  return 0;
}
